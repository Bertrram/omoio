//! Running somebody else's installer as administrator: only as its maker
//! signed it, and with nobody able to swap the file after it was checked.
//! Microsoft's runtime (vc_runtime.rs) and the controller driver
//! (pad_driver.rs) are installed this way. Omoio starts itself with permission
//! through here too, to change a portal's driver (real_portal.rs).

#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(windows)]
use windows::core::{w, HRESULT, HSTRING, PCWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE, HWND, WAIT_OBJECT_0};

/// Linux has no Authenticode and nothing of Omoio's to install this way, so
/// no file is ever taken for its maker's there, and nothing is run.
#[cfg(target_os = "linux")]
pub fn write_held(_: &Path, _: &[u8], _: &str) -> Result<std::fs::File, Refused> {
    Err(Refused::NotTheirs)
}

#[cfg(target_os = "linux")]
pub struct Running;

#[cfg(target_os = "linux")]
impl Running {
    pub fn ended(&self, _: Duration) -> Option<u32> {
        None
    }
}

#[cfg(target_os = "linux")]
pub fn run_elevated(_: &Path, _: &str, _: Option<isize>) -> Result<Running, NotStarted> {
    Err(NotStarted::Failed("nothing is installed this way on Linux".to_string()))
}

/// Why a file wasn't kept to be run.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The disk is full, or another program is in the way.
    CouldntKeep,
    /// It was changed since it was signed, nobody Windows trusts signed it,
    /// or it was somebody else.
    NotTheirs,
}

/// Why an installer didn't start.
#[derive(Debug)]
pub enum NotStarted {
    /// The player said no when Windows asked for permission.
    SaidNo,
    Failed(String),
}

/// Older than any installer the other user of this file is still running.
const AN_HOUR: Duration = Duration::from_secs(60 * 60);

/// Deletes the folders left where Omoio was closed, or gave up waiting, with
/// an installer still open. One that is open even now stays.
fn remove_left(temp: &Path, older: Duration) {
    for entry in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = name
            .to_str()
            .and_then(|name| name.strip_prefix("omoio-"))
            .is_some_and(|rest| rest.len() == 16 && rest.bytes().all(|b| b.is_ascii_hexdigit()));
        let old = || {
            let made = entry.metadata().ok().filter(|about| about.is_dir())?.modified().ok()?;
            Some(made.elapsed().ok()? >= older)
        };
        if ours && old() == Some(true) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// A folder of its own in the temporary folder, under a name no other
/// program can have made ready.
pub fn new_folder() -> std::io::Result<PathBuf> {
    use std::hash::{BuildHasher, RandomState};
    remove_left(&std::env::temp_dir(), AN_HOUR);
    let folder = std::env::temp_dir().join(format!("omoio-{:016x}", RandomState::new().hash_one(std::process::id())));
    std::fs::create_dir(&folder)?;
    Ok(folder)
}

#[cfg(windows)]
/// Writes the installer and gives it back held, if it is as `organisation`
/// signed it. Any program of the user's can write to the temporary folder,
/// and this one is about to be given administrator rights, so it is held from
/// before it is checked until it is done: nobody can change, replace or move
/// it meanwhile.
pub fn write_held(installer: &Path, bytes: &[u8], organisation: &str) -> Result<std::fs::File, Refused> {
    std::fs::write(installer, bytes).map_err(|_| Refused::CouldntKeep)?;
    let held = hold(installer).map_err(|_| Refused::CouldntKeep)?;
    // Read again through the held file: it could have been changed between
    // the write and the hold, into another program of the same maker's.
    let mut kept = Vec::new();
    std::io::Read::read_to_end(&mut &held, &mut kept).map_err(|_| Refused::CouldntKeep)?;
    if kept != bytes || !signed_by(installer, &held, organisation) {
        return Err(Refused::NotTheirs);
    }
    Ok(held)
}

#[cfg(windows)]
/// Opens a file so others can read and run it and nothing more.
pub fn hold(file: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(file)
}

#[cfg(windows)]
/// Whether Windows finds the file unchanged since it was signed, trusts who
/// signed it, and that is `organisation`, spelled as in the certificate.
fn signed_by(path: &Path, held: &std::fs::File, organisation: &str) -> bool {
    use windows::Win32::Security::Cryptography::{szOID_ORGANIZATION_NAME, CertGetNameStringW, CERT_NAME_ATTR_TYPE};
    use windows::Win32::Security::WinTrust::{
        WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2,
        WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
        WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    };

    let name = HSTRING::from(path);
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(name.as_ptr()),
        hFile: HANDLE(held.as_raw_handle()),
        ..Default::default()
    };
    let mut asked = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // Windows keeps what it found until it is told to close it, and the
    // signer's certificate is read from that, so every pointer followed here
    // is one it just gave, checked before use.
    unsafe {
        let trusted = WinVerifyTrust(HWND::default(), &mut action, (&raw mut asked).cast()) == 0;
        let mut signer = [0u16; 128];
        let mut length = 0;
        let found = WTHelperProvDataFromStateData(asked.hWVTStateData);
        if trusted && !found.is_null() {
            let chain = WTHelperGetProvSignerFromChain(found, 0, false, 0);
            if !chain.is_null() && (*chain).csCertChain > 0 {
                length = CertGetNameStringW(
                    (*(*chain).pasCertChain).pCert,
                    CERT_NAME_ATTR_TYPE,
                    0,
                    Some(szOID_ORGANIZATION_NAME.0.cast()),
                    Some(&mut signer),
                ) as usize;
            }
        }
        asked.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(HWND::default(), &mut action, (&raw mut asked).cast());
        // The length counts the zero that ends the name, and is 0 where nobody
        // was found.
        length > 1 && String::from_utf16_lossy(&signer[..length - 1]) == organisation
    }
}

#[cfg(windows)]
/// An installer that was started.
pub struct Running(OwnedHandle);

#[cfg(windows)]
impl Running {
    /// The code it ended with, waiting this long for it at most. `None` when
    /// it is still open.
    pub fn ended(&self, wait: Duration) -> Option<u32> {
        use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
        let process = HANDLE(self.0.as_raw_handle());
        let mut code = 0;
        // The process handle this owns, waited on and read.
        unsafe {
            (WaitForSingleObject(process, wait.as_millis() as u32) == WAIT_OBJECT_0
                && GetExitCodeProcess(process, &mut code).is_ok())
            .then_some(code)
        }
    }
}

#[cfg(windows)]
/// Starts the installer as administrator, its own windows showing. Windows
/// asks the user first, and this waits for the answer. `over` is the window
/// the question belongs to: without one Windows may leave it blinking in the
/// taskbar.
pub fn run_elevated(installer: &Path, parameters: &str, over: Option<isize>) -> Result<Running, NotStarted> {
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let file = HSTRING::from(installer);
    let parameters = HSTRING::from(parameters);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: HWND(over.unwrap_or(0) as *mut _),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // Fills in the struct handed over.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| {
        if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            NotStarted::SaidNo
        } else {
            NotStarted::Failed(error.to_string())
        }
    })?;
    if info.hProcess.is_invalid() {
        return Err(NotStarted::Failed("Windows gave no process".to_string()));
    }
    // A handle Windows opened for us, closed when `Running` goes.
    Ok(Running(unsafe { OwnedHandle::from_raw_handle(info.hProcess.0) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_left_from_before_is_deleted_and_nothing_else() {
        let temp = std::env::temp_dir().join(format!("omoio-left-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        let (left, other) = (temp.join("omoio-00ff00ff00ff00ff"), temp.join("omoio-left-by-a-test"));
        std::fs::create_dir_all(&left).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(left.join("setup.exe"), "x").unwrap();
        remove_left(&temp, AN_HOUR);
        assert!(left.is_dir(), "it may be in use");
        remove_left(&temp, Duration::ZERO);
        assert!(!left.exists() && other.is_dir());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[cfg(windows)]
    #[test]
    fn only_a_file_as_its_maker_signed_it_is_kept() {
        const MICROSOFT: &str = "Microsoft Corporation";
        let folder = new_folder().unwrap();
        assert_ne!(new_folder().map(|other| std::fs::remove_dir(&other).map(|()| other)).unwrap().unwrap(), folder);
        let file = folder.join("signed.exe");
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let mut bytes = std::fs::read(windows.join("explorer.exe")).unwrap();
        let held = write_held(&file, &bytes, MICROSOFT).unwrap();
        assert!(std::fs::write(&file, b"another program").is_err(), "it can't be changed once checked");
        assert!(std::fs::rename(&file, folder.join("moved.exe")).is_err());
        assert!(std::fs::rename(&folder, folder.with_extension("moved")).is_err());
        assert_eq!(write_held(&file, &bytes, MICROSOFT).unwrap_err(), Refused::CouldntKeep);
        drop(held);

        // Signed well, but by another. One changed byte. One nobody signed.
        // Only checked, so a broken check never starts them here.
        assert_eq!(write_held(&file, &bytes, "Microsoft").unwrap_err(), Refused::NotTheirs);
        assert_eq!(write_held(&file, &bytes, "").unwrap_err(), Refused::NotTheirs);
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        assert_eq!(write_held(&file, &bytes, MICROSOFT).unwrap_err(), Refused::NotTheirs);
        assert_eq!(write_held(&file, b"MZ nobody's", MICROSOFT).unwrap_err(), Refused::NotTheirs);
        assert_eq!(write_held(&file, b"MZ nobody's", "").unwrap_err(), Refused::NotTheirs);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
