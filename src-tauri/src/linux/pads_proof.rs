//! Controllers as Omoio and the emulators have them on Linux, with ones made up
//! in the kernel and real programs to hear them: SDL in the versions the
//! emulators have, and Cemu and Dolphin themselves. Only on request
//! (.github/workflows/linux-pads.yml, which has what this starts).

use super::proof::{a_gamecube_game, a_wii_u_game, installed, within};
use super::{evdev, x11};
use crate::core::console::Console;
use crate::core::library::Library;
use crate::session::Session;
use crate::{commands, pads, raw_input};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager};

const SOON: Duration = Duration::from_secs(3);
/// Long enough for a press to have come, for saying that none did.
const A_WHILE: Duration = Duration::from_millis(400);

fn start(program: &mut Command) -> (Child, ChildStdin, BufReader<ChildStdout>) {
    let mut child = program.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (into, out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    (child, into, BufReader::new(out))
}

/// The made up pads (.github/linux-pads/pads.py).
struct MadeUp {
    orders: ChildStdin,
    answers: BufReader<ChildStdout>,
    _program: Child,
}

impl MadeUp {
    fn new() -> Self {
        let (program, orders, answers) = start(Command::new("python3").arg(std::env::var("OMOIO_PADS").unwrap()));
        Self { orders, answers, _program: program }
    }

    fn order(&mut self, order: &str) -> String {
        writeln!(self.orders, "{order}").unwrap();
        let mut answer = String::new();
        self.answers.read_line(&mut answer).unwrap();
        answer.trim().to_string()
    }

    fn hold(&mut self, pad: &str, place: &str) {
        self.order(&format!("hold {pad} {place}"));
    }

    fn let_go(&mut self, pad: &str, place: &str) {
        self.order(&format!("let {pad} {place}"));
    }
}

/// A program that says what SDL hears (.github/linux-pads/hears.c).
struct Hears {
    program: Child,
    said: Arc<Mutex<Vec<String>>>,
}

impl Hears {
    fn start(program: &str) -> Self {
        let mut command = Command::new(program);
        evdev::tell(&mut command);
        let (program, _, out) = start(&mut command);
        let said = Arc::new(Mutex::new(Vec::new()));
        let lines = said.clone();
        std::thread::spawn(move || out.lines().map_while(Result::ok).for_each(|line| lines.lock().unwrap().push(line)));
        let hears = Self { program, said };
        assert!(within(SOON, || hears.said.lock().unwrap().iter().any(|line| line == "ready")));
        hears
    }

    fn says(&self, line: &str) -> bool {
        within(SOON, || self.said.lock().unwrap().iter().any(|said| said == line))
    }

    fn forget(&self) {
        self.said.lock().unwrap().clear();
    }
}

impl Drop for Hears {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}

const KINDS: [&str; 14] = [
    "xbox-360",
    "ps5",
    "xbox-360-dongle",
    "steam-deck",
    "xbox-series",
    "ps4",
    "xbox-bluetooth",
    "switch-pro",
    "ps4-bluetooth",
    "ps5-bluetooth",
    "switch-pro-bluetooth",
    "steams-own",
    "xbox-360",
    "ps4",
];

/// Each place by SDL's word for it.
const PLACES: [(&str, &str); 17] = [
    ("South", "a"),
    ("East", "b"),
    ("West", "x"),
    ("North", "y"),
    ("LB", "leftshoulder"),
    ("RB", "rightshoulder"),
    ("LT", "lefttrigger"),
    ("RT", "righttrigger"),
    ("LS", "leftstick"),
    ("RS", "rightstick"),
    ("Back", "back"),
    ("Start", "start"),
    ("Guide", "guide"),
    ("Up", "dpup"),
    ("Down", "dpdown"),
    ("Left", "dpleft"),
    ("Right", "dpright"),
];

fn holds(device: &str, places: &[&str]) -> bool {
    within(SOON, || pads::held(device).is_some_and(|held| held == places))
}

/// Every kind of pad at once: Omoio hears each place on it, and SDL calls it
/// what Omoio says it does and hears the same place.
fn sdl_agrees(made_up: &mut MadeUp) -> Result<(), String> {
    pads::connected();
    let numbers: Vec<String> = KINDS.iter().map(|kind| made_up.order(&format!("plug {kind}"))).collect();
    if !within(Duration::from_secs(15), || pads::connected().len() == KINDS.len()) {
        return Err(format!("Omoio has only {:?}", pads::connected()));
    }
    // Those of one name are numbered anew while the last ones come in.
    std::thread::sleep(Duration::from_secs(2));
    let mut wrong = Vec::new();
    let mut known = Vec::new();
    for (kind, number) in KINDS.iter().zip(&numbers) {
        made_up.hold(number, "South");
        let pressed = || pads::connected().into_iter().filter(|pad| pads::held(&pad.device).is_some_and(|held| held == ["South"])).collect::<Vec<_>>();
        within(SOON, || pressed().len() == 1);
        let pad = pressed().pop();
        made_up.let_go(number, "South");
        let Some(pad) = pad else {
            wrong.push(format!("nothing is heard of {kind}"));
            continue;
        };
        println!("{kind}: {} ({}), to Cemu {:?}", pad.device, pad.family, evdev::cemu_name(&pad.device));
        for (place, _) in PLACES {
            made_up.hold(number, place);
            if !holds(&pad.device, &[place]) {
                wrong.push(format!("{kind}: {place} is {:?}", pads::held(&pad.device)));
            }
            made_up.let_go(number, place);
            holds(&pad.device, &[]);
        }
        known.push((*kind, number, pad));
    }
    for program in std::env::var("OMOIO_SDLS").unwrap().split(' ') {
        pads::rescan();
        let hears = Hears::start(program);
        let said = hears.said.lock().unwrap().clone();
        println!("{program}: {said:#?}");
        for (kind, number, pad) in &known {
            let name = evdev::cemu_name(&pad.device).unwrap();
            if !said.contains(&format!("pad {name}|{}", pad.device)) {
                wrong.push(format!("{program} has no {name}|{} ({kind})", pad.device));
                continue;
            }
            for (place, word) in PLACES {
                hears.forget();
                made_up.hold(number, place);
                let down = hears.says(&format!("{name} {word} 1"));
                made_up.let_go(number, place);
                if !down || !hears.says(&format!("{name} {word} 0")) {
                    wrong.push(format!("{program} hears {:?} for {place} of {kind}", hears.said.lock().unwrap()));
                }
            }
        }
        wrong.extend(goes_deaf(made_up, &hears, program, known[0].1, &known[0].2.device));
    }
    for number in &numbers {
        made_up.order(&format!("unplug {number}"));
    }
    if !within(SOON, || pads::connected().is_empty()) {
        wrong.push(format!("still here: {:?}", pads::connected()));
    }
    if wrong.is_empty() { Ok(()) } else { Err(format!("{wrong:#?}")) }
}

/// A program hears nothing while it is to be deaf, but hears let go what was held
/// as that began, and Omoio hears everything.
fn goes_deaf(made_up: &mut MadeUp, hears: &Hears, program: &str, number: &str, device: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut check = |good: bool, what: &str| {
        println!("{program}: {what}: {good}");
        if !good {
            wrong.push(format!("{program}: not so: {what}"));
        }
    };
    let name = evdev::cemu_name(device).unwrap();
    let pid = hears.program.id();
    made_up.hold(number, "East");
    hears.says(&format!("{name} b 1"));
    evdev::hush(pid, true);
    std::thread::sleep(A_WHILE);
    made_up.let_go(number, "East");
    check(hears.says(&format!("{name} b 0")), "what was held is heard let go");
    std::thread::sleep(A_WHILE);
    hears.forget();
    made_up.hold(number, "South");
    check(holds(device, &["South"]), "Omoio hears a press in its menu");
    std::thread::sleep(A_WHILE);
    check(hears.said.lock().unwrap().is_empty(), "the game doesn't hear it");
    pads::rescan();
    made_up.let_go(number, "South");
    std::thread::sleep(A_WHILE);
    made_up.hold(number, "West");
    std::thread::sleep(A_WHILE);
    made_up.let_go(number, "West");
    std::thread::sleep(A_WHILE);
    check(hears.said.lock().unwrap().is_empty(), "nor after the pads are looked at afresh");
    evdev::hush(pid, false);
    std::thread::sleep(A_WHILE);
    made_up.hold(number, "South");
    check(hears.says(&format!("{name} a 1")), "the game hears again after");
    made_up.let_go(number, "South");
    wrong
}

/// The keyboard and mouse as X11 tells of them, with xdotool on them.
fn keyboard_and_mouse() -> Result<(), String> {
    let press = |words: &[&str]| assert!(Command::new("xdotool").args(words).status().unwrap().success());
    let layout = |name: &str| assert!(Command::new("setxkbmap").arg(name).status().unwrap().success());
    let reader = raw_input::start()?;
    let mut wrong = Vec::new();
    let mut check = |good: bool, what: &str| {
        println!("Keyboard and mouse: {what}: {good}");
        if !good {
            wrong.push(what.to_string());
        }
    };
    layout("us");
    press(&["keydown", "w", "keydown", "Up"]);
    check(within(SOON, || raw_input::take().keys == [0x11, 0xE048].into()), "W and the up arrow are heard");
    press(&["keyup", "w", "keyup", "Up", "mousedown", "3"]);
    check(within(SOON, || raw_input::take().keys.is_empty() && raw_input::buttons() == 2), "the right mouse button is heard");
    press(&["mouseup", "3", "click", "4"]);
    check(within(SOON, || raw_input::buttons() == 0 && raw_input::take().wheel_up == 1), "the wheel is heard");
    raw_input::take();
    press(&["mousemove_relative", "30", "20"]);
    std::thread::sleep(A_WHILE);
    let moved = raw_input::take();
    check(moved.dx > 0 && moved.dy > 0, &format!("the mouse is heard to move, by {} and {}", moved.dx, moved.dy));
    reader.stop();
    let scan = |key: &str| crate::core::keys::scan_code(key).unwrap();
    check(crate::core::keys::KEYS.iter().all(|(_, scan)| x11::key_name(*scan).is_some()), "every key has a name for Dolphin");
    check(x11::key_name(scan("KeyW")).as_deref() == Some("W") && x11::key_name(scan("Enter")).as_deref() == Some("Return"), "W and Return");
    layout("de");
    check(x11::typed(scan("KeyY")) == Some('z') && x11::typed(scan("Semicolon")) == Some('ö'), "a German keyboard types z and ö there");
    layout("us");
    if wrong.is_empty() { Ok(()) } else { Err(format!("{wrong:?}")) }
}

/// What a player brings from Windows, by hand, as docs/linux.md says: a Wii U
/// save and the figures, with the names they have there.
fn write_windows_things(app: &AppHandle, cemu: &Path) {
    let save = cemu.join("portable/mlc01/usr/save/00050000/10ffff01/user/80000001");
    std::fs::create_dir_all(&save).unwrap();
    std::fs::write(save.join("Save_Header"), "made on Windows").unwrap();
    let figures = crate::portal_menu::folder(app).unwrap();
    std::fs::create_dir_all(figures.join("Backups/Bash.sky")).unwrap();
    for name in FIGURES {
        std::fs::write(figures.join(format!("{name}.sky")), [0; 1024]).unwrap();
    }
}

const FIGURES: [&str; 3] = ["Bash", "Boom Jet (Bottom)", "Eon's Elite Chop Chop"];

/// A game in the emulator itself hears the pad it is given, and not while a menu
/// is over it.
async fn emulators_hear(app: &AppHandle, made_up: &mut MadeUp) -> Result<(), String> {
    let games = app.path().data_dir().unwrap().join("made-up-games");
    let number = made_up.order("plug ps5");
    within(SOON, || pads::connected().len() == 1);
    for backend in crate::backends::all().iter().filter(|backend| [Console::WiiU, Console::GameCube].contains(&backend.console())) {
        let name = backend.name();
        installed(app, *backend).await?;
        let own = backend.exe(app)?.ancestors().find(|folder| folder.ends_with("app")).unwrap().parent().unwrap().to_path_buf();
        let wii_u = backend.console() == Console::WiiU;
        let (game, log) = if wii_u {
            // Has Cemu write down what a game says (`CoreinitLogging`, CemuLogging.h).
            let settings = own.join("portable/settings.xml");
            let text = std::fs::read_to_string(&settings).unwrap_or_else(|_| "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<content>\n</content>\n".into());
            std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
            std::fs::write(&settings, text.replacen("<content>", "<content>\n    <logflag>131072</logflag>", 1)).unwrap();
            write_windows_things(app, &own);
            (a_wii_u_game(&games, "Snake"), own.join("portable/log.txt"))
        } else {
            (a_gamecube_game(&games, "Omoio"), own.join("User/Logs/dolphin.log"))
        };
        commands::import_game(app.clone(), game.to_string_lossy().into_owned(), app.state::<commands::InstallState>()).await?;
        let library = Library::load(&commands::library_path(app)?);
        let game = library.games().iter().find(|game| game.console == backend.console()).ok_or("the library doesn't have it")?;
        commands::launch_game(app.clone(), game.title_id.clone()).await?;
        let session = app.state::<Session>();
        let pid = session.pid().ok_or("no process")?;
        let text = || String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
        let started = within(Duration::from_secs(90), || if wii_u { text().contains("TITLE started") } else { text().contains("Added device: SDL/") });
        for line in text().lines().filter(|line| line.contains("TITLE") || line.contains("Added device") || line.contains("ontroller")) {
            println!("{name}: {line}");
        }
        if !started {
            return Err(format!("{name} didn't start the game:\n{}", text()));
        }
        if wii_u {
            if !text().contains("TITLE save says made on Windows") {
                return Err(format!("{name} doesn't find the save"));
            }
            let figures: Vec<String> = crate::portal_menu::list(app).into_iter().map(|figure| figure.name).collect();
            let kept = backend.save_folders(app, game);
            println!("Omoio's figures: {figures:?}, and the game's save: {:?}", kept.iter().map(|part| &part.saves).collect::<Vec<_>>());
            if FIGURES.iter().any(|name| !figures.contains(&name.to_string())) || kept.is_empty() {
                return Err("Omoio doesn't find the figures or the save".to_string());
            }
            std::thread::sleep(Duration::from_secs(3));
            let pressed = || text().lines().filter(|line| line.contains("TITLE buttons") && !line.ends_with(" 0000")).count();
            let mut press = |place: &str, heard: bool| {
                let before = pressed();
                made_up.hold(&number, place);
                let came = within(if heard { SOON } else { Duration::from_secs(1) }, || pressed() > before);
                made_up.let_go(&number, place);
                std::thread::sleep(A_WHILE);
                println!("{name}: {place} heard: {came}. Last said: {:?}", text().lines().rfind(|line| line.contains("TITLE buttons")));
                if came == heard { Ok(()) } else { Err(format!("{name}: {place} heard: {came}, and not {heard}")) }
            };
            for place in ["South", "East", "West", "North", "LT", "Up", "Start"] {
                press(place, true)?;
            }
            evdev::hush(pid, true);
            std::thread::sleep(A_WHILE);
            press("South", false)?;
            evdev::hush(pid, false);
            std::thread::sleep(A_WHILE);
            press("South", true)?;
        } else if !text().contains("Added device: SDL/0/PS5 Controller") {
            return Err(format!("{name} has the pad under another name"));
        }
        commands::stop_game(app.clone()).await;
        within(Duration::from_secs(20), || session.playing().is_none());
    }
    made_up.order(&format!("unplug {number}"));
    Ok(())
}

#[test]
#[ignore = "makes up controllers in the kernel and starts real emulators"]
fn pads_are_heard_and_kept_from_games() {
    let app = crate::omoio().any_thread().build(tauri::generate_context!()).unwrap();
    let handle = app.handle().clone();
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut made_up = MadeUp::new();
        let all = [
            ("SDL", sdl_agrees(&mut made_up)),
            ("Keyboard and mouse", keyboard_and_mouse()),
            ("Emulators", tauri::async_runtime::block_on(emulators_hear(&handle, &mut made_up))),
        ];
        tauri::async_runtime::block_on(commands::stop_game(handle.clone()));
        let failed: Vec<String> = all.into_iter().filter_map(|(what, done)| Some(format!("{what}: {}", done.err()?))).collect();
        say.send(failed).unwrap();
        handle.exit(0);
    });
    app.run_return(|_, _| {});
    let failed = said.recv().unwrap();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
