//! The Windows driver a friend's controller needs in a PS3 game: whether it
//! is there, and getting it from its makers when the host asks for it.
//!
//! It is ViGEmBus by Nefarius Software Solutions, BSD-3-Clause. It lets a
//! program plug in an Xbox 360 pad that isn't there, which RPCS3 reads like
//! any other. 1.22.0 of 2 November 2023 is the last: its makers have stopped,
//! so nobody will mend it again.
//!
//! Omoio never brings it along and never installs it unasked. On the
//! player's press it downloads the makers' own installer from their GitHub
//! release, runs it only if it is that very file, and shows its windows, not
//! a silent install. A ViGEmBus that is there already is used as it is, never
//! updated: its makers say an update over an older one goes wrong the first
//! time (the release's own notes). It stays when Omoio is uninstalled, since
//! other programs may use it.
//!
//! Whether it is there is asked of the driver itself, as the makers' own
//! library asks (`vigem_connect` in ViGEmClient.cpp), and never read from how
//! the installer ended.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};

use crate::net::or_cancelled;
use crate::omoio_log;
use crate::signed::{self, NotStarted, Refused};

/// Where the driver stands. Sent with every `driver` event while it is being
/// installed. The page has the same in src/coop/types.ts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Driver {
    /// It answers.
    Ready,
    Missing,
    /// In bytes.
    Fetching { done: u64, total: u64 },
    Checking,
    /// The makers' installer is open, or Windows is asking for permission.
    Installing,
    /// The player said no to Windows or closed the installer, or it couldn't
    /// start. Nothing was installed.
    Declined,
    /// What came isn't the file the makers published, and was deleted.
    WrongFile,
    NoConnection,
    /// Windows has to restart first.
    Restart,
    /// It was installed and doesn't answer.
    Silent,
}

/// The one installer Omoio runs.
struct Installer<'a> {
    url: &'a str,
    size: u64,
    sha256: &'a str,
    /// The organisation in the certificate it is signed with.
    maker: &'a str,
}

/// GitHub gives no fingerprint for this file. This one was computed from it
/// on 23 December 2026, after Windows found its signature valid, and is the
/// one Microsoft's winget has for the same address.
const VIGEMBUS: Installer<'static> = Installer {
    url: "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe",
    size: 6_278_576,
    sha256: "89220a7865076b342892f98865f3499fb7c4cfd673159e89d352c360fd014c6a",
    maker: "Nefarius Software Solutions e.U.",
};

/// What the install under way last said. `None` when there is none.
static UNDER_WAY: Mutex<Option<Driver>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn under_way() -> MutexGuard<'static, Option<Driver>> {
    UNDER_WAY.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command]
pub async fn driver_state() -> Result<Driver, String> {
    let now = *under_way();
    Ok(now.unwrap_or_else(look))
}

/// Downloads the makers' installer, checks it and starts it. Resolves once
/// that has begun, and the rest comes as `driver` events. A second press
/// while it runs changes nothing.
#[tauri::command]
pub async fn driver_install(app: AppHandle) -> Result<(), String> {
    {
        let mut now = under_way();
        if now.is_some() {
            return Ok(());
        }
        let there = look();
        if there != Driver::Missing {
            let _ = app.emit("driver", there);
            return Ok(());
        }
        CANCEL.store(false, Ordering::Relaxed);
        *now = Some(Driver::Fetching { done: 0, total: VIGEMBUS.size });
    }
    tauri::async_runtime::spawn(async move {
        let end = install(&app).await;
        omoio_log::line(&format!("Controller driver: the install ended with {end:?}"));
        // Emptied first: the page may ask again as soon as it hears.
        let before = under_way().take();
        if before != Some(end) {
            let _ = app.emit("driver", end);
        }
    });
    Ok(())
}

/// Stops the download. An installer that has started is the player's to
/// close.
#[tauri::command]
pub async fn driver_cancel() -> Result<(), String> {
    CANCEL.store(true, Ordering::Relaxed);
    Ok(())
}

async fn install(app: &AppHandle) -> Driver {
    let say = {
        let app = app.clone();
        move |driver: Driver| {
            *under_way() = Some(driver);
            let _ = app.emit("driver", driver);
        }
    };
    say(Driver::Fetching { done: 0, total: VIGEMBUS.size });
    let bytes = match fetch(&VIGEMBUS, &CANCEL, &say).await {
        Ok(bytes) => bytes,
        Err(end) => return end,
    };
    say(Driver::Checking);
    let window = app.get_webview_window("main").and_then(|window| window.hwnd().ok()).map(|hwnd| hwnd.0 as isize);
    tauri::async_runtime::spawn_blocking(move || {
        run_checked(&VIGEMBUS, &bytes, &CANCEL, |installer| {
            say(Driver::Installing);
            start_and_wait(installer, window, &say)
        })
    })
    .await
    .unwrap_or(Driver::Declined)
}

/// Downloads the installer. Given up on as soon as it is longer than it
/// should be.
async fn fetch(from: &Installer<'_>, cancel: &AtomicBool, say: &impl Fn(Driver)) -> Result<Vec<u8>, Driver> {
    let failed = |error: reqwest::Error| {
        omoio_log::line(&format!("Controller driver: the download failed: {error}"));
        Driver::NoConnection
    };
    let request = crate::net::client().get(from.url).header("User-Agent", "Omoio").send();
    let answer = or_cancelled(cancel, request)
        .await
        .ok_or(Driver::Missing)?
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?;
    let mut stream = answer.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = or_cancelled(cancel, stream.next()).await.ok_or(Driver::Missing)? {
        bytes.extend_from_slice(&chunk.map_err(failed)?);
        let done = bytes.len() as u64;
        if done > from.size {
            return Err(Driver::WrongFile);
        }
        say(Driver::Fetching { done, total: from.size });
    }
    Ok(bytes)
}

/// Hands the installer to `start` only if it is the file its makers
/// published, held so it stays that file, and deletes it afterwards.
fn run_checked(expected: &Installer, bytes: &[u8], cancel: &AtomicBool, start: impl FnOnce(&Path) -> Driver) -> Driver {
    let sha256: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    if bytes.len() as u64 != expected.size || sha256 != expected.sha256 {
        omoio_log::line(&format!("Controller driver: got {} bytes with SHA-256 {sha256}, not run", bytes.len()));
        return Driver::WrongFile;
    }
    let folder = match signed::new_folder() {
        Ok(folder) => folder,
        Err(error) => {
            omoio_log::line(&format!("Controller driver: no folder for the installer: {error}"));
            return Driver::Declined;
        }
    };
    let installer = folder.join("ViGEmBus.exe");
    let end = match signed::write_held(&installer, bytes, expected.maker) {
        Ok(_held) if cancel.load(Ordering::Relaxed) => Driver::Missing,
        Ok(_held) => start(&installer),
        Err(Refused::NotTheirs) => {
            omoio_log::line("Controller driver: the installer isn't as its makers signed it, not run");
            Driver::WrongFile
        }
        Err(Refused::CouldntKeep) => {
            omoio_log::line("Controller driver: couldn't keep the installer");
            Driver::Declined
        }
    };
    let _ = std::fs::remove_dir_all(&folder);
    end
}

/// Starts the makers' installer and stays with it until it is closed. The
/// host can go on as soon as the driver answers, which may be before that.
fn start_and_wait(installer: &Path, window: Option<isize>, say: &impl Fn(Driver)) -> Driver {
    let running = match signed::run_elevated(installer, "", window) {
        Ok(running) => running,
        Err(NotStarted::SaidNo) => return Driver::Declined,
        Err(NotStarted::Failed(why)) => {
            omoio_log::line(&format!("Controller driver: the installer didn't start: {why}"));
            return Driver::Declined;
        }
    };
    let mut told = false;
    let code = loop {
        if let Some(code) = running.ended(Duration::from_secs(1)) {
            break code;
        }
        if !told && open().is_some() {
            told = true;
            say(Driver::Ready);
        }
    };
    omoio_log::line(&format!("Controller driver: the installer ended with code {code}"));
    // Windows may still be starting it.
    for _ in 0..5 {
        if look() != Driver::Silent {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    after_installer(look(), code)
}

/// What to say once the installer has closed. The driver's own answer
/// decides. The code only tells which kind of restart to speak of.
fn after_installer(found: Driver, code: u32) -> Driver {
    /// Windows Installer's own: a restart is needed, and one has begun. That
    /// the makers' installer passes them on is a guess.
    const RESTART: [u32; 2] = [3010, 1641];
    match found {
        Driver::Ready => Driver::Ready,
        _ if RESTART.contains(&code) => Driver::Restart,
        Driver::Missing => Driver::Declined,
        other => other,
    }
}

/// Whether the driver answers, is installed without answering, or isn't
/// there.
fn look() -> Driver {
    if open().is_some() {
        Driver::Ready
    } else if installed() {
        Driver::Silent
    } else {
        Driver::Missing
    }
}

/// Whether Windows has a device that runs on it, working or not. The service
/// is called this in ViGEmBus.inf.
fn installed() -> bool {
    use windows::core::w;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_ID_List_SizeW, CM_GETIDLIST_FILTER_PRESENT, CM_GETIDLIST_FILTER_SERVICE, CR_SUCCESS,
    };
    let mut size = 0;
    // Fills in the number handed over. A list of none is the zero that ends
    // it.
    let found = unsafe {
        CM_Get_Device_ID_List_SizeW(&mut size, w!("ViGEmBus"), CM_GETIDLIST_FILTER_SERVICE | CM_GETIDLIST_FILTER_PRESENT)
    };
    found == CR_SUCCESS && size > 1
}

/// Opens the driver, if it is there and speaks the version Omoio does. What
/// is plugged in through it goes away when this is closed, also when Omoio
/// dies. Opened for overlapped calls, so one can wait while another is sent.
pub fn open() -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE};
    interfaces().into_iter().find_map(|path| {
        let bus = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .custom_flags(FILE_FLAG_OVERLAPPED.0)
            .open(path)
            .ok()?;
        speaks_our_version(&bus).then_some(bus)
    })
}

/// The driver's addresses, of which there is one or none.
fn interfaces() -> Vec<String> {
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
    };
    /// `GUID_DEVINTERFACE_BUSENUM_VIGEM` in the makers' BusShared.h.
    const VIGEM: GUID = GUID::from_u128(0x96e42b22_f5e9_42f8_b043_ed0f932f014f);

    let mut size = 0;
    // The first call says how much room the second needs, and the second is
    // given that much. One that came in between makes it fail, and the next
    // look finds it.
    let list = unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut size, &VIGEM, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT)
            != CR_SUCCESS
        {
            return Vec::new();
        }
        let mut list = vec![0u16; size as usize];
        if CM_Get_Device_Interface_ListW(&VIGEM, PCWSTR::null(), &mut list, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return Vec::new();
        }
        list
    };
    list.split(|&unit| unit == 0).filter(|path| !path.is_empty()).map(String::from_utf16_lossy).collect()
}

/// Asks the driver whether it speaks version 1, the only one there has been.
fn speaks_our_version(bus: &std::fs::File) -> bool {
    // `VIGEM_CHECK_VERSION`: its own size, then the version.
    let question = [8, 0, 0, 0, 1, 0, 0, 0];
    ask(bus, CHECK_VERSION, &question, &mut [], Duration::from_secs(2)).is_ok()
}

/// The number of one of the driver's calls: device type 0x2A, data passed by
/// copy, and the access it needs, 2 to write and 3 to read as well
/// (`BUSENUM_W_IOCTL` and `BUSENUM_RW_IOCTL` in BusShared.h).
pub const fn call(function: u32, access: u32) -> u32 {
    0x2A << 16 | access << 14 | function << 2
}

/// `IOCTL_VIGEM_CHECK_VERSION`.
const CHECK_VERSION: u32 = call(0x803, 2);

/// Makes one call to the driver and waits for its answer, which goes in
/// `answer`. One it hasn't answered `within` that time is called off, and is
/// an error like any other.
pub fn ask(
    bus: &std::fs::File,
    what: u32,
    question: &[u8],
    answer: &mut [u8],
    within: Duration,
) -> windows::core::Result<()> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::core::{HRESULT, PCWSTR};
    use windows::Win32::Foundation::{ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};

    let handle = HANDLE(bus.as_raw_handle());
    // Windows writes to `answer` and `call` until the call is over, so this
    // waits for that before it returns, also after calling it off.
    unsafe {
        let done = CreateEventW(None, true, false, PCWSTR::null())?;
        let _closed_at_the_end = OwnedHandle::from_raw_handle(done.0);
        let mut call = OVERLAPPED { hEvent: done, ..Default::default() };
        let asked = DeviceIoControl(
            handle,
            what,
            Some(question.as_ptr().cast()),
            question.len() as u32,
            (!answer.is_empty()).then_some(answer.as_mut_ptr().cast()),
            answer.len() as u32,
            None,
            Some(&mut call),
        );
        if let Err(error) = asked {
            if error.code() != HRESULT::from_win32(ERROR_IO_PENDING.0) {
                return Err(error);
            }
            if WaitForSingleObject(done, within.as_millis() as u32) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(handle, Some(&call));
            }
        }
        let mut sent = 0;
        GetOverlappedResult(handle, &call, &mut sent, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    static NEVER: AtomicBool = AtomicBool::new(false);

    #[test]
    fn the_page_reads_it_as_it_is_written() {
        let json = |driver| serde_json::to_string(&driver).unwrap();
        assert_eq!(json(Driver::Fetching { done: 1, total: 2 }), r#"{"state":"fetching","done":1,"total":2}"#);
        assert_eq!(json(Driver::WrongFile), r#"{"state":"wrong-file"}"#);
    }

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// How it ended, and whether the installer was started.
    fn tried(bytes: &[u8], size: u64, sha256: &str, maker: &str, cancel: bool) -> (Driver, bool) {
        let mut started = None;
        let expected = Installer { url: "", size, sha256, maker };
        let end = run_checked(&expected, bytes, &AtomicBool::new(cancel), |installer| {
            assert_eq!(std::fs::read(installer).unwrap(), bytes);
            assert!(std::fs::write(installer, b"another program").is_err(), "it can't be changed while it runs");
            started = Some(installer.to_path_buf());
            Driver::Ready
        });
        if let Some(installer) = &started {
            assert!(!installer.parent().unwrap().exists(), "it is deleted afterwards");
        }
        (end, started.is_some())
    }

    #[test]
    fn only_the_makers_own_file_is_ever_started() {
        const MICROSOFT: &str = "Microsoft Corporation";
        let explorer = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
        let signed = std::fs::read(explorer).unwrap();
        let (size, hash) = (signed.len() as u64, sha256(&signed));
        assert_eq!(tried(&signed, size, &hash, MICROSOFT, false), (Driver::Ready, true));

        assert_eq!(tried(&signed, size + 1, &hash, MICROSOFT, false), (Driver::WrongFile, false), "wrong size");
        assert_eq!(tried(&signed, size, VIGEMBUS.sha256, MICROSOFT, false), (Driver::WrongFile, false), "wrong hash");
        assert_eq!(tried(&signed, size, &hash, VIGEMBUS.maker, false), (Driver::WrongFile, false), "signed by another");
        let nobodys = b"MZ nobody's";
        let hash_of_nobodys = sha256(nobodys);
        assert_eq!(tried(nobodys, 11, &hash_of_nobodys, VIGEMBUS.maker, false), (Driver::WrongFile, false), "unsigned");
        assert_eq!(tried(&signed, size, &hash, MICROSOFT, true), (Driver::Missing, false), "Cancel while it was checked");
    }

    /// A server that gives one answer and closes.
    fn server(answer: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 1024]);
            let _ = stream.write_all(&answer);
        });
        url
    }

    fn fetched(answer: &str, size: u64, cancel: bool) -> (Result<Vec<u8>, Driver>, Option<Driver>) {
        let url = server(answer.as_bytes().to_vec());
        let from = Installer { url: &url, size, sha256: "", maker: "" };
        let last = std::cell::Cell::new(None);
        let cancel = AtomicBool::new(cancel);
        let got = tauri::async_runtime::block_on(fetch(&from, &cancel, &|driver| last.set(Some(driver))));
        (got, last.get())
    }

    #[test]
    fn a_download_ends_in_words_for_what_went_wrong() {
        let whole = "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
        assert_eq!(fetched(whole, 5, false), (Ok(b"hello".to_vec()), Some(Driver::Fetching { done: 5, total: 5 })));
        assert_eq!(fetched(whole, 4, false).0, Err(Driver::WrongFile), "longer than it should be");
        assert_eq!(fetched(whole, 5, true).0, Err(Driver::Missing), "Cancel leads back to the button");
        let cut = "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhello";
        assert_eq!(fetched(cut, 9, false).0, Err(Driver::NoConnection));
        assert_eq!(fetched("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n", 5, false).0, Err(Driver::NoConnection));
        let nobody = Installer { url: "http://127.0.0.1:1", ..VIGEMBUS };
        assert_eq!(tauri::async_runtime::block_on(fetch(&nobody, &NEVER, &|_| {})), Err(Driver::NoConnection));
    }

    #[test]
    fn the_drivers_own_answer_decides_over_the_installers_code() {
        assert_eq!(after_installer(Driver::Ready, 1603), Driver::Ready);
        assert_eq!(after_installer(Driver::Ready, 3010), Driver::Ready);
        assert_eq!(after_installer(Driver::Silent, 3010), Driver::Restart);
        assert_eq!(after_installer(Driver::Missing, 1641), Driver::Restart);
        assert_eq!(after_installer(Driver::Silent, 0), Driver::Silent);
        assert_eq!(after_installer(Driver::Missing, 1602), Driver::Declined, "the player closed it");
        assert_eq!(after_installer(Driver::Missing, 0), Driver::Declined);
    }

    /// Looks at the driver on this PC and says what it found. Plugs nothing
    /// in.
    #[test]
    #[ignore = "needs ViGEmBus installed"]
    fn a_driver_that_is_there_answers() {
        assert!(installed());
        assert_eq!(look(), Driver::Ready);
    }

    /// OMOIO_DRIVER_INSTALLER names the makers' installer, fetched by hand.
    /// It is checked and never started.
    #[test]
    #[ignore = "needs the makers' installer"]
    fn the_makers_installer_is_the_one_omoio_expects() {
        let bytes = std::fs::read(std::env::var_os("OMOIO_DRIVER_INSTALLER").unwrap()).unwrap();
        let mut passed = false;
        run_checked(&VIGEMBUS, &bytes, &NEVER, |_| {
            passed = true;
            Driver::Missing
        });
        assert!(passed);
    }
}
