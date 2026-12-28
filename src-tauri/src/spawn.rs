//! Starting programs: emulators, tools and the browser.
//!
//! When Omoio runs from its AppImage, its environment holds paths into the
//! mounted image (the libraries, GTK and GStreamer pieces it brought), and a
//! program that inherits them may load Omoio's copies instead of its own, or
//! fail to start. So everything Omoio starts is built here, with those taken
//! out again. On Windows there is nothing to take out, and only the console
//! window a child may bring is kept from showing.

use std::ffi::OsStr;
#[cfg(target_os = "linux")]
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// A command for `program`, ready to be given arguments.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(target_os = "linux")]
    clean(&mut command, std::env::vars_os());
    command
}

/// A command for an emulator Omoio installed, whose program is `exe`. Its
/// settings, caches and data go under `home` instead of the player's own
/// folders, and it draws with X11, inside Omoio's window.
pub fn emulator(exe: &Path, home: Option<&Path>) -> Command {
    #[cfg(windows)]
    {
        let _ = home;
        command(exe)
    }
    #[cfg(target_os = "linux")]
    {
        let mut command = command(crate::backends::appimage::launcher(exe));
        for (name, value) in [
            ("QT_QPA_PLATFORM", "xcb"),
            ("SDL_VIDEODRIVER", "x11"),
            ("GDK_BACKEND", "x11"),
            ("QT_LINUX_ACCESSIBILITY_ALWAYS_ON", "1"),
        ] {
            command.env(name, value);
        }
        if let Some(home) = home {
            keep_under(&mut command, home, std::env::var_os("HOME").as_deref());
        }
        command
    }
}

/// Points `HOME` and the XDG folders at `home`, so nothing an emulator writes
/// lands in the player's own folders. `HOME` too, since Dolphin, Cemu and
/// RPCS3 put a `.desktop` file for Discord under `$HOME/.local/share`
/// whatever `XDG_DATA_HOME` says (seen 27 December 2026). The two files of the
/// player's that are found through `HOME` or `XDG_CONFIG_HOME`, X's cookie
/// and PulseAudio's, are named outright.
#[cfg(target_os = "linux")]
fn keep_under(command: &mut Command, home: &Path, players: Option<&OsStr>) {
    for name in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
        command.env(name, home);
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| players.map(|own| Path::new(own).join(".config")));
    let theirs = [
        ("PULSE_COOKIE", config.map(|config| config.join("pulse").join("cookie"))),
        ("XAUTHORITY", players.map(|own| Path::new(own).join(".Xauthority"))),
    ];
    for (name, file) in theirs {
        if let Some(file) = file.filter(|file| std::env::var_os(name).is_none() && file.is_file()) {
            command.env(name, file);
        }
    }
}

/// What an AppImage's own starting script sets for Omoio alone, however it
/// is spelled.
#[cfg(target_os = "linux")]
const APPIMAGE_OWN: [&str; 4] = ["APPIMAGE", "APPDIR", "ARGV0", "OWD"];

/// Variables that hold a path, or a list of paths split by `:`, that an
/// AppImage points into itself.
#[cfg(target_os = "linux")]
fn may_point_into_the_image(name: &str) -> bool {
    ["LD_LIBRARY_PATH", "LD_PRELOAD", "PATH", "XDG_DATA_DIRS", "GSETTINGS_SCHEMA_DIR", "GI_TYPELIB_PATH", "QT_PLUGIN_PATH"]
        .contains(&name)
        || ["GTK_", "GDK_PIXBUF_", "GIO_", "GST_", "PYTHON"].iter().any(|start| name.starts_with(start))
}

#[cfg(target_os = "linux")]
fn clean(command: &mut Command, env: impl Iterator<Item = (OsString, OsString)>) {
    let env: Vec<(OsString, OsString)> = env.collect();
    let value = |wanted: &str| env.iter().find(|(name, _)| name == wanted).map(|(_, value)| value.clone());
    let Some(image) = value("APPDIR").filter(|dir| !dir.is_empty()) else {
        return;
    };
    let image = image.to_string_lossy().trim_end_matches('/').to_string();
    let inside = |part: &str| part == image || part.starts_with(&format!("{image}/"));
    for (name, held) in &env {
        let Some(name_text) = name.to_str() else { continue };
        // GTK_THEME is set by the AppImage's GTK hook to a theme of its own.
        if APPIMAGE_OWN.contains(&name_text) || name_text.starts_with("APPIMAGE_") || name_text == "GTK_THEME" {
            command.env_remove(name);
        } else if may_point_into_the_image(name_text) {
            let Some(held) = held.to_str() else { continue };
            let kept: Vec<&str> = held.split(':').filter(|part| !inside(part)).collect();
            let kept_any = kept.iter().any(|part| !part.is_empty());
            if kept.len() != held.split(':').count() {
                if kept_any {
                    command.env(name, kept.join(":"));
                } else {
                    command.env_remove(name);
                }
            }
        }
    }
}

/// Stands in for `tauri-plugin-opener` on Linux, which starts the browser with
/// Omoio's own environment. It answers the same command, under the same
/// permission, and opens only what capabilities/default.json lists.
#[cfg(target_os = "linux")]
pub fn opener<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("opener").invoke_handler(tauri::generate_handler![open_url]).build()
}

#[cfg(target_os = "linux")]
const MAY_OPEN: [&str; 9] = [
    "https://www.playstation.com/*",
    "https://rawg.io/*",
    "https://www.youtube.com/watch*",
    "https://rpcs3.net/*",
    "https://wiki.cemu.info/*",
    "https://wiki.dolphin-emu.org/*",
    "https://github.com/Bertrram/omoio/releases",
    "https://omoio.app/",
    "https://ko-fi.com/omoio",
];

#[cfg(target_os = "linux")]
fn may_open(url: &str) -> bool {
    MAY_OPEN.iter().any(|allowed| match allowed.strip_suffix('*') {
        Some(start) => url.starts_with(start),
        None => url == *allowed,
    })
}

#[cfg(target_os = "linux")]
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !may_open(&url) {
        return Err("Omoio doesn't open that address.".to_string());
    }
    open(&url).map_err(|why| {
        crate::omoio_log::line(&format!("Couldn't open {url}: {why}"));
        "Couldn't open your browser.".to_string()
    })
}

/// Hands a file, folder or address to the desktop, and collects the helper
/// once it has gone.
#[cfg(target_os = "linux")]
pub fn open(what: impl AsRef<OsStr>) -> std::io::Result<()> {
    let mut child = command("xdg-open").arg(what).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cleaned(env: &[(&str, &str)]) -> HashMap<String, Option<String>> {
        let mut command = Command::new("true");
        clean(&mut command, env.iter().map(|(name, value)| (OsString::from(name), OsString::from(value))));
        command
            .get_envs()
            .map(|(name, value)| {
                (name.to_string_lossy().into_owned(), value.map(|value| value.to_string_lossy().into_owned()))
            })
            .collect()
    }

    #[test]
    fn what_the_appimage_added_is_taken_out_and_the_players_own_is_kept() {
        let changed = cleaned(&[
            ("APPIMAGE", "/home/a/Omoio.AppImage"),
            ("APPDIR", "/tmp/.mount_Omoio"),
            ("ARGV0", "Omoio"),
            ("OWD", "/home/a"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_Omoio/usr/lib:/opt/mine/lib"),
            ("GTK_PATH", "/tmp/.mount_Omoio/usr/lib/gtk-3.0"),
            ("GST_PLUGIN_PATH", "/tmp/.mount_Omoio/usr/lib/gstreamer-1.0"),
            ("XDG_DATA_DIRS", "/tmp/.mount_Omoio/usr/share:/usr/share"),
            ("GTK_MODULES", "canberra"),
            ("PYTHONHOME", "/tmp/.mount_Omoio/usr"),
            ("HOME", "/home/a"),
        ]);
        for gone in ["APPIMAGE", "APPDIR", "ARGV0", "OWD", "GTK_PATH", "GST_PLUGIN_PATH", "PYTHONHOME"] {
            assert_eq!(changed.get(gone), Some(&None), "{gone}");
        }
        assert_eq!(changed["LD_LIBRARY_PATH"], Some("/opt/mine/lib".to_string()));
        assert_eq!(changed["XDG_DATA_DIRS"], Some("/usr/share".to_string()));
        assert!(!changed.contains_key("GTK_MODULES") && !changed.contains_key("HOME"));
    }

    #[test]
    fn an_omoio_that_is_no_appimage_hands_its_environment_on() {
        assert!(cleaned(&[("LD_LIBRARY_PATH", "/opt/lib"), ("PYTHONPATH", "/opt/py")]).is_empty());
    }

    #[test]
    fn an_emulators_own_folders_are_all_inside_omoios() {
        let mut command = Command::new("true");
        keep_under(&mut command, Path::new("/o/rpcs3"), None);
        let set: HashMap<_, _> = command.get_envs().collect();
        for name in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
            assert_eq!(set.get(OsStr::new(name)), Some(&Some(OsStr::new("/o/rpcs3"))), "{name}");
        }
    }

    #[test]
    fn the_browser_is_opened_only_for_what_the_page_may_ask_for() {
        let capabilities = include_str!("../capabilities/default.json");
        for allowed in MAY_OPEN {
            assert!(capabilities.contains(&format!("\"{allowed}\"")), "{allowed} isn't in the capabilities");
        }
        assert_eq!(capabilities.matches("\"url\":").count(), MAY_OPEN.len(), "one here for each there");
        assert!(may_open("https://rawg.io/apidocs") && may_open("https://github.com/Bertrram/omoio/releases"));
        assert!(!may_open("https://rawg.io.example.com/") && !may_open("file:///etc/passwd"));
    }
}
