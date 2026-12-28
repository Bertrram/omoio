// The half of portal.rs that both systems share, taken into portal.rs and
// portal_linux.rs with `include!`: the portal server of Omoio's own build of
// Cemu, one errand at a time, and what a slot is called.

const LOOKS_DIFFERENT: &str = "Cemu's portal looks different from what Omoio knows.";
const LOAD_FAILED: &str = "Cemu couldn't put that figure on the portal.";
const MAKE_FAILED: &str = "Cemu couldn't make that figure.";
const NOT_ANSWERING: &str = "Cemu's portal isn't answering. Try again.";

/// One errand in Cemu's portal window at a time. A second one would press
/// buttons in the window the first is working in.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether an errand in Cemu's portal window is under way. Each
/// reads the messages Cemu puts up for it (`dismiss_message`), so they are
/// left to it meanwhile (`start_errors`).
pub(super) fn busy() -> bool {
    making() || matches!(ONE_AT_A_TIME.try_lock(), Err(TryLockError::WouldBlock))
}

/// How many errands with Cemu's figure maker are under way or waiting their
/// turn, so the portal menu closing meanwhile leaves Cemu's windows alone
/// (`making`).
static MAKING: AtomicUsize = AtomicUsize::new(0);

/// Counts one errand with the figure maker for as long as it is kept.
struct Making;

impl Making {
    fn new() -> Self {
        MAKING.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        MAKING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Whether Omoio is having Cemu's figure maker make a figure or list its
/// characters, or is about to. Closing the input settings window `hush`
/// keeps open meanwhile can't end well.
///
/// That window is modal, and the figure maker opened over it is modal too,
/// with a modal loop of its own inside the first one (`MainWindow.cpp`,
/// `OnOptionsInput`, and `EmulatedUSBDeviceFrame.cpp`, `CreateSkylander`,
/// both `ShowModal`, v2.6). wxWidgets ends a modal loop only while it is
/// the innermost one: closing the outer window ends in `Exit`, which checks
/// `IsRunning()`, true only for the loop that is running now, and returns
/// without ending anything (wxWidgets 3.2.5, `evtloopcmn.cpp`,
/// `wxEventLoopBase::Exit`; `evtloop.h`, `IsRunning`; `dialog.cpp`,
/// `wxDialog::Show` and `EndModal`). The window is hidden all the same, so
/// its loop goes on with nothing left to end it: the game stays deaf
/// (`g_inputConfigWindowHasFocus` is cleared only when the window is
/// deleted, `InputSettings2.cpp`), Cemu's main window stays turned off, and
/// Cemu writes "Encountered wxWidgets assert!" to its log
/// (`CemuApp::OnAssertFailure`; all read 14 October 2026). That is what
/// closing the menu while a Skylander was being made ran into (GitHub issue
/// 24, 10 October 2026). So the menu leaves the window as it is until the
/// maker is done, and Omoio lets the game hear then (`portal_menu::close`,
/// `take_front`).
pub fn making() -> bool {
    MAKING.load(Ordering::SeqCst) > 0
}

/// The port asked of the portal server: its own in the build made for
/// Omoio, one above RPCS3's 28013 so the two never ask for the same one.
const DEFAULT_PORT: u16 = 28014;

/// The port written for the game now starting.
static PORT: AtomicU16 = AtomicU16::new(DEFAULT_PORT);

/// What the server answers `hello` with: its name and the version of its
/// commands. Any other answer, or none, is a Cemu without it.
const HELLO: &str = "ok cemu-portal 1";

/// How long after Cemu starts its server is asked for. The server starts
/// only with the game, once Cemu has put its portal in, and stops with it
/// (`cemu_initForGame` and `ShutdownTitle`, the build's CafeSystem.cpp lines
/// 382 to 384 and 993, commit 4607241, read 22 October 2026). In the first
/// minute of a game Cemu is still loading and building shaders
/// (`START_WAIT`), so it is given that long.
const SERVER_WAIT: Duration = Duration::from_secs(60);
/// Between tries at the server while the game starts.
const SERVER_RETRY: Duration = Duration::from_millis(250);

/// The port the portal server is to listen on for the game now starting,
/// for settings.xml (`tune_settings`): its own unless another program has
/// it, when Windows picks a free one, as for RPCS3's.
pub fn server_port(on: bool) -> u16 {
    let port = if on { free_port(DEFAULT_PORT) } else { DEFAULT_PORT };
    PORT.store(port, Ordering::Relaxed);
    port
}

fn ours() -> Server {
    Server::new(PORT.load(Ordering::Relaxed), SLOTS)
}

/// The Cemu whose start `prepare` saw, and whether its portal server
/// answered.
static ANSWERED: Mutex<Option<(u32, bool)>> = Mutex::new(None);

/// The Cemu `prepare` began asking for its server, and when.
static ASKED: Mutex<Option<(u32, Instant)>> = Mutex::new(None);

/// The Cemu `prepare` was told can't fill the Toy Pad or the Infinity Base.
static LACKS_TOYS: Mutex<Option<u32>> = Mutex::new(None);

/// Cemu's characters with each figure's id and variant, as its figure maker
/// lists them. The server gives only the numbers, and the menu knows a
/// figure by the name Cemu's window would show for it.
static NAMES: Mutex<Vec<Character>> = Mutex::new(Vec::new());

/// Asks the Cemu started as `pid` for its portal server while its game
/// starts, on a thread of its own, until it answers or `SERVER_WAIT` is up.
///
/// Until it answers, the portal goes through Cemu's windows. That way round
/// the two agree: each row of the window only points at the portal slot
/// Cemu chose for the figure (`EmulatedUSBDeviceFrame.cpp` lines 283 to
/// 308, `m_skySlots`; `LoadSkylander`, `Skylander.cpp` lines 796 to 837), so
/// a figure put on through the window is on the portal the server reports,
/// if maybe in another slot. The window, though, would show none of the
/// figures the server put on, so once the server has answered it does every
/// errand it can for the rest of the game.
///
/// `lacks_toys` is what the installed version says of it
/// (`release::lacks_toys`), kept for `toy_server`.
pub fn prepare(pid: u32, lacks_toys: bool) {
    *LACKS_TOYS.lock().unwrap_or_else(PoisonError::into_inner) = lacks_toys.then_some(pid);
    *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner) = Some((pid, false));
    *ASKED.lock().unwrap_or_else(PoisonError::into_inner) = Some((pid, Instant::now()));
    std::thread::spawn(move || {
        let until = Instant::now() + SERVER_WAIT;
        let server = ours();
        loop {
            // Another Cemu started since has its own asking.
            if *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner) != Some((pid, false)) {
                return;
            }
            if says_hello(&server) {
                let mut answered = ANSWERED.lock().unwrap_or_else(PoisonError::into_inner);
                if *answered == Some((pid, false)) {
                    *answered = Some((pid, true));
                }
                return;
            }
            if Instant::now() >= until {
                return;
            }
            std::thread::sleep(SERVER_RETRY);
        }
    });
}

fn says_hello(server: &Server) -> bool {
    server.ask("hello").is_ok_and(|lines| lines == [HELLO])
}

/// The portal server of `pid`, when it answered. The Infinity Base goes
/// through it too (infinity.rs), with no Skylanders names to wait for.
pub(super) fn answered(pid: u32) -> Option<Server> {
    (*ANSWERED.lock().unwrap_or_else(PoisonError::into_inner) == Some((pid, true))).then(ours)
}

/// Why the Toy Pad's or the Infinity Base's menu has no server to ask.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum NoServer {
    /// The installed Cemu has no commands for these toys.
    OldCemu,
    /// The game is still starting.
    Starting,
    /// `SERVER_WAIT` is up with no answer: a PC slower than that, or a Cemu
    /// that couldn't open its port ("Cannot start server on port",
    /// SkylanderPortalIPC.cpp), which only a new start mends.
    Silent,
}

/// The portal server of `pid` for the Toy Pad and the Infinity Base. That
/// the Cemu is the wrong one is said only when its version says so, never
/// from its silence.
pub(super) fn toy_server(pid: u32) -> Result<Server, NoServer> {
    answered_late(pid).ok_or_else(|| {
        let lacks = *LACKS_TOYS.lock().unwrap_or_else(PoisonError::into_inner) == Some(pid);
        no_server(lacks, never_answered(pid))
    })
}

fn no_server(lacks_toys: bool, gave_up: bool) -> NoServer {
    match (lacks_toys, gave_up) {
        (true, _) => NoServer::OldCemu,
        (false, false) => NoServer::Starting,
        (false, true) => NoServer::Silent,
    }
}

/// `answered`, for the Toy Pad and the Infinity Base, which have no window to
/// go through instead: a Cemu that took longer than `SERVER_WAIT` to start
/// its server is asked again each time the menu wants it, so a slow start
/// doesn't leave the menu shut for the rest of the game.
fn answered_late(pid: u32) -> Option<Server> {
    answered(pid).or_else(|| ask_again(pid, ours()))
}

fn ask_again(pid: u32, server: Server) -> Option<Server> {
    if !never_answered(pid) || !says_hello(&server) {
        return None;
    }
    let mut answered = ANSWERED.lock().unwrap_or_else(PoisonError::into_inner);
    // Another Cemu may have been started meanwhile.
    if *answered != Some((pid, false)) {
        return None;
    }
    *answered = Some((pid, true));
    Some(server)
}

/// Whether `prepare` asked the Cemu started as `pid` for its server for all
/// of `SERVER_WAIT` and heard nothing back.
fn never_answered(pid: u32) -> bool {
    let asked = *ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    let answered = *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner);
    gave_up(answered, asked, pid, Instant::now())
}

fn gave_up(answered: Option<(u32, bool)>, asked: Option<(u32, Instant)>, pid: u32, now: Instant) -> bool {
    answered == Some((pid, false))
        && asked.is_some_and(|(seen, since)| seen == pid && now.saturating_duration_since(since) >= SERVER_WAIT)
}

/// The server, when it answered and the figures it reports can be named.
/// Otherwise the window does the errand.
fn server(pid: u32) -> Option<Server> {
    answered(pid).filter(|_| !NAMES.lock().unwrap_or_else(PoisonError::into_inner).is_empty())
}

/// Which way the portal of `pid` was filled, for the log kept of the game,
/// or `None` when `prepare` never saw it start, as for a game with no
/// portal.
pub fn way_used(pid: u32) -> Option<&'static str> {
    match *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner) {
        Some((seen, true)) if seen == pid => Some("Omoio: the portal menu used Cemu's portal server."),
        Some((seen, false)) if seen == pid => Some("Omoio: the portal menu used Cemu's Emulated USB Devices window."),
        _ => None,
    }
}

fn know_names(characters: Vec<Character>) {
    if !characters.is_empty() {
        *NAMES.lock().unwrap_or_else(PoisonError::into_inner) = characters;
    }
}

/// Takes Cemu's characters from the list the portal menu keeps of them
/// (`portal_menu::characters`, `{ "version", "characters" }`). A list kept
/// from another Cemu names the figures all the same, and the menu reads the
/// list again from a newer one the first time it opens.
pub fn know_kept_names(file: &Path) {
    #[derive(serde::Deserialize)]
    struct Kept {
        characters: Vec<Character>,
    }
    if let Some(kept) = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str::<Kept>(&text).ok()) {
        know_names(kept.characters);
    }
}

/// Each slot's name as Cemu's window would show it, and then as the menu
/// knows it (`shown`). The window shows the list's name for the figure's id
/// and variant, else "Unknown (<id> <variant>)" (`FindSkylander`,
/// `Skylander.cpp` lines 984 to 994; `UpdateSkylanderEdits`,
/// `EmulatedUSBDeviceFrame.cpp` lines 439 to 456; v2.6), and the list is
/// the one the figure maker offers (lines 340 to 346, `GetListSkylanders`).
fn named(slots: &[Slot], names: &[Character]) -> Vec<String> {
    slots.iter().map(|slot| slot.map_or_else(String::new, |(id, variant)| name_of(names, id, variant))).collect()
}

fn name_of(names: &[Character], id: u16, variant: u16) -> String {
    let listed = names
        .iter()
        .find(|character| character.id == id && character.variant == variant)
        .map_or_else(|| format!("Unknown ({id} {variant})"), |character| character.name.clone());
    shown(&listed)
}

/// What the portal holds, as the server reports it.
fn on_portal(server: &Server) -> Result<Vec<String>, String> {
    let slots = server.status().map_err(|_| NOT_ANSWERING.to_string())?;
    Ok(named(&slots, &NAMES.lock().unwrap_or_else(PoisonError::into_inner)))
}

/// Puts the figure in `file` on in `slot` through the server. The window's
/// Load takes off what its row held first (`EmulatedUSBDeviceFrame.cpp`
/// lines 283 to 300), and the server's `load` wants the slot empty, as
/// RPCS3's does ("no free slot", the build's `SkylanderPortalIPC.cpp` lines
/// 136 to 138), so a full slot is emptied first (`Server::load_over`).
fn load_through(server: &Server, slot: usize, file: &Path) -> Result<(), String> {
    let path = file.to_str().ok_or(LOAD_FAILED)?;
    match server.load_over(slot, path) {
        Ok(_) => Ok(()),
        Err(Failed::Refused(_)) => Err(LOAD_FAILED.to_string()),
        Err(_) => Err(NOT_ANSWERING.to_string()),
    }
}

/// Takes the figure in `slot` off through the server; a slot already empty
/// is as good.
fn clear_through(server: &Server, slot: usize) -> Result<(), String> {
    match server.remove(slot) {
        Ok(()) => Ok(()),
        Err(Failed::Refused(why)) if why == "slot empty" => Ok(()),
        Err(Failed::Refused(_)) => Err("Cemu couldn't take that figure off the portal.".to_string()),
        Err(_) => Err(NOT_ANSWERING.to_string()),
    }
}

/// Has the server make a figure of `character` into `file`, as the figure
/// maker would (`CreateSkylander`, `Skylander.cpp` lines 857 to 898), and
/// puts it on in `slot`, which the maker's window does itself once it has
/// made one (`EmulatedUSBDeviceFrame.cpp` lines 311 to 319). The server
/// won't make it over a file that is there (the build's
/// `SkylanderPortalIPC.cpp` lines 166 to 170), and none is: the menu picks
/// a name not taken (`portal_menu::new_figure`).
fn create_through(server: &Server, slot: usize, character: &Character, file: &Path) -> Result<(), String> {
    make_through(server, character, file)?;
    load_through(server, slot, file)
}

fn make_through(server: &Server, character: &Character, file: &Path) -> Result<(), String> {
    let path = file.to_str().ok_or(MAKE_FAILED)?;
    match server.ask(&format!("create {} {} {path}", character.id, character.variant)) {
        Ok(_) => Ok(()),
        Err(Failed::Refused(_)) => Err(MAKE_FAILED.to_string()),
        Err(_) => Err(NOT_ANSWERING.to_string()),
    }
}

/// Whether the server fills the portal of `pid`, with no window.
pub fn is_quiet(pid: u32) -> bool {
    server(pid).is_some()
}

/// Makes a figure without putting it on, which only the server does.
pub fn make(pid: u32, character: &Character, file: &Path) -> Result<bool, String> {
    let _turn = turn();
    server(pid).map_or(Ok(false), |server| make_through(&server, character, file).map(|()| true))
}

/// How a server was made to keep the game deaf.
#[derive(Debug, PartialEq)]
enum Deaf {
    /// For `DEAF_FOR` seconds, so it has to be asked again before then.
    ForAWhile,
    /// Until it is told otherwise.
    UntilTold,
    NotAtAll,
}

/// How long the game is kept deaf by one asking, in seconds, and how often
/// it is asked while a menu is open. Cemu then lets the game hear by itself
/// soon after an Omoio that ended with a menu open, and one asking may go
/// unanswered.
const DEAF_FOR: u32 = 5;
const DEAF_AGAIN: Duration = Duration::from_secs(2);

/// Asks the server to keep the game deaf. The builds before v2.6-3 know only
/// a plain `hush on` and answer the timed one "invalid argument"
/// (`HandleHush`, the build's SkylanderPortalIPC.cpp, v2.6-2 and commit
/// 5dde1dd, read 23 December 2026).
fn deafen(server: &Server) -> Deaf {
    match server.ask(&format!("hush on {DEAF_FOR}")) {
        Ok(_) => Deaf::ForAWhile,
        Err(Failed::Refused(why)) if why == "invalid argument" && server.ask("hush on").is_ok() => Deaf::UntilTold,
        Err(_) => Deaf::NotAtAll,
    }
}

/// Whether the Cemu running as `pid` can connect a controller for `player`,
/// counted from 0, who has none or one that is `nobodys`. A build from before it could answers
/// "unknown command" (`HandleController`, the build's SkylanderPortalIPC.cpp,
/// branch 060-player-two), and one with no server for this game nothing.
pub fn has_place_for(pid: u32, player: usize, nobodys: impl Fn() -> bool) -> bool {
    answered(pid).is_some_and(|server| can_seat(&server, player, nobodys))
}

fn can_seat(server: &Server, player: usize, nobodys: impl Fn() -> bool) -> bool {
    match is_empty(server, player) {
        Some(empty) => empty || nobodys(),
        None => false,
    }
}

/// `None` for a Cemu that can't say.
fn is_empty(server: &Server, player: usize) -> Option<bool> {
    let lines = server.ask("controller status").ok()?;
    if lines.contains(&format!("player{player} empty")) {
        return Some(true);
    }
    lines.contains(&format!("player{player} connected")).then_some(false)
}

/// Has Cemu take `player`'s controller away, if they have one.
pub fn free_place(pid: u32, player: usize) -> Result<(), String> {
    let server = answered(pid).ok_or("Cemu doesn't answer")?;
    if is_empty(&server, player) != Some(false) {
        return Ok(());
    }
    server.ask(&format!("controller remove {player}")).map(drop).map_err(|why| format!("Cemu couldn't free the place: {why:?}"))
}

/// Has Cemu read `controller<player>.xml` and connect it, which the game
/// hears of as of a controller that is turned on.
pub fn connect_controller(pid: u32, player: usize) -> Result<(), String> {
    let server = answered(pid).ok_or("Cemu doesn't answer")?;
    server.ask(&format!("controller add {player}")).map(drop).map_err(|why| format!("Cemu couldn't connect the controller: {why:?}"))
}

/// Counts up each time the game is to be deaf or to hear, so what still asks
/// for the time before stops. Held while the server is asked, so a last
/// asking to be deaf never arrives after the one to hear.
static HUSHES: Mutex<u64> = Mutex::new(0);

/// Whether the server has the game deaf, or hearing again, as asked. Kept
/// deaf it is asked again every `again`, until it is to hear or `gone` says
/// so when the server doesn't answer.
fn hush_through(server: Server, hushed: bool, again: Duration, gone: impl Fn() -> bool + Send + 'static) -> bool {
    let mut hushes = HUSHES.lock().unwrap_or_else(PoisonError::into_inner);
    *hushes += 1;
    let this = *hushes;
    if !hushed {
        return server.ask("hush off").is_ok();
    }
    match deafen(&server) {
        Deaf::NotAtAll => return false,
        Deaf::UntilTold => return true,
        Deaf::ForAWhile => {}
    }
    drop(hushes);
    std::thread::spawn(move || loop {
        std::thread::sleep(again);
        let hushes = HUSHES.lock().unwrap_or_else(PoisonError::into_inner);
        if *hushes != this || (deafen(&server) == Deaf::NotAtAll && gone()) {
            return;
        }
    });
    true
}

/// A slot's name as the menu lists the character, through the same
/// `figures::named`, so the two match. Cemu calls a figure its list doesn't
/// have "Unknown (212 12302)" (`FindSkylander`, v2.6), which is how each
/// figure made with the game's own variant in place of Cemu's wrong one
/// shows, and each Sensei and Creation Crystal Omoio had made.
fn shown(name: &str) -> String {
    unknown(name)
        .and_then(|(id, variant)| figures::unlisted_name(id, variant))
        .unwrap_or_else(|| figures::named(name))
}

fn unknown(name: &str) -> Option<(u16, u16)> {
    let (id, variant) = name.strip_prefix("Unknown (")?.strip_suffix(')')?.split_once(' ')?;
    Some((id.parse().ok()?, variant.parse().ok()?))
}

fn check(slot: usize) -> Result<(), String> {
    if slot < SLOTS {
        Ok(())
    } else {
        Err("The portal has no slot there.".to_string())
    }
}
