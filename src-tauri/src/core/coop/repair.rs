//! Mends lost packets without asking for them again, which would take a trip
//! there and back. With every few packets goes one more, the XOR of them
//! all, and any one of them can be made again from the rest. How both kinds
//! are laid out is in packet.rs.
//!
//! No input or output, and no clock.

use super::packet::{DATA, REPAIR};
use std::collections::hash_map::RandomState;
use std::collections::BTreeMap;
use std::hash::BuildHasher;

/// The longest packet inside an envelope that is taken. WebRTC's are 1,200
/// at most.
pub const LONGEST: usize = 1500;

/// How many groups back a packet may come and still help to mend. A whole
/// picture of 400 packets has 134 groups at three to a group.
const KEPT: i64 = 256;

/// Puts repair packets into what is sent.
#[derive(Default)]
pub struct Guard {
    next: u16,
}

impl Guard {
    /// `packets`, which are one frame, ready to send: each in an envelope,
    /// and one repair packet for every group. There are as many groups as it
    /// takes for none to have more than `k` packets, and the packets are
    /// dealt out over them in turn, so two lost in a row are in different
    /// groups. A group ends with its frame, so nothing waits for the next.
    /// The packets come first, in their order, then the repair packets by
    /// group. Groups are numbered from 0 and go round after 65,535.
    ///
    /// With `k` 0 the packets go alone, for sound and the pad, each a group of
    /// its own.
    pub fn frame(&mut self, packets: Vec<Vec<u8>>, k: usize) -> Vec<Vec<u8>> {
        let k = k.min(usize::from(u8::MAX));
        let groups = if k == 0 { packets.len() } else { packets.len().div_ceil(k) };
        let mut repair: Vec<Repair> = Vec::new();
        repair.resize_with(if k == 0 { 0 } else { groups }, Repair::default);
        let mut out = Vec::with_capacity(packets.len() + repair.len());
        for (at, packet) in packets.iter().enumerate() {
            let group = at % groups;
            if let Some(repair) = repair.get_mut(group) {
                repair.add(packet);
            }
            out.push(envelope(DATA, 0, self.number(group), packet));
        }
        for (group, repair) in repair.iter().enumerate() {
            out.push(envelope(REPAIR, repair.count, self.number(group), &repair.xor));
        }
        self.next = self.number(groups);
        out
    }

    fn number(&self, group: usize) -> u16 {
        self.next.wrapping_add(group as u16)
    }
}

fn envelope(kind: u8, count: u8, group: u16, inside: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(4 + inside.len());
    packet.extend([kind, count]);
    packet.extend(group.to_le_bytes());
    packet.extend(inside);
    packet
}

/// The XOR of some packets, each behind its length.
#[derive(Default)]
struct Repair {
    count: u8,
    xor: Vec<u8>,
}

impl Repair {
    fn add(&mut self, packet: &[u8]) {
        let length = (packet.len() as u16).to_le_bytes();
        if self.xor.len() < packet.len() + 2 {
            self.xor.resize(packet.len() + 2, 0);
        }
        self.xor.iter_mut().zip(length.iter().chain(packet)).for_each(|(to, from)| *to ^= from);
        self.count = self.count.saturating_add(1);
    }
}

/// What came and what didn't, in packets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// Repair packets are among them, and among the lost ones.
    pub received: u32,
    pub mended: u32,
    pub lost: u32,
}

/// Takes them out again.
#[derive(Default)]
pub struct Mender {
    /// By a number that goes on where the packet's own starts again from 0.
    groups: BTreeMap<i64, Group>,
    newest: Option<i64>,
    /// Groups up to here are counted.
    counted: i64,
    /// The newest group at the last count.
    before: i64,
    tally: Count,
    hash: RandomState,
}

#[derive(Default)]
struct Group {
    got: Repair,
    /// The packets it got, to know one that comes twice.
    seen: Vec<u64>,
    /// The repair packet's count and XOR.
    repair: Option<Repair>,
    mended: bool,
    /// Something of it came since the last asking.
    arriving: bool,
}

impl Mender {
    /// What `packet` gives: nothing, what was in it, or that and one more it
    /// mended.
    pub fn take(&mut self, packet: &[u8]) -> Vec<Vec<u8>> {
        let Some(([kind, count, g0, g1], inside)) = packet.split_first_chunk::<4>() else { return Vec::new() };
        let repair = match (*kind, *count) {
            (DATA, 0) if (1..=LONGEST).contains(&inside.len()) => false,
            (REPAIR, 1..) if (3..=LONGEST + 2).contains(&inside.len()) => true,
            _ => return Vec::new(),
        };
        let Some(at) = self.place(u16::from_le_bytes([*g0, *g1])) else {
            // Too old to help mend, but still a packet that came.
            return if repair { Vec::new() } else { vec![inside.to_vec()] };
        };
        let group = self.groups.entry(at).or_default();
        group.arriving = true;
        let mut out = Vec::new();
        if repair {
            if group.repair.is_none() {
                group.repair = Some(Repair { count: *count, xor: inside.to_vec() });
            }
        } else {
            let hash = self.hash.hash_one(inside);
            if group.seen.contains(&hash) || group.got.count == u8::MAX {
                return Vec::new();
            }
            group.seen.push(hash);
            group.got.add(inside);
            out.push(inside.to_vec());
        }
        if let Some(mended) = group.mend() {
            group.seen.push(self.hash.hash_one(&mended));
            out.push(mended);
        }
        out
    }

    /// What came and what didn't since this was last asked. A packet counts
    /// as lost when its group still misses it at the second asking after the
    /// group's turn and nothing of the group came in between, so one that is
    /// late isn't taken for lost. A group's repair packet goes out after the
    /// whole picture, which on a narrow line may take longer than that.
    pub fn count(&mut self) -> Count {
        if let Some(newest) = self.newest {
            while self.counted < self.before {
                match self.groups.get(&self.counted) {
                    Some(group) if group.arriving => break,
                    Some(group) => group.count(&mut self.tally),
                    // Nothing says how many it had, so it is one.
                    None => self.tally.lost = self.tally.lost.saturating_add(1),
                }
                self.counted += 1;
            }
            self.before = newest;
            self.groups.values_mut().for_each(|group| group.arriving = false);
        }
        std::mem::take(&mut self.tally)
    }

    /// The group's place in the order they were made, or nothing when it is
    /// too far back to be kept.
    fn place(&mut self, number: u16) -> Option<i64> {
        let newest = *self.newest.get_or_insert_with(|| {
            (self.counted, self.before) = (i64::from(number), i64::from(number));
            i64::from(number)
        });
        let at = newest + i64::from(number.wrapping_sub(newest as u16) as i16);
        if at > newest {
            self.newest = Some(at);
            // After a long cut only what can still be counted by looking is.
            let oldest = at - KEPT;
            for at in self.counted..oldest.min(self.counted + KEPT) {
                match self.groups.get(&at) {
                    Some(group) => group.count(&mut self.tally),
                    None => self.tally.lost = self.tally.lost.saturating_add(1),
                }
            }
            self.counted = self.counted.max(oldest);
            self.before = self.before.max(oldest);
            self.groups = self.groups.split_off(&oldest);
        }
        (at >= newest - KEPT).then_some(at)
    }
}

impl Group {
    /// The one packet that is missing, once the rest and the repair packet
    /// are here.
    fn mend(&mut self) -> Option<Vec<u8>> {
        let repair = self.repair.as_ref()?;
        if self.mended || self.got.count.checked_add(1)? != repair.count || self.got.xor.len() > repair.xor.len() {
            return None;
        }
        let mut whole = repair.xor.clone();
        whole.iter_mut().zip(&self.got.xor).for_each(|(to, from)| *to ^= from);
        let (length, packet) = whole.split_first_chunk::<2>()?;
        let packet = packet.get(..usize::from(u16::from_le_bytes(*length)))?;
        self.mended = true;
        (!packet.is_empty()).then(|| packet.to_vec())
    }

    fn count(&self, tally: &mut Count) {
        let got = u32::from(self.got.count);
        tally.received = tally.received.saturating_add(got);
        let missing = match &self.repair {
            Some(repair) => {
                tally.received = tally.received.saturating_add(1);
                u32::from(repair.count).saturating_sub(got)
            }
            // Two in a group have a repair packet with them. One may be alone.
            None => u32::from(got > 1),
        };
        let mended = u32::from(self.mended).min(missing);
        tally.mended = tally.mended.saturating_add(mended);
        tally.lost = tally.lost.saturating_add(missing - mended);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::super::Chance;
    use super::*;

    fn frame(random: &mut Chance, packets: usize) -> Vec<Vec<u8>> {
        (0..packets).map(|_| (0..1 + random.next() % 1200).map(|_| random.next() as u8).collect()).collect()
    }

    /// With any packets lost, every group that lost one is whole again, and
    /// nothing comes out that wasn't put in.
    #[test]
    fn a_group_that_lost_one_is_whole_again() {
        let mut random = Chance(9);
        let (mut guard, mut mender) = (Guard { next: 65_000 }, Mender::default());
        for turn in 0..2_000 {
            let k = [10, 5, 3][turn % 3];
            let many = 1 + (random.next() % 40) as usize;
            let packets = frame(&mut random, many);
            let groups = packets.len().div_ceil(k);
            let mut lost = vec![0; groups];
            let sent = guard.frame(packets.clone(), k);
            assert_eq!(sent.len(), packets.len() + groups);
            let mut came = Vec::new();
            for (at, packet) in sent.iter().enumerate() {
                let group = if at < packets.len() { at % groups } else { at - packets.len() };
                if random.next() % 10 == 0 {
                    lost[group] += 1;
                } else {
                    came.extend(mender.take(packet));
                }
            }
            for (at, packet) in packets.iter().enumerate() {
                assert!(lost[at % groups] > 1 || came.contains(packet), "turn {turn}, packet {at}");
            }
            assert!(came.iter().all(|packet| packets.contains(packet)), "turn {turn}");
        }
    }

    #[test]
    fn a_run_of_lost_packets_as_long_as_the_groups_are_many_is_mended() {
        let mut random = Chance(4);
        let packets = frame(&mut random, 21);
        let sent = Guard::default().frame(packets.clone(), 5);
        for first in 0..17 {
            let mut mender = Mender::default();
            let mut came: Vec<_> = sent.iter().enumerate().filter(|(at, _)| !(first..first + 5).contains(at)).flat_map(|(_, packet)| mender.take(packet)).collect();
            came.sort();
            let mut meant = packets.clone();
            meant.sort();
            assert!(came == meant, "from {first}");
        }
    }

    #[test]
    fn packets_out_of_order_or_twice_are_taken_once() {
        let mut random = Chance(6);
        let (mut guard, mut mender) = (Guard::default(), Mender::default());
        let packets = frame(&mut random, 12);
        let mut sent = guard.frame(packets.clone(), 5);
        sent.remove(3);
        sent.reverse();
        let mut came: Vec<_> = sent.iter().chain(&sent).flat_map(|packet| mender.take(packet)).collect();
        came.sort();
        let mut meant = packets;
        meant.sort();
        assert!(came == meant);
    }

    #[test]
    fn what_came_and_what_didnt_is_counted_once() {
        let mut random = Chance(8);
        let (mut guard, mut mender) = (Guard::default(), Mender::default());
        let mut total = Count::default();
        let (mut sent, mut lost) = (0, 0);
        for turn in 0..3_000 {
            for packet in guard.frame(frame(&mut random, 9), 3).iter().chain(&guard.frame(frame(&mut random, 1), 0)) {
                sent += 1;
                if random.next() % 50 == 0 {
                    lost += 1;
                } else {
                    mender.take(packet);
                }
            }
            // Twice more at the end, for what still waits to be counted.
            for _ in 0..if turn == 2_999 { 3 } else { i32::from(turn % 10 == 0) } {
                let count = mender.count();
                total = Count { received: total.received + count.received, mended: total.mended + count.mended, lost: total.lost + count.lost };
            }
        }
        let counted = total.received + total.mended + total.lost;
        assert!(counted.abs_diff(sent) < 100, "{counted} counted of {sent}");
        assert!((total.mended + total.lost).abs_diff(lost) < 20, "{total:?}, {lost} lost");
        // The lost ones are repair packets, packets alone and two of a group.
        assert!(total.mended > total.lost, "{total:?}");
        assert_eq!(mender.count(), Count::default());
    }

    /// A whole picture on a line of 4 Mbit/s, which it takes 160 ms to cross.
    /// Nothing is lost.
    #[test]
    fn a_picture_that_takes_long_to_come_isnt_taken_for_lost() {
        let mut random = Chance(3);
        let (mut guard, mut mender) = (Guard::default(), Mender::default());
        let (mut total, mut sent) = (Count::default(), 0);
        let mut add = |count: Count| total = Count { received: total.received + count.received, mended: total.mended + count.mended, lost: total.lost + count.lost };
        for turn in 0..200 {
            let packets = frame(&mut random, if turn % 5 == 0 { 70 } else { 5 });
            for packet in &guard.frame(packets, 10) {
                sent += 1;
                mender.take(packet);
                // A report each 100 ms, which is 40 of these, wherever in a
                // picture that falls.
                if sent % 40 == 0 {
                    add(mender.count());
                }
            }
        }
        (0..4).for_each(|_| add(mender.count()));
        // The newest group waits for the one after it.
        assert_eq!(total, Count { received: sent - 6, mended: 0, lost: 0 });
    }

    #[test]
    fn a_long_cut_is_counted_without_walking_all_of_it() {
        let mut mender = Mender::default();
        mender.take(&envelope(DATA, 0, 0, b"a"));
        mender.take(&envelope(DATA, 0, 30_000, b"b"));
        let _ = mender.count();
        let count = mender.count();
        assert!((200..=600).contains(&count.lost), "{count:?}");
        assert!(mender.groups.len() <= KEPT as usize + 1);
    }

    /// What a friend's PC could send to use up memory or stop Omoio.
    #[test]
    fn no_packet_however_made_stops_the_mender_or_makes_it_grow() {
        let mut random = Chance(2);
        let mut mender = Mender::default();
        for turn in 0..400_000u32 {
            let near = random.next() % 4 > 0;
            let group = if near { (turn / 9) as u16 } else { random.next() as u16 };
            let kind = [DATA, REPAIR, 0xC2][(random.next() % 3) as usize];
            let count = if kind == DATA { 0 } else { (random.next() % 6) as u8 };
            let inside: Vec<u8> = (0..random.next() % 24).map(|_| (random.next() % 5) as u8).collect();
            assert!(mender.take(&envelope(kind, count, group, &inside)).iter().all(|packet| packet.len() <= LONGEST));
            if turn % 500 == 0 {
                mender.count();
            }
            assert!(mender.groups.len() <= KEPT as usize + 1);
        }
        assert!(mender.take(&envelope(DATA, 0, 0, &vec![0; LONGEST + 1])).is_empty());
        for length in 0..4 {
            assert!(mender.take(&vec![DATA; length]).is_empty());
        }
    }
}
