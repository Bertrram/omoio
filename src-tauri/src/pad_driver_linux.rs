//! The Linux half of pad_driver.rs: what a friend's controller needs in a PS3
//! game is the kernel's uinput module and the right to make a device with it,
//! which our packages' udev rule gives. Installing puts that rule, and one
//! line that loads the module at every start, in place with `pkexec`, which
//! asks for the password.

use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

/// Where the driver stands. The page has the same in src/coop/types.ts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
#[allow(dead_code)]
pub enum Driver {
    Ready,
    /// uinput is there and this user may not use it.
    NoPermission,
    /// The kernel's uinput module isn't loaded, so there is no device.
    NoModule,
    Missing,
    Fetching { done: u64, total: u64 },
    Checking,
    Installing,
    Declined,
    WrongFile,
    NoConnection,
    Restart,
    Silent,
}

const RULE: &str = include_str!("../../packaging/linux/60-omoio-uinput.rules");
const RULE_FILE: &str = "/etc/udev/rules.d/60-omoio-uinput.rules";
const MODULES_FILE: &str = "/etc/modules-load.d/omoio-uinput.conf";

/// Where the device and the module are. A test has its own.
struct Places {
    device: PathBuf,
}

fn here() -> Places {
    Places { device: "/dev/uinput".into() }
}

fn state(places: &Places) -> Driver {
    match std::fs::OpenOptions::new().write(true).open(&places.device) {
        Ok(_) => Driver::Ready,
        Err(why) => match why.kind() {
            std::io::ErrorKind::NotFound => Driver::NoModule,
            std::io::ErrorKind::PermissionDenied => Driver::NoPermission,
            // ENODEV: the file is there and no module answers behind it.
            _ if why.raw_os_error() == Some(libc::ENODEV) => Driver::NoModule,
            _ => Driver::Silent,
        },
    }
}

/// What root runs: check required tools before changing anything, write the two
/// files with rollback on error, load uinput, and reload udev for uinput and
/// the devices named in the rule. Never exits with 126 or 127 so those codes
/// come only from pkexec itself. Every word of it is Omoio's own.
fn script(rule: &str) -> String {
    format!(
        "command -v modprobe >/dev/null 2>&1 || exit 2\n\
         command -v udevadm >/dev/null 2>&1 || exit 2\n\
         bk_rule=\"\"\n\
         bk_mod=\"\"\n\
         if [ -e {RULE_FILE} ]; then bk_rule=$(mktemp) || exit 1; cp -p {RULE_FILE} \"$bk_rule\" || exit 1; fi\n\
         if [ -e {MODULES_FILE} ]; then bk_mod=$(mktemp) || exit 1; cp -p {MODULES_FILE} \"$bk_mod\" || exit 1; fi\n\
         rollback() {{\n\
           if [ -n \"$bk_rule\" ]; then cp -p \"$bk_rule\" {RULE_FILE} 2>/dev/null || true; rm -f \"$bk_rule\"; else rm -f {RULE_FILE}; fi\n\
           if [ -n \"$bk_mod\" ]; then cp -p \"$bk_mod\" {MODULES_FILE} 2>/dev/null || true; rm -f \"$bk_mod\"; else rm -f {MODULES_FILE}; fi\n\
           udevadm control --reload-rules >/dev/null 2>&1 || true\n\
           exit 1\n\
         }}\n\
         mkdir -p /etc/udev/rules.d /etc/modules-load.d || rollback\n\
         cat > {RULE_FILE} <<'OMOIO_RULE' || rollback\n{rule}OMOIO_RULE\n\
         printf 'uinput\\n' > {MODULES_FILE} || rollback\n\
         chmod 0644 {RULE_FILE} {MODULES_FILE} || rollback\n\
         modprobe uinput || rollback\n\
         udevadm control --reload-rules || rollback\n\
         udevadm trigger --name-match=uinput --action=add || rollback\n\
         udevadm trigger --subsystem-match=usb --attr-match=idVendor=1430 --attr-match=idProduct=0150 --action=add || true\n\
         udevadm settle --timeout=10 || true\n\
         rm -f \"$bk_rule\" \"$bk_mod\"\n"
    )
}

/// How `pkexec` ended, as the page is told. 126 is a password window closed
/// and 127 one that was refused (pkexec(1)).
fn ended(code: Option<i32>, now: Driver) -> Driver {
    match code {
        Some(126 | 127) => Driver::Declined,
        Some(0) if now == Driver::Ready => Driver::Ready,
        _ => Driver::Silent,
    }
}

#[tauri::command]
pub async fn driver_state() -> Result<Driver, String> {
    Ok(state(&here()))
}

/// Puts the udev rule in place, saying how it goes with `driver` events.
#[tauri::command]
pub async fn driver_install(app: AppHandle) -> Result<(), String> {
    if state(&here()) == Driver::Ready {
        let _ = app.emit("driver", Driver::Ready);
        return Ok(());
    }
    let pkexec = ["/usr/bin/pkexec", "/bin/pkexec"].into_iter().find(|at| Path::new(at).exists()).ok_or(
        "This system has no pkexec, which asks for your password. Install it (it comes with polkit), then try again.",
    )?;
    let _ = app.emit("driver", Driver::Installing);
    tauri::async_runtime::spawn_blocking(move || {
        // pkexec starts its program with an environment of its own, so nothing
        // of an AppImage's goes with it.
        let ran = std::process::Command::new(pkexec).args(["/bin/sh", "-c", &script(RULE)]).status();
        let code = match &ran {
            Ok(status) => status.code(),
            Err(why) => {
                crate::omoio_log::line(&format!("The friend's controller: pkexec didn't start: {why}"));
                None
            }
        };
        let now = ended(code, state(&here()));
        crate::omoio_log::line(&format!("The friend's controller: setting up ended with {code:?}, {now:?}"));
        let _ = app.emit("driver", now);
    });
    Ok(())
}

/// The same rule for the player's own portal (real_portal_linux.rs), waiting
/// for the answer. `about` starts the log's lines.
pub(crate) fn put_rule_in_place(about: &str) -> Result<(), String> {
    let pkexec = ["/usr/bin/pkexec", "/bin/pkexec"].into_iter().find(|at| Path::new(at).exists()).ok_or(
        "This system has no pkexec, which asks for your password. Install it (it comes with polkit), then try again.",
    )?;
    let ran = std::process::Command::new(pkexec).args(["/bin/sh", "-c", &script(RULE)]).status();
    crate::omoio_log::line(&format!("{about}: putting the udev rule in place ended with {ran:?}"));
    match ran.ok().and_then(|status| status.code()) {
        Some(0) => Ok(()),
        Some(126 | 127) => Err("Your password wasn't given, so nothing was changed.".to_string()),
        _ => Err("Couldn't put the rule in place. Omoio's log on the Logs page says more.".to_string()),
    }
}

#[tauri::command]
pub async fn driver_cancel() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_device_that_is_not_there_or_not_allowed_is_told_apart() {
        let folder = std::env::temp_dir().join(format!("omoio-uinput-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let places = Places { device: folder.join("uinput") };
        assert_eq!(state(&places), Driver::NoModule);
        std::fs::write(&places.device, b"").unwrap();
        assert_eq!(state(&places), Driver::Ready);
        std::fs::set_permissions(&places.device, std::fs::Permissions::from_mode(0o000)).unwrap();
        // SAFETY: only returns a number. Root may write anything.
        if unsafe { libc::geteuid() } != 0 {
            assert_eq!(state(&places), Driver::NoPermission);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_rule_lets_the_user_at_the_screen_use_uinput() {
        let rule: Vec<&str> = RULE.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).collect();
        assert!(rule.contains(&r#"KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput""#));
        // The rest is for a player's own pads and portal, and gives no more
        // than the one at the screen their use.
        assert!(rule.iter().all(|line| line.ends_with(r#"TAG+="uaccess""#) || line.contains("static_node")), "{rule:?}");
    }

    /// The script is run by a shell as root, with its own places changed for
    /// ones in a scratch folder and the programs it calls written down.
    #[test]
    fn the_script_writes_both_files_and_loads_the_module_and_stops_at_a_failure() {
        let folder = std::env::temp_dir().join(format!("omoio-script-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for failing in [false, true] {
            let run = folder.join(format!("run-{failing}"));
            std::fs::create_dir_all(&run).unwrap();
            let inside = run.to_str().unwrap();
            // A rule that names no place, so the places below change only the script's.
            let script = script("the rule\n")
                .replace("/etc/", &format!("{inside}/etc/"))
                .replace("command -v modprobe >/dev/null 2>&1 || exit 2", "true")
                .replace("command -v udevadm >/dev/null 2>&1 || exit 2", "true")
                .replace("modprobe uinput", if failing { "false" } else { "echo modprobe uinput >> $LOG" })
                .replace("udevadm ", "echo udevadm >> $LOG ");
            let log = folder.join(format!("log-{failing}"));
            let status = std::process::Command::new("/bin/sh").args(["-c", &script]).env("LOG", &log).status().unwrap();
            assert_eq!(status.success(), !failing);
            if failing {
                assert!(!run.join("etc/udev/rules.d/60-omoio-uinput.rules").exists(), "rolled back");
                assert!(!run.join("etc/modules-load.d/omoio-uinput.conf").exists(), "rolled back");
                assert_ne!(status.code(), Some(127), "never misreported as pkexec decline");
            } else {
                let rule = std::fs::read_to_string(run.join("etc/udev/rules.d/60-omoio-uinput.rules")).unwrap();
                assert_eq!(rule, "the rule\n");
                let modules = std::fs::read_to_string(run.join("etc/modules-load.d/omoio-uinput.conf")).unwrap();
                assert_eq!(modules, "uinput\n");
                let did = std::fs::read_to_string(&log).unwrap_or_default();
                assert_eq!(did.lines().count(), 5, "{did}");
            }
        }
        // Pre-existing configuration must be restored verbatim on failure.
        let keep = folder.join("run-keep");
        std::fs::create_dir_all(keep.join("etc/udev/rules.d")).unwrap();
        std::fs::create_dir_all(keep.join("etc/modules-load.d")).unwrap();
        std::fs::write(keep.join("etc/udev/rules.d/60-omoio-uinput.rules"), "old rule\n").unwrap();
        std::fs::write(keep.join("etc/modules-load.d/omoio-uinput.conf"), "old mod\n").unwrap();
        let keep_script = script("new rule\n")
            .replace("/etc/", &format!("{}/etc/", keep.to_str().unwrap()))
            .replace("command -v modprobe >/dev/null 2>&1 || exit 2", "true")
            .replace("command -v udevadm >/dev/null 2>&1 || exit 2", "true")
            .replace("modprobe uinput", "false")
            .replace("udevadm ", "true ");
        let status = std::process::Command::new("/bin/sh").args(["-c", &keep_script]).status().unwrap();
        assert!(!status.success());
        assert_eq!(std::fs::read_to_string(keep.join("etc/udev/rules.d/60-omoio-uinput.rules")).unwrap(), "old rule\n");
        assert_eq!(std::fs::read_to_string(keep.join("etc/modules-load.d/omoio-uinput.conf")).unwrap(), "old mod\n");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn how_the_password_window_ended_is_told() {
        assert_eq!(ended(Some(0), Driver::Ready), Driver::Ready);
        assert_eq!(ended(Some(0), Driver::NoPermission), Driver::Silent, "it ran and nothing changed");
        assert_eq!(ended(Some(126), Driver::NoPermission), Driver::Declined);
        assert_eq!(ended(Some(127), Driver::NoModule), Driver::Declined);
        assert_eq!(ended(Some(1), Driver::NoModule), Driver::Silent);
        assert_eq!(ended(None, Driver::NoModule), Driver::Silent);
    }
}
