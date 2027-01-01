//! What is in this PC, as Linux has it in files (hardware.rs).

use crate::core::types::{DisplayInfo, GpuInfo};
use crate::hardware::Power;
use std::path::{Path, PathBuf};

fn said(file: impl AsRef<Path>) -> Option<String> {
    std::fs::read_to_string(file).ok().map(|text| text.trim().to_string())
}

fn inside(folder: &str) -> Vec<PathBuf> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|one| one.path()).collect()
}

/// Each power supply says what it is, and a plug whether it is in
/// (Documentation/ABI/testing/sysfs-class-power in Linux). A PC with no plug
/// of its own to ask is a desktop's. Each desktop keeps a power saver in its
/// own way, so none is known of.
pub fn power() -> Power {
    let plugs: Vec<bool> = inside("/sys/class/power_supply")
        .into_iter()
        .filter(|supply| said(supply.join("type")).as_deref() == Some("Mains"))
        .filter_map(|supply| Some(said(supply.join("online"))? != "0"))
        .collect();
    Power { on_battery: !plugs.is_empty() && !plugs.contains(&true), saving: false }
}

/// The graphics card with the most memory of its own.
pub fn detect_gpu() -> Option<GpuInfo> {
    let cards = inside("/sys/class/drm").into_iter().filter(|card| {
        // Its screens are in there too, as card1-HDMI-A-1.
        let name = card.file_name().unwrap_or_default().to_string_lossy();
        name.strip_prefix("card").is_some_and(|number| number.bytes().all(|letter| letter.is_ascii_digit()))
    });
    let number = |file: PathBuf| u32::from_str_radix(said(file)?.trim_start_matches("0x"), 16).ok();
    let found = cards.filter_map(|card| {
        let device = card.join("device");
        let (vendor_id, model) = (number(device.join("vendor"))?, number(device.join("device"))?);
        // AMD's own driver says it ("amdgpu: mem_info_vram_total", Linux's
        // GPU driver documentation), and NVIDIA's has a program that does.
        let amd = || said(device.join("mem_info_vram_total"))?.parse().ok();
        let dedicated_memory_bytes = amd().or_else(|| (vendor_id == NVIDIA).then(nvidia_memory)?).unwrap_or(0);
        let name = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"]
            .iter()
            .find_map(|list| name_in(&said(list)?, vendor_id, model))
            .unwrap_or_else(|| format!("Graphics card {vendor_id:04x}:{model:04x}"));
        Some(GpuInfo { name, vendor_id, dedicated_memory_bytes })
    });
    found.max_by_key(|card| card.dedicated_memory_bytes)
}

const NVIDIA: u32 = 0x10DE;

/// In mebibytes, a line for each card (`nvidia-smi --help-query-gpu`).
fn nvidia_memory() -> Option<u64> {
    let mut asks = std::process::Command::new("nvidia-smi");
    super::appimage::clean(&mut asks);
    let asked = asks.args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"]).output();
    let text = String::from_utf8(asked.ok()?.stdout).ok()?;
    text.lines().filter_map(|line| line.trim().parse::<u64>().ok()).max().map(|mebibytes| mebibytes << 20)
}

/// A card's name in the list Linux keeps of everything that goes in a PC: a
/// maker at the start of a line, and what they make under it after one tab
/// (the syntax is told at the top of pci.ids, pci-ids.ucw.cz).
fn name_in(list: &str, vendor: u32, model: u32) -> Option<String> {
    let makers = format!("{vendor:04x}  ");
    let mut lines = list.lines().skip_while(|line| !line.starts_with(&makers));
    let maker = lines.next()?[makers.len()..].trim();
    let card = format!("\t{model:04x}  ");
    let name = lines.take_while(|line| line.starts_with(['\t', '#'])).find_map(|line| line.strip_prefix(&card))?;
    Some(format!("{maker} {}", name.trim()))
}

/// Not known: a card says only how much memory it has of its own.
pub fn shares_memory() -> Option<bool> {
    None
}

/// A connected screen's own size, the first it lists. Which one Omoio is on
/// isn't known here, nor how often it draws, so that is left at 0.
pub fn detect_display(_device: Option<&str>) -> Option<DisplayInfo> {
    inside("/sys/class/drm").into_iter().find_map(|screen| {
        if said(screen.join("status"))? != "connected" {
            return None;
        }
        let (one, other) = size(said(screen.join("modes"))?.lines().next()?)?;
        // The Steam Deck's own is a tall one that lies down, 800x1280.
        let (width, height) = (one.max(other), one.min(other));
        Some(DisplayInfo { width, height, refresh_hz: 0 })
    })
}

/// "1920x1080", or "1920x1080i" for one that draws every other line.
fn size(mode: &str) -> Option<(u32, u32)> {
    let (width, height) = mode.trim_end_matches('i').split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_cards_name() {
        let list = "# PCI IDs\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t163f  VanGogh [AMD Custom GPU 0405]\n\
                    10de  NVIDIA Corporation\n\t1eb0  TU104GL [Quadro RTX 5000]\n\t\t1028 129f  A laptop's\n# a note\n\t2684  AD102 [GeForce RTX 4090]\n\
                    8086  Intel Corporation\n\t46a6  Alder Lake-P GT2\n";
        assert_eq!(name_in(list, 0x10DE, 0x2684).unwrap(), "NVIDIA Corporation AD102 [GeForce RTX 4090]");
        assert_eq!(name_in(list, 0x1002, 0x163F).unwrap(), "Advanced Micro Devices, Inc. [AMD/ATI] VanGogh [AMD Custom GPU 0405]");
        assert_eq!(name_in(list, 0x10DE, 0x46A6), None, "another maker's");
        assert_eq!(name_in(list, 0x1234, 1), None);
    }

    #[test]
    fn reads_a_screens_size() {
        assert_eq!(size("1920x1080"), Some((1920, 1080)));
        assert_eq!(size("1920x1080i"), Some((1920, 1080)));
        assert_eq!(size("auto"), None);
    }
}
