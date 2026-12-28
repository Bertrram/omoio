//! Microsoft's Visual C++ runtime, which RPCS3, Cemu and Dolphin all need.
//!
//! Each is built with Visual Studio and links its C++ library as DLLs
//! (msvcp140.dll, vcruntime140.dll, vcruntime140_1.dll) that Windows doesn't
//! come with. Without them, starting the emulator puts up Windows' own "was
//! not found" box, one for each try, and the emulator never runs (issue #15).
//! Omoio itself doesn't need them: Tauri links the runtime into Omoio's own
//! program.
//!
//! The runtime's installer writes its version under
//! `HKLM\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64`. A program
//! built with Visual Studio 2022 17.10 or later can crash on a runtime older
//! than 14.40, the one that came with it, so an older one is updated too.
//! Where the key is missing but the DLLs are in System32, put there by some
//! other program's installer, they are taken as they are.
//!
//! The installer needs administrator rights, so Windows asks the user first.

use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::Mutex;

use crate::net::{answer, or_cancelled, stopped};
use crate::signed::{self, Refused};

/// Microsoft's own link to the newest x64 runtime for Visual Studio 2015 to
/// 2022 and later.
const INSTALLER_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
/// The oldest runtime the emulators are taken to run on: 14.40.
const OLDEST: (u32, u32) = (14, 40);

const DECLINED: &str = "The emulators need Microsoft's Visual C++ runtime, and it wasn't installed. Try again and choose Yes when Windows asks.";
/// What the download is called when it fails. The player asked for an
/// emulator, so it says why this comes first.
const RUNTIME: &str = "the Visual C++ runtime the emulators need";
const SENT_ELSEWHERE: &str = "The Visual C++ runtime the emulators need didn't come from Microsoft, so it wasn't used. A VPN, a firewall or a network's sign-in page may be in the way. Try again without it.";

const COULDNT_KEEP: &str = "Couldn't keep Microsoft's Visual C++ runtime installer.";
const NOT_MICROSOFTS: &str =
    "The Visual C++ runtime that was downloaded isn't as Microsoft signed it, so it wasn't run. Try again.";

/// Whether the runtime the emulators need is installed.
pub fn present() -> bool {
    // Linux emulators carry their libraries with them, so nothing is needed.
    if cfg!(target_os = "linux") {
        return true;
    }
    match installed_version() {
        Some(version) => new_enough(version),
        None => dlls_in_system32(),
    }
}

fn new_enough((major, minor): (u32, u32)) -> bool {
    (major, minor) >= OLDEST
}

/// Installs the runtime when it is missing or too old, asking Windows for
/// administrator rights, and waits for it. `say` hears how much of it is
/// downloaded and of how much. Stop is heard until Microsoft's installer
/// starts, which is the player's to close from then on.
pub async fn ensure(cancel: &Arc<AtomicBool>, say: impl Fn(u64, u64)) -> Result<(), String> {
    static TURNS: Turns = Turns::new();
    TURNS
        .take(cancel, present, async {
            let bytes = download(INSTALLER_URL, cancel, &say).await?;
            // How long installing takes nobody knows.
            say(0, 0);
            let cancel = cancel.clone();
            tauri::async_runtime::spawn_blocking(move || install(&bytes, &cancel)).await.map_err(|e| e.to_string())?
        })
        .await
}

/// Emulators being installed at once take turns at the runtime, so Windows
/// asks once.
struct Turns {
    /// How many turns failed, and what the last of them said.
    failed: AtomicU64,
    said: Mutex<String>,
}

impl Turns {
    const fn new() -> Self {
        Self { failed: AtomicU64::new(0), said: Mutex::const_new(String::new()) }
    }

    /// Runs `install` unless the runtime is there once the turn comes. A turn
    /// that failed while this one waited answers for it too, or a No to
    /// Windows would be followed by the same question for the next emulator.
    async fn take(
        &self,
        cancel: &AtomicBool,
        present: impl Fn() -> bool,
        install: impl Future<Output = Result<(), String>>,
    ) -> Result<(), String> {
        let before = self.failed.load(Ordering::Relaxed);
        let mut said = or_cancelled(cancel, self.said.lock()).await.ok_or("cancelled")?;
        if present() {
            return Ok(());
        }
        if self.failed.load(Ordering::Relaxed) != before {
            return Err(said.clone());
        }
        let ended = install.await;
        // One that was stopped says nothing of the others.
        if let Some(why) = ended.as_ref().err().filter(|why| *why != "cancelled") {
            *said = why.clone();
            self.failed.fetch_add(1, Ordering::Relaxed);
        }
        ended
    }
}

/// Runs the installer that was downloaded and waits for it.
fn install(bytes: &[u8], cancel: &AtomicBool) -> Result<(), String> {
    let folder = signed::new_folder().map_err(|_| COULDNT_KEEP.to_string())?;
    let ran = run_checked(&folder.join("vc_redist.x64.exe"), bytes, cancel);
    let _ = std::fs::remove_dir_all(&folder);
    ran?;
    if present() {
        Ok(())
    } else {
        Err("Microsoft's Visual C++ runtime didn't install. Restart the computer and try again.".to_string())
    }
}

/// Runs the installer only as Microsoft signed it.
fn run_checked(installer: &Path, bytes: &[u8], cancel: &AtomicBool) -> Result<(), String> {
    let _held = signed::write_held(installer, bytes, "Microsoft Corporation").map_err(|refused| match refused {
        Refused::CouldntKeep => COULDNT_KEEP.to_string(),
        Refused::NotTheirs => NOT_MICROSOFTS.to_string(),
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_string());
    }
    run_elevated(installer)
}

/// Downloads Microsoft's installer. Microsoft's link goes on to its download
/// servers, and the file is kept only when it came from one of them.
async fn download(url: &str, cancel: &AtomicBool, say: impl Fn(u64, u64)) -> Result<Vec<u8>, String> {
    let request = crate::net::client().get(url).header("User-Agent", "Omoio");
    let response = or_cancelled(cancel, answer("Microsoft", RUNTIME, request)).await.ok_or("cancelled")??;
    if !from_microsoft(response.url()) {
        let host = response.url().host_str().unwrap_or("nowhere");
        crate::omoio_log::line(&format!("{RUNTIME}: the download led to {host}, not to Microsoft"));
        return Err(SENT_ELSEWHERE.to_string());
    }
    let total = response.content_length().unwrap_or(0);
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = or_cancelled(cancel, stream.next()).await.ok_or("cancelled")? {
        bytes.extend_from_slice(&chunk.map_err(|why| stopped(RUNTIME, why))?);
        say(bytes.len() as u64, total);
    }
    Ok(bytes)
}

fn from_microsoft(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|host| host == "microsoft.com" || host.ends_with(".microsoft.com"))
}

/// The installed runtime's major and minor version, from what its installer
/// wrote. `None` when it wrote nothing, or says it is not installed.
#[cfg(windows)]
fn installed_version() -> Option<(u32, u32)> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};

    let read = |value: PCWSTR| -> Option<u32> {
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // Fills in the u32 handed over, of the size given.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64"),
                value,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut data as *mut u32).cast()),
                Some(&mut size),
            )
        };
        (status == ERROR_SUCCESS).then_some(data)
    };
    if read(w!("Installed"))? != 1 {
        return None;
    }
    Some((read(w!("Major"))?, read(w!("Minor"))?))
}

#[cfg(not(windows))]
fn installed_version() -> Option<(u32, u32)> {
    None
}

#[cfg(windows)]
fn dlls_in_system32() -> bool {
    let Some(windows) = std::env::var_os("SystemRoot") else {
        return false;
    };
    let system32 = Path::new(&windows).join("System32");
    ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]
        .iter()
        .all(|dll| system32.join(dll).is_file())
}

#[cfg(not(windows))]
fn dlls_in_system32() -> bool {
    true
}

/// Runs the installer as administrator, with its own progress window and no
/// restart, and waits for it. Windows asks the user first.
fn run_elevated(installer: &Path) -> Result<(), String> {
    /// What the installer ends with when all went well, when a newer runtime
    /// was there already, and when it wants a restart it was told not to do.
    const DONE: [u32; 3] = [0, 1638, 3010];
    /// Long enough for a slow machine, short enough not to wait for ever on
    /// an installer that hangs.
    const TEN_MINUTES: Duration = Duration::from_secs(10 * 60);

    let running =
        signed::run_elevated(installer, "/install /passive /norestart", None).map_err(|_| DECLINED.to_string())?;
    match running.ended(TEN_MINUTES) {
        Some(code) if DONE.contains(&code) => Ok(()),
        Some(code) => {
            Err(format!("Microsoft's Visual C++ runtime didn't install (code {code}). Install it from {INSTALLER_URL} or try again."))
        }
        None => {
            Err("Microsoft's Visual C++ runtime is taking too long to install. Try again once it has finished.".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_no_answers_for_every_emulator_that_waited() {
        tauri::async_runtime::block_on(async {
            let turns = Turns::new();
            let go = AtomicBool::new(false);
            let asked = AtomicU64::new(0);
            let says = |answer: &'static str| {
                let asked = &asked;
                async move {
                    asked.fetch_add(1, Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    Err(answer.to_string())
                }
            };
            let missing = || false;

            let (first, second) = futures_util::join!(turns.take(&go, missing, says("no")), turns.take(&go, missing, says("no")));
            assert_eq!((first, second), (Err("no".to_string()), Err("no".to_string())));
            assert_eq!(asked.load(Ordering::Relaxed), 1);

            // Try again asks again.
            let _ = turns.take(&go, missing, says("no")).await;
            assert_eq!(asked.load(Ordering::Relaxed), 2);

            // Stopping one is no answer for the next.
            let (stopped, next) =
                futures_util::join!(turns.take(&go, missing, says("cancelled")), turns.take(&go, missing, says("no")));
            assert_eq!((stopped, next), (Err("cancelled".to_string()), Err("no".to_string())));
            assert_eq!(asked.load(Ordering::Relaxed), 4);

            // One stopped while it waits doesn't wait for its turn.
            let stop = AtomicBool::new(true);
            let _held = turns.said.lock().await;
            assert_eq!(turns.take(&stop, missing, says("no")).await, Err("cancelled".to_string()));
        });
    }

    #[test]
    fn a_runtime_from_before_visual_studio_17_10_is_too_old() {
        assert!(!new_enough((14, 38)));
        assert!(!new_enough((14, 0)));
        assert!(new_enough((14, 40)));
        assert!(new_enough((14, 44)));
        assert!(new_enough((15, 0)));
    }

    #[test]
    fn a_download_in_the_way_of_something_blames_no_connection() {
        let ask = |says: &'static [u8]| {
            let url = crate::net::tests::silent_server(says);
            tauri::async_runtime::block_on(download(&url, &AtomicBool::new(false), |_, _| {})).unwrap_err()
        };
        let refused = ask(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 2\r\n\r\nno");
        assert!(refused.starts_with("Microsoft isn't handing out the Visual C++ runtime"), "{refused}");
        // A filter's own page, in place of Microsoft's file.
        assert_eq!(ask(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nno"), SENT_ELSEWHERE);
        let log = std::fs::read_to_string(crate::omoio_log::path().unwrap()).unwrap();
        assert!(log.contains("the download led to 127.0.0.1, not to Microsoft"));
    }

    #[test]
    fn the_installer_is_kept_only_from_microsoft() {
        let url = |text: &str| reqwest::Url::parse(text).unwrap();
        assert!(from_microsoft(&url("https://download.visualstudio.microsoft.com/download/pr/x/vc_redist.x64.exe")));
        assert!(!from_microsoft(&url("http://download.visualstudio.microsoft.com/vc_redist.x64.exe")));
        assert!(!from_microsoft(&url("https://microsoft.com.example.org/vc_redist.x64.exe")));
        assert!(!from_microsoft(&url("https://notmicrosoft.com/vc_redist.x64.exe")));
    }
}
