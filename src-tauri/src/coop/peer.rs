//! The host's end of the WebRTC connection: the picture and sound go out, the
//! friend's pad and words come in.

#![expect(unused_variables, reason = "the bodies marked todo")]

use super::encode::Encoded;
use super::path::Path;
use crate::core::coop::code::Fingerprint;
use sha2::{Digest, Sha256};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use str0m::config::DtlsCert;

/// This PC's certificate for one session. A connection made anew within it
/// uses the same one, so the codes still hold.
pub struct Keys {
    cert: DtlsCert,
}

impl Keys {
    /// `Err` when Windows can't make one.
    pub fn new() -> Result<Keys, String> {
        let cert = str0m::crypto::from_feature_flags().dtls_provider.generate_certificate();
        Ok(Keys { cert: cert.ok_or("Windows couldn't make a certificate for the connection.")? })
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint(Sha256::digest(&self.cert.certificate).into())
    }
}

/// What the friend's page says.
pub enum Said {
    Connected,
    Pad(Vec<u8>),
    Ctl(String),
    /// The picture is broken there until the next whole one.
    WantsKeyFrame,
    Closed(&'static str),
}

/// Where the picture and sound go. `Peer` is one, a test's own another.
pub trait Out: Send + Sync {
    fn video(&self, frame: Encoded);
    /// 10 ms of Opus, captured at `at_us` on the same clock as the picture's.
    fn sound(&self, opus: &[u8], at_us: u64);
}

pub struct Peer {}

impl Peer {
    /// Starts connection `epoch` over `path`, which must be open. `theirs` is
    /// the page's name and password.
    pub fn start(
        path: Arc<Path>,
        keys: &Keys,
        friend: &Fingerprint,
        epoch: u16,
        theirs: (String, String),
    ) -> Result<(Peer, Receiver<Said>), String> {
        todo!()
    }

    /// Takes a packet the path heard.
    pub fn take(&self, packet: &[u8]) {
        todo!()
    }

    /// Says `text` to the page, in order and until it has it.
    pub fn say(&self, text: &str) -> Result<(), String> {
        todo!()
    }
}

impl Out for Peer {
    fn video(&self, frame: Encoded) {
        todo!()
    }

    fn sound(&self, opus: &[u8], at_us: u64) {
        todo!()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn each_session_has_a_certificate_of_its_own_that_webrtc_names_the_same_way() {
        let (one, other) = (Keys::new().unwrap(), Keys::new().unwrap());
        assert!(one.fingerprint() != other.fingerprint());
        let mut rtc = str0m::Rtc::builder().set_dtls_cert(one.cert.clone()).build(Instant::now());
        let named = rtc.direct_api().local_dtls_fingerprint().clone();
        assert_eq!((named.hash_func.as_str(), named.bytes.as_slice()), ("sha-256", one.fingerprint().0.as_slice()));
    }
}
