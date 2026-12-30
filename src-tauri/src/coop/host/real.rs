//! What a session on the host really uses: the short codes' server, the
//! network, WebRTC, and the capture of the game's picture and sound.

use super::{About, Game, Host, Parts, Told};
use crate::backends::rpcs3::overlay;
use crate::coop::capture::{picture, View};
use crate::coop::encode::Encoded;
use crate::coop::meeting::{self, Press};
use crate::coop::own_pads::OwnPads;
use crate::coop::path::{Heard, Path};
use crate::coop::peer::{Keys, Out, Peer, Said};
use crate::coop::sound::sound;
use crate::coop::lender::{self, Lend};
use crate::coop::visitors::{self, Job};
use crate::coop::{clock_us, hold, publish, Opened, Running, Sitting, Trouble, NO_ADDRESS};
use crate::core::coop::code::{self, Fingerprint, Invite, Place, Reply};
use crate::core::coop::links::Here;
use crate::core::coop::packet::What;
use crate::core::coop::pad::FriendPad;
use crate::core::coop::rate::{Rate, Setting};
use crate::core::coop::state::{Can, CoopState, Problem};
use crate::core::coop::stopped::HostStopped;
use crate::core::coop::turns::Way;
use crate::core::coop::words::{FromHost, Why};
use crate::core::coop::Side;
use crate::core::pad_layout::{Pad, Player};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::async_runtime::{spawn, spawn_blocking};
use tauri::AppHandle;
use tokio::sync::mpsc as presses;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::coop) enum Kind {
    Short,
    Long,
}

/// How long the host's last word gets to go out before the line closes.
const LAST_WORD: Duration = Duration::from_millis(100);

/// How long the code's server is told that a code is over, at most. It has a
/// limit of its own (`Times::end_when_closing`).
const CODE_ENDS: Duration = Duration::from_millis(1_200);

/// Starts a session as number `number`, and gives the way to tell it things.
pub(in crate::coop) fn start(
    app: &AppHandle,
    number: u64,
    about: About,
    kind: Kind,
    place: Place,
    sitting: &Sitting,
    game: Game,
) -> Sender<Told> {
    let (tell, told) = channel();
    let (press, pressed) = presses::channel(4);
    let (making, made) = channel();
    let parts = Real {
        app: app.clone(),
        number,
        tell: tell.clone(),
        way: Opened::default(),
        press,
        made,
        sent: Arc::default(),
        setting: Arc::new(Mutex::new(Rate::new(place).setting())),
        capture: Arc::default(),
        pad: sitting.pad.clone(),
        in_hand: sitting.in_hand.clone(),
        tried: OwnPads::default(),
        played: OwnPads::default(),
        short: kind == Kind::Short,
        about: about.clone(),
        figures: None,
        lender: None,
    };
    let way = parts.way.clone();
    let (telling, whose) = (tell.clone(), about.clone());
    // `making` goes when this ends, whoever waits for it.
    spawn(async move {
        let _making: Sender<()> = making;
        let done = match kind {
            Kind::Short => short(&telling, pressed, &way, whose, place).await,
            Kind::Long => {
                let made = invite(&telling, &way, whose, place).await;
                made.map(|invite| Told::Made(Box::new(invite))).map_err(|text| Some(Problem { text, can: vec![Can::Again] }))
            }
        };
        let _ = telling.send(done.unwrap_or_else(Told::Stopped));
    });
    let (pad, turns) = (sitting.pad.clone(), sitting.turns.clone());
    std::thread::spawn(move || Host::new(parts, about, pad, turns, game).go_on(&told));
    tell
}

/// A short code, from the first one to the friend's reply. This PC's address
/// is found only once the friend is let in.
async fn short(
    tell: &Sender<Told>,
    mut pressed: meeting::Presses,
    way: &Opened<Keys>,
    about: About,
    place: Place,
) -> Result<Told, Option<Problem>> {
    let stopped = |why: HostStopped| {
        let can = why.can().iter().map(|&can| can.into()).collect();
        (why != HostStopped::Cancelled).then(|| Problem { text: why.words(), can })
    };
    let server = meeting::server().ok_or(None)?;
    let says = tell.clone();
    let says = Mutex::new(says);
    let approved = meeting::host(server, &mut pressed, move |what| {
        let _ = hold(&says).send(Told::Says(what));
    })
    .await
    .map_err(stopped)?;
    let invite = invite(tell, way, about, place).await.map_err(|text| Some(Problem { text, can: vec![Can::Again] }))?;
    let reply = approved.invite(&invite, &mut pressed).await.map_err(stopped)?;
    Ok(Told::Met(Box::new((invite, reply))))
}

/// Opens this PC's way out and writes the invite to it.
async fn invite(tell: &Sender<Told>, way: &Opened<Keys>, about: About, place: Place) -> Result<Invite, String> {
    let (tell, way) = (tell.clone(), way.clone());
    let opened = spawn_blocking(move || {
        let (path, found, heard) = Path::open(place)?;
        if found.at.is_empty() {
            return Err(NO_ADDRESS.to_string());
        }
        let keys = Keys::new()?;
        let invite = Invite {
            place,
            router: found.router,
            secret: code::secret()?,
            key: keys.fingerprint(),
            console: about.console,
            title: about.title,
            name: about.me,
            at: found.at,
        };
        // WebRTC's own packets go to whoever holds the connection (`hand_to`).
        // One from before there is a connection is for nobody, and may not
        // pile up here.
        std::thread::spawn(move || {
            let mut words = heard.iter().filter(|heard: &Heard| !matches!(heard, Heard::Packet(_)));
            words.try_for_each(|heard| tell.send(Told::Heard(heard)))
        });
        way.put(path, keys);
        Ok(invite)
    });
    opened.await.map_err(|err| err.to_string())?
}

/// Where the picture and sound go. They go on while a connection is made anew,
/// so the new one has a picture at once.
#[derive(Default)]
struct Sent {
    peer: Mutex<Option<Arc<Peer>>>,
    /// How the picture was doing last.
    view: Mutex<Option<View>>,
    /// The encoders that have hung, by name, each with the process of the game
    /// it was in. One may only have stalled, so the next game has it back.
    hung: Mutex<Vec<(u32, String)>>,
}

impl Sent {
    fn peer(&self) -> Option<Arc<Peer>> {
        hold(&self.peer).clone()
    }

    /// Sends it to `peer` from now on. A picture that ended while there was no
    /// connection is said on this one, or nobody would start it again.
    fn to(&self, peer: Arc<Peer>) {
        *hold(&self.peer) = Some(peer.clone());
        if let Some(view @ View::Ended(_)) = *hold(&self.view) {
            peer.view(view);
        }
    }
}

impl Out for Sent {
    fn video(&self, frame: Encoded) {
        if let Some(peer) = self.peer() {
            peer.video(frame);
        }
    }

    fn sound(&self, opus: &[u8], at_us: u64) {
        if let Some(peer) = self.peer() {
            peer.sound(opus, at_us);
        }
    }

    fn wants_whole(&self) -> bool {
        self.peer().is_some_and(|peer| peer.wants_whole())
    }

    fn view(&self, view: View) {
        *hold(&self.view) = Some(view);
        if let Some(peer) = self.peer() {
            peer.view(view);
        }
    }

    fn hung(&self, pid: u32, encoder: &str) {
        hold(&self.hung).push((pid, encoder.into()));
    }

    fn has_hung(&self, pid: u32, encoder: &str) -> bool {
        hold(&self.hung).iter().any(|(game, hung)| *game == pid && hung == encoder)
    }
}

/// The capture that is on, and how many were asked for: one that took long to
/// start may no longer be wanted.
#[derive(Default)]
struct Capture {
    asked: u32,
    running: Vec<Running>,
}

struct Real {
    app: AppHandle,
    number: u64,
    tell: Sender<Told>,
    way: Opened<Keys>,
    press: presses::Sender<Press>,
    /// Closes once the code and what it asked of the network are done with.
    made: Receiver<()>,
    sent: Arc<Sent>,
    setting: Arc<Mutex<Setting>>,
    capture: Arc<Mutex<Capture>>,
    pad: Arc<FriendPad>,
    in_hand: Arc<Mutex<Option<Pad>>>,
    /// The host's pads while the two try theirs, and in the game.
    tried: OwnPads,
    played: OwnPads,
    short: bool,
    about: About,
    /// What looks after what the friend brings and says what is on the portal,
    /// from when the friend is here in a game with figures.
    figures: Option<Sender<Job>>,
    /// Puts a duel's figures on, from the first of them on. Once this is
    /// dropped it takes them off and ends.
    lender: Option<Sender<Lend>>,
}

impl Real {
    fn stop_capture(&self) {
        let running = {
            let mut capture = hold(&self.capture);
            capture.asked += 1;
            std::mem::take(&mut capture.running)
        };
        drop(running);
    }
}

impl Parts for Real {
    fn press(&mut self, press: Press) {
        let _ = self.press.try_send(press);
    }

    fn reach(&mut self, key: [u8; 32], reply: &Reply, kbps: u32) {
        self.way.with(|path, _| {
            path.reach(key, Side::Host, &reply.at);
            path.pace(kbps);
        });
    }

    fn connect(&mut self, friend: &Fingerprint, epoch: u16) -> Result<(), String> {
        self.disconnect();
        let started = self.way.with(|path, keys| {
            path.call(None);
            let (peer, said) = Peer::start(path.clone(), keys, friend, epoch)?;
            let peer = Arc::new(peer);
            let takes = Arc::downgrade(&peer);
            path.hand_to(move |packet| {
                if let Some(peer) = takes.upgrade() {
                    peer.take(packet);
                }
            });
            Ok::<_, String>((peer, said))
        });
        let (peer, said) = started.ok_or("The connection has closed.")??;
        self.sent.to(peer);
        let (tell, pad) = (self.tell.clone(), self.pad.clone());
        std::thread::spawn(move || {
            for said in said {
                // The one thing a friend sends that can't wait.
                if let Said::Pad(packet) = &said {
                    pad.hear(packet, Instant::now());
                } else if tell.send(Told::Said(epoch, said)).is_err() {
                    return;
                }
            }
        });
        Ok(())
    }

    fn meet(&mut self, ufrag: &str, pass: &str) {
        if let Some(Err(why)) = self.sent.peer().map(|peer| peer.meet(ufrag, pass)) {
            crate::omoio_log::line(&format!("a friend's PC couldn't be met: {why}"));
        }
    }

    fn disconnect(&mut self) {
        *hold(&self.sent.peer) = None;
    }

    fn say(&mut self, word: &FromHost) {
        if let (Some(peer), Ok(text)) = (self.sent.peer(), serde_json::to_string(word)) {
            let _ = peer.say(&text);
        }
    }

    fn figures(&mut self, friend: &str, job: Job) {
        if self.figures.is_none() && matches!(job, Job::Put { .. } | Job::Make { .. } | Job::Owed { .. } | Job::Again) {
            let sent = self.sent.clone();
            let say = move |word: &FromHost| {
                if let (Some(peer), Ok(text)) = (sent.peer(), serde_json::to_string(word)) {
                    let _ = peer.say(&text);
                }
            };
            self.figures = visitors::start(&self.app, &self.about, friend.to_string(), Box::new(say), self.tell.clone());
        }
        let asked = match &job {
            Job::Put { ask, trip, .. } | Job::Refuse { ask, trip, .. } => Some((*ask, Some(trip.clone()))),
            Job::Make { ask, .. } => Some((*ask, None)),
            _ => None,
        };
        let taken = self.figures.as_ref().is_some_and(|figures| figures.send(job).is_ok());
        if let (false, Some((ask, trip))) = (taken, asked) {
            self.say(&FromHost::No { ask, why: Why::Failed });
            if let Some(trip) = trip.filter(|_| self.figures.is_none()) {
                self.say(&FromHost::Gone { trip });
            }
        }
    }

    fn lend(&mut self, friend: &str, lend: Lend) {
        let lender = self.lender.get_or_insert_with(|| lender::start(&self.app, friend.to_string(), self.tell.clone()));
        let _ = lender.send(lend);
    }

    fn send(&mut self, setting: Setting, kbps: u32) {
        *hold(&self.setting) = setting;
        self.way.with(|path, _| path.pace(kbps));
    }

    fn capture(&mut self, window: isize, pid: u32) {
        let asked = {
            let mut capture = hold(&self.capture);
            capture.asked += 1;
            capture.asked
        };
        // How the one before did is no word about this one.
        *hold(&self.sent.view) = None;
        let (capture, setting, sent, tell) = (self.capture.clone(), self.setting.clone(), self.sent.clone(), self.tell.clone());
        // Starting the encoder can take a moment.
        std::thread::spawn(move || {
            let before = std::mem::take(&mut hold(&capture).running);
            drop(before);
            let (mut running, mut troubles) = (Vec::new(), Vec::new());
            match picture(window, pid, setting, sent.clone()) {
                Ok(one) => running.push(one),
                Err(trouble) => troubles.push(trouble),
            }
            let silent = {
                let (capture, tell, troubles) = (capture.clone(), tell.clone(), troubles.clone());
                move || {
                    if hold(&capture).asked == asked {
                        let _ = tell.send(Told::Sending(troubles.iter().copied().chain([Trouble::NoSound]).collect()));
                    }
                }
            };
            match sound(pid, sent, silent) {
                Ok(one) => running.push(one),
                Err(trouble) => troubles.push(trouble),
            }
            for trouble in &troubles {
                crate::omoio_log::line(&format!("a friend goes without part of the game: {trouble:?}"));
            }
            let mut now = hold(&capture);
            if now.asked == asked {
                now.running = running;
                drop(now);
                let _ = tell.send(Told::Sending(troubles));
            }
        });
    }

    fn pad_held(&mut self) -> bool {
        self.played = OwnPads::default();
        let (app, about) = (&self.app, &self.about);
        // One that is passed goes through Omoio, which can't read them all.
        let may = |player: &Player| about.way == Way::Two || crate::pads::can_pass(player);
        // Another program's keys are its own.
        let typed = overlay::front_belongs_to(&[std::process::id()]);
        let held = self.tried.look(|| crate::controllers::by_the_layout(app, &about.title_id), may, typed);
        let Some(pad) = self.tried.in_hand().filter(|_| held).map(|player| &player.pad) else { return false };
        // The layout has the keyboard already, where it can be in hand.
        let now = Some(pad.clone()).filter(|pad| !pad.is_keyboard());
        let before = std::mem::replace(&mut *hold(&self.in_hand), now.clone());
        if before != now {
            crate::omoio_log::line(&format!("with a friend, the host has {} ({})", pad.name, pad.device));
        }
        true
    }

    fn plays_on(&self) -> Option<String> {
        let pressed = hold(&self.in_hand).clone();
        pressed.or_else(|| self.tried.in_hand().map(|player| player.pad.clone())).map(|pad| pad.name)
    }

    fn here(&mut self, window: isize) -> Here {
        // The next time they try them, any of the host's can be chosen again.
        self.tried = OwnPads::default();
        let front = overlay::front() == window;
        Here {
            in_front: !crate::session::deaf_behind(self.about.console) || front,
            asked: crate::pads::apart().is_some() || crate::dsu::is_asked_for(crate::dsu::slot_for(self.about.way)),
            another: self.about.way == Way::Two && self.played.is_another(crate::controllers::given, front),
        }
    }

    fn show(&mut self, state: &CoopState) {
        publish(&self.app, self.number, state);
    }

    fn rest(&mut self) {
        self.stop_capture();
        self.disconnect();
        // Each takes off what it has on before it goes.
        (self.figures, self.lender) = (None, None);
        self.way.with(|path, _| path.call(Some(What::Rests)));
    }

    fn end(&mut self, said: bool) {
        self.stop_capture();
        if said {
            std::thread::sleep(LAST_WORD);
        }
        self.disconnect();
        self.way.close();
        if self.short && self.press.try_send(Press::Closing).is_ok() {
            // Until the server knows, someone could still join with the code.
            let _ = self.made.recv_timeout(CODE_ENDS);
        }
    }

    fn clock_us(&self) -> u64 {
        clock_us()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encoder_that_hung_is_left_out_for_that_game_only() {
        let sent = Sent::default();
        sent.hung(7, "Card");
        assert!(sent.has_hung(7, "Card"));
        assert!(!sent.has_hung(7, "Windows"));
        assert!(!sent.has_hung(8, "Card"), "the next game has it back");
    }
}
