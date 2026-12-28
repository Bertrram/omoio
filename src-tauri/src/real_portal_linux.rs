//! The Linux half of real_portal.rs. A portal needs no driver here: libusb
//! opens it once this user may open its device node, which the udev rule in
//! Omoio's packages gives. "Get it ready" puts that rule in place with
//! `pkexec`, as for a friend's controller (pad_driver_linux.rs). There is
//! nothing to put back afterwards.

use super::{is_changing, Can, Changing, RealPortal, State, CHANGING};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const DEVICES: &str = "/sys/bus/usb/devices";
const NODES: &str = "/dev/bus/usb";
/// Portals no emulator knows: the Xbox 360's and an Xbox One's.
const OTHERS: [&str; 2] = ["1f17", "09ab"];

/// A portal of the maker plugged in, and whether this user may open it.
struct Found {
    /// Its name in sysfs, which changes with the USB port.
    name: String,
    known: bool,
    opens: bool,
}

/// Looks through `devices`, /sys/bus/usb/devices, for portals, and opens each
/// one's node in `nodes`, /dev/bus/usb, as libusb opens it. Nothing is read
/// from it or written to it.
fn portals_among(devices: &Path, nodes: &Path) -> Vec<Found> {
    let entries = std::fs::read_dir(devices).into_iter().flatten().flatten();
    let found = entries.filter_map(|device| {
        let read = |name: &str| std::fs::read_to_string(device.path().join(name)).unwrap_or_default().trim().to_string();
        let product = read("idProduct").to_lowercase();
        let known = product == "0150";
        if read("idVendor") != "1430" || !(known || OTHERS.contains(&product.as_str())) {
            return None;
        }
        let opens = match (read("busnum").parse::<u32>(), read("devnum").parse::<u32>()) {
            (Ok(bus), Ok(number)) => {
                let node: PathBuf = nodes.join(format!("{bus:03}")).join(format!("{number:03}"));
                std::fs::OpenOptions::new().read(true).write(true).open(node).is_ok()
            }
            _ => false,
        };
        Some(Found { name: device.file_name().to_string_lossy().into_owned(), known, opens })
    });
    found.collect()
}

fn state_of(found: &[Found]) -> (State, Option<Can>) {
    let known: Vec<&Found> = found.iter().filter(|portal| portal.known).collect();
    if known.is_empty() {
        (if found.is_empty() { State::NotPluggedIn } else { State::WrongKind }, None)
    } else if known.iter().all(|portal| portal.opens) {
        (State::Ready, None)
    } else if known.iter().any(|portal| portal.opens) {
        (State::NotAllReady, Some(Can::GetReady))
    } else {
        (State::NeedsGettingReady, Some(Can::GetReady))
    }
}

pub(super) fn look() -> (State, Option<Can>) {
    state_of(&portals_among(Path::new(DEVICES), Path::new(NODES)))
}

/// Whether a portal an emulator can open is plugged in. One this user may not
/// open is no use to it, and it makes its own then.
pub fn is_plugged_in() -> bool {
    portals_among(Path::new(DEVICES), Path::new(NODES)).iter().any(|portal| portal.known && portal.opens)
}

pub(super) fn told((state, can): (State, Option<Can>)) -> RealPortal {
    let (short, text) = match state {
        State::NotPluggedIn => (
            "Not plugged in",
            "Plug in a portal for PlayStation, Wii or Wii U to play with your real figures.",
        ),
        State::NeedsGettingReady => (
            "Needs getting ready",
            "Omoio can give you access to it, so your games can use it. Only a rule on this computer is added. The \
             portal itself doesn't change. Your password is asked first.",
        ),
        State::Ready => (
            "Ready",
            "Choose My own portal under Portal in the settings of each game you want to play with it. Unplug it to \
             use Omoio's portal menu.",
        ),
        State::NotAllReady => (
            "More than one portal is plugged in",
            "One is ready and another isn't. Leave in only the one you play with.",
        ),
        State::Replug => (
            "Unplug it and plug it in again",
            "The new access isn't there yet. Unplug the portal and plug it in again.",
        ),
        State::WrongKind => (
            "This portal won't work",
            "It is one for Xbox, or the one sold for PC and Mac with the first game. Games need a portal for \
             PlayStation, Wii or Wii U.",
        ),
        State::GameRuns => ("Not checked", "Omoio looks for your portal when no game is running."),
    };
    let more = if state == State::Ready { "Switch a wireless portal on first." } else { "" };
    RealPortal { state, short, text: text.to_string(), more: more.to_string(), can }
}

/// Tells the page of a portal plugged in (true) or pulled out (false), for as
/// long as Omoio runs. A look at sysfs every other second costs next to
/// nothing and needs no rights.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let names = || {
            let mut names: Vec<String> =
                portals_among(Path::new(DEVICES), Path::new(NODES)).into_iter().map(|portal| portal.name).collect();
            names.sort();
            names
        };
        let mut before = names();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = names();
            if now != before {
                let came = now.iter().any(|name| !before.contains(name));
                let _ = app.emit("portal-plugged", came);
                before = now;
            }
        }
    });
}

#[tauri::command]
pub async fn get_portal_ready(app: AppHandle) -> Result<RealPortal, String> {
    if CHANGING.swap(true, Ordering::SeqCst) {
        return Err("Omoio is already setting up the portal.".to_string());
    }
    let changing = Changing;
    debug_assert!(is_changing());
    tauri::async_runtime::spawn_blocking(move || {
        let _until_done = changing;
        if let Some(why) = crate::commands::portal_in_use(&app) {
            return Err(why);
        }
        if app.get_webview_window("main").is_some() {
            let _ = app.emit("portal-switching", ());
        }
        crate::pad_driver::put_rule_in_place("Portal")?;
        // udev takes a moment to hand the access over.
        for _ in 0..20 {
            if matches!(look().0, State::Ready) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let now = look();
        crate::omoio_log::line(&format!("Portal: the rule is in place, and the portal is now {:?}", now.0));
        Ok(match now.0 {
            // Its node was opened by no one new: plugging in again does.
            State::NeedsGettingReady => told((State::Replug, None)),
            _ => told(now),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// No button leads here on Linux, since `told` never offers it: there is no
/// driver to give back.
#[tauri::command]
pub async fn put_portal_back(app: AppHandle) -> Result<RealPortal, String> {
    Ok(super::real_portal(app))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_a_portal_that_can_be_opened_is_ready() {
        let dir = std::env::temp_dir().join(format!("omoio-real-portal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (devices, nodes) = (dir.join("devices"), dir.join("nodes"));
        let device = devices.join("1-7.1");
        std::fs::create_dir_all(&device).unwrap();
        std::fs::create_dir_all(nodes.join("001")).unwrap();
        let write = |name: &str, value: &str| std::fs::write(device.join(name), format!("{value}\n")).unwrap();
        let look = || state_of(&portals_among(&devices, &nodes));
        assert_eq!(look(), (State::NotPluggedIn, None));
        for (name, value) in [("idVendor", "1430"), ("idProduct", "0150"), ("busnum", "1"), ("devnum", "11")] {
            write(name, value);
        }
        assert_eq!(look(), (State::NeedsGettingReady, Some(Can::GetReady)), "no node to open");
        std::fs::write(nodes.join("001").join("011"), "").unwrap();
        assert_eq!(look(), (State::Ready, None));
        write("idProduct", "1f17");
        assert_eq!(look(), (State::WrongKind, None));
        write("idProduct", "0001");
        assert_eq!(look(), (State::NotPluggedIn, None), "another device of the maker");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
