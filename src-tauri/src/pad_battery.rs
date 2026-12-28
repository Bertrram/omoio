//! Says when a wireless Xbox-style pad is low on battery, as XInput tells it.
//!
//! Only what the pad itself says is low, and never how much is left: XInput
//! knows four steps, not a percentage. Any other kind of pad is silent here,
//! and so is one that is wired or doesn't say. Omoio only listens, it never
//! sends a pad anything to ask.
//!
//! On Linux the kernel's drivers list a wireless pad's battery under
//! /sys/class/power_supply, whatever kind of pad it is, and that is read.

use std::sync::{Mutex, PoisonError};
#[cfg(windows)]
use windows::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, BATTERY_DEVTYPE_GAMEPAD, BATTERY_LEVEL, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_LOW, BATTERY_TYPE,
    BATTERY_TYPE_ALKALINE, BATTERY_TYPE_NIMH, XINPUT_BATTERY_INFORMATION,
};

/// Looks in a row that must agree, since a pad that has only now connected
/// can say it is empty.
const LOOKS: u8 = 2;

#[derive(Clone, Copy, Default, Debug)]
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

#[cfg(windows)]
fn is_low(kind: BATTERY_TYPE, level: BATTERY_LEVEL) -> bool {
    matches!(kind, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH) && matches!(level, BATTERY_LEVEL_EMPTY | BATTERY_LEVEL_LOW)
}

/// One look at one pad, `None` where there is none. Whether it is low, and
/// whether that is news.
fn see(slot: &mut Slot, said: Option<bool>) -> Option<bool> {
    match said {
        Some(true) => slot.low_looks = (slot.low_looks + 1).min(LOOKS),
        Some(false) => *slot = Slot::default(),
        None => slot.low_looks = 0,
    }
    (slot.low_looks == LOOKS).then(|| !std::mem::replace(&mut slot.told, true))
}

/// One look at the four slots, `None` for one without a pad. Gives the slots
/// that are low, and whether each is news. A pad that goes to sleep and comes
/// back is told of once; one that was charged can be told of again.
#[cfg(any(windows, test))]
fn look(slots: &mut [Slot; 4], said: [Option<bool>; 4]) -> Vec<(usize, bool)> {
    let both = slots.iter_mut().zip(said).enumerate();
    both.filter_map(|(at, (slot, said))| see(slot, said).map(|news| (at, news))).collect()
}

#[cfg(windows)]
fn read(slot: u32) -> Option<bool> {
    let mut found = XINPUT_BATTERY_INFORMATION::default();
    // SAFETY: it only fills in the struct given. Anything but 0 is a slot
    // with nothing in it.
    let answer = unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut found) };
    (answer == 0).then(|| is_low(found.BatteryType, found.BatteryLevel))
}

/// The batteries of the pads in `supplies`, /sys/class/power_supply: each
/// one's entry, the pad's name, and whether it is low. A mouse or a headset
/// has a battery there too, so only one whose device is a joystick counts.
#[cfg(target_os = "linux")]
fn pad_supplies(supplies: &std::path::Path) -> Vec<(String, String, bool)> {
    let text = |path: std::path::PathBuf| std::fs::read_to_string(path).ok().map(|text| text.trim().to_string());
    let mut found: Vec<(String, String, bool)> = std::fs::read_dir(supplies)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let supply = entry.path();
            if text(supply.join("type"))? != "Battery" || text(supply.join("scope"))? != "Device" {
                return None;
            }
            let inputs = std::fs::read_dir(supply.join("device").join("input")).ok()?;
            let pad = inputs.flatten().map(|input| input.path()).find(|input| {
                std::fs::read_dir(input).into_iter().flatten().flatten().any(|inside| {
                    inside.file_name().to_string_lossy().starts_with("js")
                })
            })?;
            let name = text(pad.join("name"))?;
            let charging = text(supply.join("status")).is_some_and(|status| status == "Charging" || status == "Full");
            let level = text(supply.join("capacity_level"));
            let low = !charging
                && match level.as_deref() {
                    Some("Critical" | "Low") => true,
                    Some("Normal" | "High" | "Full") => false,
                    _ => text(supply.join("capacity")).and_then(|c| c.parse::<u32>().ok()).is_some_and(|c| c <= 15),
                };
            Some((entry.file_name().to_string_lossy().into_owned(), name, low))
        })
        .collect();
    found.sort();
    found
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub fn pad_batteries() -> Batteries {
    static PADS: Mutex<std::collections::BTreeMap<String, Slot>> = Mutex::new(std::collections::BTreeMap::new());
    let mut kept = PADS.lock().unwrap_or_else(PoisonError::into_inner);
    told(&mut kept, &pad_supplies(std::path::Path::new("/sys/class/power_supply")))
}

/// One look at the pads there are. One gone keeps what was said of it, so a
/// pad that goes to sleep and comes back is told of once.
#[cfg(target_os = "linux")]
fn told(kept: &mut std::collections::BTreeMap<String, Slot>, there: &[(String, String, bool)]) -> Batteries {
    for (supply, slot) in kept.iter_mut() {
        if !there.iter().any(|(at, ..)| at == supply) {
            see(slot, None);
        }
    }
    let mut batteries = Batteries { low: Vec::new(), news: Vec::new() };
    for (supply, name, low) in there {
        if let Some(news) = see(kept.entry(supply.clone()).or_default(), Some(*low)) {
            batteries.low.push(name.clone());
            if news {
                batteries.news.push(name.clone());
            }
        }
    }
    batteries
}

/// Asked once a minute, and only while the answer can be shown.
#[cfg(windows)]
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
    #[cfg(windows)]
    use windows::Win32::UI::Input::XboxController::{
        BATTERY_LEVEL_FULL, BATTERY_LEVEL_MEDIUM, BATTERY_TYPE_DISCONNECTED, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED,
    };

    #[cfg(windows)]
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

    /// Recorded from the shape hid-playstation and hid-nintendo give a
    /// battery in sysfs; no pad was on the machine these were written on.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_wireless_pads_battery_is_read_from_sysfs_and_a_mouses_is_not() {
        let dir = std::env::temp_dir().join(format!("omoio-battery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let add = |supply: &str, scope: &str, level: &str, status: &str, joystick: bool| {
            let at = dir.join(supply);
            let input = at.join("device/input/input7");
            std::fs::create_dir_all(input.join(if joystick { "js0" } else { "mouse0" })).unwrap();
            for (file, value) in [("type", "Battery"), ("scope", scope), ("capacity_level", level), ("status", status)] {
                std::fs::write(at.join(file), format!("{value}\n")).unwrap();
            }
            std::fs::write(input.join("name"), format!("{supply} pad\n")).unwrap();
        };
        add("ps-controller-battery-aa", "Device", "Low", "Discharging", true);
        add("ps-controller-battery-bb", "Device", "Low", "Charging", true);
        add("hidpp_battery_0", "Device", "Critical", "Discharging", false);
        add("BAT0", "System", "Low", "Discharging", true);
        let found = pad_supplies(&dir);
        assert_eq!(
            found.iter().map(|(at, _, low)| (at.as_str(), *low)).collect::<Vec<_>>(),
            [("ps-controller-battery-aa", true), ("ps-controller-battery-bb", false)]
        );
        let mut kept = Default::default();
        assert!(told(&mut kept, &found).low.is_empty(), "two looks must agree");
        assert_eq!(told(&mut kept, &found).news, ["ps-controller-battery-aa pad"]);
        assert!(told(&mut kept, &found).news.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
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
