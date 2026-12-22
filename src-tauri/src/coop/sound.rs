//! Captures the sound of the emulator's process, and of no other.

#![expect(unused_variables, reason = "the bodies marked todo")]

use super::peer::Out;
use super::{Running, Trouble};
use std::sync::Arc;

/// Sends the sound process `pid` makes to `out`, in Opus.
pub fn sound(pid: u32, out: Arc<dyn Out>) -> Result<Running, Trouble> {
    todo!()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use opus::{Application, Bitrate, Channels, Decoder, Encoder};

    /// 10 ms at a time in stereo at 128 kbit/s, as the friend's page expects.
    #[test]
    fn a_tone_comes_back_out_of_opus() {
        let mut encoder = Encoder::new(48_000, Channels::Stereo, Application::Audio).unwrap();
        encoder.set_bitrate(Bitrate::Bits(128_000)).unwrap();
        let mut decoder = Decoder::new(48_000, Channels::Stereo).unwrap();
        let tone = |at: usize| (at as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
        let mut heard = Vec::new();
        for packet in 0..50 {
            let sound: Vec<f32> = (0..480).flat_map(|at| [tone(packet * 480 + at); 2]).collect();
            let encoded = encoder.encode_vec_float(&sound, 1_000).unwrap();
            assert!(encoded.len() < 400, "{} bytes", encoded.len());
            let mut out = [0.0; 960];
            assert_eq!(decoder.decode_float(&encoded, &mut out, false).unwrap(), 480);
            heard.extend(out);
        }
        let loud = |sound: &[f32]| (sound.iter().map(|value| value * value).sum::<f32>() / sound.len() as f32).sqrt();
        let level = loud(&heard[4_800..]);
        assert!((level - 0.3536).abs() < 0.02, "as loud as it went in: {level}");
    }
}
