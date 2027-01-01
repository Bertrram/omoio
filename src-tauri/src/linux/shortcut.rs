//! A game's shortcut, as the desktops on Linux have them (Desktop Entry
//! Specification, freedesktop.org).

use std::io::Result;
use std::path::{Path, PathBuf};

pub fn write(at: &Path, target: &Path, arguments: &str, about: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(at, entry(target, arguments, about))?;
    // Without it a desktop shows the file, and doesn't start it.
    std::fs::set_permissions(at, PermissionsExt::from_mode(0o755))
}

fn entry(target: &Path, arguments: &str, about: &str) -> String {
    let one_line = |text: &str| text.replace('\\', r"\\").replace(['\n', '\r'], " ");
    format!("[Desktop Entry]\nType=Application\nName={}\nExec={}\nTerminal=false\n", one_line(about), started(target, arguments))
}

/// What is started, in quotes: " ` $ and \ get a \ in front there, and every \
/// is then written twice as in any text of the file. A % is written twice too
/// ("The Exec key"). `arguments` are Omoio's own, with an id in quotes.
fn started(target: &Path, arguments: &str) -> String {
    let mut quoted = String::new();
    for letter in target.to_string_lossy().chars() {
        match letter {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => quoted.extend([r"\\", &letter.to_string()]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(letter),
        }
    }
    format!("\"{quoted}\" {arguments}")
}

/// What a shortcut of Omoio's own starts.
pub fn read(at: &Path) -> Option<(PathBuf, String)> {
    let text = std::fs::read_to_string(at).ok()?;
    let (target, arguments) = text.lines().find_map(|line| line.strip_prefix("Exec=\""))?.split_once("\" ")?;
    let target = target.replace("%%", "%").replace(r"\\\\", "\0").replace(r"\\", "").replace('\0', r"\");
    Some((target.into(), arguments.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_says_what_it_starts() {
        let at = std::env::temp_dir().join(format!("omoio-shortcut-{}.desktop", std::process::id()));
        for target in ["/home/a player/Omoio.AppImage", r#"/tmp/100% $HOME \ "it"`s`"#] {
            write(&at, Path::new(target), "--play \"BLES00001\"", "Play\nit").unwrap();
            assert_eq!(read(&at), Some((target.into(), "--play \"BLES00001\"".to_string())));
        }
        assert_eq!(
            entry(Path::new("/opt/a $b"), "--play \"1\"", "Play it"),
            "[Desktop Entry]\nType=Application\nName=Play it\nExec=\"/opt/a \\\\$b\" --play \"1\"\nTerminal=false\n"
        );
        std::fs::remove_file(&at).unwrap();
    }
}
