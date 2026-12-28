// What convert.rs and convert_linux.rs share, taken in with `include!`.

/// The settings with `GamePaths` as `paths`, in place of the one there, or
/// added when there is none.
fn with_game_paths(text: &str, paths: &str) -> String {
    match block(text) {
        Some((start, end)) => format!("{}{paths}{}", &text[..start], &text[end..]),
        None => match text.rfind("</content>") {
            Some(at) => format!("{}    {paths}\n{}", &text[..at], &text[at..]),
            None => text.to_string(),
        },
    }
}

/// Where the `GamePaths` element starts and ends, empty or not.
fn block(text: &str) -> Option<(usize, usize)> {
    if let Some(start) = text.find("<GamePaths/>") {
        return Some((start, start + "<GamePaths/>".len()));
    }
    let start = text.find("<GamePaths>")?;
    let end = start + text[start..].find("</GamePaths>")? + "</GamePaths>".len();
    Some((start, end))
}

fn escaped(path: &str) -> String {
    path.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
