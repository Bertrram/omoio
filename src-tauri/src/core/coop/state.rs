//! What Omoio's own pages are told about a session: `CoopState` with every
//! `coop` event and from the `coop_state` command, and what the page with the
//! friend's picture gets over its channel. The same as in
//! src/coop/types.ts.
//!
//! These hold names, codes and passwords, so none is `Debug`.

use super::stopped;
use super::turns::{Turn, Way};
use super::words::Slot;
use crate::core::console::Console;
use crate::core::duel_table;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Who {
    Host,
    Friend,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    #[default]
    Idle,
    /// The host waits for someone to use the code. Without `code`, it is
    /// still being made.
    Inviting,
    /// Someone with the code waits to be let in.
    Asked,
    Connecting,
    Ready,
    Playing,
    /// The line is gone and may come back.
    Waiting,
    /// Nobody plays, and the friend may ask to come back without a code for as
    /// long as the host's game runs.
    Away,
    Ending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Line {
    Good,
    Slow,
    Lost,
}

/// What the player can press under a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Can {
    Swap,
    Home,
    Again,
    /// A new short code.
    Code,
    /// A long code instead.
    Long,
}

impl From<stopped::Can> for Can {
    fn from(can: stopped::Can) -> Can {
        match can {
            stopped::Can::Code => Can::Code,
            stopped::Can::Long => Can::Long,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub text: String,
    pub can: Vec<Can>,
}

/// The session as this PC sees it. `default` is none at all.
#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoopState {
    pub side: Option<Who>,
    pub step: Step,
    /// Set on the host from the start, on the friend once the host has said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub way: Option<Way>,
    /// The other player's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub console: Option<Console>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The code to give the other player, short or long.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Why the code before this one went, in words for the player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_note: Option<String>,
    /// What the friend's place in the game plays with, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seat: Option<String>,
    /// Who has the controller, in `Way::Turns` once the game runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turn>,
    /// The friend asks for the controller.
    pub asked: bool,
    /// The friend can bring figures of their own.
    pub figures: bool,
    /// The host can offer a duel in the running game.
    pub duels: bool,
    /// The duel on the host's PC. The friend's page has its own over its
    /// channel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duel: Option<DuelShown>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<Line>,
    /// From a press on the friend's pad to the picture that shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u32>,
    /// Whether a pad is held on each side right now, for its light.
    pub friend_pad: bool,
    pub host_pad: bool,
    /// The controller the host will play on, or the keyboard, while the two
    /// try theirs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_on: Option<String>,
    /// How long an invite still works, or how long a lost line is waited for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds_left: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
}

/// A duel, and what the host's portal is doing about it.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct DuelShown {
    #[serde(flatten)]
    pub table: duel_table::Shown,
    /// The figures are on their way on. Always `false` on the friend's PC.
    pub placing: bool,
    /// What went wrong with that, in words.
    pub said: Option<String>,
}

/// What the page says when the host's picture stands still, and when it moves
/// again (src/coop/still.ts). Numbers only, since it goes in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Stands {
    pub how: How,
    pub seconds: u32,
    pub pictures: Pictures,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    /// No picture comes.
    None,
    /// They come and aren't decoded. The page makes a new connection.
    Undecoded,
    Back,
}

/// What has come of the picture on this connection, as WebRTC counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Pictures {
    pub packets: u64,
    pub received: u64,
    pub decoded: u64,
    pub whole: u64,
    pub asked: u64,
}

impl Stands {
    /// What the log says of it.
    pub fn words(&self) -> String {
        let Stands { how, seconds, pictures: Pictures { packets, received, decoded, whole, asked } } = self;
        let what = match how {
            How::None => format!("none came for {seconds} s, though the line is there"),
            How::Undecoded => format!("they come and none was decoded for {seconds} s, so the connection is made anew"),
            How::Back => format!("they are shown again after {seconds} s"),
        };
        format!("the picture of a friend's game: {what} ({packets} packets, {received} pictures, {decoded} decoded, {whole} of them whole, {asked} asked for)")
    }
}

/// What Omoio tells the page with the host's picture in it.
#[derive(Clone, Serialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum ToPage {
    Open { port: u16, epoch: u16, ufrag: String, pass: String, fingerprint: String },
    Say { text: String },
    Pad { bytes: [u8; 16] },
    /// The player's menu button, or View with Menu: opens the card about the
    /// session, or closes it.
    Menu {},
    /// What is in the player's hands, said before any `Pad` and at each
    /// change: the kind of pad its buttons are to be named as, "keyboard", or
    /// none once the controller is out. `opener` is the menu button's place
    /// on it, such as "Guide". `east` is what the player has the right face
    /// button on: a place on the pad, or keys as in core/keys.rs. A game can
    /// ask for that one by name, and only this side knows the layout.
    Hands { family: Option<String>, opener: String, east: Option<String> },
    /// The figures in the game, and which of them are this player's own: said
    /// at each change. `said` is what came of the last thing asked.
    /// `making` is the id and variant of a new one that is on its way.
    Figures {
        on: Vec<Slot>,
        mine: Vec<Mine>,
        said: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        making: Option<[u16; 2]>,
    },
    /// The duel this player is in, said at each change, or none.
    Duel { now: Option<Box<DuelShown>> },
    /// A line that is gone is waited for this long from now on, and the player
    /// can come back after it without a new code.
    Waits { seconds: u32 },
    /// The player has left for now. The page closes its connection and is as
    /// it was at first, but for its certificate, which the host knows it by.
    Rest {},
}

/// One of this player's own figures while it is with the host.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Mine {
    /// Its file here.
    pub path: String,
    /// Not there until the host has put it on.
    pub slot: Option<u8>,
    /// Asked back.
    pub leaving: bool,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_read_it_as_it_is_written() {
        assert_eq!(
            serde_json::to_string(&CoopState::default()).unwrap(),
            r#"{"side":null,"step":"idle","asked":false,"figures":false,"duels":false,"friendPad":false,"hostPad":false}"#
        );
        let full = CoopState {
            side: Some(Who::Host),
            step: Step::Waiting,
            way: Some(Way::Turns),
            code_note: Some("A".into()),
            turn: Some(Turn::Friend),
            line: Some(Line::Lost),
            delay_ms: Some(42),
            seconds_left: Some(57),
            problem: Some(Problem { text: "B".into(), can: vec![Can::Swap, stopped::Can::Long.into()] }),
            ..CoopState::default()
        };
        assert_eq!(
            serde_json::to_string(&full).unwrap(),
            r#"{"side":"host","step":"waiting","way":"turns","codeNote":"A","turn":"friend","asked":false,"figures":false,"duels":false,"line":"lost","delayMs":42,"friendPad":false,"hostPad":false,"secondsLeft":57,"problem":{"text":"B","can":["swap","long"]}}"#
        );
        let pad = ToPage::Pad { bytes: [0; 16] };
        assert_eq!(serde_json::to_string(&pad).unwrap(), r#"{"t":"pad","bytes":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}"#);
        assert_eq!(serde_json::to_string(&ToPage::Menu {}).unwrap(), r#"{"t":"menu"}"#);
        assert_eq!(serde_json::to_string(&ToPage::Rest {}).unwrap(), r#"{"t":"rest"}"#);
        assert_eq!(serde_json::to_string(&ToPage::Waits { seconds: 9 }).unwrap(), r#"{"t":"waits","seconds":9}"#);
        let hands = ToPage::Hands { family: None, opener: "Guide".into(), east: None };
        let mine = Mine { path: "a".into(), slot: None, leaving: false };
        assert_eq!(
            serde_json::to_string(&ToPage::Figures { on: Vec::new(), mine: vec![mine], said: None, making: None }).unwrap(),
            r#"{"t":"figures","on":[],"mine":[{"path":"a","slot":null,"leaving":false}],"said":null}"#
        );
        assert_eq!(serde_json::to_string(&hands).unwrap(), r#"{"t":"hands","family":null,"opener":"Guide","east":null}"#);
    }
}
