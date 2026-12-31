//! How much picture the line can carry, from what the friend's side reports
//! ten times a second.

use super::code::Place;
use std::collections::VecDeque;

/// The least that is sent, in kbit/s with everything in it.
const LOWEST: f32 = 1_000.0;

/// The least when packets get lost and none wait in a queue. Wi-Fi loses some
/// however little is sent, and less would only make the picture worse. When
/// more than `NARROW` is lost for a second or so, the line is taken to be
/// narrower than this.
const LEAST_AT_A_LOSS: f32 = 2_000.0;
const NARROW: f32 = 0.15;

/// The least while a queue empties, which on a line that carries little takes
/// seconds otherwise.
const LEAST_TO_EMPTY: f32 = 500.0;

/// Pictures a second, and how many go when the line or the friend's PC can't
/// follow. Each then has twice the room, so a line that carries less than
/// 540p takes at 60 has a picture that can still be read.
const PICTURES: u32 = 60;
const FEWER: u32 = 30;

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

/// The share of what came while there was a queue that is sent once it has
/// emptied, so the next one is a while away.
const ROOM: f32 = 0.92;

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
    /// How fast they came since then, in kbit/s. While packets wait in a queue
    /// this is what the line carries, however much or little is sent.
    pub kbps: u32,
}

/// What to send now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    pub video_kbps: u32,
    /// How many packets one repair packet covers (`repair::Guard::frame`).
    pub k: usize,
    /// 720, or 540 on a slow line.
    pub height: u16,
    /// `PICTURES`, or `FEWER`.
    pub fps: u32,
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
    /// What was lost before more was sent on a line that takes only `FEWER`
    /// pictures, and when that was.
    raised: Option<(f32, u64)>,
    /// Until when no more is tried, once more only got lost.
    hold: u64,
    small: bool,
    /// The line takes only `FEWER` pictures, or the friend's PC does.
    few: bool,
    friend_few: bool,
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
            raised: None,
            hold: 0,
            small: false,
            few: false,
            friend_few: false,
        }
    }

    /// Everything that may be sent, in kbit/s, which the path spreads a
    /// frame's packets by.
    pub fn total_kbps(&self) -> u32 {
        self.total.round() as u32
    }

    /// Hears how many pictures a second the friend's PC can show.
    pub fn friend_takes(&mut self, fps: u32) {
        self.friend_few = fps < PICTURES;
    }

    /// What to send now.
    pub fn setting(&self) -> Setting {
        let fps = if self.few || self.friend_few { FEWER } else { PICTURES };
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
        let packets = (rest * 1000.0 / 8.0 / fps as f32 / 1200.0).ceil().max(1.0);
        let repair = (packets / k as f32).ceil();
        // The headers take about a twentieth of each packet.
        let video_kbps = (rest * packets / (packets + repair) * 0.95) as u32;
        Setting { video_kbps, k, height: if self.small { 540 } else { 720 }, fps }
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

        // Once less is sent than every picture takes, loss that isn't heavy is
        // the line's own. It must not keep the picture down there for good.
        let own = self.few && self.loss <= NARROW;
        // Loss that came with sending more isn't the line's own: it carries no
        // more than before, and has no queue to show it by.
        if let Some((was, at)) = self.raised {
            if own && lately > was + 0.04 && at_ms.saturating_sub(at) >= 1_300 {
                self.total /= 1.1;
                self.raised = None;
                self.hold = at_ms.saturating_add(20_000);
                self.clean_since = Some(at_ms);
                self.losses.clear();
                return self.setting();
            }
        }

        let rested = since_cut.is_none_or(|since| since >= CUT_EVERY);
        // While a queue empties the trip stays long for a while, and that is
        // no reason to send less still unless it gets longer.
        let fills = self.queued >= 2 && (self.after.is_none() || line.delay_up_us > 5_000);
        if rested && (fills || (lately > TOO_LOST && !own)) {
            let before = self.total;
            self.cut(lost, line, at_ms);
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
        } else if up >= QUEUED / 2 || (lately > 0.02 && !own) {
            self.clean_since = Some(at_ms);
        } else if self.few && at_ms < self.hold {
            self.clean_since = Some(at_ms);
        } else if at_ms.saturating_sub(*self.clean_since.get_or_insert(at_ms)) >= CLEAN {
            // A few seconds of loss take it all the way down on a line that
            // carries far more, so the first part of the way up is quicker.
            self.raised = self.few.then_some((lately, at_ms));
            self.total = (self.total * if self.few { 1.1 } else { 1.05 }).min(self.most);
            self.clean_since = Some(at_ms);
        }
        // By what the line carries. Less than that is sent while a queue
        // empties, for so short a while that another size and the whole
        // picture it begins with would cost more than it saves. Two different
        // numbers, so the size doesn't go back and forth around one.
        let carries = self.after.map_or(self.total, |(carries, _)| carries);
        self.small = carries < if self.small { 3_600.0 } else { 3_000.0 };
        self.few = carries < if self.few { 2_400.0 } else { 2_000.0 };
        self.setting()
    }

    /// Sends less: a fifth at least, and as much as the reports say it is too
    /// much by. Packets that take 100 ms longer after each 100 ms are sent
    /// twice as fast as the line carries them.
    ///
    /// That is only so when what is sent comes evenly. A whole picture makes a
    /// queue on a line that carries the rest with ease, so with a queue it is
    /// never less than what came through.
    fn cut(&mut self, lost: f32, line: Line, at_ms: u64) {
        let growth = line.delay_up_us.max(0) as f32 / (1_000_000.0 / SECOND as f32);
        // While a queue empties, less is sent than the line carries, and that
        // says nothing about how much it carries.
        let sent = self.after.map_or(self.total, |(carries, _)| carries);
        let carries = (sent * 0.8).min(sent / (1.0 + growth) * (1.0 - lost) * 0.9).max(LOWEST);
        if self.queued > 0 {
            let carries = carries.max((line.kbps as f32 * ROOM).min(sent));
            let since = self.after.map_or(at_ms, |(_, since)| since);
            self.after = Some((carries, since));
            self.total = (carries * 0.5).max(LEAST_TO_EMPTY);
        } else {
            self.after = None;
            self.total = if self.loss > NARROW { carries } else { carries.max(LEAST_AT_A_LOSS.min(sent)) };
        }
        self.losses.clear();
        self.raised = None;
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

    const FINE: Line = Line { lost: 0.0, mended: 0.0, delay_up_us: 0, kbps: 0 };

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
            assert_eq!(rate.total_kbps(), 1_000);
            assert_eq!((rate.setting().height, rate.setting().fps), (540, 30));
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
        assert!(lowest >= 1_000);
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
                let kbps = (carries / 10.0).min(sent + before / 1_000_000.0 * carries) * 10.0;
                rate.hear(Line { lost: lost / sent, mended: 0.0, delay_up_us: (delay - before) as i32, kbps: kbps as u32 }, 60_000 + turn * 100);
                before = delay;
                assert!(turn < 20 || delay < 100_000.0, "{delay} us of queue at {turn} with a buffer of {buffer_ms} ms");
                good += i32::from((3_000..=4_600).contains(&rate.total_kbps()));
            }
            assert!(rate.total_kbps() >= 3_000, "{} kbit/s with a buffer of {buffer_ms} ms", rate.total_kbps());
            assert!(good > 200, "near what the line carries {good} times of 300 with a buffer of {buffer_ms} ms");
        }
    }

    /// Two minutes of play on a line that carries `carries` kbit/s and loses
    /// nothing, packet by packet. A whole picture comes at first, with each
    /// change of size and every `whole_every` seconds. Gives the share of the
    /// time in 540p after the first ten seconds, how often the size or the
    /// number of pictures changed, the mean rate and the share of the time with
    /// a trip more than 100 ms longer than the line's own.
    fn played(carries: f64, whole_every: f64, seed: u64) -> (f64, u32, f64, f64) {
        let mut chance = super::super::Chance(seed * 7_919 + 1);
        let mut roll = move || (chance.next() % 1_000) as f64 / 1_000.0;
        let mut rate = Rate::new(Place::Elsewhere);
        let mut set = rate.setting();
        // When the line is through with what it has, and what comes when.
        let (mut through, mut coming) = (0.0f64, std::collections::VecDeque::<(f64, f64, Option<f64>)>::new());
        let mut paced = std::collections::VecDeque::new();
        let (mut free_at, mut frame_at, mut sound_at, mut ask_at, mut report_at) = (0.0f64, 0.0, 0.0, 0.0, 100.0);
        let (mut came, mut trip, mut before) = (0.0, None::<f64>, None::<f64>);
        let (mut whole, mut whole_at, mut height, mut on_the_way) = (true, 0.0, (set.height, set.fps), None);
        let (mut small, mut changes, mut total, mut turns, mut late) = (0u32, 0, 0.0, 0u32, 0u32);
        for turn in 0..240_000u32 {
            let now = f64::from(turn) / 2.0;
            let mut send = |bytes: f64, asks: bool| {
                through = through.max(now) + (bytes + 28.0) * 8.0 / carries;
                coming.push_back((through + 20.0 + roll(), bytes, asks.then_some(now)));
            };
            if now >= sound_at {
                sound_at += 10.0;
                send(200.0, false);
            }
            if now >= ask_at {
                ask_at += 20.0;
                send(44.0, true);
            }
            while free_at <= now && !paced.is_empty() {
                let bytes: f64 = paced.pop_front().unwrap();
                free_at = free_at.max(now - 1.0) + bytes * 8.0 / (f64::from(rate.total_kbps()) * 4.0);
                send(bytes, false);
            }
            if now >= frame_at {
                frame_at += 1_000.0 / f64::from(set.fps);
                if (set.height, set.fps) != height {
                    (height, whole, changes) = ((set.height, set.fps), true, changes + 1);
                }
                if whole || now - whole_at > whole_every * 1_000.0 {
                    (whole, whole_at) = (true, now);
                }
                let bytes = match (whole, height.0) {
                    (true, 720) => 40_000.0 + 10_000.0 * roll(),
                    (true, _) => 25_000.0 + 8_000.0 * roll(),
                    _ => f64::from(set.video_kbps) * 1_000.0 / 8.0 / f64::from(set.fps) * (0.6 + 0.8 * roll()),
                };
                whole = false;
                let packets = (bytes / 1_150.0).ceil() as usize;
                paced.extend(std::iter::repeat_n(bytes / packets as f64 + 50.0, packets));
                paced.extend(std::iter::repeat_n(1_200.0, packets.div_ceil(set.k)));
            }
            while coming.front().is_some_and(|(at, ..)| *at <= now) {
                let (at, bytes, asked) = coming.pop_front().unwrap();
                came += bytes;
                if let Some(asked) = asked {
                    trip = Some(trip.map_or(at - asked, |least| least.min(at - asked)));
                }
            }
            if now >= report_at {
                report_at += 100.0;
                let up = trip.zip(before).map_or(0.0, |(trip, before)| trip - before);
                before = trip.take().or(before);
                on_the_way = Some((now + 20.0, Line { delay_up_us: (up * 1_000.0) as i32, kbps: (came * 8.0 / 100.0) as u32, ..FINE }));
                came = 0.0;
            }
            if let Some((_, line)) = on_the_way.take_if(|(at, _)| *at <= now) {
                set = rate.hear(line, now as u64);
            }
            if now > 10_000.0 {
                small += u32::from(set.height == 540);
                total += f64::from(rate.total_kbps());
                late += u32::from(through > now + 100.0);
                turns += 1;
            }
        }
        (f64::from(small) / f64::from(turns), changes, total / f64::from(turns), f64::from(late) / f64::from(turns))
    }

    /// A whole picture makes a queue on any line, and that isn't a line that
    /// got narrower.
    #[test]
    fn a_steady_line_keeps_its_rate_and_its_picture_size() {
        for carries in [4_000.0, 5_000.0, 6_000.0, 7_000.0, 8_000.0, 10_000.0, 14_000.0] {
            for (whole_every, seed) in [(1e9, 1), (1e9, 2), (5.0, 3)] {
                let (small, changes, mean, _) = played(carries, whole_every, seed);
                assert!(small < 0.02 && changes <= 2, "{carries}: {small} of it in 540p, {changes} changes");
                assert!(mean > carries.min(12_000.0) * 0.8, "{carries}: {mean} kbit/s");
                assert!(mean < carries, "{carries}: {mean} kbit/s");
            }
        }
        // One that can't carry 720p has the smaller picture and stays there.
        let (small, changes, mean, _) = played(2_800.0, 1e9, 1);
        assert!(small > 0.98 && changes <= 2 && mean > 2_100.0, "{small} of it in 540p, {changes} changes, {mean} kbit/s");
    }

    #[test]
    fn a_line_that_carries_little_isnt_sent_more_than_it_takes() {
        for carries in [1_300.0, 1_500.0, 1_800.0, 2_300.0] {
            let (_, changes, mean, late) = played(carries, 1e9, 1);
            assert!(late < 0.1, "{carries}: 100 ms late {late} of the time");
            assert!(changes <= 2 && mean > carries * 0.8 && mean < carries, "{carries}: {changes} changes, {mean} kbit/s");
        }
    }

    /// Below what 540p takes at 60, fewer pictures go, and all of them again
    /// once the line carries them.
    #[test]
    fn a_line_too_slow_for_every_picture_has_half_of_them() {
        let mut rate = Rate::new(Place::Elsewhere);
        let mut at = 0;
        let mut hear = |rate: &mut Rate, line| {
            at += 100;
            rate.hear(line, at)
        };
        while hear(&mut rate, Line { lost: 0.3, ..FINE }).fps == 60 {
            assert!(rate.total_kbps() >= 2_000);
        }
        assert!(rate.total_kbps() < 2_000);
        let (mut changes, mut fps) = (0, 30);
        for _ in 0..3_000 {
            let now = hear(&mut rate, FINE).fps;
            changes += u32::from(now != fps);
            assert!(now == 30 || rate.total_kbps() >= 2_400);
            fps = now;
        }
        assert_eq!((fps, changes), (60, 1));
    }

    #[test]
    fn a_line_that_always_loses_some_keeps_all_its_pictures() {
        let mut rate = Rate::new(Place::Elsewhere);
        for turn in 0..1_200 {
            let setting = rate.hear(Line { lost: 0.02, mended: 0.06, ..FINE }, turn * 100);
            assert!(rate.total_kbps() >= 2_000 && setting.fps == 60, "{} kbit/s at {turn}", rate.total_kbps());
        }
    }

    #[test]
    fn one_bad_moment_on_a_line_that_always_loses_some_passes() {
        for lost in [0.03, 0.08] {
            let steady = Line { lost, kbps: 6_000, ..FINE };
            let burst = Line { lost: 0.6, ..steady };
            let later = |delay_up_us| Line { delay_up_us, ..steady };
            let spike = [later(100_000), steady, steady, steady, later(-100_000)];
            for moment in [&[burst; 10][..], &spike[..]] {
                let mut rate = Rate::new(Place::Elsewhere);
                let lines = std::iter::repeat_n(steady, 600).chain(moment.iter().copied()).chain(std::iter::repeat_n(steady, 3_000));
                let after = 600 + moment.len() + 600;
                let mut halved = 0;
                for (turn, line) in lines.enumerate() {
                    let setting = rate.hear(line, turn as u64 * 100);
                    if turn >= after {
                        assert!(rate.total_kbps() >= 1_999, "{lost}: {} at {turn}", rate.total_kbps());
                        halved += u32::from(setting.fps == FEWER);
                    }
                }
                assert_eq!(halved, 0, "{lost}: reports with half the pictures, a minute after");
            }
        }
    }

    /// A narrow line with no queue in front of it drops what is too much at once.
    #[test]
    fn a_narrow_line_that_only_drops_isnt_sent_too_much_again_and_again() {
        for (carries, own) in [(1_300.0, 0.0), (1_500.0, 0.0), (1_500.0, 0.03), (1_800.0, 0.03)] {
            let mut rate = Rate::new(Place::Elsewhere);
            let (mut heavy, mut sum) = (0, 0.0);
            for turn in 0..6_600 {
                let sent = rate.total_kbps() as f32;
                let burst = if (600..610).contains(&turn) { 0.6 } else { own };
                let lost = 1.0 - (sent * (1.0 - burst)).min(carries) / sent;
                rate.hear(Line { lost, kbps: (sent * (1.0 - lost)) as u32, ..FINE }, turn * 100);
                if turn >= 1_200 {
                    heavy += u32::from(lost > 0.1);
                    sum += sent;
                }
            }
            let mean = sum / 5_400.0;
            assert!(heavy < 540, "{carries}, {own}: too much in {heavy} reports of 5400");
            assert!(mean > carries * 0.9 && mean < carries * 1.1, "{carries}, {own}: {mean} kbit/s");
        }
    }

    #[test]
    fn a_friend_whose_pc_cant_follow_has_half_the_pictures_at_the_same_rate() {
        let mut rate = Rate::new(Place::Elsewhere);
        let all = rate.setting();
        rate.friend_takes(30);
        let half = rate.setting();
        assert_eq!((all.fps, half.fps, half.height), (60, 30, 720));
        assert!(half.video_kbps >= all.video_kbps);
        assert_eq!(rate.hear(FINE, 0).fps, 30, "and it stays so");
        rate.friend_takes(60);
        assert_eq!(rate.setting(), all);
    }

    #[test]
    fn no_report_makes_it_send_too_much_or_nothing() {
        let mut random = super::super::Chance(11);
        let mut rate = Rate::new(Place::Elsewhere);
        for turn in 0..200_000u64 {
            let odd = [0.0, 1.0, -1.0, f32::NAN, f32::INFINITY, 0.03][(random.next() % 6) as usize];
            let delay = [i32::MAX, i32::MIN, 0, 50_000, -50_000][(random.next() % 5) as usize];
            let kbps = [0, 3_000, u32::MAX][(random.next() % 3) as usize];
            let setting = rate.hear(Line { lost: odd, mended: odd, delay_up_us: delay, kbps }, turn * (random.next() % 200));
            assert!((500..=12_000).contains(&rate.total_kbps()), "{}", rate.total_kbps());
            assert!((200..12_000).contains(&setting.video_kbps) && [3, 5, 10].contains(&setting.k));
        }
    }
}
