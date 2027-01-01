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
mod cursor;
mod dsu;
mod duel_loans;
pub mod core;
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
mod omoio_log;
mod own_folders;
mod own_language;
mod own_portal;
mod prepared_graphics;
pub mod import;
mod import_room;
mod game_extras;
mod net;
mod pad_battery;
mod pad_driver;
mod pads;
mod page_watch;
mod figure_pictures;
mod fps_counter;
mod portal_lock;
mod portal_menu;
mod process_watch;
mod raw_input;
mod read_through;
mod real_portal;
mod report;
mod runs;
mod saves;
mod self_update;
pub mod session;
mod signed;
mod slow;
mod no_sound;
mod sony_pad;
mod start_game;
mod switch_pro;
mod tied;
mod toy_menu;
mod upgrades;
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
                        commands::saves::wait_for_saves(&handle);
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
                let picture = commands::library::trophy_picture(&app, &address);
                let response = tauri::http::Response::builder()
                    .status(if picture.is_some() { 200 } else { 404 })
                    .header("Content-Type", "image/png");
                if let Ok(response) = response.body(picture.unwrap_or_default()) {
                    responder.respond(response);
                }
            });
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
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
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().installer_arg(start_game::UPDATED).build())?;
            // In the log, the last of these says how far a start came that
            // ended without a word.
            omoio_log::line("Starting: the window is placed");
            big_picture::start(app.handle());
            real_portal::watch(app.handle());
            omoio_log::line("Starting: the controllers are listened to");
            figure_pictures::tidy(app.handle());
            commands::importing::tidy_unpacking(app.handle());
            commands::library::count_missed_sessions(app.handle());
            commands::saves::finish_moving_saves(app.handle());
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
            commands::emulators::get_rpcs3_version,
            commands::emulators::install_rpcs3,
            commands::emulators::cancel_rpcs3_install,
            commands::emulators::previous_rpcs3,
            commands::emulators::go_back_rpcs3,
            commands::emulators::get_firmware_version,
            commands::emulators::look_for_firmware,
            commands::emulators::install_firmware,
            commands::library::list_games,
            commands::library::library_notice,
            commands::importing::import_game,
            commands::importing::find_game,
            commands::importing::import_check,
            commands::importing::import_console,
            commands::library::game_warning,
            read_through::files_missing,
            read_through::check_files,
            read_through::stop_checking_files,
            commands::playing::launch_game,
            commands::playing::launch_warning,
            commands::playing::asked_game,
            commands::playing::make_shortcut,
            commands::game_settings::game_settings,
            commands::game_settings::set_game_settings,
            commands::game_settings::set_picture,
            commands::game_settings::set_smooth,
            commands::game_settings::own_textures,
            commands::game_settings::open_own_textures,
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
            commands::playing::stop_game,
            commands::playing::playing_game,
            commands::playing::first_start,
            commands::playing::set_game_fullscreen,
            commands::sessions::list_sessions,
            commands::sessions::read_session_log,
            commands::sessions::read_omoio_log,
            commands::sessions::save_report,
            commands::sessions::report_game,
            commands::portal::late_pad_note,
            commands::sessions::session_prompt,
            commands::library::game_compatibility,
            commands::library::refresh_compatibility,
            commands::packs::community_packs,
            commands::packs::set_community_pack,
            commands::packs::refresh_community,
            commands::packs::dropped_pack,
            commands::packs::add_community_pack,
            commands::packs::remove_community_pack,
            commands::packs::open_kept_packs,
            commands::packs::kept_packs_told,
            commands::packs::cancel_community,
            commands::scanning::scan_folder,
            bring_over::old_emulators,
            bring_over::choose_old_emulator,
            bring_over::look_over,
            bring_over::bring_over,
            commands::updates::game_updates,
            commands::updates::install_update,
            commands::updates::cancel_update,
            commands::saves::game_saves,
            commands::library::game_trophies,
            commands::saves::back_up_saves,
            commands::saves::restore_saves,
            commands::saves::start_saves_over,
            commands::saves::forget_backup,
            commands::saves::keep_backup,
            commands::game_settings::prepared_graphics,
            commands::game_settings::clear_prepared_graphics,
            commands::saves::take_out_backup,
            commands::saves::bring_in_backup,
            commands::settings::get_account,
            commands::settings::list_regions,
            commands::settings::set_username,
            commands::settings::set_region,
            commands::settings::list_languages,
            commands::settings::set_game_language,
            whats_new::whats_new_due,
            whats_new::whats_new_seen,
            self_update::note_update,
            self_update::update_starts,
            self_update::update_missed,
            commands::settings::needs_setup,
            commands::settings::finish_setup,
            commands::updates::pending_updates,
            commands::catalogue::catalogue,
            commands::catalogue::toy_versions,
            commands::catalogue::add_to_library,
            commands::updates::installed_packages,
            commands::updates::install_package,
            commands::updates::remove_package,
            commands::importing::dropped_kind,
            commands::library::cancel_compatibility,
            commands::controllers::controller_view,
            commands::controllers::set_up_controller,
            commands::controllers::set_own_remote,
            commands::controllers::save_controller,
            commands::controllers::undo_controllers,
            commands::controllers::forget_controller,
            commands::library::set_covers,
            commands::library::set_rawg_key,
            commands::library::fetch_covers,
            commands::catalogue::catalogue_cover,
            commands::emulators::emulator_versions,
            commands::emulators::install_cemu,
            commands::emulators::cancel_cemu_install,
            commands::emulators::install_dolphin,
            commands::emulators::cancel_dolphin_install,
            commands::emulators::retro_achievements,
            commands::emulators::set_retro_achievements,
            commands::emulators::open_retro_achievements,
            commands::emulators::install_azahar,
            commands::emulators::cancel_azahar_install,
            commands::emulators::cemu_keys,
            commands::emulators::add_cemu_keys,
            commands::game_settings::use_opengl,
            commands::emulators::emulator_updates,
            commands::controllers::pad_input,
            commands::portal::portal_figures,
            commands::portal::portal_load,
            commands::portal::portal_load_halves,
            commands::portal::portal_clear,
            portal_lock::portal_guests,
            commands::skylanders::skylanders_collection,
            commands::skylanders::skylander_upgrades,
            commands::skylanders::skylander_hats,
            commands::skylanders::collected_hats,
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
            commands::skylanders::figure_pictures,
            commands::skylanders::get_figure_pictures,
            commands::skylanders::stop_figure_pictures,
            commands::skylanders::used_skylanders,
            commands::skylanders::figures,
            commands::skylanders::villains,
            commands::portal::run_traps,
            figure_add::add_figures,
            figure_add::dropped_figures,
            figure_change::figure_change,
            figure_change::change_figure,
            commands::skylanders::delete_figure,
            commands::skylanders::figure_copies,
            commands::skylanders::restore_figure,
            figure_notes::favourite_figure,
            figure_notes::rename_figure,
            figure_notes::start_figure_over,
            figure_notes::swapper_pairs,
            figure_notes::note_pair,
            figure_notes::forget_pair,
            figure_notes::last_figure,
            commands::portal::close_portal_menu,
            commands::portal::open_portal_menu,
            commands::portal::portal_menu_family,
            commands::portal::portal_menu_note,
            commands::portal::portal_game,
            commands::portal::portal_made_figures,
            commands::portal::portal_make,
            commands::portal::pads_held,
            commands::controllers::steam_running,
            commands::portal::figure_characters,
            commands::portal::portal_create,
            commands::portal::portal_button,
            commands::portal::set_portal_button,
            commands::toys::toy_game,
            commands::toys::toy_places,
            commands::toys::toy_load,
            commands::toys::toy_remove,
            commands::toys::toy_offers,
            commands::toys::toy_create,
            commands::toys::toy_files,
            commands::toys::delete_toy_figure,
            commands::toys::rename_toy_figure,
            commands::toys::toypad_move,
            commands::toys::toypad_lights,
            commands::settings::get_settings,
            commands::settings::set_start_fullscreen,
            commands::settings::set_copy_saves_after_play,
            commands::settings::set_show_fps,
            commands::settings::set_keep_sessions,
            commands::settings::get_places,
            commands::settings::reveal_folder,
            commands::library::forget_all_games,
            commands::sessions::clear_session_logs,
            commands::library::remove_game,
            commands::settings::get_games_folder,
            commands::settings::set_games_folder,
            commands::importing::import_archive,
            commands::importing::cancel_import,
            commands::importing::begin_import,
            import_room::import_room,
            game_extras::extras_last,
            game_extras::extras_there,
            game_extras::remove_extras,
            commands::restart_blocked,
            own_language::language,
            own_language::language_offer,
            own_language::set_language,
            commands::playing::big_picture,
            commands::playing::set_big_picture,
            commands::playing::resume_game,
            commands::settings::set_start_in_big_picture,
            commands::settings::set_big_picture_text,
            commands::settings::set_hide_menu_from_capture,
            commands::settings::set_own_figures_only,
            commands::settings::set_hide_special_editions,
            commands::settings::support_offer,
            commands::settings::set_toy_guide_seen,
            commands::settings::set_auto_update,
            commands::settings::set_auto_update_emulators,
            commands::settings::set_buttons_shown_as,
            commands::settings::set_show_skylanders,
            commands::settings::shows_skylanders,
            commands::controllers::pads_connected,
            commands::controllers::pads_to_press,
            pad_battery::pad_batteries,
        ]))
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
