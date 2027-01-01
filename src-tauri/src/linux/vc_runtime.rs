//! The emulators' builds for Linux need nothing of Microsoft's (vc_runtime.rs).

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

pub fn present() -> bool {
    true
}

pub async fn ensure(_cancel: &Arc<AtomicBool>, _say: impl Fn(u64, u64)) -> Result<(), String> {
    Ok(())
}
