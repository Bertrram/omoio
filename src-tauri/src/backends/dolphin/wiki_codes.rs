//! The code lines that draw the Wii's Skylanders games at 60 frames a second
//! and lift SuperChargers Racing's own limit, by SuperSamus, from the pages
//! of Dolphin's wiki named with each.
//!
//! They are under the wiki's licence, Creative Commons Attribution-ShareAlike
//! 3.0, and not under Omoio's. `licences/dolphin-wiki-codes.txt` says so, and
//! goes with Omoio. Only the comments beside some lines are left out. Checked
//! against the pages on 26 December 2026.

/// wiki.dolphin-emu.org, "Skylanders: Spyro's Adventure", as edited on 16 May
/// 2026: "Worldwide (except NTSC-J)".
pub const SPYROS_ADVENTURE: &[&str] = &["0402124C 38000000"];

/// The same page: "NTSC-J".
pub const SPYROS_ADVENTURE_JAPAN: &[&str] = &["04027A00 38000000"];

/// "Skylanders: Giants", as edited on 16 May 2026: "Region-Free".
pub const GIANTS: &[&str] = &["040293EC 38000000"];

/// "Skylanders: Swap Force", as edited on 8 July 2026: "Rev 0 (all regions)".
/// After the first line, it keeps a long fall from ending early and the raft
/// in Chapter 3 at its speed, at any frame rate.
pub const SWAP_FORCE_0: &[&str] = &[
    "049963D0 60000000",
    "C26572CC 00000003",
    "48000009 44160000",
    "7C6802A6 C0030000",
    "EC0007B2 00000000",
    "C266D57C 00000006",
    "48000009 41F00000",
    "7C8802A6 C0E40000",
    "EC0001F2 3C8080E9",
    "6084F6D8 C0E40000",
    "EC0001F2 EC01002A",
    "60000000 00000000",
];

/// The same page: "Rev 1 (all regions)".
pub const SWAP_FORCE_1: &[&str] = &[
    "0499655C 60000000",
    "C2657438 00000003",
    "48000009 44160000",
    "7C6802A6 C0030000",
    "EC0007B2 00000000",
    "C266D6E8 00000006",
    "48000009 41F00000",
    "7C8802A6 C0E40000",
    "EC0001F2 3C8080E9",
    "6084F858 C0E40000",
    "EC0001F2 EC01002A",
    "60000000 00000000",
];

/// "Skylanders: SuperChargers Racing", as edited on 16 May 2026: "NTSC",
/// under "60 FPS" and under "Unlock FPS".
pub const SUPERCHARGERS_NTSC: &[&str] = &["04155FBC 60000000", "041560AC 60000000"];
pub const SUPERCHARGERS_NTSC_NO_LIMIT: &[&str] = &["046E2F20 00000000"];

/// The same page: "PAL".
pub const SUPERCHARGERS_PAL: &[&str] = &["0414F51C 60000000", "0414F60C 60000000"];
pub const SUPERCHARGERS_PAL_NO_LIMIT: &[&str] = &["046F2F60 00000000"];
