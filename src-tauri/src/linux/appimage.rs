//! The emulators' programs, which on Linux are AppImages: one file with a
//! file system in it.
//!
//! Omoio unpacks each once, with the file's own `--appimage-extract`
//! (docs.appimage.org, "Running AppImages"), into the folder `app` in the
//! emulator's own folder, and starts it from there. An AppImage started as it is
//! needs FUSE, which not every system has, and started without it unpacks
//! itself again each time and runs as a child of the program Omoio started. From
//! its folder the emulator is the very process Omoio started, and what
//! comes with it, such as Dolphin's game settings, can be read.
//!
//! An update puts a new `app` in the old one's place. Settings and saves lie
//! beside it and are left alone.

use std::ffi::{OsStr, OsString};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const APP: &str = "app";

/// The environment of a program from outside Omoio's own AppImage: what that
/// one's start put in it, for its own libraries, would have another program
/// load Omoio's old ones. `APPDIR` is where they are.
pub fn clean(command: &mut Command) {
    super::without_own_choice(command);
    let Some(own) = std::env::var_os("APPDIR").map(PathBuf::from).filter(|own| own.is_absolute()) else {
        return;
    };
    for (name, value) in std::env::vars_os() {
        match without(&own, &value) {
            Some(rest) if rest.is_empty() => command.env_remove(name),
            Some(rest) => command.env(name, rest),
            None => continue,
        };
    }
    // That start goes to a folder in there as well, which can't be let go of
    // while a browser that Omoio opened stands in it.
    if let Some(home) = std::env::home_dir().filter(|home| home.is_dir()) {
        command.current_dir(home);
    }
    // Set by the same start to what isn't a path (linuxdeploy-plugin-gtk.sh).
    for name in ["GTK_THEME", "APPIMAGE", "APPIMAGE_EXTRACT_AND_RUN", "ARGV0", "OWD"] {
        command.env_remove(name);
    }
}

/// A list of paths without those in `own`, or `None` when none is.
fn without(own: &Path, value: &OsStr) -> Option<OsString> {
    let (ours, rest): (Vec<PathBuf>, Vec<PathBuf>) = std::env::split_paths(value).partition(|path| path.starts_with(own));
    if ours.is_empty() {
        return None;
    }
    let rest = rest.into_iter().filter(|path| !path.as_os_str().is_empty());
    std::env::join_paths(rest).ok()
}

/// What starts the program at `exe`, which lies in an `app` folder. Its
/// `AppRun` readies its libraries first and then becomes it.
///
/// `APPIMAGE` is where its one file would be. RPCS3 and Cemu look for their
/// own folders beside it (backends/rpcs3/mod.rs, backends/cemu/mod.rs). All are
/// started on X11: Dolphin's games and Cemu start nowhere else, and only there
/// does Omoio see their windows (x11.rs).
pub fn command(exe: &Path) -> Command {
    let app = exe.ancestors().find(|folder| folder.file_name() == Some(OsStr::new(APP)));
    let start = app.map(|app| app.join("AppRun")).filter(|start| start.is_file() && !start.is_symlink());
    let mut command = Command::new(start.as_deref().unwrap_or(exe));
    clean(&mut command);
    command.env("QT_QPA_PLATFORM", "xcb").env("GDK_BACKEND", "x11");
    super::evdev::tell(&mut command);
    if let Some((app, folder)) = app.and_then(|app| Some((app, app.parent()?))) {
        command.env("APPDIR", app).env("APPIMAGE", folder.join("emulator.AppImage")).current_dir(folder);
    }
    command
}

/// Unpacks the AppImage at `file` into `dir`, in place of the one there, and has
/// its `program` say its version, which ends it again. One made on a newer
/// system than this one may not start, and then the one before is put back.
pub fn unpack(emulator: &str, file: &Path, dir: &Path, program: &str) -> std::result::Result<(), String> {
    let (old, app) = (dir.join("app-old"), dir.join(APP));
    place(file, dir).map_err(|why| crate::backends::not_unpacked(emulator, &why))?;
    let started = starts(emulator, &dir.join(program));
    if started.is_err() && old.exists() {
        let _ = remove(&app).and_then(|()| std::fs::rename(&old, &app));
    }
    // Left over, it goes with the next update.
    let _ = remove(&old);
    started
}

/// Leaves the one before in `app-old`.
fn place(file: &Path, dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))?;
    let (part, old, app) = (dir.join("app-new"), dir.join("app-old"), dir.join(APP));
    for folder in [&part, &old] {
        remove(folder)?;
    }
    std::fs::create_dir_all(&part)?;
    let mut unpack = Command::new(file);
    clean(&mut unpack);
    let ended = unpack
        .arg("--appimage-extract")
        .current_dir(&part)
        .env("TMPDIR", &part)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()?;
    // Named otherwise by each kind of AppImage.
    let whole = std::fs::read_dir(&part)?
        .flatten()
        .map(|entry| entry.path())
        .find(|folder| !folder.is_symlink() && folder.join("AppRun").exists());
    let Some(whole) = whole.filter(|_| ended.status.success()) else {
        let _ = remove(&part);
        let said = String::from_utf8_lossy(&ended.stderr).trim().to_string();
        return Err(Error::new(ErrorKind::InvalidData, format!("it ended with {} and said: {said}", ended.status)));
    };
    if app.exists() {
        std::fs::rename(&app, &old)?;
    }
    if let Err(why) = std::fs::rename(&whole, &app) {
        let _ = std::fs::rename(&old, &app);
        return Err(why);
    }
    remove(&part)
}

fn remove(folder: &Path) -> Result<()> {
    match std::fs::remove_dir_all(folder) {
        Err(why) if why.kind() != ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

/// Puts a link named `name` in `dir` to what lies at `inside` in its `app`, so
/// that it is found where it is on Windows. One is left from before an update.
pub fn link(dir: &Path, name: &str, inside: &str) -> Result<()> {
    let link = dir.join(name);
    if !link.is_symlink() {
        std::os::unix::fs::symlink(Path::new(APP).join(inside), link)?;
    }
    Ok(())
}

fn starts(name: &str, exe: &Path) -> std::result::Result<(), String> {
    const ANSWERS_IN: Duration = Duration::from_secs(60);
    let why = match ends_well(command(exe).arg("--version"), ANSWERS_IN) {
        Ok(()) => return Ok(()),
        Err(why) => why,
    };
    crate::omoio_log::line(&format!("{name} doesn't start here: {why}"));
    if let Some(library) = missing(&why) {
        return Err(format!("{name} needs {library}, which this Linux doesn't have. Install what it's in, then try again."));
    }
    Err(format!("{name} can't start on this Linux. It may need a newer version of it. The Logs page has the reason."))
}

/// Runs a program to its end, and ends one that takes longer than `limit`: set-up
/// would wait for it for ever. One that has said something and then doesn't end is
/// well too: Cemu 2.6 says its version and now and then, 5 times in 1,200 on
/// GitHub, waits for its own file writer for ever (`~_FileCacheAsyncWriter`).
fn ends_well(command: &mut Command, limit: Duration) -> std::result::Result<(), String> {
    use std::io::Read;
    let began = Instant::now();
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|why| why.to_string())?;
    // Read on a thread of its own, as a program stops once nobody reads what it says.
    let (say, heard) = std::sync::mpsc::channel();
    let mut stderr = child.stderr.take();
    std::thread::spawn(move || {
        let mut said = Vec::new();
        let _ = stderr.as_mut().map(|from| from.read_to_end(&mut said));
        let _ = say.send(said);
    });
    let (answer, answered) = std::sync::mpsc::channel();
    let mut stdout = child.stdout.take();
    std::thread::spawn(move || {
        let mut said = [0; 256];
        while let Some(Ok(1..)) = stdout.as_mut().map(|from| from.read(&mut said)) {
            let _ = answer.send(Instant::now());
        }
    });
    const ENDS_IN: Duration = Duration::from_secs(5);
    let mut spoke: Option<Instant> = None;
    let status = loop {
        spoke = spoke.or_else(|| answered.try_recv().ok());
        match child.try_wait().map_err(|why| why.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => break status.to_string(),
            None if spoke.is_some_and(|spoke| spoke.elapsed() > ENDS_IN) => {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            None if began.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                break format!("no answer in {} s", limit.as_secs());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    // Something it started may hold on to this, and then it isn't waited for.
    let said = heard.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
    Err(format!("{status}, {}", String::from_utf8_lossy(&said).trim()))
}

/// The library a program didn't start without, as the system's own loader names
/// it (glibc, elf/dl-load.c). An AppImage leaves out those every desktop has.
fn missing(said: &str) -> Option<&str> {
    said.split("error while loading shared libraries: ").nth(1)?.split(": cannot open shared object file").next().filter(|name| !name.contains('\n'))
}

/// An emulator has to have an X server, its own or the desktop's XWayland.
pub fn can_show() -> std::result::Result<(), String> {
    if super::x11::there() {
        return Ok(());
    }
    Err("Games need XWayland on this desktop, and it isn't running. Turn it on or install it, then press Play again.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_omoios_own_is_left_out() {
        let own = Path::new("/tmp/.mount_Omoio1");
        let rest = |value: &str| without(own, OsStr::new(value)).map(|rest| rest.into_string().unwrap());
        assert_eq!(rest("/tmp/.mount_Omoio1/usr/share:/usr/share").as_deref(), Some("/usr/share"));
        assert_eq!(rest("/tmp/.mount_Omoio1/usr/lib:").as_deref(), Some(""));
        assert_eq!(rest("/usr/bin:/bin"), None);
        assert_eq!(rest("/tmp/.mount_Omoio12/usr"), None, "another program's");
        assert_eq!(rest("en_GB.UTF-8"), None);
    }

    #[test]
    fn a_library_the_system_lacks_is_named() {
        let said = "exit status: 127, app/AppRun.wrapped: error while loading shared libraries: libjack.so.0: cannot open shared \
                    object file: No such file or directory";
        assert_eq!(missing(said), Some("libjack.so.0"));
        assert_eq!(missing("exit status: 1, symbol lookup error: undefined symbol: hb"), None);
    }

    #[test]
    fn a_program_that_never_answers_is_ended() {
        let sh = |script: &str| ends_well(Command::new("sh").args(["-c", script]), Duration::from_secs(1));
        assert_eq!(sh("exit 0"), Ok(()));
        assert_eq!(sh("echo no room >&2; exit 3"), Err("exit status: 3, no room".to_string()));
        let began = Instant::now();
        assert!(sh("sleep 30").unwrap_err().starts_with("no answer in 1 s"));
        let speaks = |script: &str| ends_well(Command::new("sh").args(["-c", script]), Duration::from_secs(20));
        assert_eq!(speaks("echo 2.6; exec sleep 30"), Ok(()));
        assert!(speaks("echo 2.6; exit 3").unwrap_err().starts_with("exit status: 3"));
        assert!(began.elapsed() < Duration::from_secs(15));
    }

    /// A program that unpacks itself the way an AppImage does.
    fn made_up(dir: &Path, top: &str, version: &str) -> PathBuf {
        let file = dir.join("made-up.AppImage");
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = --appimage-extract ] || exit 3\nmkdir -p {top}/usr/bin && ln -s {top} squashfs-link\n\
             printf '#!/bin/sh\\necho {version} $APPIMAGE' > {top}/usr/bin/emulator\n\
             printf '#!/bin/sh\\nexec \"$(dirname \"$0\")\"/usr/bin/emulator' > {top}/AppRun\nchmod +x {top}/AppRun {top}/usr/bin/emulator\n"
        );
        std::fs::write(&file, script).unwrap();
        file
    }

    #[test]
    fn an_update_replaces_the_program_and_nothing_beside_it() {
        let dir = std::env::temp_dir().join(format!("omoio-appimage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("portable")).unwrap();
        std::fs::write(dir.join("portable/save"), "level 20").unwrap();
        let exe = dir.join("app/usr/bin/emulator");
        for (top, version) in [("squashfs-root", "one"), ("AppDir", "two")] {
            unpack("A made-up one", &made_up(&dir, top, version), &dir, "app/usr/bin/emulator").unwrap();
            let said = command(&exe).output().unwrap();
            let beside = dir.join("emulator.AppImage");
            assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), format!("{version} {}", beside.display()));
        }
        assert_eq!(std::fs::read_to_string(dir.join("portable/save")).unwrap(), "level 20");
        assert!(!dir.join("app-new").exists() && !dir.join("app-old").exists());

        let broken = dir.join("broken.AppImage");
        std::fs::write(&broken, "#!/bin/sh\necho no room >&2\nexit 1\n").unwrap();
        assert!(place(&broken, &dir).unwrap_err().to_string().contains("no room"));
        assert!(exe.exists(), "the one before is kept");
        let newer = made_up(&dir, "squashfs-root", "three; exit 1");
        let said = unpack("A made-up one", &newer, &dir, "app/usr/bin/emulator").unwrap_err();
        assert!(said.starts_with("A made-up one can't start on this Linux."), "{said}");
        let back = command(&exe).output().unwrap();
        assert!(String::from_utf8_lossy(&back.stdout).starts_with("two "), "the one that starts is back");
        link(&dir, "programs", "usr/bin").unwrap();
        link(&dir, "programs", "usr/bin").unwrap();
        assert!(dir.join("programs/emulator").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
