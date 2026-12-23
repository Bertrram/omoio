//! RPCS3's performance overlay as a counter of frames a second.
//!
//! It is `Video / Performance Overlay` in config.yml: `Enabled`, and a
//! `Detail level` whose `Minimal` shows the frames a second and nothing else
//! (Emu/system_config.h lines 205 to 232, and `perf_metrics_overlay::
//! force_next_update`, Emu/RSX/Overlays/overlay_perf_metrics.cpp line 590,
//! RPCS3/rpcs3 c365ea7). RPCS3 ships it off and at `Medium`. A game with
//! settings of its own that names them goes by those.

use crate::fps_counter::Counter;
use std::ops::Range;

const OVERLAY: [&str; 2] = ["Video", "Performance Overlay"];
const MINIMAL: &str = "Minimal";

pub const COUNTER: Counter = Counter {
    name: "rpcs3",
    is_on: |text| value(text, "Enabled") == Some("true"),
    had: |text| value(text, "Detail level").unwrap_or_default().to_string(),
    turn_on: |text| {
        let on = with(text, "Enabled", "true").and_then(|text| with(&text, "Detail level", MINIMAL));
        on.unwrap_or_else(|| text.to_string())
    },
    put_back: |text, level| {
        let off = with(text, "Enabled", "false").and_then(|text| with(&text, "Detail level", level));
        off.unwrap_or_else(|| text.to_string())
    },
};

fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    place(text, key).map(|at| &text[at])
}

/// The text with that one value replaced and every other byte as it was.
fn with(text: &str, key: &str, new: &str) -> Option<String> {
    let at = place(text, key)?;
    Some(format!("{}{new}{}", &text[..at.start], &text[at.end..]))
}

/// Where the overlay's `key` has its value. Several parts of RPCS3's config
/// have an `Enabled` of their own, so the one under these headings is looked
/// for, by how far each line is set in.
fn place(text: &str, key: &str) -> Option<Range<usize>> {
    let mut depth = 0;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim();
        let inset = line.len() - line.trim_start().len();
        let at = start;
        start += line.len();
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        // Out of a heading again.
        depth = depth.min(inset / 2);
        if inset != depth * 2 {
            continue;
        }
        match OVERLAY.get(depth) {
            Some(heading) if body.strip_suffix(':') == Some(*heading) => depth += 1,
            Some(_) => {}
            None => {
                if let Some(value) = body.strip_prefix(key).and_then(|rest| rest.strip_prefix(": ")) {
                    let from = at + inset + body.len() - value.len();
                    return Some(from..from + value.len());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut from a config.yml RPCS3 wrote, with every other `Enabled` kept.
    const SHIPPED: &str = "Core:\n  PPU Decoder: Recompiler (LLVM)\nVideo:\n  Renderer: Vulkan\n  Vulkan:\n    Adapter: \"\"\n    Enabled: false\n  Performance Overlay:\n    Enabled: false\n    Enable Framerate Graph: false\n    Detail level: Medium\n    Framerate datapoints: 50\n  Shader Loading Dialog:\n    Enabled: true\n    Use custom background: true\nAudio:\n  Performance Overlay:\n    Enabled: false\nInput/Output:\n  Enabled: false\nMiscellaneous:\n  Enabled: false\n";

    #[test]
    fn only_the_overlays_lines_change() {
        let own = SHIPPED.replacen("Overlay:\n    Enabled: false", "Overlay:\n    Enabled: true", 1);
        for ending in ["\n", "\r\n"] {
            crate::fps_counter::check(&COUNTER, &SHIPPED.replace('\n', ending), &own.replace('\n', ending));
        }
        let on = (COUNTER.turn_on)(SHIPPED);
        let changed: Vec<(&str, &str)> = SHIPPED.lines().zip(on.lines()).filter(|(before, after)| before != after).collect();
        assert_eq!(changed, [("    Enabled: false", "    Enabled: true"), ("    Detail level: Medium", "    Detail level: Minimal")]);
        assert_eq!(on.matches("Enabled: true").count(), SHIPPED.matches("Enabled: true").count() + 1);
    }

    #[test]
    fn a_config_without_the_overlay_is_left_alone() {
        for text in ["", "Video:\n  Renderer: Vulkan\n", "Video:\n  Performance Overlay:\n    Enabled: false\n"] {
            assert_eq!((COUNTER.turn_on)(text), text);
        }
    }
}
