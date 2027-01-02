//! Omoio's own way from nothing to a game and back, with the real emulators:
//! each is installed, given a game, started, seen and closed as the app does
//! it. Only on request, as it fetches them (.github/workflows/linux-emulators.yml).
//!
//! The games are made up here, apart from the Wii U's: a free one with its source
//! open (github.com/ulquiorra-dev/Simple_SDL_Snake_WiiU_Port, GPL-3.0), which
//! the workflow fetches.

use crate::backends::{self, EmulatorBackend};
use crate::commands::{self, InstallState};
use crate::core::console::Console;
use crate::core::library::Library;
use crate::linux::x11;
use crate::session::Session;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

fn write(file: PathBuf, bytes: &[u8]) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, bytes).unwrap();
}

/// A 3DS program of one instruction, which goes back to itself.
fn a_3ds_game(dir: &Path) -> PathBuf {
    let words = |words: &[u32]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
    let code = 0x1000u32;
    let mut file = b"3DSX\x20\0\x08\0".to_vec();
    file.extend(words(&[0, 0, code, 0, 0, 0]));
    file.extend([0; 3 * 8]);
    file.extend(words(&[0xEAFF_FFFE]));
    file.resize(file.len() + code as usize - 4, 0);
    let game = dir.join("3ds/Made up.3dsx");
    write(game.clone(), &file);
    game
}

/// A GameCube disc whose program goes back to itself. The disc's own
/// loader says where that is, as YAGCD's chapter 13.2 has it.
pub(super) fn a_gamecube_game(dir: &Path, name: &str) -> PathBuf {
    let big = |words: &[u32]| words.iter().flat_map(|word| word.to_be_bytes()).collect::<Vec<u8>>();
    let mut boot = vec![0; 0x440];
    boot[..6].copy_from_slice(b"GOMP01");
    boot[0x1C..0x20].copy_from_slice(&0xC233_9F3Du32.to_be_bytes());
    boot[0x20..0x20 + name.len()].copy_from_slice(name.as_bytes());
    // Where its program and its list of files are, and how long that is.
    boot[0x420..0x430].copy_from_slice(&big(&[0x4000, 0x5000, 12, 12]));
    let mut settings = vec![0; 0x2000];
    settings[0x1B] = 2;

    let mut loader = b"2027/01/01\0\0\0\0\0\0".to_vec();
    let code = big(&[
        0x3CC0_8120, // the code is at 0x81200000
        0x38E6_0040, 0x90E3_0000, // its first function,
        0x38E6_0050, 0x90E4_0000, // the one with what to read,
        0x38E6_0058, 0x90E5_0000, // and the one with where to start
        0x4E80_0020, 0, 0, 0, 0, 0, 0, 0, 0,
        0x4E80_0020, 0, 0, 0,
        0x3860_0000, 0x4E80_0020, // nothing to read
        0x3C60_8120, 0x3863_0064, 0x4E80_0020, // starts here:
        0x4800_0000,
    ]);
    loader.extend(big(&[0x8120_0000, code.len() as u32, 0, 0]));
    loader.extend(&code);
    let mut program = vec![0; 0x120];
    for (at, value) in [(0, 0x100u32), (0x48, 0x8000_3100), (0x90, 0x20), (0xE0, 0x8000_3100), (0x100, 0x4800_0000)] {
        program[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }

    let mut disc = vec![0; 0x8000];
    for (at, part) in [(0, &boot), (0x440, &settings), (0x2440, &loader), (0x4000, &program), (0x5000, &big(&[0x0100_0000, 0, 1]))] {
        disc[at..at + part.len()].copy_from_slice(part);
    }
    let game = dir.join(format!("gamecube/{name}.iso"));
    write(game.clone(), &disc);
    game
}

/// The program the workflow brings, in a Wii U title's folder.
pub(super) fn a_wii_u_game(dir: &Path, name: &str) -> PathBuf {
    let game = dir.join("wiiu");
    let program = std::fs::read(std::env::var("OMOIO_WIIU_PROGRAM").unwrap()).unwrap();
    write(game.join("code/snake.rpx"), &program);
    let id = "0005000010FFFF01";
    let app = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<app type=\"complex\" access=\"777\">\n\
         <version type=\"unsignedInt\" length=\"4\">15</version>\n<os_version type=\"hexBinary\" length=\"8\">000500101000400A</os_version>\n\
         <title_id type=\"hexBinary\" length=\"8\">{id}</title_id>\n<title_version type=\"hexBinary\" length=\"2\">0000</title_version>\n\
         <sdk_version type=\"unsignedInt\" length=\"4\">21213</sdk_version>\n<app_type type=\"hexBinary\" length=\"4\">80000000</app_type>\n\
         <group_id type=\"hexBinary\" length=\"4\">0000FF01</group_id>\n</app>\n"
    );
    write(game.join("code/app.xml"), app.as_bytes());
    write(
        game.join("code/cos.xml"),
        b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<app type=\"complex\" access=\"777\">\n\
          <argstr type=\"string\" length=\"4096\">snake.rpx</argstr>\n</app>\n",
    );
    let meta = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<menu type=\"complex\" access=\"777\">\n\
         <product_code type=\"string\" length=\"32\">WUP-P-SNAK</product_code>\n<title_id type=\"hexBinary\" length=\"8\">{id}</title_id>\n\
         <title_version type=\"hexBinary\" length=\"2\">0000</title_version>\n<region type=\"hexBinary\" length=\"4\">FFFFFFFF</region>\n\
         <longname_en type=\"string\" length=\"512\">{name}</longname_en>\n<shortname_en type=\"string\" length=\"256\">{name}</shortname_en>\n</menu>\n"
    );
    write(game.join("meta/meta.xml"), meta.as_bytes());
    write(game.join("content/readme.txt"), b"made up");
    game
}

/// A PS3 disc's folder with a program RPCS3 gets as far as asking for the
/// console's own files for.
fn a_ps3_game(dir: &Path) -> PathBuf {
    let game = dir.join("ps3");
    let sfo = crate::import::tests::sfo(&[("CATEGORY", "DG"), ("TITLE", "Made up"), ("TITLE_ID", "BLES09999")]);
    write(game.join("PS3_DISC.SFB"), b".SFB");
    write(game.join("PS3_GAME/PARAM.SFO"), &sfo);
    write(game.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"\x7fELF\x02\x02\x01\x66 made up");
    game
}

pub(super) async fn installed(app: &AppHandle, backend: &dyn EmulatorBackend) -> Result<String, String> {
    let (app, state) = (app.clone(), app.state::<InstallState>());
    match backend.console() {
        Console::Ps3 => commands::install_rpcs3(app.clone(), state).await,
        Console::WiiU => commands::install_cemu(app.clone(), state, None).await,
        Console::N3ds => commands::install_azahar(app.clone(), state).await,
        _ => commands::install_dolphin(app.clone(), state).await,
    }
}

pub(super) fn within(limit: Duration, seen: impl Fn() -> bool) -> bool {
    let until = Instant::now() + limit;
    while Instant::now() < until {
        if seen() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// A picture of the screen, by the program the workflow gives for a desktop
/// X11 can't see the whole of.
fn picture(name: &str) {
    let Ok(folder) = std::env::var("OMOIO_PICTURES") else { return };
    let with = std::env::var("OMOIO_SHOT").unwrap_or_else(|_| "import -window root".to_string());
    let mut words = with.split(' ');
    let _ = std::process::Command::new(words.next().unwrap()).args(words).arg(format!("{folder}/{name}.png")).status();
}

async fn prove(app: &AppHandle, backend: &'static dyn EmulatorBackend) -> Result<(), String> {
    let name = backend.name();
    let games = app.path().data_dir().unwrap().join("made-up-games");
    let exe = backend.exe(app)?;
    for time in ["first", "again"] {
        let version = installed(app, backend).await.inspect_err(|_| {
            println!("{name}, asked its version: {:?}", crate::linux::appimage::command(&exe).arg("--version").output());
        })?;
        println!("{name}: installed {version} the {time} time");
        if backend.detect_version(app) != Some(version.clone()) || !backend.newest_version(app).await.is_ok_and(|newest| newest == version) {
            return Err(format!("{version} isn't read back, or isn't the newest"));
        }
    }
    let own = exe.ancestors().find(|folder| folder.ends_with("app")).and_then(Path::parent).unwrap().to_path_buf();
    let left: Vec<String> = std::fs::read_dir(&own).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    println!("{name}: its folder holds {left:?}");

    let game = match backend.console() {
        Console::Ps3 => {
            // What tells Omoio that the console's own files are there. RPCS3 finds none.
            write(own.join("dev_flash/vsh/etc/version.txt"), b"release:04.9200:\n");
            a_ps3_game(&games)
        }
        Console::WiiU => a_wii_u_game(&games, "Snake"),
        Console::N3ds => a_3ds_game(&games),
        _ => a_gamecube_game(&games, "Made up"),
    };
    commands::import_game(app.clone(), game.to_string_lossy().into_owned(), app.state::<InstallState>()).await?;
    let library = Library::load(&commands::library_path(app)?);
    let game = library.games().iter().find(|game| game.console == backend.console()).ok_or("the library doesn't have it")?;
    println!("{name}: imported {} as {}", game.title, game.title_id);

    commands::launch_game(app.clone(), game.title_id.clone()).await?;
    let session = app.state::<Session>();
    let pid = session.pid().ok_or("no process")?;
    let found = within(Duration::from_secs(10), || backends::processes::running(&exe));
    println!("{name}: started as {pid}, found by its program: {found}");
    let given = |file: &str| {
        let all = std::fs::read(format!("/proc/{pid}/{file}")).unwrap_or_default();
        String::from_utf8_lossy(&all).split_terminator('\0').map(str::to_string).collect::<Vec<_>>()
    };
    let (program, words, env) = (std::fs::read_link(format!("/proc/{pid}/exe")), given("cmdline"), given("environ"));
    if !found {
        return Err("Omoio doesn't find the program it started".to_string());
    }

    if backend.console() == Console::Ps3 {
        let log = backend.log_file(app).unwrap();
        let reached = within(Duration::from_secs(60), || std::fs::read_to_string(&log).is_ok_and(|log| log.contains("with cli argument failed")));
        picture(name);
        let said = backend.refused_start(app, std::time::SystemTime::now() - Duration::from_secs(300));
        println!("{name}: reached the game: {reached}. Omoio says: {said:?}");
        let ended = within(Duration::from_secs(40), || session.playing().is_none());
        if !reached || said.is_none() || !ended {
            return Err(format!("reached {reached}, ended {ended}"));
        }
    } else {
        let came = within(Duration::from_secs(90), || session.window().is_some());
        if backend.console() == Console::WiiU {
            // The snake runs into a wall four seconds in and the game ends
            // itself, after which Cemu waits for it for ever. So it is closed
            // as soon as Cemu counts its pictures.
            let draws = || session.window().is_some_and(|window| x11::title(window).contains(" - FPS: "));
            if !within(Duration::from_secs(30), draws) {
                println!("{name}: no picture of the game was counted");
            }
        } else {
            std::thread::sleep(Duration::from_secs(8));
        }
        picture(name);
        if !came {
            let titles: Vec<String> = x11::windows(pid).into_iter().map(x11::title).collect();
            println!("{name}: still runs: {}, its windows: {titles:?}", crate::linux::runs(pid));
        }
        if let (false, Ok(program)) = (crate::linux::runs(pid), program) {
            let again = std::process::Command::new("timeout")
                .args(["60", "gdb", "-batch", "-ex", "run", "-ex", "bt 30", "--args"])
                .arg(program)
                .args(words.iter().skip(1))
                .env_clear()
                .envs(env.iter().filter_map(|pair| pair.split_once('=')))
                .output();
            println!("{name} ended by itself. Started again: {again:?}");
        }
        let window = session.window().filter(|_| came).ok_or("no game window came")?;
        let (title, fills) = (x11::title(window), x11::fills_the_screen(window));
        println!("{name}: the game's window is \"{title}\", fills the screen: {fills}, in front: {}", x11::front() == window);
        if !fills {
            return Err("the game doesn't fill the screen".to_string());
        }
        let asked = Instant::now();
        let threads = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            crate::linux::runs(pid).then(|| std::process::Command::new("gdb").args(["-p", &pid.to_string(), "-batch", "-ex", "thread apply all bt 12"]).output())
        });
        commands::stop_game(app.clone()).await;
        if let Ok(Some(Ok(threads))) = threads.join() {
            println!("{name}, slow to close: {}", String::from_utf8_lossy(&threads.stdout));
        }
        let ended = within(Duration::from_secs(20), || !crate::linux::runs(pid) && session.playing().is_none());
        println!("{name}: closed: {ended}, after {:?}", asked.elapsed());
        if !ended {
            return Err("it didn't close".to_string());
        }
        if asked.elapsed() >= backend.patience().give_up {
            return Err("it was ended, as it didn't close when asked".to_string());
        }
    }
    // RPCS3 shows why it didn't start a game in a program of its own, which
    // stays until the next start.
    backends::end_left_open(app, backend)?;
    if backends::processes::running(&exe) {
        return Err("a copy is left running".to_string());
    }
    Ok(())
}

#[test]
#[ignore = "fetches and starts the real emulators"]
fn every_emulator_is_set_up_and_plays() {
    crate::linux::start_on_x11();
    let app = crate::omoio().any_thread().build(tauri::generate_context!()).unwrap();
    let handle = app.handle().clone();
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let only = std::env::var("OMOIO_ONLY").unwrap_or_default();
        let wanted = |backend: &&&dyn EmulatorBackend| only.is_empty() || only.split(' ').any(|name| name == backend.name());
        let mut failed = Vec::new();
        for backend in backends::all().iter().filter(|backend| backend.console() != Console::Wii).filter(wanted) {
            let proved = tauri::async_runtime::block_on(prove(&handle, *backend));
            println!("{}: {proved:?}", backend.name());
            if let Err(why) = proved {
                failed.push(format!("{}: {why}", backend.name()));
                tauri::async_runtime::block_on(commands::stop_game(handle.clone()));
            }
        }
        say.send(failed).unwrap();
        handle.exit(0);
    });
    app.run_return(|_, _| {});
    assert_eq!(said.recv().unwrap(), Vec::<String>::new());
}

/// Presses buttons on the controller the workflow plays (.github/linux/pad.py).
fn press(buttons: &str) {
    std::fs::write(std::env::var("OMOIO_PAD").unwrap(), format!("{buttons}\n")).unwrap();
}

/// Presses a key as a keyboard does, for as long as a finger is on it.
fn press_key(name: &str, held: u64) {
    for (how, wait) in [("keydown", held), ("keyup", 120)] {
        let _ = std::process::Command::new("xdotool").args([how, name]).status();
        std::thread::sleep(Duration::from_millis(wait));
    }
}

/// What is seen of Omoio's menus and the game under them.
struct Seen<'a> {
    app: &'a AppHandle,
    wrong: Vec<String>,
}

impl Seen<'_> {
    fn check(&mut self, what: &str, holds: impl Fn(&AppHandle) -> bool) {
        let asked = Instant::now();
        let good = within(Duration::from_secs(8), || holds(self.app));
        let front = x11::front();
        println!("{} {what}, after {:?}. In front: {front} \"{}\"", if good { "ok   " } else { "WRONG" }, asked.elapsed(), x11::title(front));
        if !good {
            self.wrong.push(what.to_string());
            picture(&format!("wrong-{}", self.wrong.len()));
        }
    }

    /// Given time to draw first.
    fn show(&self, name: &str) {
        std::thread::sleep(Duration::from_secs(3));
        picture(name);
    }
}

fn own_window(app: &AppHandle, label: &str) -> isize {
    use crate::linux::OwnWindow;
    app.get_webview_window(label).and_then(|window| window.hwnd().ok()).map_or(0, |window| window.0)
}

/// gamescope makes the window in front as large as the screen, and doesn't say
/// so of each.
fn menu_in_front(app: &AppHandle) -> bool {
    let menu = own_window(app, "portal");
    let fills = crate::linux::in_gamescope() || x11::fills_the_screen(menu);
    crate::portal_menu::showing(app) && x11::front() == menu && fills
}

fn game_in_front(app: &AppHandle) -> bool {
    let game = app.state::<Session>().window();
    !crate::portal_menu::showing(app) && game.is_some_and(|game| x11::front() == game && x11::fills_the_screen(game) && x11::visible(game))
}

fn big_picture_in_front(app: &AppHandle) -> bool {
    let main = own_window(app, "main");
    let hidden = crate::linux::in_gamescope() || app.state::<Session>().window().is_some_and(|game| !x11::visible(game));
    !crate::portal_menu::showing(app) && hidden && x11::front() == main && x11::fills_the_screen(main)
}

/// Omoio's own Cemu, from the file the workflow brings.
fn put_in_cemu(app: &AppHandle, file: &Path) -> Result<(), String> {
    use crate::linux::appimage;
    let dir = backends::cemu::install_dir(app)?;
    std::fs::create_dir_all(dir.join("portable")).unwrap();
    let copy = dir.join("omoio.AppImage");
    std::fs::copy(file, &copy).map_err(|why| why.to_string())?;
    appimage::unpack("Cemu", &copy, &dir, "app/usr/bin/Cemu")?;
    for name in ["resources", "gameProfiles"] {
        appimage::link(&dir, name, &format!("usr/share/Cemu/{name}")).map_err(|why| why.to_string())?;
    }
    std::fs::write(dir.join("omoio-version.txt"), backends::cemu::release::NEXT.tag).map_err(|why| why.to_string())
}

async fn menus(app: &AppHandle) -> Result<Vec<String>, String> {
    let games = app.path().data_dir().unwrap().join("made-up-games");
    let cemu = std::env::var_os("OMOIO_CEMU").map(PathBuf::from);
    let (console, game) = match &cemu {
        Some(file) => {
            put_in_cemu(app, file)?;
            println!("Cemu is in place");
            (Console::WiiU, a_wii_u_game(&games, "Skylanders Trap Team"))
        }
        None => {
            installed(app, backends::for_console(Console::GameCube).unwrap()).await?;
            (Console::GameCube, a_gamecube_game(&games, "Skylanders"))
        }
    };
    let backend = backends::for_console(console).unwrap();
    commands::import_game(app.clone(), game.to_string_lossy().into_owned(), app.state::<InstallState>()).await?;
    println!("the game is imported");
    let library = Library::load(&commands::library_path(app)?);
    let game = library.games().iter().find(|game| game.console == console).ok_or("the library doesn't have it")?;
    commands::launch_game(app.clone(), game.title_id.clone()).await?;
    let session = app.state::<Session>();
    let pid = session.pid().ok_or("no process")?;
    println!("started {} as {pid}, Omoio is {}", game.title, std::process::id());
    if !within(Duration::from_secs(90), || session.window().is_some()) {
        picture("no-game");
        return Err("no game window came".to_string());
    }
    let mut seen = Seen { app, wrong: Vec::new() };
    let pads: Vec<String> = crate::pads::connected().into_iter().map(|pad| format!("{} ({})", pad.name, pad.family)).collect();
    println!("controllers: {pads:?}");

    seen.check("the game fills the screen and is in front", game_in_front);
    seen.show("1-game");
    press("Guide");
    seen.check("the controller opens the menu over the game", menu_in_front);
    seen.show("2-menu");
    press("Guide");
    seen.check("the controller closes it, and the game is in front", game_in_front);
    seen.show("3-game-again");
    press_key("Insert", 120);
    std::thread::sleep(Duration::from_secs(1));
    seen.check("Insert opens the menu", menu_in_front);
    seen.show("4-menu-by-key");
    press_key("Insert", 120);
    seen.check("Insert closes it", game_in_front);
    std::thread::sleep(Duration::from_millis(500));
    press_key("Insert", 900);
    std::thread::sleep(Duration::from_secs(1));
    seen.check("Insert held down opens it once", menu_in_front);
    press_key("Insert", 120);
    seen.check("and Insert closes that", game_in_front);

    if cemu.is_some() {
        put_a_figure_on(&mut seen, backend, pid)?;
    }

    press("Back+Start");
    seen.check("View and Menu bring Big Picture over the game", big_picture_in_front);
    seen.show("6-big-picture");
    press("Back+Start");
    seen.check("the same two bring the game back", game_in_front);
    seen.show("7-game-from-big-picture");
    press("Guide");
    seen.check("the menu opens in Big Picture's game", menu_in_front);
    // Several times, as one window asked to the front can come late and lie over
    // the next, and each has to stay there.
    for _ in 0..5 {
        press("Back+Start");
        seen.check("Big Picture comes from the open menu", big_picture_in_front);
        press("Back+Start");
        seen.check("the game comes back from there", game_in_front);
        press("Guide");
        seen.check("the menu opens after that", menu_in_front);
        std::thread::sleep(Duration::from_secs(1));
        seen.check("and stays there", menu_in_front);
    }
    seen.show("8-menu-in-big-picture");

    // Another program comes to the front with the menu open: the menu makes
    // room for it, and its button then only closes the menu.
    let other = std::env::var("OMOIO_OTHER").ok().and_then(|other| std::process::Command::new(other).spawn().ok());
    if let Some(mut other) = other {
        // A Wayland program has no window X11 knows, and KWin gives one of its
        // own for it. Neither is the game's or Omoio's.
        let theirs = [pid, std::process::id()];
        let in_front = move |_: &AppHandle| x11::front() != 0 && !theirs.contains(&x11::process_of(x11::front()));
        seen.check("another program comes to the front", in_front);
        seen.show("9-another-program-over-the-menu");
        press("Guide");
        seen.check("the button closes the menu from there", |app| !crate::portal_menu::showing(app));
        seen.check("and the other program stays in front", in_front);
        press("Guide");
        std::thread::sleep(Duration::from_secs(1));
        seen.check("over it the button opens nothing", move |app| !crate::portal_menu::showing(app) && in_front(app));
        let _ = other.kill();
        let _ = other.wait();
        let game = session.window().unwrap_or(0);
        x11::bring_to_front(game);
        seen.check("the game is back in front", game_in_front);
    } else {
        press("Guide");
        seen.check("the menu closes", game_in_front);
    }

    commands::set_big_picture(app.clone(), false)?;
    seen.check("leaving Big Picture leaves the game in front", game_in_front);
    commands::stop_game(app.clone()).await;
    seen.check("the game ends, and Omoio is in front", |app| {
        !crate::linux::runs(pid) && app.state::<Session>().playing().is_none() && x11::front() == own_window(app, "main")
    });
    seen.show("10-after");
    Ok(seen.wrong)
}

/// With the controller alone, as a player does it: A puts on the first figure
/// the menu shows, made new. The program in the game writes its word to each
/// figure it finds on the portal, which then is in the figure's file.
fn put_a_figure_on(seen: &mut Seen<'_>, backend: &'static dyn EmulatorBackend, pid: u32) -> Result<(), String> {
    let folder = crate::portal_menu::folder(seen.app)?;
    press("Guide");
    seen.check("the menu opens for a figure", menu_in_front);
    seen.show("5-menu-before-the-figure");
    press("South");
    seen.check("a figure is on the portal", |_| {
        backend.portal_figures(pid).is_ok_and(|on| on.iter().any(|name| !name.is_empty()))
    });
    seen.check("the game found it there and wrote to it", |_| {
        let files = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        files.filter_map(|file| std::fs::read(file.path()).ok()).any(|figure| figure.windows(5).any(|part| part == b"OMOIO"))
    });
    println!("on the portal: {:?}", backend.portal_figures(pid));
    seen.show("5-menu-with-the-figure");
    press("Guide");
    seen.check("the menu closes over the game", game_in_front);
    seen.show("5-game-with-the-figure");
    Ok(())
}

#[test]
#[ignore = "starts a real emulator on a screen of its own (.github/linux/menus.sh)"]
fn menus_come_over_a_game() {
    crate::linux::start_on_x11();
    let app = crate::omoio().any_thread().build(tauri::generate_context!()).unwrap();
    let handle = app.handle().clone();
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let wrong = tauri::async_runtime::block_on(menus(&handle));
        tauri::async_runtime::block_on(commands::stop_game(handle.clone()));
        say.send(wrong).unwrap();
        handle.exit(0);
    });
    app.run_return(|_, _| {});
    assert_eq!(said.recv().unwrap(), Ok(Vec::new()));
}
