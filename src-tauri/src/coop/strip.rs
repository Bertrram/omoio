//! The strip over the host's game: a line at the top for a few seconds when
//! something changes, such as who has the controller (src/strip.html). It
//! can't be clicked and never has the front, and nothing depends on it: over
//! an emulator that has the whole screen to itself it may not be seen.

use std::path::PathBuf;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "strip";
const SIZE: LogicalSize<f64> = LogicalSize::new(720.0, 96.0);

/// Puts it over the screen Omoio is on. Made on the main thread, without
/// waiting for it.
pub(super) fn open(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if handle.get_webview_window(LABEL).is_none() {
            if let Err(err) = make(&handle) {
                crate::omoio_log::line(&format!("couldn't make the strip over a game: {err}"));
            }
        }
    });
}

fn make(app: &AppHandle) -> tauri::Result<()> {
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PathBuf::from("strip.html")))
        .title("Omoio")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false);
    // X11 draws nothing see-through without a compositing manager.
    #[cfg(target_os = "linux")]
    let builder = if crate::x11::composited() {
        builder
    } else {
        let (red, green, blue) = crate::x11::OPAQUE;
        builder.transparent(false).background_color(tauri::window::Color(red, green, blue, 255))
    };
    let strip = builder.build()?;
    #[cfg(windows)]
    strip.set_ignore_cursor_events(true)?;
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        // GTK applies the input shape when the hidden widget gets a window.
        // Tao's Linux request assumes the window already exists.
        strip.gtk_window()?.input_shape_combine_region(Some(&gtk::cairo::Region::create()));
    }
    let screen = app.get_webview_window("main").map(|main| main.current_monitor()).transpose()?.flatten();
    if let Some(screen) = screen {
        // Moved first: arriving on a screen of another scale changes its size.
        strip.set_position(*screen.position())?;
        let width = SIZE.to_physical::<i32>(screen.scale_factor()).width;
        let left = screen.position().x + (screen.size().width as i32 - width) / 2;
        strip.set_size(SIZE)?;
        strip.set_position(PhysicalPosition::new(left, screen.position().y))?;
    }
    strip.show()
}

/// On the main thread too, so one asked for a moment ago is there to close.
pub(super) fn close(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(strip) = handle.get_webview_window(LABEL) {
            let _ = strip.destroy();
        }
    });
}
