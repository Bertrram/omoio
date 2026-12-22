//! The friend's side: stands between the page and the path, so the page sees
//! one address on this PC that never changes.

#![expect(unused_variables, reason = "the bodies marked todo")]

use super::path::Path;
use std::sync::Arc;

/// Starts passing packets between `path` and the page, and gives the port on
/// 127.0.0.1 the page should connect to.
pub fn start(path: Arc<Path>) -> Result<u16, String> {
    todo!()
}
