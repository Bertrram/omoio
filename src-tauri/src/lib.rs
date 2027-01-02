#![cfg_attr(
    not(windows),
    allow(
        dead_code,
        unused_imports,
        unused_mut,
        unused_variables,
        unreachable_code,
        reason = "what works an emulator's windows has no use on Linux yet (linux/mod.rs)"
    )
)]

pub mod archive;
pub mod covers;
mod auto_saves;
mod backends;
mod big_picture;
mod bring_over;
mod collected_hats;
mod collection;
mod commands;
mod controllers;
pub mod coop;
#[cfg_attr(not(windows), path = "linux/cursor.rs")]
mod cursor;
mod dsu;
mod duel_loans;
pub mod core;
#[cfg_attr(not(windows), path = "linux/event_log.rs")]
mod event_log;
mod figure_add;
mod figure_change;
mod figure_notes;
mod finds;
mod hardware;
mod hat_stats;
mod hid_pad;
mod keyboard_pad;
mod leftovers;
#[cfg(not(windows))]
mod linux;
mod omoio_log;
mod own_folders;
mod own_language;
mod own_portal;
mod prepared_graphics;
pub mod import;
mod import_room;
mod game_buttons;
mod game_extras;
mod net;
#[cfg_attr(not(windows), path = "linux/pad_battery.rs")]
mod pad_battery;
#[cfg_attr(not(windows), path = "linux/pad_driver.rs")]
mod pad_driver;
mod pads;
#[cfg_attr(not(windows), path = "linux/page_watch.rs")]
mod page_watch;
mod figure_pictures;
mod fps_counter;
mod place_line;
mod portal_lock;
mod portal_menu;
#[cfg_attr(not(windows), path = "linux/process_watch.rs")]
mod process_watch;
#[cfg_attr(not(windows), path = "linux/raw_input.rs")]
mod raw_input;
mod read_through;
#[cfg_attr(not(windows), path = "linux/real_portal.rs")]
mod real_portal;
mod report;
mod runs;
mod saves;
mod self_update;
pub mod session;
#[cfg(windows)]
mod signed;
mod slow;
mod no_sound;
mod sony_pad;
mod start_game;
mod switch_pro;
#[cfg_attr(not(windows), path = "linux/tied.rs")]
mod tied;
mod toy_menu;
mod upgrades;
#[cfg_attr(not(windows), path = "linux/vc_runtime.rs")]
mod vc_runtime;
mod whats_new;
mod window_place;
#[cfg(test)]
mod window_commands;

pub use real_portal::asked_to_change;

/// Notes the commands that hold the window up (`omoio_log::if_slow`). A plain
/// command does all its work in here, on the window's thread. An async one is
/// only started, and `commands::off_the_window` times what it does.
fn timed(run: impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static) -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    move |invoke| {
        let name = invoke.message.command().to_string();
        let asked = std::time::Instant::now();
        let known = run(invoke);
        omoio_log::if_slow(&name, asked.elapsed(), true);
        known
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(not(windows))]
    {
        linux::start_on_x11();
        linux::mind_nvidia();
    }
    omoio_log::say_if_start_fails();
    cursor::let_go_if_omoio_fails();
    start_game::first();
    omoio()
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
                    // An emulator's copy would go on without Omoio, and a
                    // half made one lie there until the next start.
                    figure_pictures::stop();
                    figure_pictures::still_copying();
                }
            })
        })
        .unwrap_or_else(|e| {
            omoio_log::line(&format!("Omoio couldn't start: {e}"));
            omoio_log::couldnt_open();
        });
}

#[cfg(windows)]
use tauri_plugin_opener::init as opener;
#[cfg(not(windows))]
use linux::opener;

/// The app itself, before it runs.
fn omoio() -> tauri::Builder<tauri::Wry> {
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
            // Not on Linux: no release has a file for it yet, and a build for
            // testers must never turn into one of those by itself.
            #[cfg(desktop)]
            if cfg!(windows) {
                app.handle().plugin(tauri_plugin_updater::Builder::new().installer_arg(start_game::UPDATED).build())?;
            }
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
        .invoke_handler(timed(tauri::generate_handler![
            commands::library_drawn,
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
            read_through::files_missing,
            read_through::check_files,
            read_through::stop_checking_files,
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
            no_sound::sound_steps,
            no_sound::sound_change,
            no_sound::game_volume,
            no_sound::set_game_volume,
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
            coop::commands::visit_stands,
            coop::commands::visit_ask_turn,
            coop::commands::visit_give_back,
            coop::commands::visit_leave,
            coop::commands::visit_figures,
            coop::commands::visit_put,
            coop::commands::visit_offers,
            coop::commands::visit_make,
            coop::commands::visit_off,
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
            commands::set_game_fullscreen,
            commands::list_sessions,
            commands::read_session_log,
            commands::read_omoio_log,
            commands::save_report,
            commands::report_game,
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
            commands::set_own_remote,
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
            commands::portal_load_halves,
            commands::portal_clear,
            portal_lock::portal_guests,
            commands::skylanders_collection,
            commands::skylander_upgrades,
            commands::skylander_hats,
            commands::collected_hats,
            finds::skylander_finds,
            commands::may_read_by_itself,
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
            figure_add::add_figures,
            figure_add::dropped_figures,
            figure_change::figure_change,
            figure_change::change_figure,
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
            place_line::place_line,
            commands::portal_menu_note,
            commands::portal_game,
            commands::portal_made_figures,
            commands::portal_make,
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
            commands::set_place_line,
            commands::set_hide_menu_from_capture,
            commands::set_own_figures_only,
            commands::set_hide_special_editions,
            commands::support_offer,
            commands::set_toy_guide_seen,
            commands::set_auto_update,
            commands::set_auto_update_emulators,
            commands::set_buttons_shown_as,
            game_buttons::game_buttons,
            game_buttons::set_game_button,
            game_buttons::reset_game_buttons,
            game_buttons::reset_game_button,
            game_buttons::undo_game_buttons,
            game_buttons::show_game_buttons,
            commands::set_show_skylanders,
            commands::shows_skylanders,
            commands::pads_connected,
            commands::pads_to_press,
            pad_battery::pad_batteries,
        ]))
}
