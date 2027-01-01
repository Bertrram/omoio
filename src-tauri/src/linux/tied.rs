//! An emulator can't be made to end with Omoio once it runs: on Linux only the
//! process itself can ask for that (PR_SET_PDEATHSIG, prctl(2)). So no figures
//! are lent for a duel (tied.rs, coop/lender.rs).

use std::io::{ErrorKind, Result};

pub enum Tied {}

impl Tied {
    pub fn to(_pid: u32) -> Result<Tied> {
        Err(ErrorKind::Unsupported.into())
    }

    pub fn hold(&self, _on: bool) -> Result<()> {
        match *self {}
    }
}
