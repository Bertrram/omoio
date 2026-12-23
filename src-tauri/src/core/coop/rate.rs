//! How much picture the line can carry, from what the friend's side reports
//! ten times a second.

use super::code::Place;
use std::collections::VecDeque;

/// The least that is sent, in kbit/s with everything in it.
const LOWEST: f32 = 2_000.0;

/// The game's sound and what each of its packets travels in.
const SOUND: f32 = 170.0;

/// How many reports a second is.
const SECOND: usize = 10;

/// The share of lost packets, mended or not, that means more is sent than
/// the line carries. Below it loss is taken for the line's own.
const TOO_LOST: f32 = 0.05;

/// How much longer than at its best the trip may take before packets are
/// taken to be waiting in a queue, in microseconds.
const QUEUED: i64 = 40_000;

/// How much longer than at its best the trip may be for the queue to count
/// as empty.
const DRAINED: i64 = 15_000;

/// The shortest time between two cuts, in milliseconds: a cut shows only in
/// the reports after next.
const CUT_EVERY: u64 = 500;

/// How long after a cut the reports still count what was lost before it, in
/// milliseconds: two reports and a trip there and back (`Mender::count`).
const COUNTS_LATE: u64 = 300;

/// How long after a cut the next report comes at the latest, in
/// milliseconds.
const GONE_AT_ONCE: u64 = 150;

/// How long the line has to do well before more is sent, in milliseconds.
const CLEAN: u64 = 3_000;

/// How long a queue may take to empty once less is sent, in milliseconds. A
/// trip that is still long then is long for another reason.
const DRAINS_IN: u64 = 2_500;

/// How the line did since the last report.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The share of packets that never came and couldn't be mended, 0 to 1.
    pub lost: f32,
    /// The share that never came and could.
    pub mended: f32,
    /// How much longer packets took than at the last report, in microseconds.
    pub delay_up_us: i32,
}

/// What to send now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    pub video_kbps: u32,
    /// How many packets one repair packet covers (`repair::Guard::frame`).
    pub k: usize,
    /// 720, or 540 on a slow line.
    pub height: u16,
}

/// How much is sent, by what the line does with it. Less at once when it is
/// too much, a little more each few seconds when it isn't.
pub struct Rate {
    /// Everything that is sent, repair and sound with it, in kbit/s.
    total: f32,
    most: f32,
    /// How much longer the trip is than at the first report, in microseconds.
    delay: i64,
    /// The shortest it has been lately.
    low: i64,
    /// How many reports running it has been `QUEUED` longer, with one that is
    /// twice that as two.
    queued: u32,
    /// The share lost in each report of the last second.
    losses: VecDeque<f32>,
    /// The share lost over some seconds, which picks how much repair to send.
    loss: f32,
    cut_at: Option<u64>,
    clean_since: Option<u64>,
    /// What the line seems to carry and since when it is waited for the
    /// queue to empty before that much is sent.
    after: Option<(f32, u64)>,
    /// What was sent before a cut that one report alone brought on.
    before: Option<f32>,
    small: bool,
}

impl Rate {
    pub fn new(place: Place) -> Self {
        let (total, most) = match place {
            Place::Home => (12_000.0, 20_000.0),
            Place::Elsewhere => (6_000.0, 12_000.0),
        };
        Rate {
            total,
            most,
            delay: 0,
            low: 0,
            queued: 0,
            losses: VecDeque::new(),
            loss: 0.0,
            cut_at: None,
            clean_since: None,
            after: None,
            before: None,
            small: false,
        }
    }

    /// Everything that may be sent, in kbit/s, which the path spreads a
    /// frame's packets by.
    pub fn total_kbps(&self) -> u32 {
        self.total.round() as u32
    }

    /// What to send now.
    pub fn setting(&self) -> Setting {
        let k = if self.loss > 0.02 {
            3
        } else if self.loss >= 0.005 {
            5
        } else {
            10
        };
        // A frame of few packets has a repair packet all the same, so the
        // share repair takes grows as the frames get smaller.
        let rest = self.total - SOUND;
        let packets = (rest * 1000.0 / 8.0 / 60.0 / 1200.0).ceil().max(1.0);
        let repair = (packets / k as f32).ceil();
        // The headers take about a twentieth of each packet.
        let video_kbps = (rest * packets / (packets + repair) * 0.95) as u32;
        Setting { video_kbps, k, height: if self.small { 540 } else { 720 } }
    }

    /// What to send after hearing `line` at `at_ms`, by any clock that only
    /// goes forward.
    pub fn hear(&mut self, line: Line, at_ms: u64) -> Setting {
        let share = |share: f32| if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 };
        let lost = (share(line.lost) + share(line.mended)).min(1.0);
        self.loss += (lost - self.loss) * 0.1;
        let since_cut = self.cut_at.map(|cut| at_ms.saturating_sub(cut));
        // What was lost before a cut is still being counted for a while after
        // it, and must not bring on the next.
        self.losses.push_back(if since_cut.is_some_and(|since| since <= COUNTS_LATE) { 0.0 } else { lost });
        if self.losses.len() > SECOND {
            self.losses.pop_front();
        }
        self.delay = self.delay.saturating_add(i64::from(line.delay_up_us));
        // The two clocks drift, and a route can get longer for good.
        self.low = self.low.saturating_add(200).min(self.delay);
        let up = self.delay.saturating_sub(self.low);
        // Twice as long at once needs no second report: a queue that fills
        // this fast has filled by then.
        let bad = if up >= 2 * QUEUED { 2 } else { 1 };
        let at_once = self.queued == 0 && bad == 2;
        self.queued = if up >= QUEUED { self.queued.saturating_add(bad) } else { 0 };
        // Always over a whole second, so the first bad report has to be very
        // bad to count alone.
        let lately = self.losses.iter().sum::<f32>() / SECOND as f32;

        let rested = since_cut.is_none_or(|since| since >= CUT_EVERY);
        // While a queue empties the trip stays long for a while, and that is
        // no reason to send less still unless it gets longer.
        let fills = self.queued >= 2 && (self.after.is_none() || line.delay_up_us > 5_000);
        if rested && (fills || lately > TOO_LOST) {
            let before = self.total;
            self.cut(lost, line.delay_up_us, at_ms);
            self.before = (at_once && self.after.is_some()).then_some(before);
        } else if let Some((carries, since)) = self.after {
            if up < DRAINED {
                // A queue that made the trip that much longer takes more than
                // one report to empty, however little is sent. So there was
                // none: a PC or a Wi-Fi card stood still for a moment.
                let nothing = self.before.filter(|_| since_cut.is_some_and(|since| since <= GONE_AT_ONCE));
                self.settle(nothing.unwrap_or(carries), at_ms);
            } else if at_ms.saturating_sub(since) >= DRAINS_IN {
                self.low = self.delay;
                self.settle(carries, at_ms);
            }
        } else if up >= QUEUED / 2 || lately > 0.02 {
            self.clean_since = Some(at_ms);
        } else if at_ms.saturating_sub(*self.clean_since.get_or_insert(at_ms)) >= CLEAN {
            self.total = (self.total * 1.05).min(self.most);
            self.clean_since = Some(at_ms);
        }
        // Two different numbers, so the picture doesn't change size back and
        // forth around one.
        self.small = self.total < if self.small { 4_800.0 } else { 4_000.0 };
        self.setting()
    }

    /// Sends less: a fifth at least, and as much as the reports say it is too
    /// much by. Packets that take 100 ms longer after each 100 ms are sent
    /// twice as fast as the line carries them.
    fn cut(&mut self, lost: f32, delay_up_us: i32, at_ms: u64) {
        let growth = delay_up_us.max(0) as f32 / (1_000_000.0 / SECOND as f32);
        // While a queue empties, less is sent than the line carries, and that
        // says nothing about how much it carries.
        let sent = self.after.map_or(self.total, |(carries, _)| carries);
        let carries = (sent * 0.8).min(sent / (1.0 + growth) * (1.0 - lost) * 0.9).max(LOWEST);
        if self.queued > 0 {
            let since = self.after.map_or(at_ms, |(_, since)| since);
            self.after = Some((carries, since));
            self.total = (carries * 0.5).max(LOWEST);
        } else {
            self.after = None;
            self.total = carries;
        }
        self.losses.clear();
        self.cut_at = Some(at_ms);
        self.clean_since = Some(at_ms);
    }

    fn settle(&mut self, carries: f32, at_ms: u64) {
        self.total = carries.clamp(LOWEST, self.most);
        (self.after, self.before) = (None, None);
        self.queued = 0;
        self.clean_since = Some(at_ms);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const FINE: Line = Line { lost: 0.0, mended: 0.0, delay_up_us: 0 };

    #[test]
    fn it_starts_where_the_plan_says_and_stays_within_it() {
        for (place, start, most) in [(Place::Elsewhere, 6_000, 12_000), (Place::Home, 12_000, 20_000)] {
            let mut rate = Rate::new(place);
            assert_eq!(rate.total_kbps(), start);
            for turn in 0..6_000 {
                rate.hear(FINE, turn * 100);
            }
            assert_eq!(rate.total_kbps(), most);
            for turn in 6_000..6_600 {
                rate.hear(Line { lost: 1.0, ..FINE }, turn * 100);
            }
            assert_eq!(rate.total_kbps(), 2_000);
            assert_eq!(rate.setting().height, 540);
        }
    }

    #[test]
    fn it_sends_a_little_more_after_three_clean_seconds() {
        let mut rate = Rate::new(Place::Elsewhere);
        for turn in 0..30 {
            assert_eq!((rate.hear(FINE, turn * 100), rate.total_kbps()).1, 6_000, "turn {turn}");
        }
        rate.hear(FINE, 3_000);
        assert_eq!(rate.total_kbps(), 6_300);
    }

    #[test]
    fn loss_picks_how_much_repair_goes_with_the_picture() {
        for (loss, k) in [(0.0, 10), (0.01, 5), (0.03, 3)] {
            let mut rate = Rate::new(Place::Elsewhere);
            let setting = (0..60).map(|turn| rate.hear(Line { mended: loss, ..FINE }, turn * 100)).last().unwrap();
            assert_eq!(setting.k, k, "{loss}");
            assert!(rate.total_kbps() >= 6_000, "{loss} is not too much");
            let all = setting.video_kbps as f32 * (1.0 + 1.0 / k as f32) + SOUND;
            assert!(all <= rate.total_kbps() as f32, "{all} of {}", rate.total_kbps());
        }
    }

    #[test]
    fn a_route_that_is_longer_for_good_is_got_used_to() {
        let mut rate = Rate::new(Place::Elsewhere);
        rate.hear(FINE, 0);
        rate.hear(Line { delay_up_us: 80_000, ..FINE }, 100);
        let lowest = (2..100).map(|turn| (rate.hear(FINE, turn * 100), rate.total_kbps()).1).min().unwrap();
        assert!(lowest >= 2_000);
        assert!(rate.total_kbps() >= 2_500, "{}", rate.total_kbps());
        for turn in 100..700 {
            rate.hear(FINE, turn * 100);
        }
        assert!(rate.total_kbps() > 6_000, "{}", rate.total_kbps());
    }

    #[test]
    fn a_moment_when_everything_stood_still_costs_nothing() {
        let mut rate = Rate::new(Place::Elsewhere);
        for turn in 0..30 {
            rate.hear(FINE, turn * 100);
        }
        rate.hear(Line { delay_up_us: 170_000, ..FINE }, 3_000);
        assert!(rate.total_kbps() < 6_000, "it might be a queue");
        rate.hear(Line { delay_up_us: -170_000, ..FINE }, 3_100);
        assert_eq!(rate.total_kbps(), 6_000);
    }

    /// A line with a queue in front of it, in steps of a tenth of a second.
    #[test]
    fn a_line_that_gets_narrower_is_found_and_its_queue_emptied() {
        for buffer_ms in [100.0, 300.0, 1_000.0] {
            let mut rate = Rate::new(Place::Elsewhere);
            for turn in 0..600 {
                rate.hear(FINE, turn * 100);
            }
            assert_eq!(rate.total_kbps(), 12_000);
            let carries = 4_000.0;
            let (mut queue, mut before, mut good) = (0.0f32, 0.0f32, 0);
            for turn in 0..300 {
                let sent = rate.total_kbps() as f32 / 10.0;
                queue += sent - carries / 10.0;
                let lost = (queue - carries * buffer_ms / 1_000.0).max(0.0);
                queue = (queue - lost).max(0.0);
                let delay = queue / carries * 1_000_000.0;
                rate.hear(Line { lost: lost / sent, mended: 0.0, delay_up_us: (delay - before) as i32 }, 60_000 + turn * 100);
                before = delay;
                assert!(turn < 20 || delay < 100_000.0, "{delay} us of queue at {turn} with a buffer of {buffer_ms} ms");
                good += i32::from((3_000..=4_600).contains(&rate.total_kbps()));
            }
            assert!(rate.total_kbps() >= 3_000, "{} kbit/s with a buffer of {buffer_ms} ms", rate.total_kbps());
            assert!(good > 200, "near what the line carries {good} times of 300 with a buffer of {buffer_ms} ms");
        }
    }

    #[test]
    fn no_report_makes_it_send_too_much_or_nothing() {
        let mut random = super::super::Chance(11);
        let mut rate = Rate::new(Place::Elsewhere);
        for turn in 0..200_000u64 {
            let odd = [0.0, 1.0, -1.0, f32::NAN, f32::INFINITY, 0.03][(random.next() % 6) as usize];
            let delay = [i32::MAX, i32::MIN, 0, 50_000, -50_000][(random.next() % 5) as usize];
            let setting = rate.hear(Line { lost: odd, mended: odd, delay_up_us: delay }, turn * (random.next() % 200));
            assert!((2_000..=12_000).contains(&rate.total_kbps()), "{}", rate.total_kbps());
            assert!((1_000..12_000).contains(&setting.video_kbps) && [3, 5, 10].contains(&setting.k));
        }
    }
}
