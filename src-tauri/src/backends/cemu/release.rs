//! The Cemu releases Omoio installs: its own build of the newest Cemu it has
//! been checked against (`NEXT`), the one before it (`OMOIO`), to go back to,
//! and the official release, for a PC Omoio's builds crash on (`Builds`).
//!
//! Omoio's Cemu code was read out of Cemu's source at one tag: the folders it
//! uses, the settings it writes, and above all how its SDL input names a pad
//! (sdl.rs), which a profile has to match byte for byte. A later Cemu can
//! change any of that. Cemu's own main branch has moved on to SDL 3 since
//! v2.6 (its `vcpkg.json`), and SDL 3 names a Bluetooth pad differently and
//! reports a Switch pad's face buttons by place (sdl.rs), so a profile
//! written for v2.6 would leave such a pad without a player. Omoio updates
//! Cemu without asking, so it goes no further than `NEXT` until a later one
//! has been read and tried.
//!
//! `OMOIO` is Cemu v2.6 with some additions (github.com/Bertrram/Cemu,
//! branch omoio-portal-ipc, tag v2.6-4): a server on 127.0.0.1 that puts
//! figures on the emulated Skylanders portal and takes them off, which the
//! portal menu uses instead of Cemu's windows (portal.rs; v2.6-1, Bertram,
//! 22 October 2026); Imaginators' last two level pieces and the Mystery
//! Chests in the figure maker; Trap Team's portal speaker, mixed into
//! the TV's sound (v2.6-2, 28 October 2026); what a friend's controller
//! needs, with a crash fixed (v2.6-3, 24 December 2026); and a menu Windows
//! refuses no longer ending Cemu, with figures kept apart as they are changed
//! (v2.6-4, 25 December 2026). GitHub's machines build it from that
//! repository's source with the libraries v2.6 was built with,
//! SDL2 2.30.3 and wxWidgets 3.2.5 among them, so it names pads as v2.6
//! does, and packed as Cemu packs a release. An installed v2.6, or an
//! earlier build of Omoio's, is replaced by it, as by any newer release.
//!
//! `NEXT` has the same additions on Cemu's main branch as of 22 December 2026
//! (branch omoio-on-upstream, tag v2.6-7, commit 78d19f73), which draws with
//! less work for the processor. Omoio's builds of that branch start at
//! `FIRST_FROM_MAIN`, and what else is different in them for Omoio is in
//! `fit_to_main` (mod.rs) and sdl.rs. Players could choose the first of them,
//! `FASTER` (v2.6-6, commit 0d97888b), from 0.6.0 on. `NEXT` differs from it
//! in three things: it ends at once after a crash, and it mends two faults
//! in Skylanders SuperChargers itself (rpl_game_faults.cpp), a race that
//! closed the game as a level loaded and a clock that lost time in slow
//! motion. They all unpack over one another and share `portable`, so going
//! from one to another keeps saves, keys and settings.
//!
//! Each download is a fixed file, so it is checked against the SHA-256 it had
//! when it was built or published or, for Cemu's own, when Omoio
//! checked it (6 October 2026). GitHub gives no checksum for Cemu's own
//! Windows build, only for files uploaded later (its `digest` is null, read
//! 22 December 2026, when the file still had the same SHA-256).

use super::sdl::Sdl;
use crate::core::ending::OtherCemu;
use crate::core::settings::Settings;
use serde::Deserialize;

pub struct Release {
    pub tag: &'static str,
    /// The Windows build, from the project's GitHub releases.
    pub download: &'static str,
    /// The file's name, which is what it is saved as while it downloads.
    pub file: &'static str,
    /// SHA-256 of `download`, as hex.
    pub sha256: &'static str,
}

/// What everyone gets, made from Cemu's main branch as `FASTER` is. `OMOIO` is
/// the earlier one a player can go back to, and `FASTER` is no longer offered.
/// With its `download`, `file` and `sha256` empty it is as if it weren't there.
#[cfg(windows)]
pub const NEXT: Release = Release {
    tag: "v2.6-7",
    download: "https://github.com/Bertrram/Cemu/releases/download/v2.6-7/cemu-2.6-7-windows-x64.zip",
    file: "cemu-2.6-7-windows-x64.zip",
    sha256: "9d09952f60dcf0efe14592a360389f18912a0b343a015d2c9e8295637968d9e3",
};

/// What everyone gets on Linux: the same with what Linux needs on top, as an
/// AppImage (branch omoio-linux, commit fd57c092). Its release on GitHub is
/// tagged v2.6-7-linux, beside the Windows one.
#[cfg(not(windows))]
pub const NEXT: Release = Release {
    tag: "v2.6-7",
    download: "https://github.com/Bertrram/Cemu/releases/download/v2.6-7-linux/cemu-2.6-7-linux-x64.AppImage",
    file: "cemu-2.6-7-linux-x64.AppImage",
    sha256: "9ab49c04339dfb0103d00c63b1890a06c040cf3f953aaf1232958a6e8e5fabb0",
};

/// What everyone got until `NEXT`.
pub const OMOIO: Release = Release {
    tag: "v2.6-4",
    download: "https://github.com/Bertrram/Cemu/releases/download/v2.6-4/cemu-2.6-4-windows-x64.zip",
    file: "cemu-2.6-4-windows-x64.zip",
    sha256: "32823464a3babd684e25b16c69baa55f819d58d8d448d70d557defbdd4b8dca8",
};

/// The official Cemu, which a player can switch to on the Emulators screen.
/// It is what Omoio installed until 0.3.3, and the portal menu goes through
/// its windows as it did then (portal.rs).
#[cfg(windows)]
pub const OFFICIAL: Release = Release {
    tag: "v2.6",
    download: "https://github.com/cemu-project/Cemu/releases/download/v2.6/cemu-2.6-windows-x64.zip",
    file: "cemu-2.6-windows-x64.zip",
    sha256: "a6bcc2bc42a362d10213819948f3152fae7d47f70067f25939b51d3ddcfb0896",
};

/// The official Cemu for Linux. GitHub publishes the same SHA-256 for it (read 1
/// January 2027).
#[cfg(not(windows))]
pub const OFFICIAL: Release = Release {
    tag: "v2.6",
    download: "https://github.com/cemu-project/Cemu/releases/download/v2.6/Cemu-2.6-x86_64.AppImage",
    file: "Cemu-2.6-x86_64.AppImage",
    sha256: "0c20c4aeb800bb13d9bab9474ef45a6f8fcde6402cad9b32ac2a1bbd03186313",
};

/// The faster Cemu, which a player could switch to on the Emulators screen
/// before `NEXT`, and may still have.
pub const FASTER: Release = Release {
    tag: "v2.6-6",
    download: "https://github.com/Bertrram/Cemu/releases/download/v2.6-6/cemu-2.6-6-windows-x64.zip",
    file: "cemu-2.6-6-windows-x64.zip",
    sha256: "dd718e6f7ff7704d7a0641319749ce7c6ab013b34514c74eea3a2fa4755d2c7b",
};

/// The first of Omoio's builds made from Cemu's main branch rather than from
/// v2.6, by the number after the dash. It has SDL 3 and wxWidgets 3.3 in it;
/// every build before it has SDL 2 and wxWidgets 3.2.
const FIRST_FROM_MAIN: u32 = 6;

/// The Cemus Omoio can put in, one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Build {
    Omoio,
    Official,
    Faster,
    /// `OMOIO`, once `NEXT` has taken its place.
    Earlier,
}

impl Build {
    /// The one chosen last.
    pub fn chosen(settings: &Settings) -> Build {
        match (settings.official_cemu, settings.faster_cemu, settings.earlier_cemu) {
            (true, _, _) => Build::Official,
            (_, true, _) => Build::Faster,
            (_, _, true) => Build::Earlier,
            _ => Build::Omoio,
        }
    }

    pub fn keep(self, settings: &mut Settings) {
        settings.official_cemu = self == Build::Official;
        settings.faster_cemu = self == Build::Faster;
        settings.earlier_cemu = self == Build::Earlier;
    }
}

/// Omoio's own builds as they can be had now.
pub struct Builds {
    usual: &'static Release,
    earlier: Option<&'static Release>,
    faster: Option<&'static Release>,
}

#[cfg(windows)]
pub fn builds() -> Builds {
    Builds::with(&NEXT)
}

#[cfg(not(windows))]
pub fn builds() -> Builds {
    Builds { usual: published(&NEXT).unwrap_or(&OFFICIAL), earlier: None, faster: None }
}

impl Builds {
    #[cfg(any(windows, test))]
    fn with(next: &'static Release) -> Builds {
        match published(next) {
            Some(next) => Builds { usual: next, earlier: Some(&OMOIO), faster: None },
            None => Builds { usual: &OMOIO, earlier: None, faster: published(&FASTER) },
        }
    }

    /// What to download for `build`. One that isn't out, or no longer is,
    /// gives Omoio's usual one, which is then the one chosen.
    pub fn to_install(&self, build: Build) -> (Build, &'static Release) {
        match (build, self.faster, self.earlier) {
            (Build::Official, ..) => (build, &OFFICIAL),
            (Build::Faster, Some(faster), _) => (build, faster),
            (Build::Earlier, _, Some(earlier)) => (build, earlier),
            _ => (Build::Omoio, self.usual),
        }
    }

    /// Whether the Cemu installed is the official one, for the Emulators
    /// screen. `None` where Omoio has no build of its own to switch to.
    pub fn on_official(&self, installed: Option<&str>) -> Option<bool> {
        (self.usual.tag != OFFICIAL.tag).then(|| is_official(installed))
    }

    /// Whether the Cemu installed is the faster one, for the Emulators screen:
    /// `None` where it isn't and there is none to switch to. One installed
    /// stays known as it when it can't be downloaded any more, so there is a
    /// way back.
    pub fn on_faster(&self, installed: Option<&str>) -> Option<bool> {
        let on = self.is_faster(installed);
        (on || self.faster.is_some()).then_some(on)
    }

    /// One from the main branch is only the faster one while the usual isn't
    /// from there too.
    fn is_faster(&self, installed: Option<&str>) -> bool {
        from_main(installed) && !from_main(Some(self.usual.version()))
    }

    /// Whether the player went back to the earlier Cemu, for the Emulators
    /// screen. `None` where there is none to go back to from the one
    /// installed. The earlier one nobody chose is only waiting to be updated.
    pub fn on_earlier(&self, chosen: Build, installed: Option<&str>) -> Option<bool> {
        self.earlier?;
        let on = chosen == Build::Earlier && self.stays(chosen, installed);
        (on || from_main(installed)).then_some(on)
    }

    /// What the Cemu installed is updated to, as `detect_version` reports it.
    /// A player on the faster one by choice gets the next of those. Any other,
    /// one that was taken back included, gets Omoio's usual once that is newer.
    pub fn newest(&self, chosen: Build, installed: Option<&str>) -> &'static str {
        match self.faster {
            Some(faster) if chosen == Build::Faster && self.is_faster(installed) => faster.version(),
            _ => self.usual.version(),
        }
    }

    /// Whether the Cemu installed is the official or the earlier one because
    /// the player chose it, so no update replaces it. An official 2.6 nobody
    /// chose was left by an Omoio before 0.3.3 and is updated, and a choice
    /// from before another Cemu was put in its place holds nothing back.
    pub fn stays(&self, chosen: Build, installed: Option<&str>) -> bool {
        match chosen {
            Build::Official => is_official(installed),
            Build::Earlier => self.earlier.is_some_and(|earlier| installed == Some(earlier.version())),
            Build::Omoio | Build::Faster => false,
        }
    }

    /// The Cemu to try instead when games crash in the one installed.
    pub fn other(&self, chosen: Build, installed: Option<&str>) -> Option<OtherCemu> {
        if self.on_faster(installed) == Some(true) {
            return Some(OtherCemu::Usual);
        }
        if self.on_earlier(chosen, installed) == Some(false) {
            return Some(OtherCemu::Earlier);
        }
        (!is_official(installed)).then_some(OtherCemu::Official)
    }

    /// The SDL in the Cemu installed, by the version `detect_version` reports,
    /// which decides how sdl.rs names its pads. `None` for any version but
    /// those Omoio was checked against, or one not known: its PlayStation and
    /// Switch pads are then left to stand in for or warn about, rather than
    /// named in a way Cemu may not find.
    pub fn sdl(&self, installed: Option<&str>) -> Option<Sdl> {
        let got = installed?.trim();
        let got = got.strip_prefix('v').unwrap_or(got);
        let read = [self.usual.version(), FASTER.version()].contains(&got) || READ_BEFORE.contains(&got);
        read.then_some(if from_main(Some(got)) { Sdl::Three } else { Sdl::Two })
    }
}

fn published(release: &Release) -> Option<&Release> {
    (!release.download.is_empty() && !release.sha256.is_empty()).then_some(release)
}

/// Whether the Cemu installed is made from Cemu's main branch.
pub fn from_main(installed: Option<&str>) -> bool {
    installed.and_then(omoios_build).is_some_and(|build| build >= FIRST_FROM_MAIN)
}

/// Cemu's own v2.6 and Omoio's builds up to now, whose SDL has been read and
/// which an earlier Omoio installed. A pad stays named while such a Cemu waits
/// to be updated.
const READ_BEFORE: [&str; 5] = ["2.6", "2.6-1", "2.6-2", "2.6-3", "2.6-4"];

/// The first of Omoio's builds of v2.6, by the number after the dash, that
/// drops a pad's packet for a place past the eighth or from a sender it
/// didn't ask (`reader_thread`, DSUControllerProvider.cpp, branch
/// 050-dsu-slots). Those before it, and Cemu's own v2.6, write past the end
/// of a list for such a packet, so a friend's pad never goes near them. The
/// build tagged v2.6-3 must have that commit in it.
pub const CHECKS_PADS: u32 = 3;

/// The first of Omoio's builds of v2.6 whose portal server fills the Toy Pad
/// and the Infinity Base (commits ecd90b6, a4c43f5 and dda4064, read 25
/// December 2026).
const FILLS_TOYS: u32 = 3;

/// The first of Omoio's builds that shows other pictures of a game's buttons
/// when told to (button_signs.rs).
const SHOWS_BUTTONS: u32 = 8;

pub fn shows_buttons(installed: Option<&str>) -> bool {
    installed.and_then(omoios_build).is_some_and(|build| build >= SHOWS_BUTTONS)
}

/// Whether the Cemu installed is known to have no way to fill the Toy Pad or
/// the Infinity Base for Omoio: any but Omoio's own build from `FILLS_TOYS`
/// on. One whose version isn't known is given the chance to answer.
pub fn lacks_toys(installed: Option<&str>) -> bool {
    installed.is_some_and(|version| omoios_build(version).is_none_or(|build| build < FILLS_TOYS))
}

/// The build of Omoio's that Cemu's list of Skylanders figures last changed in
/// (`s_listSkylanders`, Skylander.cpp, the same 488 lines in v2.6-3, v2.6-4,
/// v2.6-6 and v2.6-7). While a game runs, Cemu takes some five seconds to show
/// that list.
const LISTS_FIGURES: u32 = 3;

/// Whether the Cemu installed lists the figures Omoio has with it
/// (`portal::know_names_of`). A build whose list changed would need a new
/// `figures.json`, which scripts/check-cemu.mjs looks at.
pub fn has_own_list(installed: Option<&str>) -> bool {
    installed.and_then(omoios_build).is_some_and(|build| build >= LISTS_FIGURES)
}

pub fn figures_as_of(version: &str) -> String {
    match omoios_build(version) {
        Some(build) if build >= LISTS_FIGURES => format!("2.6-{LISTS_FIGURES}"),
        _ => version.to_string(),
    }
}

/// Which of Omoio's builds the Cemu installed is, by the version
/// `detect_version` reports. `None` for any other Cemu.
pub fn omoios_build(installed: &str) -> Option<u32> {
    let installed = installed.trim();
    installed.strip_prefix('v').unwrap_or(installed).strip_prefix("2.6-")?.parse().ok()
}

impl Release {
    /// The tag as `detect_version` reports a version, without the `v`.
    pub fn version(&self) -> &'static str {
        self.tag.strip_prefix('v').unwrap_or(self.tag)
    }
}

/// Whether the Cemu installed is the official one, whoever put it there.
pub fn is_official(installed: Option<&str>) -> bool {
    installed == Some(OFFICIAL.version())
}

pub fn sdl(installed: Option<&str>) -> Option<Sdl> {
    builds().sdl(installed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::versions::is_newer_release;

    /// `NEXT` as it is once it is out, with a made-up download.
    const OUT: Release = Release { tag: "v2.6-7", download: "https://example.com/x.zip", file: "x.zip", sha256: "ab" };
    const NOT_OUT: Release = Release { download: "", file: "", sha256: "", ..OUT };

    fn before() -> Builds {
        Builds::with(&NOT_OUT)
    }

    fn after() -> Builds {
        Builds::with(&OUT)
    }

    #[test]
    fn the_downloads_are_the_tagged_releases() {
        assert_eq!(OMOIO.version(), "2.6-4");
        assert_eq!(OFFICIAL.version(), "2.6");
        assert!(OFFICIAL.download.starts_with("https://github.com/cemu-project/Cemu/"), "Cemu's own");
        for release in [Some(&OMOIO), Some(&OFFICIAL), published(&FASTER), published(&NEXT)].into_iter().flatten() {
            let linux = release.file.ends_with(".AppImage");
            let tag = if linux && release.tag == NEXT.tag { format!("{}-linux", release.tag) } else { release.tag.to_string() };
            assert!(release.download.ends_with(&format!("/releases/download/{tag}/{}", release.file)));
            assert_eq!(linux, cfg!(not(windows)) && [OFFICIAL.tag, NEXT.tag].contains(&release.tag), "this system's");
            assert!(linux || release.file.ends_with(&format!("-{}-windows-x64.zip", release.version())), "the Windows build");
            assert_eq!(release.sha256.len(), 64);
            assert!(release.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        }
        assert_ne!(OMOIO.sha256, OFFICIAL.sha256);
        assert_ne!(FASTER.sha256, OMOIO.sha256);
        assert_ne!(NEXT.sha256, FASTER.sha256);
        let Release { download, file, sha256, .. } = NEXT;
        assert!([file, sha256].iter().all(|each| each.is_empty() == download.is_empty()), "all of it or none");
    }

    #[test]
    fn the_faster_cemu_is_offered_only_once_it_can_be_downloaded_and_checked() {
        let with = |download, sha256| Release { download, sha256, ..FASTER };
        assert!(published(&with("", "")).is_none());
        assert!(published(&with("https://github.com/x.zip", "")).is_none(), "nothing to check it by");
        assert!(published(&with("", "ab")).is_none(), "nowhere to get it");
        assert!(published(&with("https://github.com/x.zip", "ab")).is_some());

        let builds = before();
        let out = builds.faster.is_some();
        let Release { download, sha256, .. } = FASTER;
        assert_eq!(download.is_empty(), sha256.is_empty(), "both or neither");
        for other in [Some("2.6-4"), Some("2.6"), Some("2.6-3"), None] {
            assert_eq!(builds.on_faster(other), out.then_some(false), "{other:?}");
        }
        assert_eq!(builds.on_faster(Some(FASTER.version())), Some(true), "whoever has it is shown the way back");
        let (build, release) = builds.to_install(Build::Faster);
        assert_eq!(build, if out { Build::Faster } else { Build::Omoio });
        assert_eq!(release.tag, if out { FASTER.tag } else { OMOIO.tag });
    }

    #[test]
    fn the_official_cemu_is_only_told_apart_where_there_is_another() {
        assert_eq!(after().on_official(Some("2.6")), Some(true));
        assert_eq!(after().on_official(Some("2.6-7")), Some(false));
        let alone = Builds { usual: &OFFICIAL, earlier: None, faster: None };
        assert_eq!(alone.on_official(Some("2.6")), None);
        assert_eq!(alone.to_install(Build::Omoio).1.tag, OFFICIAL.tag);
        assert_eq!(alone.other(Build::Omoio, Some("2.6")), None, "nothing else to try");
        assert_eq!(alone.sdl(Some("2.6")), Some(Sdl::Two));
    }

    #[test]
    fn nobody_gets_another_cemu_than_omoios_usual_without_choosing_it() {
        let mut settings = Settings::default();
        assert_eq!(Build::chosen(&settings), Build::Omoio);
        assert_eq!(before().to_install(Build::Omoio).1.tag, OMOIO.tag);
        for build in [Build::Faster, Build::Official, Build::Earlier, Build::Omoio] {
            build.keep(&mut settings);
            assert_eq!(Build::chosen(&settings), build);
        }
        assert!(!settings.official_cemu && !settings.faster_cemu && !settings.earlier_cemu);
        for (said, build) in [("omoio", Build::Omoio), ("official", Build::Official), ("faster", Build::Faster), ("earlier", Build::Earlier)] {
            assert_eq!(serde_json::from_str::<Build>(&format!("\"{said}\"")).unwrap(), build);
        }
    }

    #[test]
    fn an_update_leaves_the_faster_cemu_until_there_is_a_newer_one() {
        let on = Some(FASTER.version());
        for chosen in [Build::Omoio, Build::Official, Build::Faster] {
            assert_eq!(before().newest(chosen, Some("2.6-3")), OMOIO.version(), "{chosen:?} gone back from");
            assert!(!is_newer_release(before().newest(chosen, on), FASTER.version()), "{chosen:?}");
        }
        if published(&FASTER).is_some() {
            assert_eq!(before().newest(Build::Faster, on), FASTER.version());
        }
        assert!(!from_main(Some(OMOIO.version())) && !from_main(Some("2.6")) && !from_main(Some("2.7")) && !from_main(None));
        assert!(from_main(Some("2.6-6")) && from_main(Some("2.6-12")));
    }

    #[test]
    fn only_an_official_cemu_someone_chose_is_kept_from_updates() {
        for builds in [before(), after()] {
            assert!(builds.stays(Build::Official, Some("2.6")));
            assert!(!builds.stays(Build::Omoio, Some("2.6")), "left by an older Omoio");
            assert!(!builds.stays(Build::Official, Some("2.6-2")), "replaced since");
            assert!(!builds.stays(Build::Official, None), "gone");
        }
        assert!(is_official(Some("2.6")), "and is the official one all the same");
        assert!(!is_official(Some("2.6-2")) && !is_official(None));
    }

    #[test]
    fn an_older_cemu_is_updated_to_the_checked_release_and_no_further() {
        // What the update check does with `newest_version`, which is this
        // release until `NEXT` is out.
        let version = || before().newest(Build::Omoio, None);
        assert!(is_newer_release(version(), "2.5"));
        assert!(is_newer_release(version(), "2.0-94"));
        assert!(is_newer_release(version(), "2.6"), "Cemu's own 2.6 is replaced by Omoio's build");
        assert!(is_newer_release(version(), "2.6-1"), "and so is Omoio's earlier build");
        assert!(is_newer_release(version(), "2.6-3"), "the one before this too");
        assert!(!is_newer_release(version(), "2.6-4"), "the checked release is kept");
        assert!(!is_newer_release(version(), "2.7"), "a newer Cemu is never taken back");
    }

    #[test]
    fn omoios_builds_are_told_from_cemus_own() {
        assert_eq!(omoios_build("2.6-2"), Some(2));
        assert_eq!(omoios_build("v2.6-10"), Some(10));
        assert_eq!(omoios_build(OMOIO.version()), Some(4), "what everyone gets is one of them");
        for other in ["2.6", "2.7", "2.6.1", "2.0-94", "2.6-", "2.6-3-dirty", ""] {
            assert_eq!(omoios_build(other), None, "{other}");
        }
    }

    #[test]
    fn the_figures_are_read_again_only_from_a_cemu_that_lists_others() {
        for build in [&OMOIO, &FASTER, &NEXT] {
            assert_eq!(figures_as_of("2.6-3"), figures_as_of(build.version()));
        }
        assert_ne!(figures_as_of("2.6-2"), figures_as_of("2.6-3"));
        assert_eq!(figures_as_of("2.7"), "2.7");
        assert_eq!(NEXT.version(), "2.6-7", "compare a new build's list with v2.6-4's, and set LISTS_FIGURES if it changed");
    }

    #[test]
    fn only_a_cemu_known_to_lack_the_toys_is_told_so() {
        assert!(lacks_toys(Some(OFFICIAL.version())));
        assert!(lacks_toys(Some("2.6-1")) && lacks_toys(Some("2.6-2")));
        assert!(!lacks_toys(Some(NEXT.version())), "what everyone gets has them");
        assert!(!lacks_toys(Some("2.6-4")) && !lacks_toys(Some(FASTER.version())));
        assert!(!lacks_toys(None), "not known, so not said");
    }

    #[test]
    fn only_a_checked_release_has_its_sdl_pads_named() {
        for with_2 in ["2.6-4", "v2.6-4", "2.6-3", "2.6-1", "v2.6-1", "2.6", "v2.6"] {
            assert_eq!(sdl(Some(with_2)), Some(Sdl::Two), "{with_2}");
        }
        for not_read in ["2.7", "2.5", "2.6.1", ""] {
            assert_eq!(sdl(Some(not_read)), None, "{not_read}");
        }
        assert_eq!(sdl(None), None, "no version file");
    }

    #[test]
    fn a_cemu_from_the_main_branch_has_its_pads_named_as_sdl_3_does() {
        assert_eq!(FASTER.version(), "2.6-6", "a new one needs its SDL and its list of figures read again");
        assert_eq!(NEXT.version(), "2.6-7", "and so does this one");
        for with_3 in ["2.6-6", "v2.6-6"] {
            assert_eq!(sdl(Some(with_3)), Some(Sdl::Three), "{with_3}");
        }
        assert_eq!(after().sdl(Some("2.6-7")), Some(Sdl::Three), "and what everyone gets once it is out");
        assert_eq!(before().sdl(Some("2.6-7")), None, "not before");
        assert_eq!(sdl(Some("2.6-60")), None, "a later one nobody has read");
        // Gone back to, or never left.
        for with_2 in READ_BEFORE {
            assert_eq!(sdl(Some(with_2)), Some(Sdl::Two), "{with_2}");
        }
    }

    /// What the update check does: the version it would put in, if any.
    fn updated(builds: &Builds, settings: &Settings, installed: &str) -> Option<&'static str> {
        let chosen = Build::chosen(settings);
        let newest = builds.newest(chosen, Some(installed));
        if builds.stays(chosen, Some(installed)) || !is_newer_release(newest, installed) {
            return None;
        }
        let (_, release) = builds.to_install(chosen);
        assert_eq!(release.version(), newest, "the one it told of is the one it gets");
        Some(newest)
    }

    fn read(json: &str) -> Settings {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_player_who_never_chose_gets_the_next_cemu_as_an_update() {
        for file in ["{}", r#"{"official_cemu":false,"faster_cemu":false}"#] {
            let settings = read(file);
            assert_eq!(updated(&before(), &settings, "2.6-4"), None);
            for old in ["2.6-4", "2.6-3", "2.6"] {
                assert_eq!(updated(&after(), &settings, old), Some("2.6-7"), "{old}");
            }
            assert_eq!(updated(&after(), &settings, "2.6-7"), None);
        }
        assert_eq!(before().on_earlier(Build::Omoio, Some("2.6-4")), None);
        assert_eq!(after().on_earlier(Build::Omoio, Some("2.6-4")), None, "waiting to be updated");
        assert_eq!(after().on_earlier(Build::Omoio, Some("2.6-7")), Some(false));
    }

    #[test]
    fn a_player_on_the_faster_cemu_is_on_the_usual_one_after_the_update() {
        let mut settings = read(r#"{"faster_cemu":true}"#);
        assert_eq!(updated(&before(), &settings, "2.6-6"), None);
        assert_eq!(updated(&after(), &settings, "2.6-6"), Some("2.6-7"));
        after().to_install(Build::chosen(&settings)).0.keep(&mut settings);
        assert_eq!(Build::chosen(&settings), Build::Omoio);
        for on in ["2.6-6", "2.6-7"] {
            assert_eq!(after().on_faster(Some(on)), None, "{on} is not spoken of as the faster one");
        }
        assert_eq!(updated(&after(), &settings, "2.6-7"), None);
        // One whose choice was lost is brought along too.
        assert_eq!(updated(&before(), &Settings::default(), "2.6-6"), None);
        assert_eq!(updated(&after(), &Settings::default(), "2.6-6"), Some("2.6-7"));
    }

    #[test]
    fn a_player_on_the_official_cemu_stays_there() {
        let settings = read(r#"{"official_cemu":true,"faster_cemu":false}"#);
        for builds in [before(), after()] {
            assert_eq!(updated(&builds, &settings, "2.6"), None);
            assert_eq!(builds.to_install(Build::Official).1.tag, OFFICIAL.tag);
            assert_eq!(builds.on_earlier(Build::Official, Some("2.6")), None);
        }
    }

    #[test]
    fn a_player_who_goes_back_stays_on_the_earlier_cemu() {
        let mut settings = Settings::default();
        let (build, release) = after().to_install(Build::Earlier);
        assert_eq!((build, release.tag), (Build::Earlier, "v2.6-4"));
        build.keep(&mut settings);
        let settings = read(&serde_json::to_string(&settings).unwrap());
        let chosen = Build::chosen(&settings);
        assert_eq!(updated(&after(), &settings, "2.6-4"), None);
        assert_eq!(after().to_install(chosen).1.tag, "v2.6-4", "Reinstall keeps to it");
        assert_eq!(after().on_earlier(chosen, Some("2.6-4")), Some(true));
        assert_eq!(after().on_earlier(chosen, Some("2.6-7")), Some(false), "another was put in its place");

        // An Omoio without an earlier one to offer.
        assert_eq!(before().to_install(chosen).0, Build::Omoio);
        assert_eq!(updated(&before(), &settings, "2.6-4"), None);
        assert_eq!(before().on_earlier(chosen, Some("2.6-4")), None);
    }

    #[test]
    fn an_older_omoio_reads_the_file_as_one_it_knows() {
        // It knows two of the three, and takes neither for its usual, v2.6-4.
        let mut settings = Settings::default();
        Build::Earlier.keep(&mut settings);
        assert!(!settings.official_cemu && !settings.faster_cemu);
        // What it wrote last goes before a choice it doesn't know.
        assert_eq!(Build::chosen(&read(r#"{"earlier_cemu":true,"official_cemu":true}"#)), Build::Official);
        assert_eq!(Build::chosen(&read(r#"{"earlier_cemu":true,"faster_cemu":true}"#)), Build::Faster);
    }

    #[test]
    fn a_crash_offers_the_way_back_first() {
        let before = |installed| before().other(Build::Omoio, Some(installed));
        assert_eq!(before("2.6-4"), Some(OtherCemu::Official));
        assert_eq!(before("2.6-6"), Some(OtherCemu::Usual));
        assert_eq!(before("2.6"), None);
        let after = |chosen, installed| after().other(chosen, Some(installed));
        assert_eq!(after(Build::Omoio, "2.6-7"), Some(OtherCemu::Earlier));
        assert_eq!(after(Build::Faster, "2.6-6"), Some(OtherCemu::Earlier));
        assert_eq!(after(Build::Earlier, "2.6-4"), Some(OtherCemu::Official), "gone back already");
        assert_eq!(after(Build::Omoio, "2.6-4"), Some(OtherCemu::Official));
        assert_eq!(after(Build::Official, "2.6"), None);
    }
}
