//! Says when a wireless Xbox-style pad is low on battery, as XInput tells it.
//!
//! Only what the pad itself says is low, and never how much is left: XInput
//! knows four steps, not a percentage. Any other kind of pad is silent here,
//! and so is one that is wired or doesn't say. Omoio only listens, it never
//! sends a pad anything to ask.

use std::sync::{Mutex, PoisonError};
use windows::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, BATTERY_DEVTYPE_GAMEPAD, BATTERY_LEVEL, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_LOW, BATTERY_TYPE,
    BATTERY_TYPE_ALKALINE, BATTERY_TYPE_NIMH, XINPUT_BATTERY_INFORMATION,
};

/// Looks in a row that must agree, since a pad that has only now connected
/// can say it is empty.
const LOOKS: u8 = 2;

#[derive(Clone, Copy, Default)]
struct Slot {
    low_looks: u8,
    told: bool,
}

#[derive(serde::Serialize)]
pub struct Batteries {
    /// The names of the pads that are low.
    low: Vec<String>,
    /// Those of them the player hasn't been told of.
    news: Vec<String>,
}

fn is_low(kind: BATTERY_TYPE, level: BATTERY_LEVEL) -> bool {
    matches!(kind, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH) && matches!(level, BATTERY_LEVEL_EMPTY | BATTERY_LEVEL_LOW)
}

/// One look at the four slots, `None` for one without a pad. Gives the slots
/// that are low, and whether each is news. A pad that goes to sleep and comes
/// back is told of once; one that was charged can be told of again.
fn look(slots: &mut [Slot; 4], said: [Option<bool>; 4]) -> Vec<(usize, bool)> {
    let mut low = Vec::new();
    for (at, (slot, said)) in slots.iter_mut().zip(said).enumerate() {
        match said {
            Some(true) => slot.low_looks = (slot.low_looks + 1).min(LOOKS),
            Some(false) => *slot = Slot::default(),
            None => slot.low_looks = 0,
        }
        if slot.low_looks == LOOKS {
            low.push((at, !slot.told));
            slot.told = true;
        }
    }
    low
}

fn read(slot: u32) -> Option<bool> {
    let mut found = XINPUT_BATTERY_INFORMATION::default();
    // SAFETY: it only fills in the struct given. Anything but 0 is a slot
    // with nothing in it.
    let answer = unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut found) };
    (answer == 0).then(|| is_low(found.BatteryType, found.BatteryLevel))
}

/// Asked once a minute, and only while the answer can be shown.
#[tauri::command]
pub fn pad_batteries() -> Batteries {
    static SLOTS: Mutex<[Slot; 4]> = Mutex::new([Slot { low_looks: 0, told: false }; 4]);
    let mut slots = SLOTS.lock().unwrap_or_else(PoisonError::into_inner);
    let low = look(&mut slots, [0, 1, 2, 3].map(read));
    let name = |at: usize| crate::pads::xinput_slot(at).name;
    Batteries {
        low: low.iter().map(|&(at, _)| name(at)).collect(),
        news: low.iter().filter(|(_, news)| *news).map(|&(at, _)| name(at)).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::XboxController::{
        BATTERY_LEVEL_FULL, BATTERY_LEVEL_MEDIUM, BATTERY_TYPE_DISCONNECTED, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED,
    };

    #[test]
    fn only_a_pad_on_batteries_can_be_low() {
        for kind in [BATTERY_TYPE_ALKALINE, BATTERY_TYPE_NIMH] {
            assert!(is_low(kind, BATTERY_LEVEL_EMPTY) && is_low(kind, BATTERY_LEVEL_LOW));
            assert!(!is_low(kind, BATTERY_LEVEL_MEDIUM) && !is_low(kind, BATTERY_LEVEL_FULL));
        }
        for kind in [BATTERY_TYPE_WIRED, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_DISCONNECTED] {
            assert!(!is_low(kind, BATTERY_LEVEL_EMPTY), "a virtual pad reports an empty level too");
        }
    }

    #[test]
    fn a_low_pad_is_told_of_once_and_after_two_looks() {
        let mut slots = [Slot::default(); 4];
        let mut second = |said| look(&mut slots, [Some(false), said, None, None]);
        assert_eq!(second(Some(true)), []);
        assert_eq!(second(Some(true)), [(1, true)]);
        assert_eq!(second(Some(true)), [(1, false)]);
        // Asleep and back: low again, and no news.
        assert_eq!(second(None), []);
        assert_eq!(second(Some(true)), []);
        assert_eq!(second(Some(true)), [(1, false)]);
        // Charged, then low another day.
        assert_eq!(second(Some(false)), []);
        assert_eq!(second(Some(true)), []);
        assert_eq!(second(Some(true)), [(1, true)]);
    }
}
