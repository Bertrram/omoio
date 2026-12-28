//! The desktop's shortcuts on Linux: `.desktop` files, as the Desktop Entry
//! Specification writes them (specifications.freedesktop.org).

use std::path::{Path, PathBuf};

/// The program a shortcut runs: this one, or inside an AppImage the AppImage
/// itself, since the mounted or unpacked copy is gone once Omoio closes.
pub fn program(appimage: Option<std::ffi::OsString>, this: PathBuf) -> PathBuf {
    appimage.map(PathBuf::from).filter(|path| path.is_file()).unwrap_or(this)
}

/// One argument of an `Exec` line, quoted as the specification asks: `"`,
/// `` ` ``, `$` and `\` escaped inside the quotes, `%` doubled so it isn't
/// read as a field code, and then every backslash doubled again, since the
/// line is a string value and those are read first.
fn quoted(argument: &str) -> String {
    let mut inside = String::from("\"");
    for c in argument.chars() {
        if "\"`$\\".contains(c) {
            inside.push('\\');
        }
        inside.push(c);
        if c == '%' {
            inside.push('%');
        }
    }
    inside.push('"');
    inside.replace('\\', "\\\\")
}

/// A string value: no line may end inside it.
fn value(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t")
}

fn unvalued(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('s') => out.push(' '),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// The arguments of an `Exec` line that `quoted` wrote.
fn words(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut chars = unvalued(exec).chars().collect::<Vec<_>>().into_iter().peekable();
    while chars.peek().is_some() {
        let mut word = String::new();
        let quoted = chars.next_if_eq(&'"').is_some();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted => break,
                ' ' if !quoted => break,
                '\\' if quoted => word.extend(chars.next()),
                '%' => {
                    chars.next_if_eq(&'%');
                    word.push('%');
                }
                _ => word.push(c),
            }
        }
        if quoted {
            chars.next_if_eq(&' ');
        }
        words.push(word);
    }
    words
}

pub fn entry(program: &Path, arguments: &[&str], name: &str, about: &str, icon: Option<&Path>) -> Result<String, String> {
    let program = program.to_str().ok_or("Omoio's own path isn't text")?;
    let exec: Vec<String> = std::iter::once(program).chain(arguments.iter().copied()).map(quoted).collect();
    let icon = icon.and_then(Path::to_str).map_or_else(|| "omoio".to_string(), value);
    Ok(format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName={}\nComment={}\nExec={}\nIcon={icon}\n\
         Terminal=false\nCategories=Game;\n",
        value(name),
        value(about),
        exec.join(" "),
    ))
}

/// Writes the file, and marks it as one the player made, so the desktop
/// starts it without asking: executable, and on GNOME "trusted" as well.
pub fn write(at: &Path, entry: &str) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let said = |e: std::io::Error| e.to_string();
    if let Some(folder) = at.parent() {
        std::fs::create_dir_all(folder).map_err(said)?;
    }
    std::fs::write(at, entry).map_err(said)?;
    std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).map_err(said)?;
    // Only GNOME's file manager keeps this note; elsewhere it fails quietly.
    let _ = crate::spawn::command("gio")
        .args(["set"])
        .arg(at)
        .args(["metadata::trusted", "true"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    Ok(())
}

/// What a shortcut runs and with which arguments.
pub fn read(at: &Path) -> Option<(PathBuf, String)> {
    let text = std::fs::read_to_string(at).ok()?;
    let exec = text.lines().find_map(|line| line.strip_prefix("Exec="))?;
    let mut words = words(exec).into_iter();
    let program = PathBuf::from(words.next()?);
    let arguments: Vec<String> = words.collect();
    Some((program, arguments.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_holds_any_path_and_reads_back_as_it_was_written() {
        let dir = std::env::temp_dir().join(format!("omoio-desktop-{}", std::process::id()));
        let program = Path::new("/home/anna/My \"Games\" $HOME `x` 100% \\ new/Omoio.AppImage");
        let text = entry(program, &["--play", "BLES01234"], "Spyro's\nAdventure", "Play it", None).unwrap();
        assert_eq!(text.lines().count(), 9, "a name never breaks a line: {text}");
        assert!(text.contains("Name=Spyro's\\nAdventure\n") && text.contains("Icon=omoio\n"), "{text}");
        assert!(text.contains("100%%") && text.contains("\\\\$HOME") && text.contains("\\\\\"Games"), "{text}");
        let at = dir.join("Spyro.desktop");
        write(&at, &text).unwrap();
        assert_eq!(read(&at), Some((program.to_path_buf(), "--play\nBLES01234".to_string())));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&at).unwrap().permissions().mode() & 0o777, 0o755);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn inside_an_appimage_the_shortcut_names_the_appimage() {
        let this = PathBuf::from("/tmp/.mount_Omoio/usr/bin/omoio");
        let appimage = std::env::current_exe().unwrap();
        assert_eq!(program(Some(appimage.clone().into()), this.clone()), appimage);
        assert_eq!(program(None, this.clone()), this);
        assert_eq!(program(Some("/gone/Omoio.AppImage".into()), this.clone()), this);
    }
}
