//! Why a short code came to nothing, and what each player is told. The
//! reasons hold names, so the ones that do aren't `Debug`.

use super::code::Name;
use serde::Serialize;

/// What the player can press under the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Can {
    /// New code.
    Code,
    /// Use a long code.
    Long,
}

/// The server can't be used, whoever's side it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOn {
    /// Down, blocked, slow, used up, full, or not our server at all.
    NotWorking,
    SwitchedOff,
    TooManyTries,
    TooOld,
    OtherVersions,
}

/// Why the host got a new code without asking for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spoiled {
    WrongCode,
    /// The server forgot it, or someone joined and then said nothing or left.
    /// Which can't be told, so the words claim none of it.
    Stopped,
}

#[derive(Clone, PartialEq, Eq)]
pub enum HostStopped {
    /// The player did it, so there is nothing to say.
    Cancelled,
    ThreeSpoiled,
    NotLetIn(Name),
    /// Nobody came in 8 minutes.
    RanOut,
    /// Somebody did, but 10 minutes went.
    TimeRanOut(Option<Name>),
    Left(Option<Name>),
    /// The server no longer has the code: it started again, or this PC or the
    /// friend's slept too long. Which can't be told, so nobody is named.
    CodeStopped,
    Lost,
    Server(NotOn),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FriendStopped {
    Cancelled,
    Mistyped,
    WrongCode,
    NoSuchCode,
    NotLetIn,
    NoAnswer,
    StoppedAnswering,
    /// As for the host.
    CodeStopped,
    Lost,
    Server(NotOn),
}

impl Spoiled {
    pub fn words(self) -> &'static str {
        match self {
            Spoiled::WrongCode => "Someone tried a wrong code, so it stopped working. Here is a new one.",
            Spoiled::Stopped => "That code stopped working. Here is a new one.",
        }
    }
}

impl HostStopped {
    pub fn words(&self) -> String {
        let who = |name: &Option<Name>| name.as_ref().map_or("Your friend", Name::as_str).to_string();
        match self {
            HostStopped::Cancelled => String::new(),
            HostStopped::ThreeSpoiled => {
                "Three codes were spoiled. Check who you gave them to, or use a long code.".into()
            }
            HostStopped::NotLetIn(name) => format!("{} wasn't let in.", name.as_str()),
            HostStopped::RanOut => "The code ran out.".into(),
            HostStopped::TimeRanOut(name) => format!("{} waited, but the time ran out.", who(name)),
            HostStopped::Left(name) => format!("{} left before you were connected.", who(name)),
            // Linux's words allow for a meeting server that says this of a
            // code that ran out between two looks.
            HostStopped::CodeStopped if cfg!(windows) => "The code stopped working before you were connected.".into(),
            HostStopped::CodeStopped => "The code stopped working. Make a new one.".into(),
            HostStopped::Lost => "Lost the connection. Try a new code, or use a long code.".into(),
            HostStopped::Server(why) => why.words("Use a long code instead."),
        }
    }

    pub fn can(&self) -> &'static [Can] {
        match self {
            HostStopped::Cancelled => &[],
            HostStopped::Server(_) => &[Can::Long],
            // Some networks cut every wait short, and each new code would end so.
            HostStopped::ThreeSpoiled | HostStopped::Lost => &[Can::Code, Can::Long],
            _ => &[Can::Code],
        }
    }
}

impl FriendStopped {
    pub fn words(self) -> String {
        match self {
            FriendStopped::Cancelled => "",
            FriendStopped::Mistyped => "That code isn't right. Check each letter and number.",
            FriendStopped::WrongCode => "That code isn't right. Ask your friend for the new one.",
            FriendStopped::NoSuchCode => {
                "That code doesn't work. A code works once, for a few minutes. Ask your friend for a new one."
            }
            FriendStopped::NotLetIn => "Your friend didn't let you in.",
            FriendStopped::NoAnswer if cfg!(windows) => "Your friend didn't answer in time. Ask for a new code.",
            FriendStopped::NoAnswer => "The code expired. Ask your friend for a new one.",
            FriendStopped::StoppedAnswering => "Your friend's Omoio stopped answering. Ask for a new code.",
            FriendStopped::CodeStopped => "That code stopped working. Ask your friend for a new one.",
            FriendStopped::Lost => "Lost the connection. Ask your friend for a new code, or for a long code.",
            FriendStopped::Server(why) => return why.words("Ask your friend for a long code."),
        }
        .into()
    }
}

impl NotOn {
    /// `instead` is what this side can do about it.
    fn words(self, instead: &str) -> String {
        match self {
            NotOn::NotWorking => format!("Short codes aren't working right now. {instead}"),
            NotOn::SwitchedOff => format!("Short codes are switched off for now. {instead}"),
            NotOn::TooManyTries => "Too many tries from your network. Wait 10 minutes, or use a long code.".into(),
            NotOn::TooOld => "Update Omoio to use short codes, or use a long code.".into(),
            NotOn::OtherVersions => {
                "You and your friend have different versions of Omoio. Update both, or use a long code.".into()
            }
        }
    }
}
