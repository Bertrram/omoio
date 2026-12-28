fn main() {
    tauri_build::build();
    // Windows looks for the app's own DLLs in System32 only (0x800,
    // LOAD_LIBRARY_SEARCH_SYSTEM32), never beside omoio.exe. Any program of
    // the player's can put a file there, and Omoio starts itself as
    // administrator to change a portal's driver (real_portal.rs).
    // The app gets a manifest that asks for the current common controls, and
    // an example with a window doesn't start without the same. Only Windows'
    // linker knows the switch.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        println!("cargo:rustc-link-arg-examples=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-examples=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    }
}
