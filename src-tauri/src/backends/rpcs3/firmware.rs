use std::path::{Path, PathBuf};
use tauri::AppHandle;

const PUP_MAGIC: &[u8] = b"SCEUF\0\0\0";

fn dev_flash_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::install_dir(app)?.join("dev_flash"))
}

pub fn detect_version(app: &AppHandle) -> Option<String> {
    let path = dev_flash_dir(app)
        .ok()?
        .join("vsh")
        .join("etc")
        .join("version.txt");
    parse_version(&std::fs::read_to_string(path).ok()?)
}

// version.txt reads "release:04.8900:..." - we read the same file and apply the
// same trimming RPCS3 does, so the number we show matches the emulator's.
fn parse_version(contents: &str) -> Option<String> {
    let after_first = contents.find(':')? + 1;
    let rest = contents.get(after_first..)?;
    let raw = &rest[..rest.find(':')?];

    let first_significant = raw.find(|c: char| c != '0')?;
    let begin = if raw.as_bytes()[first_significant] == b'.' {
        // Keep one digit before the dot, so "00.3100" reads "0.31", not ".31".
        first_significant.checked_sub(1)?
    } else {
        first_significant
    };

    let trimmed = &raw[begin..];
    let dot = trimmed.find('.')?;

    // Two decimals always, so "04.9000" reads "4.90" rather than "4.9".
    let mut len = trimmed.len();
    while len > dot + 3 && trimmed.as_bytes()[len - 1] == b'0' {
        len -= 1;
    }
    Some(trimmed[..len].to_string())
}

/// The newest firmware there is, as RPCS3 has it (`cur_version` in
/// rpcs3qt/main_window.cpp, RPCS3/rpcs3 127867b, and Sony's own page, both
/// read 25 December 2026). RPCS3 asks before it installs an older one.
const NEWEST: &str = "4.93";

/// The version a firmware file has to have to be taken without asking, which
/// is never older than what is there.
pub(super) fn newest(installed: Option<String>) -> String {
    installed.filter(|installed| super::compat::is_newer(installed, NEWEST)).unwrap_or_else(|| NEWEST.to_string())
}

const UNREADABLE: &str = "Couldn't open that file. Check that it's still there and no other program is using it.";

/// Why a file can't be installed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Problem {
    NotFirmware,
    Empty,
    Unreadable,
    CutShort,
}

impl Problem {
    /// For the file the player chose.
    fn says(self) -> &'static str {
        match self {
            Self::NotFirmware => "That file isn't PS3 firmware. Look for one named PS3UPDAT.PUP.",
            Self::Empty => "That file is empty. Download it again.",
            Self::Unreadable => UNREADABLE,
            Self::CutShort => "That file is cut short, so its download didn't finish. Download it again.",
        }
    }

    /// For one Omoio came upon in the Downloads folder.
    pub(super) fn in_downloads(self, name: &str) -> String {
        match self {
            Self::NotFirmware => format!("{name} in your Downloads folder isn't PS3 firmware. Download it on Sony's page."),
            Self::Unreadable => {
                format!("Omoio can't open {name} in your Downloads folder. Check that no other program is using it.")
            }
            Self::Empty | Self::CutShort => format!(
                "{name} in your Downloads folder is cut short, so its download didn't finish. Download it again on Sony's page."
            ),
        }
    }
}

/// Why this file can't be installed, if it can't. A PUP's header gives its
/// own length and its data's, two big-endian numbers from byte 32, and RPCS3
/// refuses a file shorter than the two together (Loader/PUP.h and PUP.cpp,
/// `pup_error::expected_size`, RPCS3/rpcs3 7172747, read 22 December 2026).
pub(super) fn problem(path: &Path) -> Option<Problem> {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return Some(Problem::Unreadable);
    };
    let size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    if size == 0 {
        return Some(Problem::Empty);
    }
    let mut header = Vec::new();
    if file.take(48).read_to_end(&mut header).is_err() || !header.starts_with(PUP_MAGIC) {
        return Some(Problem::NotFirmware);
    }
    let number = |at: usize| header.get(at..at + 8).map(|bytes| u64::from_be_bytes(bytes.try_into().unwrap()));
    match number(32).zip(number(40)) {
        Some((head, data)) if size >= head.saturating_add(data) => None,
        _ => Some(Problem::CutShort),
    }
}

/// The version a whole PUP holds, such as "4.93": the first line of its file
/// 0x100. The files are listed after the header, 32 bytes each: an id, where
/// it starts and how long it is (`PUPFileEntry` in Loader/PUP.h, and
/// `main_window::InstallPup`, RPCS3/rpcs3 127867b, read 25 December 2026).
pub(super) fn version_in(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let mut header = [0; 48];
    file.read_exact(&mut header).ok()?;
    let number = |bytes: &[u8], at: usize| u64::from_be_bytes(bytes[at..at + 8].try_into().unwrap());
    // A limit, for a file that says it lists billions.
    for _ in 0..number(&header, 24).min(100) {
        let mut entry = [0; 32];
        file.read_exact(&mut entry).ok()?;
        if number(&entry, 0) != 0x100 {
            continue;
        }
        file.seek(SeekFrom::Start(number(&entry, 8))).ok()?;
        let mut text = String::new();
        file.take(number(&entry, 16).min(64)).read_to_string(&mut text).ok()?;
        let version = text.lines().next()?.trim();
        let (whole, part) = version.split_once('.')?;
        let digits = |piece: &str| !piece.is_empty() && piece.bytes().all(|b| b.is_ascii_digit());
        return (digits(whole) && digits(part)).then(|| version.to_string());
    }
    None
}

// RPCS3 does the actual work: we hand it the file the user picked and let it
// unpack the firmware, exactly as its own menu would. `--headless` is the only
// mode that installs without a window and exits when it's finished; `--no-gui`
// refuses outright.
pub fn install(app: &AppHandle, pup: &Path) -> Result<String, String> {
    let exe = super::exe_path(app)?;
    if !exe.exists() {
        return Err("Install RPCS3 first, then add the firmware.".to_string());
    }
    if let Some(problem) = problem(pup) {
        return Err(problem.says().to_string());
    }
    super::refuse_while_running(app)?;

    let log = super::install_dir(app)?.join("log").join("RPCS3.log");
    let run = || {
        let started = std::time::SystemTime::now();
        let ended = super::command(&exe).arg("--headless").arg("--installfw").arg(pup).status();
        let ended = ended.map_err(|e| {
            crate::omoio_log::line(&format!("Firmware: couldn't run RPCS3: {e}"));
            NOT_STARTED.to_string()
        })?;
        Ok::<_, String>((ended, super::launch::this_run(&log, started)))
    };
    let (mut ended, mut said) = run()?;
    // The first start ever of a fresh RPCS3 crashes on its way out and leaves
    // no log, whether or not the firmware went in (0.0.44-20783, tried 25
    // December 2026). The next one writes it, so that one can be believed.
    if says_nothing(&said, ended.success()) {
        crate::omoio_log::line(&format!("Firmware: RPCS3 wrote no log ({ended}), so once more"));
        (ended, said) = run()?;
    }
    let installed = outcome(&said, ended.success(), detect_version(app));
    installed.map_err(|(say, why)| {
        crate::omoio_log::line(&format!("Firmware: not installed ({ended}): {why}"));
        if say == DAMAGED {
            super::firmware_downloads::remember_damaged(pup);
        }
        say.to_string()
    })
}

const NOT_STARTED: &str = "RPCS3 couldn't start, so the firmware wasn't installed. Reinstall RPCS3 in Settings, \
                           under Emulators, then try again.";
const STOPPED: &str = "RPCS3 stopped before the firmware was installed. Try again.";
const NO_ROOM: &str = "There isn't enough room for the firmware on the drive RPCS3 is on. Free some room and try again.";
const BLOCKED: &str = "RPCS3 couldn't unpack the firmware. Antivirus software may have stopped it: allow RPCS3 \
                       there, then try again.";
const DAMAGED: &str = "Couldn't install that firmware. The file may be damaged. Download it again.";

fn says_nothing(log: &str, ended_well: bool) -> bool {
    log.is_empty() && !ended_well
}

/// What a headless install came to: the version now there, or what to tell
/// the player and what to log. RPCS3 ends the same way whether or not it
/// worked, and says which only in its log (`main_window::InstallPup`,
/// rpcs3qt/main_window.cpp, RPCS3/rpcs3 127867b, read 24 December 2026). A
/// version on disk proves nothing by itself: it may be from before, or from
/// an install that stopped part way. Nor does a crash on the way out, which
/// follows good installs too (`launch::install_package`), so the log's word
/// comes before how it ended.
fn outcome(log: &str, ended_well: bool, version: Option<String>) -> Result<String, (&'static str, String)> {
    const FAILED: &str = "Error while installing firmware: ";
    if log.contains("Successfully installed PS3 firmware version") {
        return version.ok_or((DAMAGED, "RPCS3 said it was, and left no version".to_string()));
    }
    if let Some((_, why)) = log.lines().filter_map(|line| line.split_once(FAILED)).last() {
        // What follows is a folder of the player's.
        let why = why.split(" ('").next().unwrap_or_default().trim();
        let said = match why {
            _ if why.starts_with("Out of disk space") => NO_ROOM,
            _ if why.starts_with("TAR contents are invalid") => BLOCKED,
            _ => DAMAGED,
        };
        return Err((said, why.to_string()));
    }
    if log.contains("Error opening PUP file") {
        return Err((UNREADABLE, "RPCS3 couldn't open the file".to_string()));
    }
    if says_nothing(log, ended_well) {
        return Err((NOT_STARTED, "RPCS3 wrote no log".to_string()));
    }
    // One that was ended from outside, by antivirus or for want of memory,
    // leaves no line about it.
    let crash = crate::core::ending::log_crash(crate::core::console::Console::Ps3, log);
    if !ended_well || crash.is_some() {
        return Err((STOPPED, crash.unwrap_or_else(|| "its log says neither how nor why".to_string())));
    }
    // RPCS3 may word its lines another way one day.
    crate::omoio_log::line("Firmware: RPCS3's log says neither that it was installed nor why not");
    version.ok_or((DAMAGED, "no version is there".to_string()))
}

#[cfg(test)]
pub(super) mod tests {
    use super::{
        newest, outcome, parse_version, problem, version_in, Problem, BLOCKED, DAMAGED, NOT_STARTED, NO_ROOM, STOPPED,
        UNREADABLE,
    };

    struct TempFile(std::path::PathBuf);

    impl TempFile {
        fn with(name: &str, bytes: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!("omoio-{}-{name}", std::process::id()));
            std::fs::write(&path, bytes).unwrap();
            Self(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// A PUP whose header says it is 48 bytes long with `data` after it.
    fn pup(data: u64) -> Vec<u8> {
        let mut bytes = b"SCEUF\0\0\0".to_vec();
        for number in [1, 0, 1, 48, data] {
            bytes.extend_from_slice(&u64::to_be_bytes(number));
        }
        bytes
    }

    /// A whole PUP of this version, with another file listed before it.
    pub fn pup_of(version: &str) -> Vec<u8> {
        let text = format!("{version}\n");
        let mut bytes = b"SCEUF\0\0\0".to_vec();
        let (head, long) = (48 + 2 * 32, text.len() as u64);
        for number in [1, 0, 2, head, long, 0x300, head, 0, 0, 0x100, head, long, 0] {
            bytes.extend_from_slice(&u64::to_be_bytes(number));
        }
        bytes.extend_from_slice(text.as_bytes());
        bytes
    }

    #[test]
    fn reads_the_version_a_pup_holds() {
        let read = |bytes: &[u8]| version_in(&TempFile::with("version.pup", bytes).0);
        assert_eq!(problem(&TempFile::with("whole.pup", &pup_of("4.93")).0), None);
        assert_eq!(read(&pup_of("4.93")).as_deref(), Some("4.93"));
        assert_eq!(read(&pup_of("../../x")), None);
        assert_eq!(read(&pup_of("")), None);
        assert_eq!(read(&pup(0)), None, "it lists a file it doesn't have");
        assert_eq!(read(b"SCEUF"), None);
    }

    #[test]
    fn nothing_older_than_what_is_there_is_the_newest() {
        assert_eq!(newest(None), "4.93");
        assert_eq!(newest(Some("4.80".to_string())), "4.93");
        assert_eq!(newest(Some("5.01".to_string())), "5.01");
    }

    #[test]
    fn takes_a_whole_pup() {
        let mut bytes = pup(100);
        bytes.extend_from_slice(&[7; 100]);
        assert_eq!(problem(&TempFile::with("good.pup", &bytes).0), None);
    }

    #[test]
    fn says_what_is_wrong_with_a_file_that_cannot_be_installed() {
        assert_eq!(problem(&TempFile::with("empty.pup", b"").0), Some(Problem::Empty));
        let mut cut = pup(100);
        cut.extend_from_slice(&[7; 99]);
        assert_eq!(problem(&TempFile::with("cut.pup", &cut).0), Some(Problem::CutShort));
        assert_eq!(problem(&TempFile::with("header.pup", &cut[..20]).0), Some(Problem::CutShort));
        assert_eq!(problem(&TempFile::with("odd.pup", &pup(u64::MAX)).0), Some(Problem::CutShort));
        assert_eq!(problem(&TempFile::with("wrong.pup", b"PK\x03\x04not a pup").0), Some(Problem::NotFirmware));
        assert_eq!(problem(&TempFile::with("short.pup", b"SCEUF").0), Some(Problem::NotFirmware));
        assert_eq!(problem(std::path::Path::new("no-such-file.pup")), Some(Problem::Unreadable));
    }

    #[test]
    fn a_failed_install_is_not_taken_for_done_because_a_version_is_there() {
        let had = || Some("4.90".to_string());
        let said = |log: &str, ended_well| outcome(log, ended_well, had()).map_err(|(said, _)| said);
        let error = |why: &str| format!("RPCS3 v0.0.43\n·E 0:00:03.1 GUI: Error while installing firmware: {why}\n");
        assert_eq!(said(&error("Hash check failed."), true), Err(DAMAGED));
        assert_eq!(said(&error("TAR contents are invalid. (package=dev_flash_010.tar)"), true), Err(BLOCKED));
        let full = error("Out of disk space. ('C:/Users/someone/dev_flash/', needed: 5 bytes)");
        assert_eq!(outcome(&full, true, had()), Err((NO_ROOM, "Out of disk space.".to_string())), "no folder is logged");
        assert_eq!(said("·E GUI: Error opening PUP file x (y)\n", true), Err(UNREADABLE));
        assert_eq!(said("", false), Err(NOT_STARTED));
        assert_eq!(said("RPCS3 v0.0.43\n·F 0:00:04.0 Thread terminated\n", false), Err(STOPPED));
        assert_eq!(said("RPCS3 v0.0.43\n", false), Err(STOPPED), "ended from outside");

        // RPCS3 crashes on the way out of good installs too.
        let good = "RPCS3 v0.0.43\n·S 0:00:09.0 GUI: Successfully installed PS3 firmware version 4.90.\n·F 0:00:09.9 x\n";
        assert_eq!(said(good, false), Ok("4.90".to_string()));
        // Neither line: the version is all there is to go by.
        assert_eq!(said("RPCS3 v0.0.43\n", true), Ok("4.90".to_string()));
        assert_eq!(outcome("RPCS3 v0.0.43\n", true, None).map_err(|(said, _)| said), Err(DAMAGED));
    }

    #[test]
    fn trims_padding_the_way_rpcs3_does() {
        assert_eq!(parse_version("release:04.8900:").as_deref(), Some("4.89"));
        assert_eq!(parse_version("release:04.9000:").as_deref(), Some("4.90"));
        assert_eq!(parse_version("release:00.3100:").as_deref(), Some("0.31"));
        assert_eq!(parse_version("release:04.9300:").as_deref(), Some("4.93"));
    }

    #[test]
    fn reads_a_full_version_file() {
        let contents = "release:04.9300:\nbuild:1234\n";
        assert_eq!(parse_version(contents).as_deref(), Some("4.93"));
    }

    #[test]
    fn rejects_malformed_input() {
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("release"), None);
        assert_eq!(parse_version("release:04.8900"), None);
        assert_eq!(parse_version("release:.8900:"), None);
        assert_eq!(parse_version("release:0489:"), None);
    }
}
