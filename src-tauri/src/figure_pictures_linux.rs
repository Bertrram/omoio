//! Getting the picture reader on Linux.
//!
//! omoio-portraits has no licence, so Omoio may not ship a Linux build of it,
//! and none is published. When the player asks for pictures, Omoio builds it
//! on their own computer from the source of the release it pins, with cargo
//! where there is one, or else runs the release's own Windows program, the
//! same one Windows gets, with Wine.

use super::{fingerprint, CANCEL, READER, READER_SHA256, READER_URL, RUNNING};
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};

/// The commit tag v0.5.0 names, and the SHA-256 of GitHub's source archive of
/// it (read 27 December 2026).
const COMMIT: &str = "a96961670cf9030682c3e3be948e7c3f07220649";
const SOURCE_SHA256: &str = "de16c63b019e0377bb63e0fda627ebf97e129079c8c3b3e68e98f9af27d5549e";

const NEITHER: &str = "Omoio can't read the pictures yet. Install Rust with its cargo tool (rustup.rs, or your \
                       system's cargo package) together with a C compiler, or install Wine, then press Get \
                       pictures again.";
const NOT_BUILT: &str = "Couldn't build the picture reader. Check that you are online and have a C compiler \
                         installed, then try again. Omoio's log says more.";

/// The reader, ready to run.
pub(super) enum Reader {
    Built(PathBuf),
    Wine { wine: PathBuf, program: PathBuf },
}

/// A program on the PATH, or for cargo where rustup puts it, which a program
/// started from the desktop may not have on its PATH.
fn found(name: &str) -> Option<PathBuf> {
    let listed = std::env::var_os("PATH").unwrap_or_default();
    let rustup = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cargo")))
        .map(|cargo| cargo.join("bin"));
    std::env::split_paths(&listed).chain(rustup).map(|dir| dir.join(name)).find(|file| file.is_file())
}

pub(super) async fn reader(app: &AppHandle) -> Result<Reader, String> {
    let tools = app.path().local_data_dir().map_err(|e| e.to_string())?.join("Omoio").join("tools");
    let cache = app.path().cache_dir().map_err(|e| e.to_string())?.join("Omoio");
    let (cargo, wine) = (found("cargo"), found("wine"));
    let built = tools.join(format!("omoio-portraits-{COMMIT}"));
    if built.is_file() {
        return Ok(Reader::Built(built));
    }
    if let Some(cargo) = cargo {
        match source(&cache).await {
            Ok(archive) => {
                let (from, to, at) = (archive, built.clone(), cache.clone());
                let made = tauri::async_runtime::spawn_blocking(move || build(&cargo, &from, &at, &to))
                    .await
                    .map_err(|e| e.to_string())?;
                match made {
                    Ok(()) => return Ok(Reader::Built(built)),
                    Err(_) if CANCEL.load(Ordering::Relaxed) => {
                        return Err("Stopped. The pictures from before are kept.".to_string());
                    }
                    Err(why) => {
                        crate::omoio_log::line(&format!("The picture reader wouldn't build: {why}"));
                        if wine.is_none() {
                            return Err(NOT_BUILT.to_string());
                        }
                    }
                }
            }
            Err(_) if CANCEL.load(Ordering::Relaxed) => {
                return Err("Stopped. The pictures from before are kept.".to_string());
            }
            Err(why) if wine.is_none() => return Err(why),
            Err(why) => crate::omoio_log::line(&format!("The picture reader's source didn't come: {why}")),
        }
    }
    if CANCEL.load(Ordering::Relaxed) {
        return Err("Stopped. The pictures from before are kept.".to_string());
    }
    let Some(wine) = wine else {
        return Err(NEITHER.to_string());
    };
    let program = tools.join(READER);
    if !std::fs::read(&program).is_ok_and(|bytes| fingerprint(&bytes) == READER_SHA256) {
        let bytes = fetched(READER_URL, READER_SHA256).await?;
        keep(&program, &bytes)?;
    }
    Ok(Reader::Wine { wine, program })
}

/// `url`, if it is the file Omoio knows.
async fn fetched(url: &str, sha256: &str) -> Result<Vec<u8>, String> {
    let request = crate::net::client().get(url).header("User-Agent", "Omoio");
    let answered = crate::net::answer("GitHub", "the picture reader", request).await?;
    let bytes = answered.bytes().await.map_err(|why| crate::net::stopped("The picture reader", why))?;
    if fingerprint(&bytes) != sha256 {
        return Err("The picture reader that came down isn't the one Omoio expects, so it wasn't run.".to_string());
    }
    Ok(bytes.to_vec())
}

fn keep(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let unwritable = |_| "Couldn't keep the picture reader in Omoio's folder.".to_string();
    std::fs::create_dir_all(path.parent().ok_or("Couldn't keep the picture reader.")?).map_err(unwritable)?;
    crate::core::files::replace(path, bytes).map_err(unwritable)
}

/// The source archive, in Omoio's cache.
async fn source(cache: &Path) -> Result<PathBuf, String> {
    let archive = cache.join(format!("omoio-portraits-{COMMIT}.tar.gz"));
    if !std::fs::read(&archive).is_ok_and(|bytes| fingerprint(&bytes) == SOURCE_SHA256) {
        let url = format!("https://github.com/Bertrram/omoio-portraits/archive/{COMMIT}.tar.gz");
        keep(&archive, &fetched(&url, SOURCE_SHA256).await?)?;
    }
    Ok(archive)
}

/// Builds the reader from `archive` under `cache` and puts the program at
/// `built`. The build's own folder goes afterwards. Stopping Omoio's read
/// (`stop`) ends it.
pub(super) fn build(cargo: &Path, archive: &Path, cache: &Path, built: &Path) -> Result<(), String> {
    let work = cache.join("portraits-build");
    let _ = std::fs::remove_dir_all(&work);
    let failed = |why: std::io::Error| why.to_string();
    let unpacked = flate2::read::GzDecoder::new(std::fs::File::open(archive).map_err(failed)?);
    tar::Archive::new(unpacked).unpack(&work).map_err(failed)?;
    let source = work.join(format!("omoio-portraits-{COMMIT}"));
    let said = work.join("build.log");
    let log = std::fs::File::create(&said).map_err(failed)?;
    let mut command = crate::spawn::command(cargo);
    command
        .args(["build", "--release", "--locked", "--target-dir"])
        .arg(work.join("target"))
        .current_dir(&source)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .process_group(0);
    if CANCEL.load(Ordering::Relaxed) {
        let _ = std::fs::remove_dir_all(&work);
        return Err("stopped".to_string());
    }
    let mut child = command.spawn().map_err(failed)?;
    {
        let mut running = RUNNING.lock().unwrap();
        if CANCEL.load(Ordering::Relaxed) {
            // SAFETY: kill the process group created with `.process_group(0)`.
            unsafe {
                let _ = libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            drop(running);
            let _ = std::fs::remove_dir_all(&work);
            return Err("stopped".to_string());
        }
        *running = Some(child);
    }
    let ended = loop {
        let mut running = RUNNING.lock().unwrap();
        let Some(child) = running.as_mut() else {
            drop(running);
            let _ = std::fs::remove_dir_all(&work);
            return Err("stopped".to_string());
        };
        match child.try_wait() {
            Ok(None) => {}
            ended => {
                running.take();
                break ended.map_err(failed)?;
            }
        }
        drop(running);
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    if !ended.is_some_and(|status| status.success()) {
        let text = std::fs::read_to_string(&said).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&work);
        let last: Vec<&str> = text.lines().rev().take(5).collect();
        return Err(last.into_iter().rev().collect::<Vec<_>>().join(" "));
    }
    std::fs::create_dir_all(built.parent().ok_or("no folder for it")?).map_err(failed)?;
    let part = built.with_extension("part");
    std::fs::copy(work.join("target").join("release").join("omoio-portraits"), &part).map_err(failed)?;
    std::fs::rename(&part, built).map_err(failed)?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

/// A command that runs the reader, ready for its arguments.
pub(super) fn run(reader: &Reader) -> Command {
    match reader {
        Reader::Built(program) => crate::spawn::command(program),
        Reader::Wine { wine, program } => {
            let mut command = crate::spawn::command(wine);
            command.arg(program).env("WINEDEBUG", "-all");
            // A Wine of Omoio's own, so the player's is never touched.
            if let Some(cache) = program.parent() {
                command.env("WINEPREFIX", cache.join("wine"));
            }
            command
        }
    }
}

/// A file as the reader is to be given it: under Wine, by the `Z:` drive,
/// which is the whole of this computer's file system.
pub(super) fn named(reader: &Reader, path: &Path) -> OsString {
    match reader {
        Reader::Built(_) => path.as_os_str().to_owned(),
        Reader::Wine { .. } => {
            let mut windows = OsString::from("Z:");
            windows.push(path.to_string_lossy().replace('/', "\\"));
            windows
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wine_is_given_paths_on_its_z_drive() {
        let wine = Reader::Wine { wine: "wine".into(), program: "/x/omoio-portraits.exe".into() };
        assert_eq!(named(&wine, Path::new("/home/a b/copy")), "Z:\\home\\a b\\copy");
        assert_eq!(named(&Reader::Built("p".into()), Path::new("/a")), "/a");
        assert!(NEITHER.contains("cargo") && NEITHER.contains("Wine"));
    }

    /// Builds the reader from the real source archive at `PORTRAITS_SOURCE`
    /// into the folder `PORTRAITS_INTO`, and runs it once.
    #[test]
    #[ignore = "needs the source archive and the network for its crates"]
    fn the_real_source_builds_and_the_program_runs() {
        let var = |name: &str| PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("{name} isn't set")));
        let (archive, into) = (var("PORTRAITS_SOURCE"), var("PORTRAITS_INTO"));
        assert_eq!(fingerprint(&std::fs::read(&archive).unwrap()), SOURCE_SHA256);
        let built = into.join("omoio-portraits");
        build(&found("cargo").expect("cargo"), &archive, &into, &built).unwrap();
        let game = into.join("no-game");
        std::fs::create_dir_all(&game).unwrap();
        let ran = run(&Reader::Built(built)).arg("pictures").arg(&game).arg(into.join("out")).output().unwrap();
        println!("status {:?}\n{}", ran.status.code(), String::from_utf8_lossy(&ran.stderr));
        assert_eq!(ran.status.code(), Some(1), "it says why in words, for an empty folder");
    }
}
