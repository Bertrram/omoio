//! What a session on the friend's PC really uses: the short codes' server,
//! the network, the window with the picture, and this player's own pad.

#[cfg(target_os = "linux")]
use crate::win_types::HwndExt;
use super::{Friend, Linked, Parts, Told};
use crate::controllers;
use crate::coop::meeting::{self, Press};
use crate::coop::path::{Heard, Path};
use crate::backends::rpcs3::overlay;
use crate::coop::{hold, publish, relay, tries_a_pad, visit_in_front, Coop, Opened, Running, Visiting, NO_ADDRESS, VISIT};
use crate::core::console::Console;
use crate::core::coop::address::{self, NoWay, GIVE_UP, GIVE_UP_AT_HOME};
use crate::core::coop::code::{self, Fingerprint, Invite, Name, Place, Reply};
use crate::core::coop::in_hand::InHand;
use crate::core::coop::state::{Can, CoopState, Problem, ToPage};
use crate::core::coop::stopped::FriendStopped;
use crate::core::coop::packet::What;
use crate::core::coop::{packet, pad, Side};
use crate::core::pad_layout::{Pad, Player};
use crate::core::pad_state::PadState;
use crate::keyboard_pad::{self, Aim};
use crate::raw_input::{self, Reader};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::async_runtime::{spawn, spawn_blocking};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc as presses, oneshot};

const PAGE: &str = "visit.html";

/// How long the page gets to start and make its certificate.
const PAGE_STARTS: Duration = Duration::from_secs(20);

/// How long the host's last word, or this side's, gets to go out.
const LAST_WORD: Duration = Duration::from_millis(100);

/// How long the code's server is told that a code is over, at most.
const CODE_ENDS: Duration = Duration::from_millis(1_200);

/// How long a window that was closed is waited for before the next is made.
const CLOSES_IN: Duration = Duration::from_secs(3);

/// A code as the player gave it.
pub(in crate::coop) enum Code {
    Short(String),
    Long(Box<Invite>),
}

/// Starts a session as number `number`, and gives the way to tell it things.
pub(in crate::coop) fn start(
    app: &AppHandle,
    number: u64,
    code: Code,
    me: Name,
) -> Result<Sender<Told>, String> {
    close_window(app);
    let gone_by = Instant::now() + CLOSES_IN;
    while app.get_webview_window(VISIT).is_some() && Instant::now() < gone_by {
        std::thread::sleep(Duration::from_millis(20));
    }
    let (key, mine) = oneshot::channel();
    // Before there is a page to send it.
    *hold(&app.state::<Coop>().key) = Some(key);
    WebviewWindowBuilder::new(app, VISIT, WebviewUrl::App(PathBuf::from(PAGE)))
        .title("Playing with a friend")
        .visible(false)
        .inner_size(1280.0, 760.0)
        .min_inner_size(480.0, 320.0)
        // What it shows comes from another PC, so it goes nowhere else.
        .on_navigation(|to| {
            matches!(to.host_str(), Some("tauri.localhost" | "localhost")) && to.path().trim_start_matches('/') == PAGE
        })
        .build()
        .map_err(|err| {
            crate::omoio_log::line(&format!("couldn't make the window for a friend's game: {err}"));
            "Couldn't open the window for the picture. Restart Omoio, then try again.".to_string()
        })?;

    let (tell, told) = channel();
    let (press, pressed) = presses::channel(4);
    let (making, made) = channel();
    let short = matches!(code, Code::Short(_));
    let parts = Real { app: app.clone(), number, way: Opened::default(), press, made, short };
    let (way, telling, name) = (parts.way.clone(), tell.clone(), me.clone());
    // `making` goes when this ends, whoever waits for it.
    spawn(async move {
        let _making: Sender<()> = making;
        let done = join(&telling, pressed, &way, code, name, mine).await;
        let _ = telling.send(done.map_or_else(Told::Stopped, |linked| Told::Linked(Box::new(linked))));
    });
    let trip = crate::portal_menu::data_dir(app).ok().map(crate::coop::away::Trip::new);
    std::thread::spawn(move || Friend::new(parts, me, trip, Instant::now()).go_on(&told));
    Ok(tell)
}

async fn join(
    tell: &Sender<Told>,
    mut pressed: meeting::Presses,
    way: &Opened<()>,
    code: Code,
    me: Name,
    mine: oneshot::Receiver<Fingerprint>,
) -> Result<Linked, Option<Problem>> {
    let plain = |text: String| Some(Problem { text, can: Vec::new() });
    let stopped = |why: FriendStopped| (why != FriendStopped::Cancelled).then(|| Problem { text: why.words(), can: Vec::new() });
    let mine = tokio::time::timeout(PAGE_STARTS, mine).await.ok().and_then(Result::ok);
    let mine = mine.ok_or_else(|| plain("The window for the picture didn't start. Restart Omoio, then try again.".into()))?;
    match code {
        Code::Long(invite) => {
            let (linked, reply) = open(tell, way, *invite, me, mine, true).await.map_err(plain)?;
            drop(reply);
            Ok(linked)
        }
        Code::Short(typed) => {
            let server = meeting::server().ok_or(None)?;
            let waiting = tell.clone();
            let let_in = meeting::join(server, &typed, &me, &mut pressed, move || {
                let _ = waiting.send(Told::Waiting);
            })
            .await
            .map_err(stopped)?;
            let (linked, reply) = open(tell, way, let_in.invite.clone(), me, mine, false).await.map_err(plain)?;
            let_in.reply(&reply).map_err(stopped)?;
            Ok(linked)
        }
    }
}

/// Opens this PC's way out, reaches for the host's PC and writes the reply.
async fn open(
    tell: &Sender<Told>,
    way: &Opened<()>,
    invite: Invite,
    me: Name,
    mine: Fingerprint,
    long: bool,
) -> Result<(Linked, Reply), String> {
    let (tell, way) = (tell.clone(), way.clone());
    let opened = spawn_blocking(move || {
        let (path, found, heard) = Path::open(invite.place)?;
        if found.at.is_empty() {
            return Err(NO_ADDRESS.to_string());
        }
        let reply = Reply { router: found.router, key: mine, name: me, at: found.at };
        path.reach(packet::key(&invite.secret, &invite.key, &mine), Side::Friend, &invite.at);
        let path = Arc::new(path);
        let port = relay::start(path.clone())?;
        let same = address::same_outside(&reply.at, &invite.at);
        crate::omoio_log::line(&format!(
            "co-op: joining with a {} code, {} invite, same outside address: {same}, host gave a home address: {}",
            if long { "long" } else { "short" },
            if invite.place == Place::Home { "own network" } else { "internet" },
            invite.at.iter().any(|at| matches!(at.ip(), std::net::IpAddr::V4(ip) if ip.is_private()))
        ));
        let patience = if cfg!(target_os = "linux") && same && invite.place == Place::Elsewhere { GIVE_UP_AT_HOME } else { GIVE_UP };
        let linked = Linked {
            patience,
            host: invite.key,
            no_way: no_way(&invite, &reply),
            code: long.then(|| code::write_reply(&reply, &invite.secret)),
            name: invite.name,
            console: invite.console,
            title: invite.title,
            port,
        };
        // After `Told::Linked` would do as well: the host's PC knows nothing
        // of this one until it has the reply.
        // WebRTC's own packets go to whoever holds the connection (`hand_to`).
        // One from before there is a connection is for nobody, and may not
        // pile up here.
        std::thread::spawn(move || {
            let mut words = heard.iter().filter(|heard: &Heard| !matches!(heard, Heard::Packet(_)));
            words.try_for_each(|heard| tell.send(Told::Heard(heard)))
        });
        way.put(path, ());
        Ok((linked, reply))
    });
    opened.await.map_err(|err| err.to_string())?
}

/// What is said when the two PCs don't reach each other. The host sees the
/// same, with what to do about it on that side.
fn no_way(invite: &Invite, reply: &Reply) -> Problem {
    let why = NoWay::why(invite.place, (reply.router, &reply.at), (invite.router, &invite.at));
    let can = if why == NoWay::Unknown { vec![Can::Swap] } else { Vec::new() };
    Problem { text: why.words_to_friend(invite.name.as_str()), can }
}

/// Set as Omoio closes the window itself, so that isn't taken for the player
/// leaving (`left_by_window`).
static CLOSING: AtomicBool = AtomicBool::new(false);

/// Closes the window with the picture, if there is one, without waiting.
pub(in crate::coop) fn close_window(app: &AppHandle) {
    let coop = app.state::<Coop>();
    *hold(&coop.visiting) = None;
    *hold(&coop.page) = None;
    if let Some(window) = app.get_webview_window(VISIT) {
        CLOSING.store(true, Ordering::Relaxed);
        if window.destroy().is_err() {
            CLOSING.store(false, Ordering::Relaxed);
        }
    }
}

/// Whether the window that has gone was closed by the player.
pub(in crate::coop) fn left_by_window() -> bool {
    !CLOSING.swap(false, Ordering::Relaxed)
}

struct Real {
    app: AppHandle,
    number: u64,
    way: Opened<()>,
    press: presses::Sender<Press>,
    made: Receiver<()>,
    short: bool,
}

impl Parts for Real {
    fn page(&mut self, message: ToPage) {
        if let Some(page) = hold(&self.app.state::<Coop>().page).as_ref() {
            page.tell(message);
        }
    }

    fn answer(&mut self, epoch: u16, ufrag: &str, pass: &str) {
        self.way.with(|path, ()| path.setup(epoch, ufrag, pass));
    }

    fn call(&mut self, what: Option<What>) {
        self.way.with(|path, ()| path.call(what));
    }

    fn hide_window(&mut self) {
        *hold(&self.app.state::<Coop>().visiting) = None;
        if let Some(window) = self.app.get_webview_window(VISIT) {
            let _ = window.set_fullscreen(false);
            let _ = window.hide();
        }
    }

    #[cfg(windows)]
    fn show_window(&mut self, console: Console, title_id: &str, title: &str) {
        let Some(window) = self.app.get_webview_window(VISIT) else { return };
        let Ok(handle) = window.hwnd() else { return };
        *hold(&self.app.state::<Coop>().visiting) =
            Some(Visiting { console, title_id: title_id.into(), title: title.into(), window: handle.0 as isize });
        // On the screen Omoio is on.
        let main = self.app.get_webview_window("main").and_then(|main| main.current_monitor().ok().flatten());
        if let Some(screen) = main {
            let _ = window.set_position(*screen.position());
        }
        let _ = window.show();
        let _ = window.set_fullscreen(true);
        let _ = window.set_focus();
    }

    /// On GTK's own thread, where the window can be made real first.
    #[cfg(target_os = "linux")]
    fn show_window(&mut self, console: Console, title_id: &str, title: &str) {
        let (app, title_id, title) = (self.app.clone(), title_id.to_owned(), title.to_owned());
        let _ = self.app.run_on_main_thread(move || {
            let Some(window) = app.get_webview_window(VISIT) else { return };
            if let Ok(widget) = window.gtk_window() {
                use gtk::prelude::WidgetExt;
                // The visit has been hidden since joining. GTK may only
                // allocate its native window when the widget is realized.
                widget.realize();
            }
            let Ok(handle) = window.hwnd() else { return };
            *hold(&app.state::<Coop>().visiting) = Some(Visiting { console, title_id, title, window: handle.0 as isize });
            let main = app.get_webview_window("main").and_then(|main| main.current_monitor().ok().flatten());
            if let Some(screen) = main {
                let _ = window.set_position(*screen.position());
            }
            let _ = window.show();
            let _ = window.set_fullscreen(true);
            let _ = window.set_focus();
        });
    }

    fn show(&mut self, state: &CoopState) {
        publish(&self.app, self.number, state);
    }

    fn pad_held(&self) -> bool {
        hold(&self.app.state::<Coop>().page).as_ref().is_some_and(Page::held)
    }

    fn end(&mut self, said: bool) {
        if said {
            std::thread::sleep(LAST_WORD);
        }
        self.way.close();
        if self.short && self.press.try_send(Press::Closing).is_ok() {
            let _ = self.made.recv_timeout(CODE_ENDS);
        }
        // One the player has seen says itself why it ended, and stays until
        // they close it.
        if hold(&self.app.state::<Coop>().visiting).is_none() {
            close_window(&self.app);
        }
    }
}

/// The page, and the reading of this player's pad for it.
pub(in crate::coop) struct Page {
    page: Channel<ToPage>,
    pressed: Arc<Mutex<Option<Instant>>>,
    #[allow(dead_code, reason = "reads until it is dropped")]
    reading: Running,
}

/// How long a press counts as one. Longer than the session's thread is
/// between two looks, so it misses none.
const PRESSED_FOR: Duration = Duration::from_millis(150);

/// How often the pad is read, and how often the page hears of one on which
/// nothing changes. The page takes it to be gone after 300 ms (hand.ts).
const PAD_EVERY: Duration = Duration::from_millis(8);
const SAY_EVERY: Duration = Duration::from_millis(50);

/// How often it is looked up which pad that is.
const LOOK_UP_EVERY: Duration = Duration::from_secs(1);

impl Page {
    pub fn new(app: &AppHandle, page: Channel<ToPage>) -> Page {
        let pressed = Arc::<Mutex<Option<Instant>>>::default();
        let (app, to, press) = (app.clone(), page.clone(), pressed.clone());
        let reading = Running::start(move |stop| feed(&app, &to, stop, || *hold(&press) = Some(Instant::now())));
        Page { page, pressed, reading }
    }

    fn held(&self) -> bool {
        hold(&self.pressed).is_some_and(|at| at.elapsed() < PRESSED_FOR)
    }

    pub fn tell(&self, message: ToPage) {
        let _ = self.page.send(message);
    }
}

/// What the player's pad is read with.
enum Hands {
    None,
    Pad(Player),
    Keyboard(Box<keyboard_pad::Pad>, Reader),
}

impl Hands {
    fn of(player: Player) -> Hands {
        if !player.pad.is_keyboard() {
            return Hands::Pad(player);
        }
        match raw_input::start() {
            Ok(reader) => Hands::Keyboard(Box::new(keyboard_pad::Pad::new(&player, Aim::Layout)), reader),
            Err(why) => {
                crate::omoio_log::line(&format!("couldn't read the keyboard for a friend's game: {why}"));
                Hands::None
            }
        }
    }

    fn let_go(self) {
        if let Hands::Keyboard(_, reader) = self {
            reader.stop();
        }
    }

    fn read(&mut self, since: Duration, in_front: bool) -> PadState {
        match self {
            Hands::None => PadState::rest(),
            Hands::Pad(player) if in_front => crate::pads::state_in_front(player).unwrap_or_else(PadState::rest),
            Hands::Pad(_) => PadState::rest(),
            Hands::Keyboard(pad, _) => pad.step(&raw_input::take(), since.as_secs_f32(), in_front),
        }
    }
}

/// Player 1 as a game of this player's own would start, when that player is
/// here, and every other pad here in its player's layout (`InHand`).
fn players(app: &AppHandle) -> (Option<Player>, Vec<Player>) {
    let connected = crate::pads::connected();
    let players = controllers::about_to_play(app, "");
    let here = |pad: &Pad| pad.is_keyboard() || connected.iter().any(|other| other.device == pad.device);
    let own = players.first().filter(|player| here(&player.pad)).cloned();
    let is_own = |pad: &Pad| own.as_ref().is_some_and(|own| own.pad.device == pad.device);
    let laid_out = |pad: Pad| players.iter().find(|player| player.pad.device == pad.device).cloned().unwrap_or_else(|| Player::on(pad));
    let others = crate::pads::to_press().into_iter().filter(|pad| !is_own(pad)).map(laid_out).collect();
    (own, others)
}

/// Player 1 alone, before there is a game to press anything in.
pub(in crate::coop) fn player(app: &AppHandle) -> Option<Player> {
    players(app).0
}

/// Tells the page how this player's pad is, until told to stop, and calls
/// `pressed` while something on it is. At rest while the window isn't in
/// front, so another program's keys stay its own. Before there is a game the
/// window is hidden, and the pad is tried in front of Omoio's own.
fn feed(app: &AppHandle, page: &Channel<ToPage>, stop: &AtomicBool, pressed: impl Fn()) {
    let mut hands = Hands::None;
    let (mut holds, mut opener): (Option<Player>, String) = (None, String::new());
    let mut looked: Option<Instant> = None;
    let (mut own, mut others, mut in_hand) = (None, Vec::new(), InHand::default());
    let mut button = String::new();
    let (mut told, mut told_at) = (PadState::rest(), Instant::now());
    let (mut last, mut was, mut number) = (Instant::now(), false, 0u32);
    let mut keys = crate::portal_menu::MenuKeys::default();
    // Whether a press on it is written down, for a report of one that isn't
    // heard in the game.
    let mut heard = false;
    #[cfg(debug_assertions)]
    let mut script = crate::coop::scripted::Played::as_own_pad();
    while !stop.load(Ordering::Relaxed) {
        let first = looked.is_none();
        if looked.is_none_or(|looked| looked.elapsed() >= LOOK_UP_EVERY) {
            (own, others) = players(app);
            button = crate::portal_menu::button(app);
            looked = Some(Instant::now());
        }
        // Not asked of the window itself: that waits for the main thread,
        // which may be waiting for this one to end (`close_window`).
        let visits = visit_in_front(app);
        let in_front = visits || (tries_a_pad(app) && overlay::front_belongs_to(&[std::process::id()]));
        if in_front {
            in_hand.hear(own.as_ref(), &others, |player| crate::pads::state_in_front(player).is_some_and(|state| state.is_pressed()));
        }
        let now = in_hand.holds(own.as_ref(), &others);
        if first || now != holds.as_ref() || button != opener {
            let now = now.cloned();
            let family = now.as_ref().map(|player| player.pad.family.clone());
            let _ = page.send(ToPage::Hands { family, opener: button.clone() });
            if now != holds {
                let with = now.as_ref().map_or("nothing", |player| player.pad.name.as_str());
                crate::omoio_log::line(&format!("a friend's game: this player has {with}"));
                heard = false;
                std::mem::replace(&mut hands, Hands::None).let_go();
                hands = now.clone().map_or(Hands::None, Hands::of);
                holds = now;
            }
            opener = button.clone();
        }

        let held = holds.as_ref().and_then(|player| crate::pads::held(&player.pad.device)).is_some_and(|held| held.contains(&opener.as_str()));
        // Asked every time, so a press for another program is used up.
        let key = keys.pressed();
        if visits && ((held && !was) || key) {
            let _ = page.send(ToPage::Menu {});
        }
        was = held;

        let state = hands.read(last.elapsed(), in_front);
        #[cfg(debug_assertions)]
        let (state, in_front) = match &mut script {
            Some(script) => (script.pad(Instant::now(), |_| {}).unwrap_or_else(PadState::rest), true),
            None => (state, in_front),
        };
        last = Instant::now();
        if state.is_pressed() {
            pressed();
            if !std::mem::replace(&mut heard, true) {
                crate::omoio_log::line("a friend's game: heard a press on it");
            }
        }
        if state != told || told_at.elapsed() >= SAY_EVERY {
            number = number.wrapping_add(1);
            // The page puts its own number in as it passes it on.
            if page.send(ToPage::Pad { bytes: pad::write(&state, !in_front, number) }).is_err() {
                break;
            }
            (told, told_at) = (state, Instant::now());
        }
        std::thread::sleep(PAD_EVERY);
    }
    hands.let_go();
}
