//! What the system wrote down about an emulator that ended on its own, where
//! Windows has its event log: the journal, when there is one. Read only.
//!
//! systemd-coredump writes an entry with its own message id for every core
//! dump, and the kernel says which process its out-of-memory killer took and
//! when the graphics driver reset the card. A user outside the groups that
//! may read the system's journal sees their own core dumps and no kernel
//! lines, and a system without the journal gives nothing; how the process
//! ended is still known from `process_watch`.
//!
//! The entries are handed on in the XML core::ending reads Windows' events
//! from, so the rest of Omoio treats both alike.

use crate::core::ending::{COREDUMP, GRAPHICS_DRIVER, OUT_OF_MEMORY};
use std::io::Read;
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// systemd's SD_MESSAGE_COREDUMP (systemd/sd-messages.h).
const COREDUMP_MESSAGE: &str = "MESSAGE_ID=fc2e22bc6ee647b6b90729ab34a250b1";

/// A core dump is written after the process has gone, so it is looked for
/// more than once.
const LOOK_EVERY: Duration = Duration::from_millis(700);
const LOOK_FOR: Duration = Duration::from_secs(5);
/// The longest one look may take, and the most entries it reads.
const ASK_FOR: Duration = Duration::from_secs(3);
const MOST: &str = "200";
const BEFORE_START: Duration = Duration::from_secs(2);

/// The graphics driver's trouble since `since`.
pub fn events_since(since: SystemTime) -> Vec<String> {
    kernel_lines(&journal(since, &["-k"]))
        .into_iter()
        .filter(|event| event.contains(GRAPHICS_DRIVER))
        .collect()
}

/// The entries since the emulator started that `matches` says are about it.
pub fn wait_for_events(started: SystemTime, ended: SystemTime, matches: impl Fn(&str) -> bool) -> Vec<String> {
    let since = started.checked_sub(BEFORE_START).unwrap_or(started);
    loop {
        let mut found = core_dumps(&journal(since, &[COREDUMP_MESSAGE]));
        found.extend(kernel_lines(&journal(since, &["-k"])));
        found.retain(|event| matches(event));
        let waited = ended.elapsed().unwrap_or(LOOK_FOR);
        if !found.is_empty() || waited >= LOOK_FOR {
            return found;
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// journalctl's entries since `since`, one JSON object to a line. Empty when
/// it isn't there, fails or takes too long.
fn journal(since: SystemTime, filter: &[&str]) -> String {
    let since = since.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let mut command = crate::spawn::command("journalctl");
    command
        .args(["--quiet", "--no-pager", "--output=json", "-n", MOST])
        .arg(format!("--since=@{since}"))
        .args(filter)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return String::new();
    };
    let mut out = child.stdout.take().expect("stdout is piped");
    let reading = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = out.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let until = Instant::now() + ASK_FOR;
    while matches!(child.try_wait(), Ok(None)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    reading.join().unwrap_or_default()
}

fn entries(journal: &str) -> impl Iterator<Item = serde_json::Value> + '_ {
    journal.lines().filter_map(|line| serde_json::from_str(line).ok())
}

fn core_dumps(journal: &str) -> Vec<String> {
    entries(journal)
        .filter_map(|entry| {
            let field = |name: &str| entry[name].as_str().unwrap_or_default().to_string();
            let pid = field("COREDUMP_PID");
            (!pid.is_empty()).then(|| {
                event(
                    COREDUMP,
                    &entry,
                    &[
                        ("ProcessId", pid),
                        ("Signal", field("COREDUMP_SIGNAL_NAME")),
                        ("Program", field("COREDUMP_COMM")),
                    ],
                )
            })
        })
        .collect()
}

/// The kernel's lines about the out-of-memory killer and the graphics card.
fn kernel_lines(journal: &str) -> Vec<String> {
    entries(journal)
        .filter_map(|entry| {
            let said = entry["MESSAGE"].as_str()?;
            // "Out of memory: Killed process 4242 (rpcs3) ..." and, inside a
            // memory limit, "Memory cgroup out of memory: Killed process ...".
            if let Some((_, rest)) = said.split_once("Killed process ") {
                let (pid, rest) = rest.split_once(' ').unwrap_or((rest, ""));
                let name = rest.strip_prefix('(').and_then(|rest| rest.split_once(')')).map_or("", |(name, _)| name);
                return said.to_ascii_lowercase().contains("out of memory").then(|| {
                    event(OUT_OF_MEMORY, &entry, &[("ProcessId", pid.to_string()), ("Program", name.to_string())])
                });
            }
            let graphics = said.contains("GPU HANG")
                || said.starts_with("NVRM: Xid")
                || (said.contains("amdgpu") && (said.contains("GPU reset") || said.contains(" timeout")));
            graphics.then(|| event(GRAPHICS_DRIVER, &entry, &[("Said", said.to_string())]))
        })
        .collect()
}

fn event(provider: &str, entry: &serde_json::Value, data: &[(&str, String)]) -> String {
    let micros: u64 = entry["__REALTIME_TIMESTAMP"].as_str().and_then(|at| at.parse().ok()).unwrap_or(0);
    let time = crate::omoio_log::stamp(micros / 1000).replace(' ', "T");
    let escape = |text: &str| quick_xml::escape::escape(text).into_owned();
    let data: String =
        data.iter().map(|(name, value)| format!("<Data Name='{name}'>{}</Data>", escape(value))).collect();
    format!(
        "<Event><System><Provider Name='{provider}'/><EventID>1</EventID><TimeCreated SystemTime='{time}Z'/>\
         <Channel>journal</Channel></System><EventData>{data}</EventData></Event>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::ending::{is_about, is_display_event, parse_event};

    #[test]
    fn a_core_dump_and_the_memory_killer_are_read_for_the_process_they_name() {
        let dumps = concat!(
            r#"{"__REALTIME_TIMESTAMP":"1798366800000000","COREDUMP_PID":"71","COREDUMP_SIGNAL_NAME":"SIGSEGV","COREDUMP_COMM":"Cemu"}"#,
            "\nnot json\n",
        );
        let event = parse_event(&core_dumps(dumps)[0]).unwrap();
        assert!(is_about(&event, 71, 0));
        assert_eq!(event.field("Signal"), Some("SIGSEGV"));

        let kernel = concat!(
            r#"{"MESSAGE":"Out of memory: Killed process 4242 (rpcs3) total-vm:1kB"}"#,
            "\n",
            r#"{"MESSAGE":"i915 0000:00:02.0: [drm] GPU HANG: ecode 12:1:85dffffb <&>"}"#,
            "\n",
            r#"{"MESSAGE":"usb 1-1: new device"}"#,
        );
        let events: Vec<_> = kernel_lines(kernel).iter().map(|xml| parse_event(xml).unwrap()).collect();
        assert_eq!(events.len(), 2);
        assert!(is_about(&events[0], 4242, 0) && !is_display_event(&events[0]));
        assert_eq!(events[0].field("Program"), Some("rpcs3"));
        assert!(is_display_event(&events[1]) && !is_about(&events[1], 4242, 0));
        assert!(events[1].field("Said").unwrap().ends_with("<&>"));
    }

    #[test]
    fn asking_for_the_journal_never_fails() {
        let _ = events_since(SystemTime::now());
    }
}
