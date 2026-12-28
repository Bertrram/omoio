//! One button layout per player, kept by Omoio and shared by every emulator.
//!
//! Inputs are named by where they sit on a pad, in the names SDL gives them:
//! South is the bottom face button whatever is printed on it, A on an Xbox
//! pad, Cross on a PlayStation one, B on a Nintendo one. A layout says which
//! input on the player's own pad stands for each of those places, and each
//! emulator turns the places into its own console's buttons. A pad set up
//! once then feels the same in every game.

use crate::core::coop::turns::Way;
use crate::core::keys;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const PLAYERS: usize = 4;

/// Every place a layout covers.
pub const INPUTS: [&str; 25] = [
    "South", "East", "West", "North", "LB", "RB", "LT", "RT", "LS", "RS", "Up", "Down", "Left",
    "Right", "Back", "Start", "Guide", "LS Y+", "LS Y-", "LS X-", "LS X+", "RS Y+", "RS Y-",
    "RS X-", "RS X+",
];

fn generic() -> String {
    "generic".to_string()
}

/// A pad, as the emulators address it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pad {
    /// An Xbox-style pad by its XInput slot, "XInput Pad #1", or any other by
    /// its SDL name and a number, "DualSense Wireless Controller 0".
    pub device: String,
    pub name: String,
    /// How it is read: "XInput" or "SDL".
    pub handler: String,
    /// "xbox", "playstation", "nintendo" or "generic": which drawing it gets
    /// and what its buttons are called.
    #[serde(default = "generic")]
    pub family: String,
}

/// The handler of the pad a player has when someone chose no controller for
/// them.
pub const NO_PAD: &str = "None";

/// The handler of the keyboard and mouse, when someone chose them for a
/// player.
pub const KEYBOARD: &str = "Keyboard";

/// The handler of the pad Omoio plays into a game itself (`Pad::omoio`).
pub const OMOIO: &str = "Omoio";

impl Pad {
    /// An empty place a player can give to a controller when it comes.
    #[cfg(target_os = "linux")]
    pub fn automatic(slot: usize) -> Self {
        Self {
            device: format!("Automatic Pad #{}", slot + 1),
            name: format!("Automatic controller {}", slot + 1),
            handler: "Automatic".to_string(),
            family: generic(),
        }
    }

    pub fn is_automatic(&self) -> bool {
        self.handler == "Automatic"
    }

    /// No controller at all, chosen for a player so no pad is ever given to
    /// them by itself (`fill`, `seat`, `give_lone_pad`). It is kept in the
    /// layout like a pad. Its device is empty, which no pad plugged in has
    /// (pads.rs names each by its name and a number), so it is never taken
    /// for one: RPCS3's side writes such a player with RPCS3's own handler for
    /// no pad, and Cemu's and Dolphin's leave the player's file without a
    /// device.
    pub fn none() -> Self {
        Pad {
            device: String::new(),
            name: "No controller".to_string(),
            handler: NO_PAD.to_string(),
            family: generic(),
        }
    }

    /// Whether this is `Pad::none`, no controller.
    pub fn is_none(&self) -> bool {
        self.handler == NO_PAD
    }

    /// The keyboard and mouse, chosen for a player the way no controller is,
    /// and never given to anyone by itself. Its device is a name with no
    /// number on the end, which no pad plugged in has (pads.rs names each by
    /// its name and a number), so it is never taken for one, and being one
    /// device, it goes to one player at a time (`give`).
    pub fn keyboard() -> Self {
        Pad {
            device: "Keyboard and mouse".to_string(),
            name: "Keyboard and mouse".to_string(),
            handler: KEYBOARD.to_string(),
            family: "keyboard".to_string(),
        }
    }

    /// Whether this is `Pad::keyboard`.
    pub fn is_keyboard(&self) -> bool {
        self.handler == KEYBOARD
    }

    /// The pad Omoio plays into a game from `slot` of its pad server
    /// (dsu.rs), for a friend or for two who take turns. Only ever in the
    /// players one start is given (`with_friend`): it is never listed among
    /// the pads plugged in, never given to a player by itself and never kept.
    pub fn omoio(slot: u8) -> Self {
        Pad {
            device: format!("Omoio {slot}"),
            name: "Omoio".to_string(),
            handler: OMOIO.to_string(),
            family: generic(),
        }
    }

    /// The slot this pad is in when it is `Pad::omoio`.
    pub fn omoio_slot(&self) -> Option<u8> {
        self.device.strip_prefix("Omoio ").filter(|_| self.handler == OMOIO)?.parse().ok()
    }

    /// Whether a player on this is waiting for a pad to be plugged in. No
    /// controller and the keyboard were chosen, and are there already.
    pub fn waits_to_be_plugged_in(&self) -> bool {
        !self.is_none() && !self.is_keyboard() && self.handler != OMOIO
    }
}

fn default_mouse() -> u32 {
    keys::DEFAULT_MOUSE
}

fn is_default_mouse(mouse: &u32) -> bool {
    *mouse == keys::DEFAULT_MOUSE
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub pad: Pad,
    /// The places whose input is not the one they start with: the place
    /// itself on a pad, and on the keyboard the keys in `keys::default_input`.
    /// Nothing else is kept, so a layout nobody changed is empty.
    #[serde(default)]
    pub buttons: BTreeMap<String, String>,
    /// How fast the mouse turns a stick, in percent of each emulator's own
    /// speed. Only the keyboard and mouse use it. It is left out of the file
    /// while it is the default, so a layout kept before there was one reads
    /// the same.
    #[serde(default = "default_mouse", skip_serializing_if = "is_default_mouse")]
    pub mouse: u32,
}

impl Player {
    pub fn on(pad: Pad) -> Self {
        Self {
            pad,
            buttons: BTreeMap::new(),
            mouse: keys::DEFAULT_MOUSE,
        }
    }

    /// Keeps only places and inputs a layout knows, and only where they
    /// differ from what the place starts with. On the keyboard an input is
    /// one key or mouse input or more, separated by spaces (`keys`).
    pub fn with_buttons(pad: Pad, buttons: BTreeMap<String, String>) -> Self {
        let keyboard = pad.is_keyboard();
        let known = |name: &str| INPUTS.contains(&name);
        let buttons = buttons
            .into_iter()
            .filter(|(place, _)| known(place))
            .filter_map(|(place, input)| {
                if keyboard {
                    let input = keys::normalise(&input)?;
                    (input != keys::default_input(&place)).then_some((place, input))
                } else {
                    (known(&input) && place != input).then_some((place, input))
                }
            })
            .collect();
        Self {
            pad,
            buttons,
            mouse: keys::DEFAULT_MOUSE,
        }
    }

    /// `self` with the mouse at `percent`, kept within `keys::MOUSE_RANGE`.
    pub fn with_mouse(mut self, percent: u32) -> Self {
        let (slowest, fastest) = keys::MOUSE_RANGE;
        self.mouse = percent.clamp(slowest, fastest);
        self
    }

    /// The input on this player's pad that stands for `place`. On the
    /// keyboard, its keys and mouse inputs separated by spaces, which `keys`
    /// gives one by one.
    pub fn input<'a>(&'a self, place: &'a str) -> &'a str {
        match self.buttons.get(place) {
            Some(input) => input,
            None if self.pad.is_keyboard() => keys::default_input(place),
            None => place,
        }
    }

    /// The keys and mouse inputs a keyboard player presses for `place`, none
    /// for a place with nothing on it.
    pub fn keys<'a>(&'a self, place: &'a str) -> impl Iterator<Item = &'a str> {
        self.input(place).split_whitespace()
    }

    /// Every place with its input, for the Controller screen.
    pub fn all_buttons(&self) -> BTreeMap<String, String> {
        INPUTS
            .iter()
            .map(|place| (place.to_string(), self.input(place).to_string()))
            .collect()
    }
}

/// Everything kept: the layout for every game, and any game's own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Layouts {
    #[serde(default)]
    pub every_game: Vec<Player>,
    #[serde(default)]
    pub games: BTreeMap<String, Vec<Player>>,
}

impl Layouts {
    /// `None` when nothing has been kept yet, or what was is damaged and has
    /// been set aside. An error when the file can't be opened now.
    pub fn load(path: &Path) -> std::io::Result<Option<Self>> {
        let kept = super::files::read_list(path)?;
        Ok(path.exists().then_some(kept))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        super::files::replace(path, text).map_err(|e| e.to_string())
    }

    /// A game's own players, or with an empty title id the ones for every
    /// game. `None` when there are none.
    pub fn get(&self, title_id: &str) -> Option<&Vec<Player>> {
        if title_id.is_empty() {
            Some(&self.every_game).filter(|players| !players.is_empty())
        } else {
            self.games.get(title_id)
        }
    }

    pub fn set(&mut self, title_id: &str, players: Vec<Player>) {
        if title_id.is_empty() {
            self.every_game = players;
        } else {
            self.games.insert(title_id.to_string(), players);
        }
    }
}

/// Who gets which pad when nothing has been chosen. Pads plugged in now take
/// the first players, in the order they are listed, and the `spare` pads
/// nobody has fill the rest and wait.
pub fn default_players(connected: &[Pad], spare: &[Pad]) -> Vec<Player> {
    let mut pads: Vec<Pad> = connected.to_vec();
    for pad in spare {
        if !pads.iter().any(|known| known.device == pad.device) {
            pads.push(pad.clone());
        }
    }
    pads.truncate(PLAYERS);
    pads.into_iter().map(Player::on).collect()
}

/// Four players from however many were found, each in their place. A player
/// missing gets a `spare` pad no other player has. A player found with no
/// controller (`Pad::none`) keeps none.
pub fn fill(found: Vec<Option<Player>>, spare: &[Pad]) -> Vec<Player> {
    let taken: Vec<String> = found.iter().flatten().map(|p| p.pad.device.clone()).collect();
    let mut free = spare.iter().filter(|pad| !taken.contains(&pad.device));
    let mut found = found.into_iter();
    (0..PLAYERS)
        .map(|at| {
            found
                .next()
                .flatten()
                .or_else(|| free.next().cloned().map(Player::on))
                .unwrap_or_else(|| Player::on(spare[at % spare.len().max(1)].clone()))
        })
        .collect()
}

/// Gives each pad plugged in that belongs to no player the place of the first
/// player whose own pad is not plugged in. Their buttons stay as they were.
/// Returns whether anyone moved.
pub fn seat(players: &mut [Player], connected: &[Pad]) -> bool {
    seat_from(players, connected, connected)
}

/// `seat`, handing out only the pads in `seatable`, those among the pads
/// `connected` that a player may be given without anyone choosing them
/// (pads.rs, `seatable`). A player on any pad plugged in keeps it, and a
/// player someone gave no controller (`Pad::none`) is not waiting for one.
pub fn seat_from(players: &mut [Player], connected: &[Pad], seatable: &[Pad]) -> bool {
    let mut moved = false;
    for pad in seatable {
        if players.iter().any(|p| p.pad.device == pad.device) {
            continue;
        }
        let waiting = players
            .iter()
            .position(|p| p.pad.waits_to_be_plugged_in() && !connected.iter().any(|c| c.device == p.pad.device));
        if let Some(at) = waiting {
            players[at].pad = pad.clone();
            moved = true;
        }
    }
    moved
}

/// `seat_from` when some of the pads plugged in are ones Omoio can't read
/// (`unread`, pads.rs `switch_2s`). A player on one of those is waiting: a
/// free pad that works takes its place, and with none free, the pad of a
/// player further down does, who gets the one that can't be read. Omoio
/// 0.5.0 gave such a pad to player 1 and the Xbox pads to those after, and
/// kept that.
pub fn seat_past(players: &mut [Player], unread: &[Pad], connected: &[Pad], seatable: &[Pad]) -> bool {
    let is_in = |pads: &[Pad], pad: &Pad| pads.iter().any(|p| p.device == pad.device);
    let read: Vec<Pad> = connected.iter().filter(|pad| !is_in(unread, pad)).cloned().collect();
    let mut moved = seat_from(players, &read, seatable);
    for at in 0..players.len() {
        if !is_in(unread, &players[at].pad) {
            continue;
        }
        if let Some(other) = (at + 1..players.len()).find(|&other| is_in(seatable, &players[other].pad)) {
            let works = players[other].pad.clone();
            players[other].pad = std::mem::replace(&mut players[at].pad, works);
            moved = true;
        }
    }
    moved
}

/// Gives player 1 the only pad plugged in when it is one XInput doesn't read,
/// such as a DualSense or a Switch Pro Controller, and no player has it.
/// Players otherwise wait on the XInput slots, so a lone PlayStation pad
/// would sit unused until someone picked it. An Xbox-style pad is left
/// alone even when it shows up without its XInput slot, as one does for a
/// moment while it is switched on or off. An automatic place can take an
/// Xbox pad over SDL. A pad a player already has is
/// never moved, and player 1's own pad cannot be plugged in, since this one
/// is the only one. Their buttons stay as they were. Player 1 with no
/// controller chosen (`Pad::none`) keeps none, and player 1 on the keyboard
/// keeps it. Returns whether player 1 changed.
pub fn give_lone_pad(players: &mut [Player], connected: &[Pad]) -> bool {
    let [pad] = connected else {
        return false;
    };
    let automatic = players.first().is_some_and(|first| first.pad.is_automatic());
    let xbox = pad.handler == "XInput" || (pad.family == "xbox" && !automatic);
    if xbox || players.iter().any(|p| p.pad.device == pad.device) {
        return false;
    }
    let Some(first) = players.first_mut().filter(|first| first.pad.waits_to_be_plugged_in()) else {
        return false;
    };
    first.pad = pad.clone();
    true
}

/// The players with player 1 on a pad that is plugged in. With theirs not
/// among `connected`, the first of the others on one of the pads `offered`
/// gives it to them and takes theirs. For one start only: the layout as it is
/// kept stays, so everyone is back in their place once their pads are on.
pub fn player_one_first(players: &[Player], connected: &[Pad], offered: &[Pad]) -> Vec<Player> {
    let mut players = players.to_vec();
    let on = |player: &Player, pads: &[Pad]| pads.iter().any(|pad| pad.device == player.pad.device);
    let waiting = players.first().filter(|first| first.pad.waits_to_be_plugged_in() && !on(first, connected)).cloned();
    let Some(first) = waiting else {
        return players;
    };
    if let Some(pad) = players.iter().find(|player| on(player, offered)).map(|player| player.pad.clone()) {
        give(&mut players, 0, Player { pad, ..first });
    }
    players
}

/// The players' pads that are XInput slots, which an emulator is told of
/// whether or not a pad is in them yet.
pub fn xinput_pads(players: &[Player]) -> Vec<Pad> {
    players.iter().filter(|player| player.pad.handler == "XInput").map(|player| player.pad.clone()).collect()
}

/// Gives player `at` this pad and layout. A pad another player had is swapped
/// over, so no pad ever drives two players, and the keyboard counts as one
/// pad. Any number of players can have no controller (`Pad::none`), so that
/// is never swapped.
///
/// Between two pads each player keeps their own buttons, as a place on one
/// pad is the same place on any. A key means nothing on a pad and a pad's
/// button nothing on the keyboard, so when the keyboard and a pad change
/// hands, each player's buttons and mouse speed go with the device.
pub fn give(players: &mut [Player], at: usize, player: Player) {
    let mut player = player;
    let swapped = (!player.pad.is_none())
        .then(|| players.iter().position(|p| p.pad.device == player.pad.device))
        .flatten()
        .filter(|&other| other != at);
    if let Some(other) = swapped {
        if players[other].pad.is_keyboard() == players[at].pad.is_keyboard() {
            players[other].pad = players[at].pad.clone();
        } else {
            let ours = players[at].clone();
            let theirs = std::mem::replace(&mut players[other], ours);
            player.buttons = theirs.buttons;
            player.mouse = theirs.mouse;
        }
    }
    players[at] = player;
}

/// The place the friend has, counted from 0: player 2 for two players, and
/// player 1, passed between the two, for taking turns.
pub fn friends_place(way: Way) -> usize {
    match way {
        Way::Two => 1,
        Way::Turns => 0,
    }
}

/// The players for one game with a friend in it, on `pad`: player 2's place
/// for two players, player 1's for taking turns. Whoever had the place sits
/// out, and the rest stay where they are. `players` is the layout as it is
/// kept, which this leaves alone.
pub fn with_friend(players: &[Player], way: Way, pad: Pad) -> Vec<Player> {
    let mut players = players.to_vec();
    let at = friends_place(way);
    while players.len() <= at {
        players.push(Player::on(Pad::none()));
    }
    players[at] = Player::on(pad);
    players
}

/// A pad plugged in tells us more than a file does: its name as it reports
/// it, and so which kind it is. Players on it take those.
pub fn refresh(players: &mut [Player], connected: &[Pad]) {
    for player in players {
        if let Some(pad) = connected.iter().find(|c| c.device == player.pad.device) {
            player.pad = pad.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(device: &str) -> Pad {
        Pad {
            device: device.to_string(),
            name: device.to_string(),
            handler: if device.starts_with("XInput") { "XInput" } else { "SDL" }.to_string(),
            family: generic(),
        }
    }

    fn slots() -> Vec<Pad> {
        (1..=4).map(|n| pad(&format!("XInput Pad #{n}"))).collect()
    }

    fn devices(players: &[Player]) -> Vec<&str> {
        players.iter().map(|p| p.pad.device.as_str()).collect()
    }

    #[test]
    fn a_friend_takes_one_place_and_the_kept_layout_stays() {
        let kept = default_players(&[], &slots());
        let two = with_friend(&kept, Way::Two, Pad::omoio(1));
        assert_eq!(devices(&two), ["XInput Pad #1", "Omoio 1", "XInput Pad #3", "XInput Pad #4"]);
        assert_eq!(two[1].pad.omoio_slot(), Some(1));
        let turns = with_friend(&kept, Way::Turns, Pad::omoio(0));
        assert_eq!(devices(&turns), ["Omoio 0", "XInput Pad #2", "XInput Pad #3", "XInput Pad #4"]);
        assert_eq!(kept, default_players(&[], &slots()));
        assert!(with_friend(&[], Way::Two, Pad::omoio(1))[0].pad.is_none());
        assert_eq!(slots()[0].omoio_slot(), None);
    }

    #[test]
    fn omoios_own_pad_never_makes_way_for_one_plugged_in() {
        let mut players = with_friend(&default_players(&[], &slots()), Way::Turns, Pad::omoio(0));
        assert!(!give_lone_pad(&mut players, &[pad("DualSense Wireless Controller 0")]));
        seat(&mut players, &[pad("DualSense Wireless Controller 0")]);
        assert_eq!(devices(&players)[..2], ["Omoio 0", "DualSense Wireless Controller 0"]);
    }

    #[test]
    fn only_changed_known_buttons_are_kept() {
        let buttons = BTreeMap::from([
            ("South".to_string(), "East".to_string()),
            ("East".to_string(), "East".to_string()),
            ("Nonsense".to_string(), "South".to_string()),
            ("North".to_string(), "Nonsense".to_string()),
        ]);
        let player = Player::with_buttons(pad("XInput Pad #1"), buttons);
        assert_eq!(player.buttons.len(), 1);
        assert_eq!(player.input("South"), "East");
        assert_eq!(player.input("West"), "West", "untouched places are themselves");
        assert_eq!(player.all_buttons().len(), INPUTS.len());
    }

    #[test]
    fn with_nothing_plugged_in_four_players_wait_on_the_spare_pads() {
        assert_eq!(
            devices(&default_players(&[], &slots())),
            ["XInput Pad #1", "XInput Pad #2", "XInput Pad #3", "XInput Pad #4"]
        );
    }

    #[test]
    fn pads_plugged_in_take_the_first_players() {
        let players = default_players(&[pad("XInput Pad #2"), pad("DualSense Wireless Controller 0")], &slots());
        assert_eq!(
            devices(&players),
            ["XInput Pad #2", "DualSense Wireless Controller 0", "XInput Pad #1", "XInput Pad #3"]
        );
    }

    #[test]
    fn missing_players_are_filled_in_their_places() {
        let players = fill(vec![None, Some(Player::on(pad("XInput Pad #1")))], &slots());
        assert_eq!(
            devices(&players),
            ["XInput Pad #2", "XInput Pad #1", "XInput Pad #3", "XInput Pad #4"]
        );
    }

    #[test]
    fn a_pad_nobody_has_takes_the_place_of_one_not_plugged_in() {
        let mut players = default_players(&[], &slots());
        let connected = [pad("XInput Pad #1"), pad("DualSense Wireless Controller 0")];
        assert!(seat(&mut players, &connected));
        assert_eq!(
            devices(&players),
            ["XInput Pad #1", "DualSense Wireless Controller 0", "XInput Pad #3", "XInput Pad #4"]
        );
        assert!(!seat(&mut players, &connected), "nothing moves the second time");
    }

    #[test]
    fn a_lone_playstation_pad_is_player_one() {
        let mut players = default_players(&[], &slots());
        let lone = [pad("PS5 Controller 0")];
        assert!(give_lone_pad(&mut players, &lone));
        assert_eq!(
            devices(&players),
            ["PS5 Controller 0", "XInput Pad #2", "XInput Pad #3", "XInput Pad #4"]
        );
        assert!(!give_lone_pad(&mut players, &lone), "nothing moves the second time");
    }

    #[test]
    fn a_lone_pad_keeps_player_ones_buttons() {
        let buttons = BTreeMap::from([("South".to_string(), "East".to_string())]);
        let mut players = default_players(&[], &slots());
        players[0] = Player::with_buttons(players[0].pad.clone(), buttons);
        give_lone_pad(&mut players, &[pad("PS5 Controller 0")]);
        assert_eq!(players[0].input("South"), "East");
    }

    #[test]
    fn a_lone_pad_someone_chose_for_another_player_stays_there() {
        let mut players = default_players(&[], &slots());
        give(&mut players, 1, Player::on(pad("PS5 Controller 0")));
        assert!(!give_lone_pad(&mut players, &[pad("PS5 Controller 0")]));
        assert_eq!(devices(&players)[..2], ["XInput Pad #1", "PS5 Controller 0"]);
    }

    #[test]
    fn a_lone_xbox_pad_and_two_pads_are_left_as_they_are() {
        let mut players = default_players(&[], &slots());
        assert!(!give_lone_pad(&mut players, &[pad("XInput Pad #2")]));
        let mut powera = pad("PowerA Xbox Series X Controller 0");
        powera.family = "xbox".to_string();
        assert!(!give_lone_pad(&mut players, &[powera]), "an Xbox-style pad seen without its slot");
        assert!(!give_lone_pad(&mut players, &[pad("XInput Pad #1"), pad("PS5 Controller 0")]));
        assert!(!give_lone_pad(&mut players, &[]));
        assert_eq!(devices(&players), devices(&default_players(&[], &slots())));
    }

    #[test]
    fn giving_a_pad_another_player_has_swaps_them() {
        let mut players = default_players(&[], &slots());
        give(&mut players, 0, Player::on(pad("XInput Pad #3")));
        assert_eq!(
            devices(&players),
            ["XInput Pad #3", "XInput Pad #2", "XInput Pad #1", "XInput Pad #4"]
        );
    }

    #[test]
    fn no_controller_stays_chosen_when_players_are_filled_in() {
        let players = fill(vec![Some(Player::on(pad("XInput Pad #1"))), Some(Player::on(Pad::none())), None], &slots());
        assert_eq!(devices(&players), ["XInput Pad #1", "", "XInput Pad #2", "XInput Pad #3"]);
        assert!(players[1].pad.is_none());
    }

    #[test]
    fn a_player_with_no_controller_is_not_waiting_for_one() {
        let mut players = default_players(&[], &slots());
        players[0] = Player::on(Pad::none());
        let connected = [pad("vJoy Device 0"), pad("DualSense Wireless Controller 0")];
        assert!(seat(&mut players, &connected));
        assert_eq!(
            devices(&players),
            ["", "vJoy Device 0", "DualSense Wireless Controller 0", "XInput Pad #4"]
        );
    }

    #[test]
    fn only_seatable_pads_are_handed_out() {
        let mut players = default_players(&[], &slots());
        let connected = [pad("vJoy Device 0"), pad("PS4 Controller 0")];
        assert!(seat_from(&mut players, &connected, &connected[1..]));
        assert_eq!(
            devices(&players),
            ["PS4 Controller 0", "XInput Pad #2", "XInput Pad #3", "XInput Pad #4"]
        );
    }

    #[test]
    fn a_pad_that_works_takes_the_place_of_one_omoio_cant_read() {
        let switch_2 = pad("Switch 2 Pro Controller 0");
        let unread = std::slice::from_ref(&switch_2);
        // As 0.5.0 kept it with the Switch 2 pad alone, by either way it had.
        let first = default_players(unread, &slots());
        let mut taken = default_players(&[], &slots());
        assert!(give_lone_pad(&mut taken, unread));
        for kept in [first, taken] {
            for works in [pad("XInput Pad #1"), pad("PS5 Controller 0")] {
                let mut players = kept.clone();
                players[0].buttons.insert("South".to_string(), "East".to_string());
                let connected = [switch_2.clone(), works.clone()];
                assert!(seat_past(&mut players, unread, &connected, &connected[1..]));
                assert_eq!(players[0].pad, works);
                assert_eq!(players[0].buttons.get("South").map(String::as_str), Some("East"), "the buttons stay");
                assert_eq!(players.iter().filter(|p| p.pad == works).count(), 1);
                assert!(!seat_past(&mut players, unread, &connected, &connected[1..]), "and it stays there");
            }
            // With nothing else plugged in, nobody moves.
            let mut players = kept.clone();
            assert!(!seat_past(&mut players, unread, unread, &[]));
            assert_eq!(players, kept);
        }
    }

    #[test]
    fn a_pad_picked_by_hand_is_kept_though_it_would_not_be_handed_out() {
        let mut players = default_players(&[], &slots());
        give(&mut players, 2, Player::on(pad("vJoy Device 0")));
        let connected = [pad("vJoy Device 0"), pad("PS4 Controller 0")];
        assert!(seat_from(&mut players, &connected, &connected[1..]));
        assert_eq!(
            devices(&players),
            ["PS4 Controller 0", "XInput Pad #2", "vJoy Device 0", "XInput Pad #4"]
        );
    }

    #[test]
    fn a_lone_pad_leaves_player_one_with_no_controller_alone() {
        let mut players = default_players(&[], &slots());
        players[0] = Player::on(Pad::none());
        assert!(!give_lone_pad(&mut players, &[pad("PS5 Controller 0")]));
        assert!(players[0].pad.is_none());
    }

    #[test]
    fn no_controller_is_never_swapped() {
        let mut players = default_players(&[], &slots());
        give(&mut players, 1, Player::on(Pad::none()));
        give(&mut players, 3, Player::on(Pad::none()));
        assert_eq!(devices(&players), ["XInput Pad #1", "", "XInput Pad #3", ""]);
        // A pad another player has still swaps, and that player takes no
        // controller in return.
        give(&mut players, 1, Player::on(pad("XInput Pad #1")));
        assert_eq!(devices(&players), ["", "XInput Pad #1", "XInput Pad #3", ""]);
    }

    #[test]
    fn no_controller_is_kept_with_the_layout() {
        let layouts = Layouts {
            every_game: vec![Player::on(Pad::none())],
            games: BTreeMap::new(),
        };
        let text = serde_json::to_string(&layouts).unwrap();
        let back: Layouts = serde_json::from_str(&text).unwrap();
        assert!(back.every_game[0].pad.is_none());
        assert_eq!(back.every_game[0].pad, Pad::none());
    }

    #[cfg(windows)]
    #[test]
    fn kept_layouts_that_cant_be_read_are_never_saved_over() {
        let dir = std::env::temp_dir().join(format!("omoio-layouts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("controllers.json");
        assert_eq!(Layouts::load(&path).unwrap(), None);
        let kept = Layouts { every_game: vec![Player::on(Pad::keyboard())], games: BTreeMap::new() };
        kept.save(&path).unwrap();
        assert_eq!(Layouts::load(&path).unwrap().as_ref(), Some(&kept));

        // Locked, it is an error rather than nothing kept.
        let locked = std::os::windows::fs::OpenOptionsExt::share_mode(std::fs::OpenOptions::new().read(true), 0)
            .open(&path)
            .unwrap();
        assert!(Layouts::load(&path).is_err());
        drop(locked);

        // Damaged, it is out of the way of the next save.
        std::fs::write(&path, r#"{"every_game":["#).unwrap();
        assert_eq!(Layouts::load(&path).unwrap(), None);
        assert!(!path.exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_keyboard_player_is_not_waiting_for_a_pad() {
        let mut players = default_players(&[], &slots());
        players[0] = Player::on(Pad::keyboard());
        let connected = [pad("XInput Pad #1"), pad("PS5 Controller 0")];
        assert!(seat(&mut players, &connected));
        assert_eq!(
            devices(&players),
            ["Keyboard and mouse", "XInput Pad #1", "PS5 Controller 0", "XInput Pad #4"],
            "pads go to the next players whose pad is missing"
        );
        assert!(!give_lone_pad(&mut players, &[pad("PS5 Controller 0")]));
        let mut alone = vec![Player::on(Pad::keyboard())];
        assert!(!give_lone_pad(&mut alone, &[pad("PS5 Controller 1")]));
        assert!(alone[0].pad.is_keyboard());
    }

    #[test]
    fn the_keyboard_goes_to_one_player_at_a_time() {
        let mut players = default_players(&[], &slots());
        give(&mut players, 0, Player::on(Pad::keyboard()));
        give(&mut players, 2, Player::on(Pad::keyboard()));
        assert_eq!(
            devices(&players),
            ["XInput Pad #3", "XInput Pad #2", "Keyboard and mouse", "XInput Pad #4"]
        );
    }

    #[test]
    fn buttons_go_with_the_device_between_the_keyboard_and_a_pad() {
        let keys = BTreeMap::from([("South".to_string(), "KeyG".to_string())]);
        let pad_buttons = BTreeMap::from([("South".to_string(), "East".to_string())]);
        let mut players = default_players(&[], &slots());
        players[0] = Player::with_buttons(Pad::keyboard(), keys).with_mouse(150);
        players[1] = Player::with_buttons(pad("XInput Pad #2"), pad_buttons);
        // Player 2 picks the keyboard, sending the buttons they had.
        let sent = players[1].buttons.clone();
        give(&mut players, 1, Player::with_buttons(Pad::keyboard(), sent));
        assert!(players[1].pad.is_keyboard());
        assert_eq!(players[1].input("South"), "KeyG", "the keys came with the keyboard");
        assert_eq!(players[1].mouse, 150);
        assert_eq!(players[0].pad.device, "XInput Pad #2");
        assert_eq!(players[0].input("South"), "East", "the pad's buttons came with the pad");
        assert_eq!(players[0].mouse, keys::DEFAULT_MOUSE);
    }

    #[test]
    fn a_keyboard_player_keeps_only_the_keys_changed() {
        let buttons = BTreeMap::from([
            ("South".to_string(), "Space".to_string()),
            ("East".to_string(), "KeyX".to_string()),
            ("West".to_string(), "Insert".to_string()),
            ("North".to_string(), "North".to_string()),
        ]);
        let player = Player::with_buttons(Pad::keyboard(), buttons);
        assert_eq!(player.buttons.len(), 1, "{:?}", player.buttons);
        assert_eq!(player.input("East"), "KeyX");
        assert_eq!(player.input("South"), "Space");
        assert_eq!(player.keys("West").collect::<Vec<_>>(), ["MouseLeft", "KeyJ"], "a refused key leaves the place as it was");
        assert_eq!(player.keys("Guide").count(), 0);
        assert_eq!(player.all_buttons()["LS Y+"], "KeyW");
    }

    #[test]
    fn a_player_sent_to_the_screen_and_back_is_the_same() {
        let keys = BTreeMap::from([("South".to_string(), "KeyG".to_string()), ("East".to_string(), String::new())]);
        let pad_buttons = BTreeMap::from([("South".to_string(), "East".to_string())]);
        let players = [
            Player::with_buttons(Pad::keyboard(), keys).with_mouse(150),
            Player::with_buttons(pad("XInput Pad #2"), pad_buttons),
            Player::on(Pad::none()),
        ];
        for player in players {
            let back = Player::with_buttons(player.pad.clone(), player.all_buttons()).with_mouse(player.mouse);
            assert_eq!(back, player);
        }
    }

    #[test]
    fn the_mouse_speed_is_kept_only_when_changed() {
        let player = Player::on(Pad::keyboard()).with_mouse(1000);
        assert_eq!(player.mouse, keys::MOUSE_RANGE.1);
        let text = serde_json::to_string(&Player::on(Pad::keyboard())).unwrap();
        assert!(!text.contains("\"mouse\""), "{text}");
        let back: Player = serde_json::from_str(&serde_json::to_string(&player).unwrap()).unwrap();
        assert_eq!(back, player);
    }

    #[test]
    fn a_layout_kept_before_pads_had_a_kind_still_loads() {
        let text = r#"{"every_game":[{"pad":{"device":"XInput Pad #1","name":"Controller 1","handler":"XInput"}}]}"#;
        let layouts: Layouts = serde_json::from_str(text).unwrap();
        assert_eq!(layouts.every_game[0].pad.family, "generic");
        assert!(layouts.every_game[0].buttons.is_empty());
        assert!(layouts.get("BCES01663").is_none());
    }
}
