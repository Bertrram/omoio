//! The logs of games played, and the reports made from them.

use crate::backends::rpcs3;
use crate::core::playlog::{self, Session as PlaySession};
use std::path::{Path, PathBuf};
use super::{game_and_emulator, off_the_window, omoio_data_dir};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub fn clear_session_logs(app: AppHandle) -> Result<(), String> {
    let data = omoio_data_dir(&app)?;
    // Play time starts from these sessions, so it is kept before they go.
    crate::core::playtime::read(&data)
        .map_err(|_| "Couldn't keep your play time, so the logs are still there. Try again in a moment.")?;
    crate::session::forget_kept(&data.join("logs"))
}

fn sessions_index(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(omoio_data_dir(app)?.join("logs").join("sessions.json"))
}

/// Every session we kept, newest first. Optionally just one game's.
#[tauri::command]
pub fn list_sessions(app: AppHandle, title_id: Option<String>) -> Result<Vec<PlaySession>, String> {
    let text = std::fs::read_to_string(sessions_index(&app)?).unwrap_or_default();
    let all: Vec<PlaySession> = serde_json::from_str(&text).unwrap_or_default();
    Ok(match title_id {
        Some(id) => all.into_iter().filter(|s| s.title_id == id).collect(),
        None => all,
    })
}

/// Omoio's own log (omoio_log.rs), for the Logs page to copy.
#[tauri::command(async)]
pub fn read_omoio_log(app: AppHandle) -> Result<String, String> {
    crate::omoio_log::read()
        .map(|log| crate::report::without_whose(&app, &log))
        .ok_or_else(|| "Omoio hasn't written anything in its log yet.".to_string())
}

/// Writes one file to send when asking for help, about a session or about
/// Omoio alone (report.rs).
#[tauri::command]
pub async fn save_report(app: AppHandle, log_file: Option<String>, to: String) -> Result<(), String> {
    let session = match log_file {
        Some(log_file) => Some(
            list_sessions(app.clone(), None)?
                .into_iter()
                .find(|session| session.log_file == log_file)
                .ok_or("That session isn't in the list any more.")?,
        ),
        None => None,
    };
    let title_id = session.as_ref().map(|session| session.title_id.as_str());
    crate::report::write(&app, title_id, session.as_ref(), Path::new(&to))
}

/// Puts a report about one game on the desktop, with the log of the last time
/// it was played, and shows the file. Gives back the file's name.
#[tauri::command]
pub async fn report_game(app: AppHandle, title_id: String) -> Result<String, String> {
    off_the_window(move || {
        let (_, game) = game_and_emulator(&app, &title_id)?;
        let last = list_sessions(app.clone(), Some(title_id.clone()))?.into_iter().next();
        let name = format!("Omoio report, {}.txt", crate::start_game::file_name(&game.title));
        let to = app.path().desktop_dir().map_err(|e| e.to_string())?.join(&name);
        crate::report::write(&app, Some(&title_id), last.as_ref(), &to)
            .map_err(|_| "Couldn't put the report on the desktop. Save it under Logs in Settings.".to_string())?;
        rpcs3::show_in_explorer(&to);
        Ok(name)
    })
    .await?
}

/// The kept log of one session, for when the errors alone are not enough.
/// Only a log in the list of sessions is read, never any other file.
#[tauri::command]
pub async fn read_session_log(app: AppHandle, path: String) -> Result<String, String> {
    off_the_window(move || {
        let logs = omoio_data_dir(&app)?.join("logs");
        list_sessions(app, None)?
            .iter()
            .find(|session| session.log_file == path)
            .and_then(|session| kept_log(&logs, Path::new(&session.log_file)))
            // One kept before logs had a limit can be any size.
            .and_then(|log| crate::core::files::read_ends(&log, crate::core::files::LOG_END).ok())
            .map(|log| crate::report::without_addresses(&log))
            .ok_or_else(|| "That log isn't there any more.".to_string())
    })
    .await?
}

/// `path` with every link in it followed, when that is a file in the `logs`
/// folder. It is looked at as written first: following a path on another PC
/// would already have Windows sign in there.
fn kept_log(logs: &Path, path: &Path) -> Option<PathBuf> {
    if !path.starts_with(logs) {
        return None;
    }
    let file = path.canonicalize().ok()?;
    (file.starts_with(logs.canonicalize().ok()?) && file.is_file()).then_some(file)
}

/// A question about this session, ready to paste wherever it helps.
#[tauri::command]
pub fn session_prompt(app: AppHandle, log_file: String) -> Result<String, String> {
    let text = std::fs::read_to_string(sessions_index(&app)?).unwrap_or_default();
    let all: Vec<PlaySession> = serde_json::from_str(&text).unwrap_or_default();
    let session = all
        .iter()
        .find(|s| s.log_file == log_file)
        .ok_or_else(|| "That session isn't in the list any more.".to_string())?;

    // What is set for this game now, rather than what was set when it ran.
    // Anyone advising needs to know what has already been tried.
    let applied: Vec<(String, String)> = rpcs3::game_config::read(&app, &session.title_id)
        .into_iter()
        .map(|(key, value)| (key.split('\n').collect::<Vec<_>>().join(" / "), value))
        .collect();

    // Omoio sets this one for every game, to fit the screen and the card.
    let scale = rpcs3::game_config::in_use(&app, &session.title_id).remove(rpcs3::game_config::RESOLUTION);

    Ok(crate::report::without_addresses(&playlog::troubleshooting_prompt(session, &applied, scale.as_deref())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_in_the_logs_folder_is_read_as_a_log() {
        let root = std::env::temp_dir().join(format!("omoio-kept-log-{}", std::process::id()));
        let (logs, beside) = (root.join("logs"), root.join("logs-too"));
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::create_dir_all(&beside).unwrap();
        std::fs::write(logs.join("BCES00850-1.log"), "kept").unwrap();
        std::fs::write(root.join("settings.json"), "secret").unwrap();
        std::fs::write(beside.join("secret.log"), "secret").unwrap();
        // A link to a folder, which anyone may make, unlike one to a file.
        let link = logs.join("out");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&beside).output().unwrap();
        assert!(made.status.success() && link.join("secret.log").is_file(), "the link is there to be refused");

        let log = kept_log(&logs, &logs.join("BCES00850-1.log")).unwrap();
        assert_eq!(std::fs::read_to_string(log).unwrap(), "kept");
        for refused in [
            logs.join("..").join("settings.json"),
            logs.join("..\\logs-too\\secret.log"),
            link.join("secret.log"),
            root.join("settings.json"),
            beside.join("secret.log"),
            PathBuf::from("C:\\Windows\\win.ini"),
            PathBuf::from("..\\settings.json"),
            PathBuf::from("BCES00850-1.log"),
            PathBuf::from("\\\\127.0.0.1\\nothing\\x.log"),
            logs.clone(),
            logs.join("gone.log"),
        ] {
            assert_eq!(kept_log(&logs, &refused), None, "{}", refused.display());
        }
        // The logs folder may itself be reached through a link.
        let through = root.join("moved");
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&through).arg(&logs).output().unwrap();
        assert!(made.status.success());
        assert!(kept_log(&through, &through.join("BCES00850-1.log")).is_some());

        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir(&through);
        let _ = std::fs::remove_dir_all(&root);
    }
}
