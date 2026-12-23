//! The Windows driver a friend's controller needs in a PS3 game: whether it
//! is there, and getting it from its makers when the host asks for it.

use serde::Serialize;

/// Where the driver stands. Sent with every `driver` event while it is being
/// installed. The page has the same in src/coop/types.ts.
#[allow(dead_code, reason = "nothing looks for the driver yet")]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Driver {
    /// It answers.
    Ready,
    Missing,
    /// In bytes.
    Fetching { done: u64, total: u64 },
    Checking,
    /// The makers' installer is open, or Windows is asking for permission.
    Installing,
    /// The player said no to Windows or closed the installer.
    Declined,
    /// What came isn't the file the makers published, and was deleted.
    WrongFile,
    NoConnection,
    /// Windows has to restart first.
    Restart,
    /// It was installed and doesn't answer.
    Silent,
}

const NOT_YET: &str = "Omoio can't look for the controller driver yet.";

#[tauri::command]
pub async fn driver_state() -> Result<Driver, String> {
    Err(NOT_YET.to_string())
}

/// Downloads the makers' installer, checks it and starts it. Resolves once
/// that has begun, and the rest comes as `driver` events.
#[tauri::command]
pub async fn driver_install() -> Result<(), String> {
    Err(NOT_YET.to_string())
}

#[tauri::command]
pub async fn driver_cancel() -> Result<(), String> {
    Err(NOT_YET.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_reads_it_as_it_is_written() {
        let json = |driver| serde_json::to_string(&driver).unwrap();
        assert_eq!(json(Driver::Fetching { done: 1, total: 2 }), r#"{"state":"fetching","done":1,"total":2}"#);
        assert_eq!(json(Driver::WrongFile), r#"{"state":"wrong-file"}"#);
    }
}
