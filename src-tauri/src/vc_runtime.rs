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

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Microsoft's own link to the newest x64 runtime for Visual Studio 2015 to
/// 2022 and later.
const INSTALLER_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
/// The oldest runtime the emulators are taken to run on: 14.40.
const OLDEST: (u32, u32) = (14, 40);

const DECLINED: &str = "The emulators need Microsoft's Visual C++ runtime, and it wasn't installed. Try again and choose Yes when Windows asks.";
const OFFLINE: &str = "Couldn't download Microsoft's Visual C++ runtime, which the emulators need. Check the internet connection and try again.";

const COULDNT_KEEP: &str = "Couldn't keep Microsoft's Visual C++ runtime installer.";
const NOT_MICROSOFTS: &str =
    "The Visual C++ runtime that was downloaded isn't as Microsoft signed it, so it wasn't run. Try again.";

/// Whether the runtime the emulators need is installed.
pub fn present() -> bool {
    match installed_version() {
        Some(version) => new_enough(version),
        None => dlls_in_system32(),
    }
}

fn new_enough((major, minor): (u32, u32)) -> bool {
    (major, minor) >= OLDEST
}

/// Installs the runtime when it is missing or too old, asking Windows for
/// administrator rights, and waits for it. Blocks, so it is called off the
/// window's thread.
pub fn ensure() -> Result<(), String> {
    // Two emulators being installed at once ask once.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    if present() {
        return Ok(());
    }
    let bytes = tauri::async_runtime::block_on(download())?;
    let folder = new_folder()?;
    let ran = run_checked(&folder.join("vc_redist.x64.exe"), &bytes);
    let _ = std::fs::remove_dir_all(&folder);
    ran?;
    if present() {
        Ok(())
    } else {
        Err("Microsoft's Visual C++ runtime didn't install. Restart the computer and try again.".to_string())
    }
}

/// `ensure` from an async command, on a thread of its own.
pub async fn ensure_async() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(ensure).await.map_err(|e| e.to_string())?
}

/// A folder of its own in the temporary folder, under a name no other
/// program can have made ready.
fn new_folder() -> Result<PathBuf, String> {
    use std::hash::{BuildHasher, RandomState};
    let folder = std::env::temp_dir().join(format!("omoio-{:016x}", RandomState::new().hash_one(std::process::id())));
    std::fs::create_dir(&folder).map_err(|_| COULDNT_KEEP.to_string())?;
    Ok(folder)
}

/// Runs the installer only as Microsoft signed it.
fn run_checked(installer: &Path, bytes: &[u8]) -> Result<(), String> {
    let _held = write_checked(installer, bytes)?;
    run_elevated(installer)
}

/// Writes the installer and gives it back held, if it is as Microsoft signed
/// it. Any program of the user's can write to the temporary folder, and this
/// one is about to be given administrator rights, so it is held from before
/// it is checked until it is done: nobody can change, replace or move it
/// meanwhile.
fn write_checked(installer: &Path, bytes: &[u8]) -> Result<std::fs::File, String> {
    std::fs::write(installer, bytes).map_err(|_| COULDNT_KEEP.to_string())?;
    let held = hold(installer).map_err(|_| COULDNT_KEEP.to_string())?;
    if !signed_by_microsoft(installer, &held) {
        return Err(NOT_MICROSOFTS.to_string());
    }
    Ok(held)
}

/// Opens a file so others can read and run it and nothing more.
#[cfg(windows)]
fn hold(file: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(file)
}

#[cfg(not(windows))]
fn hold(file: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(file)
}

/// Whether Windows finds the file unchanged since it was signed, trusts who
/// signed it, and that is Microsoft.
#[cfg(windows)]
fn signed_by_microsoft(path: &Path, held: &std::fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows::core::HSTRING;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HANDLE, HWND};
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
        // The length counts the zero that ends the name.
        String::from_utf16_lossy(&signer[..length.saturating_sub(1)]) == "Microsoft Corporation"
    }
}

#[cfg(not(windows))]
fn signed_by_microsoft(_path: &Path, _held: &std::fs::File) -> bool {
    false
}

/// Downloads Microsoft's installer. Microsoft's link goes on to its download
/// servers, and the file is kept only when it came from one of them.
async fn download() -> Result<Vec<u8>, String> {
    let response = reqwest::Client::new()
        .get(INSTALLER_URL)
        .header("User-Agent", "Omoio")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| OFFLINE.to_string())?;
    if !from_microsoft(response.url()) {
        return Err(OFFLINE.to_string());
    }
    Ok(response.bytes().await.map_err(|_| OFFLINE.to_string())?.to_vec())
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
#[cfg(windows)]
fn run_elevated(installer: &Path) -> Result<(), String> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// What the installer ends with when all went well, when a newer runtime
    /// was there already, and when it wants a restart it was told not to do.
    const DONE: [u32; 3] = [0, 1638, 3010];
    /// Long enough for a slow machine, short enough not to wait for ever on
    /// an installer that hangs.
    const TEN_MINUTES: u32 = 10 * 60 * 1000;

    let file = HSTRING::from(installer);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: w!("/install /passive /norestart"),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // Fills in the struct handed over. Fails when the user says no.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|_| DECLINED.to_string())?;
    if info.hProcess.is_invalid() {
        return Err(DECLINED.to_string());
    }
    let mut code = u32::MAX;
    // The process handle asked for above, waited on, read and closed.
    let finished = unsafe {
        let finished = WaitForSingleObject(info.hProcess, TEN_MINUTES) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code).is_ok();
        let _ = CloseHandle(info.hProcess);
        finished
    };
    if !finished {
        return Err("Microsoft's Visual C++ runtime is taking too long to install. Try again once it has finished.".to_string());
    }
    if DONE.contains(&code) {
        Ok(())
    } else {
        Err(format!("Microsoft's Visual C++ runtime didn't install (code {code}). Try again, or install it from {INSTALLER_URL}"))
    }
}

#[cfg(not(windows))]
fn run_elevated(_installer: &Path) -> Result<(), String> {
    Err("Only supported on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runtime_from_before_visual_studio_17_10_is_too_old() {
        assert!(!new_enough((14, 38)));
        assert!(!new_enough((14, 0)));
        assert!(new_enough((14, 40)));
        assert!(new_enough((14, 44)));
        assert!(new_enough((15, 0)));
    }

    #[test]
    fn only_a_file_as_microsoft_signed_it_is_run() {
        let folder = new_folder().unwrap();
        assert_ne!(new_folder().map(|other| std::fs::remove_dir(&other).map(|()| other)).unwrap().unwrap(), folder);
        let file = folder.join("signed.exe");
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let mut bytes = std::fs::read(windows.join("explorer.exe")).unwrap();
        let held = write_checked(&file, &bytes).unwrap();
        assert!(std::fs::write(&file, b"another program").is_err(), "it can't be changed once checked");
        assert!(std::fs::rename(&file, folder.join("moved.exe")).is_err());
        assert!(std::fs::rename(&folder, folder.with_extension("moved")).is_err());
        drop(held);

        // One changed byte, and one nobody signed. Only checked, so a broken
        // check never starts them here.
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        assert_eq!(write_checked(&file, &bytes).unwrap_err(), NOT_MICROSOFTS);
        assert_eq!(write_checked(&file, b"MZ nobody's").unwrap_err(), NOT_MICROSOFTS);
        let _ = std::fs::remove_dir_all(&folder);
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
