//! The graphics card and the screen on Linux, from /sys, /proc and RandR.

use super::Power;
use crate::core::types::{DisplayInfo, GpuInfo};
use std::path::Path;

const NVIDIA: u32 = 0x10de;
const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;

/// The card with the most memory of its own. A card built into the processor
/// has none to speak of, as Windows says of it too.
pub fn detect_gpu_found() -> Option<GpuInfo> {
    let cards = std::fs::read_dir("/sys/class/drm").ok()?;
    cards
        .flatten()
        .filter(|entry| is_card(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| card(&entry.path().join("device")))
        .max_by_key(|gpu| gpu.dedicated_memory_bytes)
}

/// `card0` is a card; `card0-HDMI-A-1` is one of its connectors.
fn is_card(name: &str) -> bool {
    name.strip_prefix("card").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

fn hex(file: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(file).ok()?;
    u32::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
}

fn card(device: &Path) -> Option<GpuInfo> {
    let vendor_id = hex(&device.join("vendor"))?;
    let product = hex(&device.join("device")).unwrap_or(0);
    let slot = std::fs::canonicalize(device)
        .ok()
        .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()));
    let nvidia = (vendor_id == NVIDIA).then_some(slot).flatten();
    let name = nvidia
        .as_deref()
        .and_then(nvidia_name)
        .or_else(|| listed_name(vendor_id, product))
        .unwrap_or_else(|| {
            let maker = match vendor_id {
                NVIDIA => "NVIDIA",
                AMD => "AMD",
                INTEL => "Intel",
                _ => "Unknown",
            };
            format!("{maker} graphics")
        });
    // amdgpu says it in /sys. NVIDIA's own driver says it through its tool.
    let dedicated_memory_bytes = std::fs::read_to_string(device.join("mem_info_vram_total"))
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .or_else(|| nvidia.as_deref().and_then(nvidia_memory))
        .unwrap_or(0);
    Some(GpuInfo { name, vendor_id, dedicated_memory_bytes })
}

fn nvidia_name(slot: &str) -> Option<String> {
    let text = std::fs::read_to_string(format!("/proc/driver/nvidia/gpus/{slot}/information")).ok()?;
    let model = text.lines().find_map(|line| line.strip_prefix("Model:"))?.trim();
    Some(model.to_string())
}

fn nvidia_memory(slot: &str) -> Option<u64> {
    let out = crate::spawn::command("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits", "-i", slot])
        .output()
        .ok()?;
    let mebibytes: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(mebibytes * 1024 * 1024)
}

/// The card's name from the list of PCI names most systems carry.
fn listed_name(vendor: u32, device: u32) -> Option<String> {
    ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids", "/usr/share/pci.ids"]
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .and_then(|list| name_in(&list, vendor, device))
}

/// pci.ids lists each maker at the start of a line and its devices below it,
/// one tab in.
fn name_in(list: &str, vendor: u32, device: u32) -> Option<String> {
    let (maker, wanted) = (format!("{vendor:04x}  "), format!("\t{device:04x}  "));
    let mut lines = list.lines().skip_while(|line| !line.starts_with(&maker));
    let who = lines.next()?.strip_prefix(&maker)?;
    let name = lines
        .take_while(|line| line.starts_with('\t') || line.starts_with('#'))
        .find_map(|line| line.strip_prefix(&wanted))?;
    // "Navi 23 [Radeon RX 6600/6650 XT]": what is sold is in the brackets.
    let sold = name.split_once('[').and_then(|(_, rest)| rest.rsplit_once(']')).map_or(name, |(sold, _)| sold);
    let maker = match vendor {
        NVIDIA => "NVIDIA",
        AMD => "AMD",
        INTEL => "Intel",
        _ => who,
    };
    Some(format!("{maker} {sold}"))
}

/// The pictures a second of the screen whose corner is at `at`, or else of the
/// first one.
pub fn monitor_rate(at: Option<(i32, i32)>) -> Option<u32> {
    let monitors = crate::x11::monitors();
    let on = monitors.iter().find(|monitor| at == Some((monitor.area.left, monitor.area.top)));
    on.or_else(|| monitors.first()).map(|monitor| monitor.refresh_hz)
}

/// `None`: Linux says of no card whether its memory is the processor's.
pub fn shares_memory() -> Option<bool> {
    None
}

pub fn power() -> Power {
    power_in(Path::new("/sys/class/power_supply"), Path::new("/sys/firmware/acpi/platform_profile"))
}

/// On battery while a battery of the computer's own drains: a pad or a mouse
/// has a battery there too, with the scope "Device". Saving while the
/// computer's profile is "low-power".
fn power_in(supplies: &Path, profile: &Path) -> Power {
    let drains = std::fs::read_dir(supplies).into_iter().flatten().flatten().any(|supply| {
        let read = |name: &str| std::fs::read_to_string(supply.path().join(name)).unwrap_or_default().trim().to_string();
        read("type") == "Battery" && read("scope") != "Device" && read("status") == "Discharging"
    });
    let saving = std::fs::read_to_string(profile).is_ok_and(|text| text.trim() == "low-power");
    Power { on_battery: drains, saving }
}

pub fn detect_display(_device: Option<&str>) -> Option<DisplayInfo> {
    let monitor = *crate::x11::monitors().first()?;
    Some(DisplayInfo {
        width: (monitor.area.right - monitor.area.left) as u32,
        height: (monitor.area.bottom - monitor.area.top) as u32,
        refresh_hz: monitor.refresh_hz,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pads_battery_does_not_put_the_computer_on_battery() {
        let dir = std::env::temp_dir().join(format!("omoio-power-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let supply = |name: &str, values: &[(&str, &str)]| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            for (file, value) in values {
                std::fs::write(dir.join(name).join(file), format!("{value}\n")).unwrap();
            }
        };
        let look = || power_in(&dir, &dir.join("profile"));
        supply("ps-controller", &[("type", "Battery"), ("scope", "Device"), ("status", "Discharging")]);
        assert_eq!(look(), Power::default());
        supply("BAT0", &[("type", "Battery"), ("status", "Discharging")]);
        std::fs::write(dir.join("profile"), "low-power\n").unwrap();
        assert_eq!(look(), Power { on_battery: true, saving: true });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_card_is_named_from_the_pci_list() {
        let list = "# names\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t73ef  Navi 23 [Radeon RX 6650 XT]\n\t\t1043 05e1  Some board\n\t9999  Plain name\n8086  Intel Corporation\n\t73ef  Not this one\n";
        assert_eq!(name_in(list, AMD, 0x73ef).as_deref(), Some("AMD Radeon RX 6650 XT"));
        assert_eq!(name_in(list, AMD, 0x9999).as_deref(), Some("AMD Plain name"));
        assert_eq!(name_in(list, AMD, 0x0001), None);
        assert_eq!(name_in(list, NVIDIA, 0x73ef), None);
        assert!(is_card("card1") && !is_card("card1-HDMI-A-1") && !is_card("renderD128"));
    }
}
