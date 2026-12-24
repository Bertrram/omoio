use super::*;
use std::collections::VecDeque;

/// Two PCs and the line between them. What is said waits in it until it is
/// heard, or is lost when it is cut.
struct Two {
    tables: [Table; 2],
    line: [VecDeque<Bytes256>; 2],
    cut: bool,
    now: Instant,
}

const HOST: usize = 0;
const FRIEND: usize = 1;

impl Two {
    fn new() -> Two {
        Two { tables: [Table::new(Side::Host), Table::new(Side::Guest)], line: Default::default(), cut: false, now: Instant::now() }
    }

    /// Offered in Giants, and not answered.
    fn offered(format: Format) -> Two {
        let mut two = Two::new();
        two.press(HOST, Press::Start(format)).unwrap();
        two
    }

    fn rolled(format: Format) -> Two {
        let mut two = Two::offered(format);
        two.press(HOST, Press::Ban(3)).unwrap();
        two.press(FRIEND, Press::Ban(0)).unwrap();
        assert_eq!(two.sees(HOST).stage, Stage::Picking);
        two
    }

    fn fighting(format: Format) -> Two {
        let mut two = Two::rolled(format);
        for who in [FRIEND, HOST] {
            two.press(who, Press::Pick { card: 1, path: Path::Right }).unwrap();
        }
        two.lend();
        assert_eq!(two.sees(FRIEND).stage, Stage::Fighting);
        two
    }

    fn say(&mut self, who: usize, words: Vec<Bytes256>) {
        if !self.cut {
            self.line[who].extend(words);
        }
    }

    /// Everything said is heard, and what is said to that.
    fn hear(&mut self) {
        while let Some((who, word)) = [HOST, FRIEND].into_iter().find_map(|who| Some((who, self.line[who].pop_front()?))) {
            let answer = self.tables[1 - who].hear(&word.0);
            self.say(1 - who, answer);
        }
    }

    fn press(&mut self, who: usize, press: Press) -> Result<(), String> {
        let words = self.tables[who].press(Game::Giants, press)?;
        self.say(who, words);
        self.hear();
        Ok(())
    }

    fn lend(&mut self) {
        let (step, files) = self.tables[HOST].loans().expect("figures to put on");
        assert!(files.iter().all(|side| !side.is_empty()));
        let words = self.tables[HOST].placed(step).unwrap();
        self.say(HOST, words);
        self.hear();
    }

    fn sees(&self, who: usize) -> Shown {
        self.tables[who].shown(self.now).unwrap()
    }

    fn wait(&mut self, seconds: u64) {
        for _ in 0..seconds * 2 {
            self.now += Duration::from_millis(500);
            for who in [HOST, FRIEND] {
                let words = self.tables[who].look(self.now, !self.cut);
                self.say(who, words);
            }
            self.hear();
        }
    }

    /// The line is there again, as a new connection.
    fn mend(&mut self) {
        self.cut = false;
        self.line = Default::default();
        let words = self.tables[HOST].again();
        self.say(HOST, words);
        self.hear();
    }

    /// What isn't each PC's own is the same on both.
    fn agree(&self) {
        let shared = |who: usize| {
            let Shown { me: _, seconds_left: _, fighters: _, ..  } = self.sees(who);
            Shown { me: 0, seconds_left: None, fighters: [None, None], ..self.sees(who) }
        };
        assert_eq!(shared(HOST), shared(FRIEND));
    }
}

#[test]
fn a_duel_goes_from_the_offer_to_the_end_with_the_same_draw_on_both_pcs() {
    for format in [Format::TwoRandom, Format::OneOfThree] {
        let mut two = Two::offered(format);
        assert_eq!((two.sees(FRIEND).stage, two.sees(FRIEND).format), (Stage::Banning, format));
        two.press(FRIEND, Press::Ban(4)).unwrap();
        assert_eq!(two.sees(HOST).banned, [false, true]);
        assert_eq!(two.sees(HOST).bans, None, "what is banned shows with the roll");
        assert!(!two.tables[HOST].is_fought());
        two.press(HOST, Press::Ban(3)).unwrap();
        assert_eq!(two.sees(HOST).bans, Some([Some(Element::Fire), Some(Element::Water)]));
        two.agree();
        for won in 1..=2 {
            if two.sees(HOST).stage == Stage::Picking {
                two.press(HOST, Press::Pick { card: 0, path: Path::Left }).unwrap();
                assert_eq!(two.sees(FRIEND).fighters, [None, None], "hidden until both have picked");
                two.press(FRIEND, Press::Pick { card: 1, path: Path::Right }).unwrap();
            }
            assert!(two.tables[FRIEND].loans().is_none(), "only the host has the files");
            two.lend();
            assert!(two.tables[HOST].is_fighting());
            // The loser says so, and that is all.
            two.press(FRIEND, Press::Answer(Answer::Lost)).unwrap();
            assert_eq!(two.sees(HOST).played.len(), won);
        }
        for who in [HOST, FRIEND] {
            assert_eq!((two.sees(who).end, two.sees(who).who), (Some(End::Won), Some(HOST)));
        }
        two.agree();
        assert!(!two.tables[HOST].is_fought() && two.tables[HOST].loans().is_none());
    }
}

#[test]
fn a_rematch_begins_once_both_want_it_and_not_with_one_who_left() {
    let mut two = Two::fighting(Format::TwoRandom);
    two.press(FRIEND, Press::Answer(Answer::Lost)).unwrap();
    two.lend();
    two.press(FRIEND, Press::Answer(Answer::Lost)).unwrap();
    let first = two.sees(HOST).hands;
    two.press(FRIEND, Press::Rematch).unwrap();
    assert_eq!(two.sees(HOST).rematch, [false, true]);
    two.press(HOST, Press::Rematch).unwrap();
    two.agree();
    assert_eq!((two.sees(HOST).stage, two.sees(HOST).hands), (Stage::Banning, None));
    two.press(HOST, Press::Ban(3)).unwrap();
    two.press(FRIEND, Press::Ban(0)).unwrap();
    assert_ne!(two.sees(HOST).hands, first);

    let mut two = Two::fighting(Format::TwoRandom);
    two.press(HOST, Press::Answer(Answer::Lost)).unwrap();
    two.lend();
    two.press(HOST, Press::Answer(Answer::Lost)).unwrap();
    two.press(FRIEND, Press::Leave).unwrap();
    assert!(two.tables[FRIEND].shown(two.now).is_none());
    assert_eq!(two.sees(HOST).left, [false, true]);
    assert_eq!(two.sees(HOST).who, Some(FRIEND), "it stays won");
    assert!(two.press(HOST, Press::Rematch).is_err());
    two.press(HOST, Press::Start(Format::OneOfThree)).unwrap();
    assert_eq!(two.sees(FRIEND).format, Format::OneOfThree);
}

/// The line goes with every word on it, at each step of a duel in turn, and
/// again a step later.
#[test]
fn a_cut_anywhere_is_caught_up_with() {
    let presses = [
        (HOST, Press::Start(Format::OneOfThree)),
        (FRIEND, Press::Ban(1)),
        (HOST, Press::Ban(2)),
        (HOST, Press::Pick { card: 2, path: Path::Left }),
        (FRIEND, Press::Pick { card: 0, path: Path::Left }),
        (FRIEND, Press::Answer(Answer::Won)),
        (HOST, Press::Answer(Answer::Lost)),
        (HOST, Press::Pick { card: 0, path: Path::Left }),
        (FRIEND, Press::Pick { card: 0, path: Path::Left }),
        (HOST, Press::Answer(Answer::Lost)),
        (HOST, Press::Rematch),
        (FRIEND, Press::Rematch),
        (FRIEND, Press::Ban(5)),
    ];
    for cut in 0..presses.len() {
        let mut two = Two::new();
        for (at, &(who, press)) in presses.iter().enumerate() {
            two.cut = at == cut;
            two.press(who, press).unwrap();
            if at == cut {
                two.mend();
                two.agree();
            }
            if two.tables[HOST].loans().is_some() && !two.tables[HOST].is_fighting() {
                two.cut = at == cut;
                two.lend();
                if at == cut {
                    two.mend();
                }
            }
            two.agree();
        }
        assert_eq!((two.sees(HOST).stage, two.sees(HOST).banned), (Stage::Banning, [false, true]), "cut at {cut}");
    }
}

#[test]
fn nobody_waits_forever_and_nobody_is_taken_into_a_duel_by_saying_nothing() {
    let mut two = Two::offered(Format::TwoRandom);
    two.press(HOST, Press::Ban(1)).unwrap();
    two.wait(55);
    assert_eq!(two.sees(HOST).stage, Stage::Banning);
    two.wait(10);
    assert_eq!((two.sees(HOST).end, two.sees(HOST).who), (Some(End::Left), Some(FRIEND)));
    assert!(two.tables[FRIEND].shown(two.now).is_none());

    let mut two = Two::rolled(Format::OneOfThree);
    two.wait(100);
    assert_eq!(two.sees(HOST).stage, Stage::Picking, "with nobody waiting there is no hurry");
    two.press(FRIEND, Press::Pick { card: 2, path: Path::Left }).unwrap();
    two.wait(1);
    assert!(two.sees(HOST).seconds_left.is_some_and(|left| (18..=20).contains(&left)));
    assert_eq!(two.sees(FRIEND).seconds_left, None);
    // The clock stands still while the line is gone.
    two.cut = true;
    two.wait(50);
    two.mend();
    assert_eq!(two.sees(HOST).stage, Stage::Picking);
    two.wait(25);
    assert_eq!(two.sees(HOST).stage, Stage::Placing);
    assert_eq!(two.sees(HOST).fighters[HOST], two.sees(HOST).hands.map(|[host, _]| host[0].clone()));

    // The other PC keeps to no time at all.
    let mut one = Table::new(Side::Host);
    one.press(Game::Giants, Press::Start(Format::TwoRandom)).unwrap();
    one.press(Game::Giants, Press::Ban(0)).unwrap();
    let now = Instant::now();
    for second in 0..=95 {
        one.look(now + Duration::from_secs(second), true);
    }
    assert_eq!(one.shown(now).unwrap().end, Some(End::Lost));
}

/// The figures are on the portal for as long as `is_fighting`.
#[test]
fn a_fight_nobody_ends_is_over_for_both_after_a_while() {
    let mut two = Two::fighting(Format::TwoRandom);
    two.wait(14 * 60);
    assert!(two.tables[HOST].is_fighting());
    assert_eq!(two.sees(HOST).seconds_left, None, "nothing hurries a fight");
    two.wait(2 * 60);
    assert!(!two.tables[HOST].is_fighting() && !two.tables[HOST].is_fought());
    assert_eq!((two.sees(HOST).end, two.sees(FRIEND).end), (Some(End::Lost), Some(End::Lost)));
}

/// The figures stay on while the line is gone, so their time goes on too.
#[test]
fn a_line_that_comes_and_goes_gives_a_fight_no_more_time() {
    let mut two = Two::fighting(Format::TwoRandom);
    for _ in 0..14 {
        two.wait(50);
        two.cut = true;
        two.wait(10);
        two.mend();
    }
    assert!(two.tables[HOST].is_fighting());
    two.wait(30);
    two.cut = true;
    two.wait(40);
    assert!(!two.tables[HOST].is_fighting(), "also with nobody there");
    assert_eq!(two.sees(FRIEND).stage, Stage::Fighting);
    two.mend();
    assert_eq!((two.sees(HOST).end, two.sees(FRIEND).end), (Some(End::Lost), Some(End::Lost)));

    // Each fight has its own time.
    let mut two = Two::fighting(Format::TwoRandom);
    two.wait(10 * 60);
    two.press(FRIEND, Press::Answer(Answer::Lost)).unwrap();
    two.lend();
    two.wait(10 * 60);
    assert!(two.tables[HOST].is_fighting());
}

#[test]
fn a_host_who_has_no_duel_any_more_ends_the_friends() {
    let mut two = Two::rolled(Format::TwoRandom);
    two.cut = true;
    two.press(HOST, Press::Leave).unwrap();
    two.mend();
    assert_eq!(two.sees(FRIEND).end, Some(End::Lost));
}

#[test]
fn only_what_a_player_may_do_is_done() {
    let mut two = Two::new();
    for press in [Press::Ban(0), Press::Rematch, Press::Answer(Answer::Won), Press::Pick { card: 0, path: Path::Left }] {
        assert!(two.press(HOST, press).is_err());
    }
    assert!(two.press(FRIEND, Press::Start(Format::TwoRandom)).is_err(), "the host's game");
    assert!(two.tables[HOST].press(Game::TrapTeam, Press::Start(Format::TwoRandom)).is_err(), "it has no fights");
    two.press(HOST, Press::Start(Format::TwoRandom)).unwrap();
    assert!(two.press(HOST, Press::Start(Format::TwoRandom)).is_err());
    assert!(two.press(HOST, Press::Ban(9)).is_err());
    two.press(HOST, Press::Ban(0)).unwrap();
    assert!(two.press(HOST, Press::Ban(1)).is_err(), "once");
}

#[test]
fn every_word_is_read_as_it_was_written_and_nothing_else_is() {
    let (id, sum) = ([7; 16], [8; 32]);
    let moves = [
        Move::Commit(sum),
        Move::Reveal(Secret { ban: 8, number: sum }),
        Move::Pick { round: 3, card: 2, path: Path::Right },
        Move::Placed { round: 1, again: 4 },
        Move::Result { round: 2, again: 1, asked: 2, answer: Answer::Draw },
        Move::Rematch,
        Move::Leave,
    ];
    let mut words: Vec<Word> = moves.map(|step| Word::Made { id, at: 300, step }).to_vec();
    words.extend([Word::None { id }, Word::Have { id, moves: 9 }]);
    for game in [Game::Spyro, Game::Giants, Game::SwapForce, Game::SuperChargers, Game::Imaginators] {
        words.extend([Format::TwoRandom, Format::OneOfThree].map(|format| Word::Offer { id, game, format }));
    }
    for word in words {
        let mut bytes = word.write().0;
        assert_eq!(Word::read(&bytes), Some(word));
        bytes[255] = 1;
        assert_eq!(Word::read(&bytes), None, "something after it");
    }
    for kind in [0, 5, 255] {
        let mut bytes = [0; 256];
        bytes[0] = kind;
        assert_eq!(Word::read(&bytes), None);
    }
    // Another version of the rules, and a game without fights.
    let mut offer = Word::Offer { id, game: Game::Giants, format: Format::TwoRandom }.write().0;
    offer[19] = 3;
    assert_eq!(Word::read(&offer), None);
    offer[19] = 1;
    offer[17] += 1;
    assert_eq!(Word::read(&offer), None);
}

/// A friend's PC may send anything.
#[test]
fn no_word_of_another_pc_brings_this_one_down() {
    let mut stream = crate::core::duel_draw::Stream(5);
    for _ in 0..300 {
        let mut two = Two::rolled(Format::OneOfThree);
        let id = *two.tables[HOST].duel.as_ref().unwrap().id();
        for _ in 0..40 {
            let mut bytes = [0u8; 256];
            bytes[0] = 1 + stream.below(4) as u8;
            bytes[1..17].copy_from_slice(&id);
            for at in 17..24 {
                bytes[at] = stream.below(6) as u8;
            }
            two.tables[HOST].hear(&bytes);
            two.tables[HOST].shown(two.now);
        }
    }
}

/// The page reads and writes these (src/coop/types.ts).
#[test]
fn the_page_speaks_the_same() {
    for (json, press) in [
        (r#"{"start":"one-of-three"}"#, Press::Start(Format::OneOfThree)),
        (r#"{"ban":3}"#, Press::Ban(3)),
        (r#"{"pick":{"card":1,"path":"right"}}"#, Press::Pick { card: 1, path: Path::Right }),
        (r#"{"answer":"lost"}"#, Press::Answer(Answer::Lost)),
        (r#""rematch""#, Press::Rematch),
        (r#""leave""#, Press::Leave),
    ] {
        assert_eq!(serde_json::from_str::<Press>(json).unwrap(), press);
    }
    let two = Two::offered(Format::TwoRandom);
    assert_eq!(
        serde_json::to_string(&two.sees(FRIEND)).unwrap(),
        r#"{"game":"giants","format":"two-random","me":1,"stage":"banning","end":null,"who":null,"round":1,"asked":0,"startedOver":false,"banned":[false,false],"bans":null,"hands":null,"vehicle":null,"picked":[false,false],"fighters":[null,null],"answers":[null,null],"played":[],"rematch":[false,false],"left":[false,false],"secondsLeft":null}"#
    );
}
