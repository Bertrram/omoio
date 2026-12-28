pub mod archive;
pub mod covers;
mod auto_saves;
mod backends;
mod big_picture;
mod bring_over;
mod collection;
mod commands;
mod controllers;
pub mod coop;
mod cursor;
mod dsu;
mod duel_loans;
#[cfg(all(test, target_os = "linux"))]
mod emulator_tryout;
pub mod core;
#[cfg_attr(target_os = "linux", path = "event_log_linux.rs")]
mod event_log;
mod figure_notes;
mod hardware;
mod keyboard_pad;
mod keys;
mod leftovers;
mod omoio_log;
mod own_folders;
mod own_language;
mod own_portal;
mod prepared_graphics;
pub mod import;
mod import_room;
mod game_extras;
mod net;
mod system;
mod pad_battery;
#[cfg_attr(target_os = "linux", path = "pad_driver_linux.rs")]
mod pad_driver;
mod pads;
mod page_watch;
mod figure_pictures;
mod fps_counter;
mod portal_lock;
mod portal_menu;
#[cfg_attr(target_os = "linux", path = "process_watch_linux.rs")]
mod process_watch;
#[cfg_attr(target_os = "linux", path = "raw_input_linux.rs")]
mod raw_input;
mod real_portal;
mod report;
mod runs;
mod saves;
mod self_update;
pub mod session;
mod signed;
mod slow;
mod sony_pad;
mod spawn;
mod start_game;
mod switch_pro;
#[cfg_attr(target_os = "linux", path = "tied_linux.rs")]
mod tied;
mod toy_menu;
mod upgrades;
mod vc_runtime;
mod whats_new;
mod win_types;
mod window_place;
#[cfg(target_os = "linux")]
pub mod x11;
#[cfg(test)]
mod window_commands;

/// What has to be so before GTK starts, on the thread that starts it. Games
/// run inside Omoio's window, which Wayland doesn't allow between programs, so
/// Omoio draws with X11, under XWayland in a Wayland session.
#[cfg(target_os = "linux")]
pub fn before_start() {
    std::env::set_var("GDK_BACKEND", "x11");
    // The portals and base windows of the emulators are worked through the
    // accessibility bus (backends/qt.rs), which every program Omoio starts
    // then answers, with Qt's own file windows rather than the desktop's.
    std::env::set_var("QT_LINUX_ACCESSIBILITY_ALWAYS_ON", "1");
    std::env::remove_var("NO_AT_BRIDGE");
    std::env::remove_var("QT_QPA_PLATFORMTHEME");
    std::thread::spawn(backends::qt::turn_on_accessibility);
    if !x11::available() {
        let why = "Omoio needs an X11 display, and there is none. In a Wayland session, turn XWayland on and start Omoio again.";
        omoio_log::line(why);
        eprintln!("{why}");
        std::process::exit(1);
    }
    // WebKitGTK's DMABUF renderer draws nothing with NVIDIA's own driver on
    // X11, and can't work without a graphics device, as in some virtual
    // machines. Elsewhere it stays, being the quicker one.
    let nvidia = std::path::Path::new("/proc/driver/nvidia/version").exists();
    let no_device = !std::path::Path::new("/dev/dri").exists();
    if (nvidia || no_device) && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}

/// Opens the browser for the page. On Linux Omoio's own, which leaves the
/// AppImage's environment behind (spawn.rs).
fn opener<R: tauri::Runtime>() -> impl tauri::plugin::Plugin<R> {
    #[cfg(target_os = "linux")]
    return spawn::opener();
    #[cfg(windows)]
    return tauri_plugin_opener::init();
}

#[cfg(windows)]
pub use real_portal::asked_to_change;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    omoio_log::say_if_start_fails();
    cursor::let_go_if_omoio_fails();
    start_game::first();
    tauri::Builder::default()
        // Before everything else, so a second Omoio ends before it touches
        // anything the first one is using.
        .plugin(tauri_plugin_single_instance::init(|app, args, from| start_game::again(app, &args, &from)))
        .plugin(omoio_log::starting())
        .manage(commands::InstallState::default())
        .manage(session::Session::default())
        .manage(coop::Coop::default())
        // The game picture is a separate window sitting over ours, so it has to
        // be moved whenever ours is, and taken down when ours closes rather
        // than left running with nothing to sit on.
        .on_window_event(|window, event| {
            use tauri::{Manager, WindowEvent};
            let app = window.app_handle();
            let session = app.state::<session::Session>();
            if matches!(event, WindowEvent::CloseRequested { .. }) && window.label() == "main" {
                window_place::keep(app);
            }
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                    if let Some(main) = app.get_webview_window("main") {
                        session::place(&main, &session);
                    }
                }
                // A running game is ended, and its play time and log are
                // kept, before our window goes: the game's picture sits on
                // it, and Omoio goes with it. Off this thread, which draws
                // the window, since an emulator asked to close takes seconds.
                // Both are out of sight meanwhile, as the user asked for
                // them to go.
                // Saves on their way are waited for in the same way, so none
                // is left half in its place.
                WindowEvent::CloseRequested { api, .. }
                    if window.label() == "main"
                        && (session.playing().is_some()
                            || coop::has_to_end(app)
                            || app.state::<commands::InstallState>().is_moving_saves()) =>
                {
                    api.prevent_close();
                    let _ = window.hide();
                    start_game::closing();
                    let (handle, ours) = (app.clone(), window.clone());
                    std::thread::spawn(move || {
                        // Off this thread too: the call waits on the
                        // emulator's window, which may have hung.
                        let game = handle.clone();
                        std::thread::spawn(move || game.state::<session::Session>().hide_game());
                        // The friend is told before the game goes.
                        coop::close(&handle);
                        session::end_game(&handle);
                        session::finish_keeping();
                        commands::wait_for_saves(&handle);
                        // Started again before it was gone: it stays.
                        if start_game::wanted_back() {
                            let _ = ours.show();
                            let _ = ours.set_focus();
                            start_game::back(&handle);
                        } else {
                            let _ = ours.destroy();
                        }
                    });
                }
                // Only for our main window: the portal menu's window closes
                // as a game ends, and then the next game may already run.
                // Its session is written here and now: Omoio ends right
                // after. A close asked for over a game was seen to above.
                WindowEvent::Destroyed if window.label() == "main" => {
                    session::end_with_omoio(app);
                }
                WindowEvent::CloseRequested { api, .. }
                    if window.label() == coop::VISIT && coop::leaves_before_closing(app) =>
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
                WindowEvent::Destroyed if window.label() == coop::VISIT => coop::visit_closed(app),
                // Omoio's window came to the front, as Alt+Tab back to Omoio
                // brings it. Over a game that fills the screen the game gets
                // the front, since Omoio has nothing there to use. On Windows
                // Tauri sends this from WebView2's GotFocus, so it comes a
                // moment after the window became active (tauri-runtime-wry
                // 2.11.4, lib.rs).
                WindowEvent::Focused(true) if window.label() == "main" => {
                    session::omoio_activated(app);
                }
                _ => {}
            }
        })
        // Trophy pictures lie in RPCS3's folder, in the game's own files or
        // inside a disc image, so the page asks for each by name and gets
        // its bytes, instead of a file copied out for it.
        .register_asynchronous_uri_scheme_protocol("trophy", |context, request, responder| {
            let app = context.app_handle().clone();
            let address = request.uri().path().trim_start_matches('/').to_string();
            tauri::async_runtime::spawn_blocking(move || {
                let picture = commands::trophy_picture(&app, &address);
                let response = tauri::http::Response::builder()
                    .status(if picture.is_some() { 200 } else { 404 })
                    .header("Content-Type", "image/png");
                if let Ok(response) = response.body(picture.unwrap_or_default()) {
                    responder.respond(response);
                }
            });
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(system::plugin())
        .plugin(opener())
        .on_page_load(|webview, load| {
            use tauri::Manager;
            if webview.label() == "main" && load.event() == tauri::webview::PageLoadEvent::Finished {
                omoio_log::opened();
                page_watch::start(webview.app_handle());
            }
        })
        // The window is there before this runs (`setup`, tauri 2.11.5,
        // app.rs), and shows nothing until it is done.
        .setup(|app| {
            omoio_log::window_made();
            // First, so Big Picture fills the screen Omoio was on.
            window_place::restore(app.handle());
            // Upstream's feed has Windows only, and this port has none.
            #[cfg(windows)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().installer_arg(start_game::UPDATED).build())?;
            // In the log, the last of these says how far a start came that
            // ended without a word.
            omoio_log::line("Starting: the window is placed");
            big_picture::start(app.handle());
            real_portal::watch(app.handle());
            omoio_log::line("Starting: the controllers are listened to");
            figure_pictures::tidy(app.handle());
            commands::tidy_unpacking(app.handle());
            commands::count_missed_sessions(app.handle());
            commands::finish_moving_saves(app.handle());
            duel_loans::tidy_left(app.handle());
            own_folders::mark(app.handle());
            coop::visitors::tidy_left(app.handle());
            coop::away::take_in(app.handle());
            controllers::put_back_left_behind(app.handle());
            omoio_log::line("Starting: all is tidied up");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_hardware_info,
            commands::get_rpcs3_version,
            commands::install_rpcs3,
            commands::cancel_rpcs3_install,
            commands::previous_rpcs3,
            commands::go_back_rpcs3,
            commands::get_firmware_version,
            commands::look_for_firmware,
            commands::install_firmware,
            commands::list_games,
            commands::library_notice,
            commands::import_game,
            commands::find_game,
            commands::import_check,
            commands::import_console,
            commands::game_warning,
            commands::launch_game,
            commands::launch_warning,
            commands::asked_game,
            commands::make_shortcut,
            commands::game_settings,
            commands::set_game_settings,
            commands::set_picture,
            commands::set_smooth,
            commands::own_textures,
            commands::open_own_textures,
            slow::slow_steps,
            slow::slow_change,
            coop::commands::coop_state,
            coop::commands::coop_waits,
            coop::commands::coop_check,
            coop::commands::coop_seated,
            coop::commands::coop_hands,
            coop::commands::coop_name,
            coop::commands::coop_set_name,
            coop::commands::coop_code,
            coop::commands::coop_invite,
            coop::commands::coop_paste_reply,
            coop::commands::coop_let_in,
            coop::commands::coop_dont,
            coop::commands::coop_duel,
            coop::commands::coop_duel_put_on,
            coop::commands::coop_cancel,
            coop::commands::coop_start_game,
            coop::commands::coop_join,
            coop::commands::coop_joining,
            coop::commands::coop_system,
            coop::commands::coop_restarts,
            coop::commands::coop_for_friends,
            coop::commands::coop_make_room,
            coop::commands::coop_open_invite,
            coop::commands::coop_again,
            coop::commands::coop_not_now,
            coop::commands::coop_leave,
            coop::commands::coop_turn,
            coop::commands::coop_card,
            coop::commands::coop_remove,
            coop::commands::visit_open,
            coop::commands::visit_duel,
            coop::commands::visit_pictures,
            coop::commands::visit_key,
            coop::commands::visit_answer,
            coop::commands::visit_heard,
            coop::commands::visit_line,
            coop::commands::visit_ask_turn,
            coop::commands::visit_give_back,
            coop::commands::visit_leave,
            coop::commands::visit_figures,
            coop::commands::visit_put,
            coop::commands::visit_off,
            #[cfg(target_os = "linux")]
            coop::commands::visit_native_start,
            #[cfg(target_os = "linux")]
            coop::commands::visit_native_open,
            #[cfg(target_os = "linux")]
            coop::commands::visit_native_say,
            #[cfg(target_os = "linux")]
            coop::commands::visit_native_pad,
            #[cfg(target_os = "linux")]
            coop::commands::visit_native_picture,
            #[cfg(target_os = "linux")]
            coop::commands::visit_native_sound,
            #[cfg(target_os = "linux")]
            coop::commands::visit_native_close,
            pad_driver::driver_state,
            pad_driver::driver_install,
            pad_driver::driver_cancel,
            real_portal::real_portal,
            real_portal::get_portal_ready,
            real_portal::put_portal_back,
            real_portal::ask_about_portal,
            own_portal::own_portal_games,
            own_portal::set_own_portal_games,
            commands::stop_game,
            commands::playing_game,
            commands::first_start,
            commands::game_fills_screen,
            commands::set_game_fullscreen,
            commands::list_sessions,
            commands::read_session_log,
            commands::read_omoio_log,
            commands::save_report,
            commands::late_pad_note,
            commands::session_prompt,
            commands::game_compatibility,
            commands::refresh_compatibility,
            commands::community_packs,
            commands::set_community_pack,
            commands::refresh_community,
            commands::dropped_pack,
            commands::add_community_pack,
            commands::remove_community_pack,
            commands::open_kept_packs,
            commands::kept_packs_told,
            commands::cancel_community,
            commands::scan_folder,
            bring_over::old_emulators,
            bring_over::choose_old_emulator,
            bring_over::look_over,
            bring_over::bring_over,
            commands::game_updates,
            commands::install_update,
            commands::cancel_update,
            commands::game_saves,
            commands::game_trophies,
            commands::back_up_saves,
            commands::restore_saves,
            commands::start_saves_over,
            commands::forget_backup,
            commands::keep_backup,
            commands::prepared_graphics,
            commands::clear_prepared_graphics,
            commands::take_out_backup,
            commands::bring_in_backup,
            commands::get_account,
            commands::list_regions,
            commands::set_username,
            commands::set_region,
            commands::list_languages,
            commands::set_game_language,
            whats_new::whats_new_due,
            whats_new::whats_new_seen,
            self_update::note_update,
            self_update::update_starts,
            self_update::update_missed,
            commands::needs_setup,
            commands::finish_setup,
            commands::pending_updates,
            commands::catalogue,
            commands::toy_versions,
            commands::add_to_library,
            commands::installed_packages,
            commands::install_package,
            commands::remove_package,
            commands::dropped_kind,
            commands::cancel_compatibility,
            commands::controller_view,
            commands::set_up_controller,
            commands::save_controller,
            commands::undo_controllers,
            commands::forget_controller,
            commands::set_covers,
            commands::set_rawg_key,
            commands::fetch_covers,
            commands::catalogue_cover,
            commands::emulator_versions,
            commands::install_cemu,
            commands::cancel_cemu_install,
            commands::install_dolphin,
            commands::cancel_dolphin_install,
            commands::retro_achievements,
            commands::set_retro_achievements,
            commands::open_retro_achievements,
            commands::install_azahar,
            commands::cancel_azahar_install,
            commands::cemu_keys,
            commands::add_cemu_keys,
            commands::use_opengl,
            commands::emulator_updates,
            commands::pad_input,
            commands::portal_figures,
            commands::portal_load,
            commands::portal_clear,
            portal_lock::portal_guests,
            commands::skylanders_collection,
            commands::skylander_upgrades,
            runs::game_modes,
            runs::set_mode_on,
            runs::start_modes,
            runs::modes_opening,
            runs::modes_setup,
            runs::run_here,
            runs::run_start,
            runs::run_read_code,
            runs::run_do,
            runs::run_put_on,
            runs::run_put_other,
            runs::run_went_on,
            runs::run_make_ahead,
            runs::run_move_here,
            runs::run_keep,
            runs::run_delete,
            runs::run_save_picture,
            runs::run_pictures,
            commands::figure_pictures,
            commands::get_figure_pictures,
            commands::stop_figure_pictures,
            commands::used_skylanders,
            commands::figures,
            commands::villains,
            commands::run_traps,
            commands::add_figures,
            commands::delete_figure,
            commands::figure_copies,
            commands::restore_figure,
            figure_notes::favourite_figure,
            figure_notes::rename_figure,
            figure_notes::start_figure_over,
            figure_notes::swapper_pairs,
            figure_notes::note_pair,
            figure_notes::forget_pair,
            figure_notes::last_figure,
            commands::close_portal_menu,
            commands::open_portal_menu,
            commands::portal_menu_family,
            commands::portal_menu_note,
            commands::portal_game,
            commands::portal_made_figures,
            commands::pads_held,
            commands::steam_running,
            commands::figure_characters,
            commands::portal_create,
            commands::portal_button,
            commands::set_portal_button,
            commands::toy_game,
            commands::toy_places,
            commands::toy_load,
            commands::toy_remove,
            commands::toy_offers,
            commands::toy_create,
            commands::toy_files,
            commands::delete_toy_figure,
            commands::rename_toy_figure,
            commands::toypad_move,
            commands::toypad_lights,
            commands::get_settings,
            commands::set_start_fullscreen,
            commands::set_copy_saves_after_play,
            commands::set_show_fps,
            commands::set_keep_sessions,
            commands::get_places,
            commands::reveal_folder,
            commands::forget_all_games,
            commands::clear_session_logs,
            commands::remove_game,
            commands::get_games_folder,
            commands::set_games_folder,
            commands::import_archive,
            commands::cancel_import,
            commands::begin_import,
            import_room::import_room,
            game_extras::extras_last,
            game_extras::extras_there,
            game_extras::remove_extras,
            commands::restart_blocked,
            own_language::language,
            own_language::language_offer,
            own_language::set_language,
            commands::big_picture,
            commands::set_big_picture,
            commands::resume_game,
            commands::set_start_in_big_picture,
            commands::set_big_picture_text,
            commands::set_hide_menu_from_capture,
            commands::set_own_figures_only,
            commands::set_hide_special_editions,
            commands::support_offer,
            commands::set_toy_guide_seen,
            commands::set_auto_update,
            commands::set_auto_update_emulators,
            commands::set_buttons_shown_as,
            commands::set_show_skylanders,
            commands::shows_skylanders,
            commands::pads_connected,
            commands::pads_to_press,
            pad_battery::pad_batteries,
        ])
        .build(tauri::generate_context!())
        .map(|app| {
            app.run(|app, event| {
                // Windows shutting down, restarting or signing out closes no
                // window first: this is all that comes, with about five
                // seconds for it (`WM_ENDSESSION`, tao 0.35.3,
                // platform_impl/windows/event_loop.rs). Any other end has
                // seen to the game already, and then this finds none.
                if let tauri::RunEvent::Exit = event {
                    session::end_with_omoio(app);
                }
            })
        })
        .unwrap_or_else(|e| {
            omoio_log::line(&format!("Omoio couldn't start: {e}"));
            omoio_log::couldnt_open();
        });
}
