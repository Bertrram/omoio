//! Whether Trap Team is asking for a Skylander on the portal right now.
//!
//! The game draws "Player one, place a Skylander on the Traptanium Portal" as
//! models of its own, and those only then. Omoio's Cemu looks for the ones on
//! a list Omoio hands it (`DrawWatch`, branch omoio-waiting), each known by how
//! many indices it has and a fingerprint of them, so nothing of the game is in
//! here. It answers over the portal server's connection:
//!
//! - `watch`: "ok off" while it has no list, "ok none" while none of the
//!   models is drawn, or the numbers of those that are, "ok 1 3". A Cemu
//!   without this has no such command.
//! - `watch <number>:<indices>:<fingerprint>,...`: look for these, until the
//!   game ends.
//!
//! Read in the European disc in its ten languages, 2 January 2027. None of
//! them was drawn on the title, while loading, in play or on the pause screen.
//! Only English was seen with player 2 in the game.

use crate::backends::portal_ipc::{Failed, Server};
use crate::backends::Asking;

/// The words that name player 1, the same for player 2, and words that name
/// no player or were only seen with player 1 in the game.
const ONE: u32 = 1;
const TWO: u32 = 2;
const EITHER: u32 = 3;

/// A model's number, how many indices it has and their fingerprint. Each line
/// of the message is a model of its faces and one of its sides. One of the
/// two is enough, and both are here as either may be left out on a low
/// setting.
type Model = (u32, u32, u64);

const TRAP_TEAM: [Model; 27] = [
    // English.
    (ONE, 5436, 0xc186_24c7_f0fa_27ac),
    (ONE, 3696, 0xe5a1_d3b0_2816_b8f0),
    (TWO, 5427, 0xa6ca_fc92_7070_f58d),
    (TWO, 3690, 0xc27e_9935_70ce_b127),
    // "Traptanium Portal", in Dutch too, and the second in German.
    (EITHER, 2814, 0x3729_76b1_4b95_d10e),
    (EITHER, 1908, 0x80fd_8b9f_6943_d7cb),
    // French.
    (ONE, 4380, 0x8984_a703_6e2c_49c4),
    (EITHER, 3216, 0x2307_b1c7_561f_974d),
    (EITHER, 2184, 0x8db5_4fb7_660a_3357),
    // Italian.
    (EITHER, 3216, 0x281a_50d7_b41d_d473),
    (EITHER, 2184, 0x55ce_e814_f33b_d3dc),
    // German.
    (EITHER, 2844, 0xcb07_9adf_5ea1_e7be),
    // Spanish.
    (ONE, 4338, 0xae23_edfb_c616_a572),
    (EITHER, 3186, 0xa0f4_ae53_52d3_eb55),
    (EITHER, 2160, 0x787a_e3f0_7891_f884),
    // Norwegian.
    (EITHER, 2943, 0xdf3c_8d9f_76f3_4eac),
    (EITHER, 2010, 0xec55_0bcc_9e9a_cb23),
    // Danish.
    (ONE, 5634, 0x1905_67cf_f966_e4a5),
    (ONE, 3828, 0xd559_b6b5_c166_9492),
    (EITHER, 2943, 0x43ca_0e91_195e_2cbc),
    (EITHER, 2010, 0x24fe_375e_a2e8_106f),
    // Swedish.
    (EITHER, 3000, 0xeaa4_b4c7_05da_828d),
    (EITHER, 2040, 0x94b3_a61e_f417_a1ba),
    // Finnish.
    (ONE, 3603, 0x30c2_56eb_f552_492c),
    (ONE, 2454, 0x408a_95a2_606d_634f),
    (EITHER, 3042, 0x14ab_1c41_e4e0_75e2),
    (EITHER, 2076, 0x3873_e6f4_839e_14b8),
];

fn list() -> String {
    let models: Vec<String> =
        TRAP_TEAM.iter().map(|(number, indices, fingerprint)| format!("{number}:{indices}:{fingerprint:016x}")).collect();
    models.join(",")
}

/// `None` for a game Omoio has no list of, and for a Cemu that can't look.
pub fn asking(pid: u32, title: &str) -> Option<Asking> {
    use crate::core::figures::{game_from_title, Game};
    if game_from_title(title) != Some(Game::TrapTeam) {
        return None;
    }
    match super::portal::answered_late(pid) {
        Some(server) => ask(&server),
        None => Some(Asking::NotYet),
    }
}

fn ask(server: &Server) -> Option<Asking> {
    let answer = match server.ask("watch") {
        Ok(lines) => lines.last().cloned().unwrap_or_default(),
        Err(Failed::Refused(_)) => return None,
        // Its server takes one connection at a time, so this is asked again.
        Err(_) => return Some(Asking::Nobody),
    };
    if answer == "ok off" {
        return match server.ask(&format!("watch {}", list())) {
            Err(Failed::Refused(_)) => None,
            _ => Some(Asking::Nobody),
        };
    }
    let drawn: Vec<u32> = answer.split(' ').filter_map(|number| number.parse().ok()).collect();
    Some(if drawn.contains(&TWO) {
        Asking::Player(2)
    } else if drawn.is_empty() {
        Asking::Nobody
    } else {
        Asking::Player(1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// A Cemu that gives `answers` in turn, and what it was asked.
    fn cemu(answers: &'static [&'static str]) -> (Server, std::thread::JoinHandle<Vec<String>>) {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let server = Server::new(listener.local_addr().unwrap().port(), 16);
        let asked = std::thread::spawn(move || {
            let answer = |answer: &&str| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(stream.try_clone().unwrap()).read_line(&mut line).unwrap();
                stream.write_all(format!("{answer}\n").as_bytes()).unwrap();
                line.trim_end().to_string()
            };
            answers.iter().map(answer).collect()
        });
        (server, asked)
    }

    #[test]
    fn cemu_gets_the_list_once_and_then_says_who_is_asked() {
        let (server, asked) = cemu(&["ok off", "ok", "ok none", "ok 1 3", "ok 2 3", "ok 3"]);
        let heard: Vec<_> = (0..5).map(|_| ask(&server).unwrap()).collect();
        assert_eq!(heard, [Asking::Nobody, Asking::Nobody, Asking::Player(1), Asking::Player(2), Asking::Player(1)]);
        let asked = asked.join().unwrap();
        assert!(asked[1].starts_with("watch 1:5436:c18624c7f0fa27ac,1:3696:"), "{}", asked[1]);
        assert!(asked.iter().enumerate().all(|(at, line)| at == 1 || line == "watch"), "{asked:?}");
    }

    #[test]
    fn a_cemu_that_cant_look_is_left_alone() {
        let (server, asked) = cemu(&["error unknown command"]);
        assert_eq!(ask(&server), None);
        assert_eq!(asked.join().unwrap(), ["watch"]);
        assert_eq!(asking(0, "Skylanders SWAP Force"), None);
    }

    /// Cemu reads no longer line (`MAX_COMMAND_SIZE`, SkylanderPortalIPC.cpp),
    /// and looks for no model with more indices (`MAX_INDEX_COUNT`, DrawWatch.h).
    #[test]
    fn cemu_can_take_the_list() {
        assert!(format!("watch {}", list()).len() < 4096);
        assert!(TRAP_TEAM.iter().all(|(_, indices, _)| (1..=0xffff).contains(indices)));
        let each: std::collections::BTreeSet<u64> = TRAP_TEAM.iter().map(|model| model.2).collect();
        assert_eq!(each.len(), TRAP_TEAM.len());
    }
}
