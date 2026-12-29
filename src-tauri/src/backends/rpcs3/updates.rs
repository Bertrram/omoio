//! The official updates Sony published for a game.
//!
//! This is the one place Omoio fetches game content, and it is the content the
//! user's own copy of the game is entitled to: the publisher's own patches for
//! a disc they own. Nothing here decrypts anything or works around any
//! protection.
//!
//! Two hosts, two different problems:
//!
//! - The manifest is served over HTTPS by a host whose certificate chains to
//!   Sony's own private root, which no public trust store carries, and that
//!   root signs with SHA-1 so a modern TLS stack rejects it twice over. Rather
//!   than turn certificate checking off, which is what comparable tools do,
//!   this pins the server's public key. Only Sony's key gets through, and if
//!   they rotate it the fetch fails loudly instead of quietly trusting anyone.
//! - The packages themselves are plain HTTP, so there is nothing to verify at
//!   the transport. Every one carries a SHA-1 in the manifest, and a download
//!   that does not match it is thrown away.

use crate::backends::Temporary;
use crate::core::library::Game;
use crate::core::sfo::{Category, Sfo};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use tauri::AppHandle;

const MANIFEST_HOST: &str = "a0.ww.np.dl.playstation.net";

/// A package ends with a footer that the published checksum does not cover.
///
/// Found by measuring rather than by reading it somewhere: the real 01.33
/// package for BCES00850 arrives at exactly the size the manifest states, and
/// the SHA-1 of the whole file does not match, while the SHA-1 of everything
/// but the last 32 bytes matches exactly.
const FOOTER: usize = 32;

/// SHA-256 of the server's public key, base64, as a browser would pin it.
///
/// Taken from the live certificate for `*.ww.np.dl.playstation.net`, which
/// Sony issued in May 2025 and which runs to July 2028. Pinning the key rather
/// than the certificate means a re-issue with the same key keeps working.
const PINNED_KEY: &str = "RKM381gVfu5xg8EQ2cvZ+dOSxlat56AxiT0Kq8nF7KA=";

fn manifest_url(title_id: &str) -> String {
    format!("https://{MANIFEST_HOST}/tpl/np/{title_id}/{title_id}-ver.xml")
}

/// One published update.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Update {
    pub version: String,
    pub size: u64,
    pub sha1: String,
    pub url: String,
    /// The firmware this update expects. Shown so a failure to run afterwards
    /// is not a mystery.
    pub firmware: String,
}

/// Reads the packages out of Sony's manifest.
///
/// The shape was taken from a real response rather than assumed: a
/// `titlepatch` element holding `tag` elements, each holding `package`
/// elements with version, size, sha1sum and url attributes.
fn parse(xml: &str) -> Vec<Update> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let mut reader = Reader::from_str(xml);
    let mut updates = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) if e.name().as_ref() == b"package" => {
                let mut update = Update {
                    version: String::new(),
                    size: 0,
                    sha1: String::new(),
                    url: String::new(),
                    firmware: String::new(),
                };
                for attribute in e.attributes().flatten() {
                    let value = attribute.unescape_value().unwrap_or_default().into_owned();
                    match attribute.key.as_ref() {
                        b"version" => update.version = value,
                        b"size" => update.size = value.parse().unwrap_or(0),
                        b"sha1sum" => update.sha1 = value,
                        b"url" => update.url = value,
                        b"ps3_system_ver" => update.firmware = value,
                        _ => {}
                    }
                }
                if !update.version.is_empty() && !update.url.is_empty() {
                    updates.push(update);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    // Newest first, so the one most people want is at the top.
    updates.reverse();
    updates
}

/// The build carries two crypto providers, so rustls refuses to pick one on
/// its own. Naming it here keeps that choice explicit and out of global state.
fn provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    std::sync::Arc::new(rustls::crypto::ring::default_provider())
}

/// Accepts exactly one public key and nothing else.
///
/// This deliberately does not walk the certificate chain. The chain ends at a
/// root signed with SHA-1 that no modern verifier will accept, so checking it
/// is not an option that exists. Matching the key is stronger than what the
/// chain would have told us anyway: it admits one specific server rather than
/// anything a trusted authority chose to vouch for.
#[derive(Debug)]
struct PinnedKey {
    provider: std::sync::Arc<rustls::crypto::CryptoProvider>,
}

impl PinnedKey {
    fn matches(cert: &rustls::pki_types::CertificateDer<'_>) -> bool {
        Self::pin_of(cert).is_some_and(|pin| pin == PINNED_KEY)
    }

    /// Read by rustls itself, so this is the very key it then checks the
    /// server's signature with. A certificate can hold Sony's key elsewhere,
    /// as in its name, and be signed for with another.
    fn pin_of(cert: &rustls::pki_types::CertificateDer<'_>) -> Option<String> {
        use sha2::{Digest, Sha256};
        let key = rustls::server::ParsedCertificate::try_from(cert).ok()?.subject_public_key_info();
        Some(base64_encode(&Sha256::digest(&key)))
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(SET[(n >> 18) as usize & 63] as char);
        out.push(SET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { SET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { SET[n as usize & 63] as char } else { '=' });
    }
    out
}

impl rustls::client::danger::ServerCertVerifier for PinnedKey {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        if Self::matches(end_entity) {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(
                "the update server presented an unexpected key".into(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

fn pinned_client() -> Result<reqwest::Client, String> {
    let provider = provider();
    let config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|_| "Couldn't set up a secure connection.".to_string())?
        .dangerous()
        .with_custom_certificate_verifier(std::sync::Arc::new(PinnedKey { provider }))
        .with_no_client_auth();

    crate::net::with_limits(reqwest::Client::builder())
        .use_preconfigured_tls(config)
        .user_agent(super::USER_AGENT)
        .build()
        .map_err(|_| "Couldn't reach Sony's update service.".to_string())
}

/// Every update Sony has published for this game, newest first.
pub async fn available(title_id: &str) -> Result<Vec<Update>, String> {
    let response = pinned_client()?
        .get(manifest_url(title_id))
        .send()
        .await
        .map_err(|_| "Couldn't reach Sony's update service.".to_string())?;

    // A game with no updates answers with a document saying so, not an error.
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(Vec::new());
    }
    if !response.status().is_success() {
        return Err("Sony's update service isn't answering right now.".into());
    }

    let xml = response
        .text()
        .await
        .map_err(|_| "Sony's update service sent something we couldn't read.".to_string())?;
    Ok(parse(&xml))
}

/// The updates to install, oldest first, to take a game from `installed` up
/// to `target`.
///
/// None can be skipped. A package names the version it expects to find
/// installed (TARGET_APP_VER in its PARAM.SFO) and RPCS3 refuses it otherwise,
/// in `package_reader::check_target_app_version`. LittleBigPlanet 3 has 26
/// updates and each one expects the one before it.
pub fn chain(updates: &[Update], installed: &str, target: &str) -> Vec<Update> {
    use super::compat::is_newer;
    let mut steps: Vec<Update> = updates
        .iter()
        .filter(|u| is_newer(&u.version, installed) && !is_newer(&u.version, target))
        .cloned()
        .collect();
    steps.sort_by(|a, b| {
        if is_newer(&a.version, &b.version) {
            std::cmp::Ordering::Greater
        } else if is_newer(&b.version, &a.version) {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    });
    steps
}

/// `chain`, or why there is nothing to install. An official update names the
/// version it goes on top of, or for a first one takes only an installed
/// version that isn't newer, so RPCS3 refuses every older one
/// (Crypto/unpkg.cpp, `package_reader::check_target_app_version`, read
/// 24 December 2026).
pub fn steps(updates: &[Update], installed: &str, target: &str) -> Result<Vec<Update>, String> {
    let steps = chain(updates, installed, target);
    if steps.is_empty() {
        return Err(format!("RPCS3 can't go from version {installed} to {target}. It only installs updates newer than the one a game has."));
    }
    Ok(steps)
}

/// The version of a game RPCS3 runs, read from its files now, so the
/// patches, the fixes and the Updates page follow an update however it went
/// in: through Omoio, through RPCS3's own window or copied in by hand. A run
/// of updates starts from it too. Omoio's own note of what it installed can
/// fall behind, as it did when an update went in and Omoio misread the log,
/// and it knows nothing of an update put in any other way.
pub fn running_version(app: &AppHandle, game: &Game) -> Option<String> {
    // Where RPCS3 keeps dev_hdd0 unless it is moved in RPCS3's settings
    // (Emu/vfs_config.h, line 13, RPCS3/rpcs3 b2e52d6, read 4 November 2026),
    // as everywhere else in Omoio.
    let installed = super::install_dir(app).ok().map(|dir| dir.join("dev_hdd0").join("game"));
    running_version_in(installed.as_deref(), game)
}

/// `running_version`, given RPCS3's `dev_hdd0/game` folder.
///
/// RPCS3 takes the version from the PARAM.SFO beside the program it boots,
/// APP_VER or else VERSION, and matches patches against it (Emu/System.cpp,
/// `Emulator::Load`, lines 1744 to 1756; Emu/system_utils.cpp,
/// `get_sfo_dir_from_game_path`, lines 533 to 583; Utilities/bin_patch.cpp,
/// `patch_engine::apply`, lines 1484 to 1535; RPCS3/rpcs3 b2e52d6, read
/// 4 November 2026).
///
/// An installed title, with USRDIR at the top of its folder where launch.rs
/// finds its program, boots from its own folder, and its updates replace
/// that folder's PARAM.SFO. A trial with its full game's licence boots C00
/// inside it instead, which Omoio doesn't look into, as it never reads
/// licences. A disc, a disc image among them, runs its own version unless
/// RPCS3 boots an update from dev_hdd0 in its place (`update_in`). A folder
/// that can't be seen, on a drive that's unplugged, is read as a disc:
/// dev_hdd0 is on this PC either way, and for an installed title it seldom
/// holds anything RPCS3 would boot, so that comes to the game's own version.
fn running_version_in(installed: Option<&Path>, game: &Game) -> Option<String> {
    // A game noted from the catalogue has no files, so nothing of it runs yet.
    if !game.is_set_up() {
        return game.version.clone();
    }
    let own_program = |at: &Path| at.join("USRDIR").join("EBOOT.BIN").is_file();
    let installed_title = !own_program(&game.path.join("PS3_GAME")) && own_program(&game.path);
    let found = if installed_title {
        std::fs::read(game.path.join("PARAM.SFO"))
            .ok()
            .and_then(|bytes| Sfo::parse(&bytes).ok())
            .and_then(|sfo| sfo.app_version().map(str::to_string))
    } else {
        installed.and_then(|installed| update_installed(installed, &game.title_id))
    };
    found.or_else(|| game.version.clone())
}

/// `update_in` for the disc with this title id, read from RPCS3's
/// `dev_hdd0/game` folder now.
fn update_installed(installed: &Path, title_id: &str) -> Option<String> {
    // A title id is one folder name. Anything else would reach outside.
    if title_id.is_empty() || title_id.contains(['/', '\\', '.', ':']) {
        return None;
    }
    let folder = installed.join(title_id);
    let has_eboot = folder.join("USRDIR").join("EBOOT.BIN").is_file();
    let sfo = has_eboot.then(|| std::fs::read(folder.join("PARAM.SFO")).ok()).flatten();
    update_in(sfo.as_deref(), has_eboot, title_id)
}

/// The version of the update RPCS3 boots in place of a disc's own program,
/// from what `dev_hdd0/game/<title id>/` holds: the bytes of its PARAM.SFO,
/// if it has one, and whether its USRDIR/EBOOT.BIN is a file. `None` when
/// RPCS3 boots the disc's own program.
///
/// RPCS3's own test, kept whole (Emu/System.cpp, `Emulator::Load`, lines
/// 2572 to 2599, RPCS3/rpcs3 b2e52d6, read 4 November 2026): that EBOOT.BIN
/// is a file, and that PARAM.SFO has the disc's TITLE_ID and CATEGORY GD.
/// RPCS3 then boots from that folder and takes its version as for any boot.
/// An official update passes, whoever installed it. Data a game keeps for
/// itself in a folder of that name doesn't: RPCS3 writes it CATEGORY GD and
/// the game's own data version as VERSION, with no APP_VER and no program
/// beside it (Emu/Cell/Modules/cellGame.cpp, lines 1169 to 1200 and 1324 to
/// 1331, same commit), so a version read from it matches neither the disc
/// nor any update. RPCS3 also needs the program to load, which can't be told
/// without decrypting it, so the file being there is taken as enough.
fn update_in(sfo: Option<&[u8]>, has_eboot: bool, title_id: &str) -> Option<String> {
    if !has_eboot {
        return None;
    }
    let sfo = Sfo::parse(sfo?).ok()?;
    let boots = sfo.title_id() == Some(title_id) && sfo.category() == Some(Category::GameData);
    boots.then(|| sfo.app_version().map(str::to_string)).flatten()
}

fn from_sony(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|host| host.ends_with(".playstation.net"))
    })
}

fn downloads_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(super::install_dir(app)?.join("omoio-updates"))
}

/// Takes away packages a closed Omoio left. Only while no other is being
/// downloaded.
pub fn clear_downloads(app: &AppHandle) {
    let left = downloads_dir(app).ok().and_then(|dir| std::fs::read_dir(dir).ok());
    for path in left.into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.extension().is_some_and(|extension| extension == "pkg") {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Downloads one update for RPCS3 to install.
///
/// The file is checked against the checksum Sony published before RPCS3 is
/// allowed near it, and goes when it is let go of.
pub async fn download(
    app: &AppHandle,
    update: &Update,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<Temporary, String> {
    let dir = downloads_dir(app)?;
    std::fs::create_dir_all(&dir).map_err(not_written)?;
    let file_name = update
        .url
        .rsplit('/')
        .next()
        .filter(|name| name.ends_with(".pkg") && from_sony(&update.url))
        .ok_or("That update's address doesn't look right.")?;
    fetch(update, Temporary(dir.join(file_name)), cancel, progress).await
}

fn not_written(why: std::io::Error) -> String {
    crate::backends::not_written("A game update", &why)
}

async fn fetch(
    update: &Update,
    package: Temporary,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<Temporary, String> {
    use crate::net::{answer, or_cancelled, stopped};
    use futures_util::StreamExt;
    use sha1::{Digest, Sha1};
    use tokio::io::AsyncWriteExt;

    let request = crate::net::client().get(&update.url).header("User-Agent", super::USER_AGENT);
    let response = or_cancelled(cancel, answer("Sony's server", "the update", request)).await.ok_or("cancelled")??;

    let total = response.content_length().unwrap_or(update.size);
    let mut file = tokio::fs::File::create(&package.0).await.map_err(not_written)?;
    let mut hasher = Sha1::new();
    // The published checksum covers everything but the package's own trailing
    // footer, so the last FOOTER bytes are held back and never hashed. Checked
    // against a real package: hashing the whole file does not match, and
    // hashing all but the last 32 bytes does.
    let mut tail: Vec<u8> = Vec::with_capacity(FOOTER * 2);
    let mut done = 0u64;
    let mut stream = response.bytes_stream();

    loop {
        let Some(next) = or_cancelled(cancel, stream.next()).await else {
            return Err("cancelled".into());
        };
        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk.map_err(|why| stopped("The update", why))?;
        file.write_all(&chunk).await.map_err(not_written)?;
        done += chunk.len() as u64;

        // Only bytes that can no longer turn out to be the footer are hashed.
        tail.extend_from_slice(&chunk);
        if tail.len() > FOOTER {
            let upto = tail.len() - FOOTER;
            hasher.update(&tail[..upto]);
            tail.drain(..upto);
        }
        progress(done, total);
    }
    file.flush().await.map_err(not_written)?;
    drop(file);

    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(&update.sha1) {
        return Err("The update didn't arrive intact. Try again.".into());
    }
    Ok(package)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trimmed from the real response for BCES00850.
    const MANIFEST: &str = r#"<?xml version='1.0' encoding='UTF-8'?>
<titlepatch status="alive" titleid="BCES00850"><tag name="BCES00850_T44" popup="true" signoff="true">
<package version="01.01" size="7865440" sha1sum="3e169188c0e46a490824901e627865c3f81d7fc3" url="http://b0.ww.np.dl.playstation.net/tppkg/np/BCES00850/x/a.pkg" ps3_system_ver="03.5000"/>
<package version="01.33" size="51273408" sha1sum="9ef3979e0220cc0193a680dca5dc5855f3ab5750" url="http://b0.ww.np.dl.playstation.net/tppkg/np/BCES00850/x/b.pkg" ps3_system_ver="04.2000"><paramsfo><TITLE>LittleBigPlanet 2</TITLE></paramsfo></package>
</tag></titlepatch>"#;

    #[test]
    fn reads_the_packages_out_of_a_real_manifest() {
        let updates = parse(MANIFEST);
        assert_eq!(updates.len(), 2);
        // Newest first.
        assert_eq!(updates[0].version, "01.33");
        assert_eq!(updates[0].size, 51273408);
        assert_eq!(updates[0].sha1, "9ef3979e0220cc0193a680dca5dc5855f3ab5750");
        assert!(updates[0].url.ends_with("b.pkg"));
        assert_eq!(updates[0].firmware, "04.2000");
        assert_eq!(updates[1].version, "01.01");
    }

    fn published(versions: &[&str]) -> Vec<Update> {
        // Newest first, the way `parse` hands them over.
        versions
            .iter()
            .rev()
            .map(|version| Update {
                version: version.to_string(),
                size: 1,
                sha1: String::new(),
                url: String::new(),
                firmware: String::new(),
            })
            .collect()
    }

    fn versions(steps: &[Update]) -> Vec<&str> {
        steps.iter().map(|u| u.version.as_str()).collect()
    }

    #[test]
    fn a_package_is_there_only_while_it_is_whole_and_wanted() {
        // The published checksum of "hello" and the footer it leaves out.
        const WHOLE: &str = "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d";
        let package = std::env::temp_dir().join(format!("omoio-update-{}.pkg", std::process::id()));
        let get = |promised: usize, sha1: &str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let mut update = published(&["01.01"]).remove(0);
            update.url = format!("http://{}/a.pkg", listener.local_addr().unwrap());
            update.sha1 = sha1.to_string();
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 1024]);
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {promised}\r\n\r\nhello").as_bytes());
                let _ = stream.write_all(&[0; FOOTER]);
            });
            let go_on = AtomicBool::new(false);
            tauri::async_runtime::block_on(fetch(&update, Temporary(package.clone()), &go_on, |_, _| {}))
        };
        // Broken off part way, and damaged.
        for broken in [get(1000, WHOLE), get(5 + FOOTER, "00")] {
            assert!(broken.is_err());
            assert!(!package.exists());
        }
        let whole = get(5 + FOOTER, WHOLE).unwrap();
        assert!(package.exists());
        drop(whole);
        assert!(!package.exists());
    }

    #[test]
    fn every_update_up_to_the_one_chosen_is_installed_oldest_first() {
        let all = published(&["01.01", "01.02", "01.09", "01.10", "01.26"]);
        assert_eq!(
            versions(&chain(&all, "01.00", "01.26")),
            ["01.01", "01.02", "01.09", "01.10", "01.26"]
        );
        assert_eq!(versions(&chain(&all, "01.00", "01.09")), ["01.01", "01.02", "01.09"]);
    }

    #[test]
    fn updates_already_installed_are_not_installed_again() {
        let all = published(&["01.01", "01.02", "01.09", "01.10"]);
        assert_eq!(versions(&chain(&all, "01.02", "01.10")), ["01.09", "01.10"]);
        assert!(chain(&all, "01.10", "01.10").is_empty());
        assert!(steps(&all, "01.10", "01.02").is_err(), "RPCS3 refuses to go back");
        assert_eq!(versions(&steps(&all, "01.02", "01.09").unwrap()), ["01.09"]);
    }

    /// A PARAM.SFO with these keys as null-terminated text, as real ones
    /// carry them.
    fn sfo(entries: &[(&str, &str)]) -> Vec<u8> {
        const HEADER: usize = 20;
        let (mut keys, mut data, mut index) = (Vec::new(), Vec::new(), Vec::new());
        for (key, value) in entries {
            let key_offset = keys.len();
            keys.extend_from_slice(key.as_bytes());
            keys.push(0);

            let data_offset = data.len();
            data.extend_from_slice(value.as_bytes());
            data.push(0);
            let len = value.len() + 1;

            index.extend_from_slice(&(key_offset as u16).to_le_bytes());
            index.extend_from_slice(&0x0204u16.to_le_bytes());
            index.extend_from_slice(&(len as u32).to_le_bytes());
            index.extend_from_slice(&(len as u32).to_le_bytes());
            index.extend_from_slice(&(data_offset as u32).to_le_bytes());
        }
        while keys.len() % 4 != 0 {
            keys.push(0);
        }

        let key_table = HEADER + index.len();
        let mut out = Vec::new();
        out.extend_from_slice(b"\0PSF");
        out.extend_from_slice(&0x0101u32.to_le_bytes());
        out.extend_from_slice(&(key_table as u32).to_le_bytes());
        out.extend_from_slice(&((key_table + keys.len()) as u32).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&index);
        out.extend_from_slice(&keys);
        out.extend_from_slice(&data);
        out
    }

    /// SWAP Force on the PS3, European disc.
    const DISC: &str = "BLES01860";

    #[test]
    fn a_disc_with_nothing_installed_runs_its_own_version() {
        assert_eq!(update_in(None, false, DISC), None);
    }

    #[test]
    fn an_official_update_runs_however_it_went_in() {
        let update = sfo(&[("APP_VER", "01.01"), ("CATEGORY", "GD"), ("TITLE_ID", DISC), ("VERSION", "01.00")]);
        assert_eq!(update_in(Some(&update), true, DISC).as_deref(), Some("01.01"));
    }

    #[test]
    fn an_update_with_no_app_ver_runs_its_version() {
        let update = sfo(&[("CATEGORY", "GD"), ("TITLE_ID", DISC), ("VERSION", "01.01")]);
        assert_eq!(update_in(Some(&update), true, DISC).as_deref(), Some("01.01"));
    }

    #[test]
    fn data_the_game_wrote_for_itself_is_not_an_update() {
        // What RPCS3 writes for a game's own data: GD, the game's id, its
        // data version, no APP_VER and no program.
        let data = sfo(&[("CATEGORY", "GD"), ("TITLE", "Skylanders SWAP Force"), ("TITLE_ID", DISC), ("VERSION", "00.03")]);
        assert_eq!(update_in(Some(&data), false, DISC), None);
    }

    #[test]
    fn a_package_with_no_program_is_not_an_update() {
        // Add-on content, or a package the disc installs on its first boot.
        let package = sfo(&[("APP_VER", "01.00"), ("CATEGORY", "GD"), ("TITLE_ID", DISC), ("VERSION", "01.00")]);
        assert_eq!(update_in(Some(&package), false, DISC), None);
    }

    #[test]
    fn an_update_for_another_game_is_not_booted() {
        let other = sfo(&[("APP_VER", "01.05"), ("CATEGORY", "GD"), ("TITLE_ID", "BLES02055"), ("VERSION", "01.00")]);
        assert_eq!(update_in(Some(&other), true, DISC), None);
    }

    #[test]
    fn only_game_data_is_booted_in_a_discs_place() {
        let installed = sfo(&[("APP_VER", "01.05"), ("CATEGORY", "HG"), ("TITLE_ID", DISC), ("VERSION", "01.00")]);
        assert_eq!(update_in(Some(&installed), true, DISC), None);
    }

    #[test]
    fn a_param_sfo_that_does_not_read_is_not_an_update() {
        assert_eq!(update_in(Some(b"not a PARAM.SFO at all"), true, DISC), None);
        assert_eq!(update_in(None, true, DISC), None);
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("omoio-updates-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn write(&self, relative: &str, bytes: &[u8]) {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn game(title_id: &str, version: &str, path: PathBuf) -> Game {
        Game {
            console: crate::core::console::Console::Ps3,
            title_id: title_id.to_string(),
            title: "Skylanders SWAP Force".to_string(),
            version: Some(version.to_string()),
            update_version: None,
            path,
            size_bytes: 1,
        }
    }

    #[test]
    fn a_disc_runs_the_update_in_dev_hdd0() {
        let dir = TempDir::new("disc");
        dir.write("disc/PS3_DISC.SFB", &[0; 16]);
        dir.write("disc/PS3_GAME/USRDIR/EBOOT.BIN", &[0; 16]);
        let hdd0 = dir.0.join("dev_hdd0").join("game");
        let disc = game(DISC, "01.00", dir.0.join("disc"));
        assert_eq!(running_version_in(Some(&hdd0), &disc).as_deref(), Some("01.00"));

        dir.write(
            &format!("dev_hdd0/game/{DISC}/PARAM.SFO"),
            &sfo(&[("APP_VER", "01.01"), ("CATEGORY", "GD"), ("TITLE_ID", DISC)]),
        );
        assert_eq!(running_version_in(Some(&hdd0), &disc).as_deref(), Some("01.00"), "no program, no update");
        dir.write(&format!("dev_hdd0/game/{DISC}/USRDIR/EBOOT.BIN"), &[0; 16]);
        assert_eq!(running_version_in(Some(&hdd0), &disc).as_deref(), Some("01.01"));

        // The drive the disc is on unplugged: the update is still on this PC.
        let unplugged = game(DISC, "01.00", dir.0.join("gone"));
        assert_eq!(running_version_in(Some(&hdd0), &unplugged).as_deref(), Some("01.01"));
        // A disc image has no folder of its own to look in.
        let image = game(DISC, "01.00", dir.0.join("SWAP Force.iso"));
        assert_eq!(running_version_in(Some(&hdd0), &image).as_deref(), Some("01.01"));
        // A game noted from the catalogue has no files and no version yet.
        let noted = Game::not_set_up(crate::core::console::Console::Ps3, DISC.to_string(), "SWAP Force".to_string());
        assert_eq!(running_version_in(Some(&hdd0), &noted), None);
    }

    #[test]
    fn an_installed_title_runs_its_own_folders_version_read_now() {
        let dir = TempDir::new("installed");
        let id = "NPEB01234";
        dir.write("title/USRDIR/EBOOT.BIN", &[0; 16]);
        dir.write("title/PARAM.SFO", &sfo(&[("APP_VER", "01.00"), ("CATEGORY", "HG"), ("TITLE_ID", id)]));
        let hdd0 = dir.0.join("dev_hdd0").join("game");
        let title = game(id, "01.00", dir.0.join("title"));
        assert_eq!(running_version_in(Some(&hdd0), &title).as_deref(), Some("01.00"));

        // Its update replaces the folder's PARAM.SFO; the library still says
        // what it said at import.
        dir.write("title/PARAM.SFO", &sfo(&[("APP_VER", "01.02"), ("CATEGORY", "HG"), ("TITLE_ID", id)]));
        assert_eq!(running_version_in(Some(&hdd0), &title).as_deref(), Some("01.02"));

        // Unplugged, it is the version the library has.
        let unplugged = game(id, "01.00", dir.0.join("gone"));
        assert_eq!(running_version_in(Some(&hdd0), &unplugged).as_deref(), Some("01.00"));
    }

    #[test]
    fn a_title_id_that_is_not_one_folder_name_reads_nothing() {
        // Laid out as an update one folder up, where ".." would reach.
        let dir = TempDir::new("escape");
        dir.write("dev_hdd0/PARAM.SFO", &sfo(&[("APP_VER", "09.99"), ("CATEGORY", "GD"), ("TITLE_ID", "..")]));
        dir.write("dev_hdd0/USRDIR/EBOOT.BIN", &[0; 16]);
        let hdd0 = dir.0.join("dev_hdd0").join("game");
        assert_eq!(update_installed(&hdd0, ".."), None);
        assert_eq!(update_installed(&hdd0, ""), None);
    }

    #[test]
    fn a_game_with_no_updates_is_not_an_error() {
        let empty = r#"<?xml version='1.0'?><titlepatch status="notfound" titleid="X"></titlepatch>"#;
        assert!(parse(empty).is_empty());
    }

    #[test]
    fn base64_matches_what_openssl_produces() {
        // The pin itself was produced by openssl; this checks our encoder
        // agrees with it rather than quietly producing something else.
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    /// One DER element. Every length here fits two bytes.
    fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
        let inside = parts.concat();
        let mut out = vec![tag];
        match inside.len() {
            len @ 0..=127 => out.push(len as u8),
            len => out.extend([0x82, (len >> 8) as u8, len as u8]),
        }
        out.extend(inside);
        out
    }

    /// An RSA public key as a certificate holds it.
    fn rsa_key(fill: u8) -> Vec<u8> {
        let algorithm = der(0x30, &[&[0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00]]);
        der(0x30, &[&algorithm, &der(0x03, &[&[0; 1], &[fill; 256]])])
    }

    #[test]
    fn a_key_written_into_a_certificates_name_is_not_its_key() {
        let (sonys, attackers) = (rsa_key(1), rsa_key(2));
        let certificate = |subject: &[u8], key: &[u8]| {
            let signed_with = der(0x30, &[&[0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b, 0x05, 0x00]]);
            let version = der(0xa0, &[&[0x02, 0x01, 0x02]]);
            let serial = der(0x02, &[&[1]]);
            let empty = der(0x30, &[]);
            let body = der(0x30, &[&version, &serial, &signed_with, &empty, &empty, &der(0x30, &[subject]), key]);
            let whole = der(0x30, &[&body, &signed_with, &der(0x03, &[&[0; 257]])]);
            rustls::pki_types::CertificateDer::from(whole)
        };
        let pin = PinnedKey::pin_of(&certificate(&[], &sonys));
        assert!(pin.is_some());
        assert_eq!(PinnedKey::pin_of(&certificate(&attackers, &sonys)), pin);
        assert_ne!(PinnedKey::pin_of(&certificate(&sonys, &attackers)), pin);
        assert_eq!(PinnedKey::pin_of(&rustls::pki_types::CertificateDer::from(sonys)), None);
    }

    #[test]
    fn packages_come_from_sony_only() {
        assert!(from_sony("http://b0.ww.np.dl.playstation.net/tppkg/np/BCES00850/x/a.pkg"));
        assert!(!from_sony("http://playstation.net.example.org/a.pkg"));
        assert!(!from_sony("http://notplaystation.net/a.pkg"));
        assert!(!from_sony("http://b0.ww.np.dl.playstation.net@example.org/a.pkg"));
        assert!(!from_sony("file:///C:/a.pkg"));
    }

    /// Reads the key out of the certificate Sony actually serves. Point
    /// OMOIO_SONY_CERT at a DER copy to run it.
    #[test]
    #[ignore]
    fn pins_the_key_sony_is_serving() {
        let path = std::env::var("OMOIO_SONY_CERT").expect("set OMOIO_SONY_CERT");
        let der = std::fs::read(path).expect("read the certificate");
        let cert = rustls::pki_types::CertificateDer::from(der);
        assert!(
            PinnedKey::matches(&cert),
            "the live key no longer matches the pin, so updates would stop"
        );
    }

    /// The checksum rule, run against a real package. Point OMOIO_PKG at a
    /// downloaded .pkg and OMOIO_PKG_SHA1 at the sha1sum the manifest gives
    /// for it.
    #[test]
    #[ignore]
    fn the_published_checksum_covers_everything_but_the_footer() {
        use sha1::{Digest, Sha1};

        let path = std::env::var("OMOIO_PKG").expect("set OMOIO_PKG");
        let expected = std::env::var("OMOIO_PKG_SHA1").expect("set OMOIO_PKG_SHA1");
        let bytes = std::fs::read(path).expect("read the package");

        let hex = |data: &[u8]| -> String {
            Sha1::digest(data).iter().map(|b| format!("{b:02x}")).collect()
        };

        assert_ne!(
            hex(&bytes),
            expected,
            "if the whole file matched, the footer rule would be wrong"
        );
        assert_eq!(
            hex(&bytes[..bytes.len() - FOOTER]),
            expected,
            "the checksum should cover everything but the last {FOOTER} bytes"
        );
    }

    /// reqwest names the limit only when there is one.
    #[test]
    fn sony_is_given_up_on_as_soon_as_any_other_server() {
        let limit = |client: reqwest::Client| {
            let told = format!("{client:?}");
            told.split("read_timeout: ").nth(1).map(|rest| rest.split([',', ' ']).next().unwrap().to_string())
        };
        assert!(limit(crate::net::client()).is_some());
        assert_eq!(limit(pinned_client().unwrap()), limit(crate::net::client()));
    }

    /// Talks to Sony. This is the only check that the pin, the handshake and
    /// the parser all work against the real thing rather than a copy.
    #[test]
    #[ignore]
    fn reaches_sony_and_reads_what_they_published() {
        let updates = tauri::async_runtime::block_on(available("BCES00850"))
            .expect("the manifest should be reachable");

        assert!(!updates.is_empty(), "no updates came back");
        assert_eq!(updates[0].version, "01.33", "newest should be first");
        assert!(updates[0].url.starts_with("http://"), "packages are plain http");
        assert_eq!(updates[0].sha1.len(), 40, "sha1 should be 40 hex characters");
        // Versions must arrive newest first and never repeat.
        let mut seen: Vec<&String> = updates.iter().map(|u| &u.version).collect();
        let before = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!(before, seen.len(), "the same version appeared twice");
    }
}
