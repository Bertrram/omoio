//! Batteries are read through XInput, which is Windows' (pad_battery.rs). On
//! Linux none is known yet, so none is called low.

#[derive(serde::Serialize)]
pub struct Batteries {
    low: Vec<String>,
    news: Vec<String>,
}

#[tauri::command]
pub fn pad_batteries() -> Batteries {
    Batteries { low: Vec::new(), news: Vec::new() }
}
