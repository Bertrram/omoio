//! Which figure is in which slot of the portal, and whose it is, so a second
//! player can never push off a figure that isn't theirs.

#![allow(unused_variables, reason = "none of these has a body yet")]

use crate::core::coop::words::Why;
use crate::core::figures::Kind;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    Host,
    Friend,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Placed {
    pub owner: Owner,
    pub file: PathBuf,
    pub id: u16,
    pub kind: Kind,
}

/// Where a figure goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub slot: usize,
    /// The slots to empty first. Only ever the same owner's.
    pub off_first: Vec<usize>,
}

/// Knows of nothing and has room for nothing until this is built.
#[derive(Default)]
pub struct Slots {}

impl Slots {
    /// Where a figure of `kind` that `owner` puts on goes, with `on` what the
    /// emulator says is on its portal.
    pub fn choose(&self, owner: Owner, kind: Kind, on: &[String]) -> Result<Choice, Why> {
        Err(Why::Failed)
    }

    pub fn put(&mut self, slot: usize, placed: Placed) {}

    pub fn off(&mut self, slot: usize) -> Option<Placed> {
        None
    }

    pub fn of(&self, owner: Owner) -> Vec<(usize, Placed)> {
        Vec::new()
    }
}
