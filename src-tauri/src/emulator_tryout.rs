//! Installs each emulator through Omoio's own code into the data folder the
//! environment names, and starts it on free homebrew. Run by hand, under a
//! virtual screen, with the user folders in a scratch folder:
//! `OMOIO_HOMEBREW=<folder> cargo test real_emulators -- --ignored --nocapture`
//! The folder holds `Universal-Updater.3dsx`, `apollo-ps3.pkg`, `appstore.rpx`,
//! `wii/apps/fceugx/boot.dol` and `PS3UPDAT.PUP`.

use crate::backends::EmulatorBackend;
use crate::core::console::Console;
use crate::core::library::Game;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};

fn game(console: Console, title_id: &str, title: &str, path: PathBuf) -> Game {
    Game {
        console,
        title_id: title_id.to_string(),
        title: title.to_string(),
        version: None,
        update_version: None,
        path,
        size_bytes: 0,
    }
}

fn shows_a_window(pid: u32) -> Option<String> {
    for _ in 0..240 {
        let found = crate::x11::windows_of(pid).into_iter().find(|&window| crate::x11::visible(window));
        if let Some(window) = found {
            // Time for the game's own title and a first log.
            std::thread::sleep(Duration::from_secs(8));
            let titles: Vec<String> = crate::x11::windows_of(pid)
                .into_iter()
                .filter(|&window| crate::x11::visible(window))
                .map(crate::x11::title)
                .collect();
            return Some(format!("{window:#x} {titles:?}"));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    None
}

/// Starts `game`, checks the process is the emulator's and has a window and a
/// log, and ends it.
fn play(app: &AppHandle, backend: &dyn EmulatorBackend, game: &Game) -> Result<(), String> {
    let exe = backend.exe(app)?;
    let _ = backend.prepare(app, game, None);
    let players = [crate::core::pad_layout::Player::on(crate::core::pad_layout::Pad::keyboard())];
    println!("  layout: {:?}", backend.write_layout(app, "", &players));
    let launched = backend.launch(app, game)?;
    let pid = launched.pid;
    let window = shows_a_window(pid);
    let runs = std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    let ours = crate::backends::processes::copies(&exe).1;
    let log = backend.log_file(app);
    let said = log.as_ref().and_then(|log| std::fs::read_to_string(log).ok());
    println!("  pid {pid} is {runs:?}");
    println!("  copies of {}: {ours:?}", exe.display());
    println!("  window: {window:?}");
    println!("  log {log:?}: {:?} lines", said.as_ref().map(|said| said.lines().count()));
    println!("  version from log: {:?}", said.as_ref().and_then(|said| backend.version_from_log(said)));
    if let Some(shot) = std::env::var_os("OMOIO_HOMEBREW").map(PathBuf::from) {
        let name = shot.join(format!("shot-{}.png", backend.name()));
        let _ = std::process::Command::new("import").args(["-window", "root"]).arg(name).status();
    }
    crate::backends::processes::end_all(&exe, &|_| false);
    std::thread::sleep(Duration::from_secs(1));
    if runs.as_deref() != Some(exe.as_path()) {
        return Err(format!("the process runs {runs:?}, not {exe:?}"));
    }
    window.map(drop).ok_or_else(|| "no window".to_string())
}

#[test]
#[ignore = "downloads the emulators and starts them"]
fn real_emulators() {
    let homebrew = PathBuf::from(std::env::var("OMOIO_HOMEBREW").expect("OMOIO_HOMEBREW"));
    let only = std::env::var("OMOIO_ONLY").unwrap_or_default();
    let wanted = |name: &str| only.is_empty() || only.split(',').any(|one| one == name);
    let app = tauri::Builder::default()
        .any_thread()
        .manage(crate::commands::InstallState::default())
        .manage(crate::session::Session::default())
        .manage(crate::coop::Coop::default())
        .build(tauri::generate_context!())
        .expect("an app");
    let app = app.handle().clone();
    let block = tauri::async_runtime::block_on::<std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>>>>>;
    let stop = || Arc::new(AtomicBool::new(false));
    let mut failed = Vec::new();
    let mut note = |what: &str, result: Result<(), String>| {
        println!("{what}: {result:?}");
        if let Err(why) = result {
            failed.push(format!("{what}: {why}"));
        }
    };
    let backend = |console| crate::backends::for_console(console).expect("a backend");

    if wanted("azahar") {
        println!("Azahar install: {:?}", block(Box::pin(crate::backends::azahar::install(app.clone(), stop()))));
        let azahar = backend(Console::N3ds);
        println!("  version {:?}", azahar.detect_version(&app));
        let homebrew = game(Console::N3ds, "0004000000000000", "Universal Updater", homebrew.join("Universal-Updater.3dsx"));
        note("Azahar", play(&app, azahar, &homebrew));
    }
    if wanted("dolphin") {
        println!("Dolphin install: {:?}", block(Box::pin(crate::backends::dolphin::install::install(app.clone(), stop()))));
        let dolphin = backend(Console::Wii);
        println!("  version {:?}", dolphin.detect_version(&app));
        // A virtual screen has no DRI3, which Dolphin's Vulkan needs.
        let config = crate::backends::dolphin::install::user_dir(&app).unwrap().join("Config");
        std::fs::create_dir_all(&config).unwrap();
        crate::backends::dolphin::ini::update(&config.join("Dolphin.ini"), &[("Core", "GFXBackend", "OGL")]).unwrap();
        let homebrew = game(Console::Wii, "FCEUGX", "FCE Ultra GX", homebrew.join("wii/apps/fceugx/boot.dol"));
        note("Dolphin", play(&app, dolphin, &homebrew));
    }
    for (name, official) in [("cemu", false), ("cemu-official", true)] {
        if !wanted(name) {
            continue;
        }
        let installed = block(Box::pin(crate::backends::cemu::install(
            app.clone(),
            Some(if official { crate::backends::cemu::release::Build::Official } else { crate::backends::cemu::release::Build::Omoio }),
            stop(),
        )));
        println!("Cemu (official {official}) install: {installed:?}");
        println!("  resources {:?}", app.path().resource_dir());
        let cemu = backend(Console::WiiU);
        println!("  version {:?}", cemu.detect_version(&app));
        let homebrew = game(Console::WiiU, "0005000000000000", "Homebrew App Store", homebrew.join("appstore.rpx"));
        note(name, play(&app, cemu, &homebrew));
    }
    if wanted("rpcs3") {
        println!("RPCS3 install: {:?}", block(Box::pin(crate::backends::rpcs3::install(app.clone(), stop()))));
        let rpcs3 = backend(Console::Ps3);
        println!("  version {:?}", rpcs3.detect_version(&app));
        let firmware = crate::backends::rpcs3::firmware::install(&app, &homebrew.join("PS3UPDAT.PUP"));
        println!("  firmware: {firmware:?}");
        note("RPCS3 firmware", firmware.map(drop));
        let package = crate::backends::rpcs3::launch::install_package(&app, &homebrew.join("apollo-ps3.pkg"));
        println!("  package: {package:?}");
        note("RPCS3 package", package);
        let games = crate::backends::rpcs3::install_dir(&app).unwrap().join("dev_hdd0").join("game");
        let installed: Vec<PathBuf> = std::fs::read_dir(&games).into_iter().flatten().flatten().map(|e| e.path()).collect();
        println!("  installed: {installed:?}");
        match installed.iter().find(|path| Path::new(path).join("USRDIR").join("EBOOT.BIN").is_file()) {
            Some(path) => {
                let homebrew = game(Console::Ps3, "NP0APOLLO", "Apollo Save Tool", path.clone());
                note("RPCS3", play(&app, rpcs3, &homebrew));
            }
            None => note("RPCS3", Err("the package left no game".to_string())),
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
