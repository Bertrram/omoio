//! An emulator's sound can't be sent to a friend from Linux yet
//! (coop/sound.rs).

use super::peer::Out;
use super::{Running, Trouble};
use std::sync::Arc;

pub fn sound(_pid: u32, _out: Arc<dyn Out>, _silent: impl Fn() + Send + 'static) -> Result<Running, Trouble> {
    Err(Trouble::NoSound)
}
