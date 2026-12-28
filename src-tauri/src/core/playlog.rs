//! Keeping what RPCS3 said about a game after it stops.
//!
//! RPCS3 overwrites its log on every launch, so a crash is erased the moment
//! anything is started again. Omoio copies each session out before that
//! happens, which is the whole point: you cannot look into a crash whose
//! evidence is gone.

use serde::{Deserialize, Serialize};

/// What RPCS3 writes in front of a warning. Taken from its own logs.cpp
/// rather than guessed. Its fatals and errors are read in core/ending.rs.
const WARNING: &str = "·W";

/// How a session ended. Only `Crashed` claims a crash, and only on evidence:
/// an exception exit code, the emulator's own crash mark, or Windows' report
/// of the crash (`decide` in core/ending.rs). Closing a game is not a crash,
/// and telling someone their game crashed when they closed it is worse than
/// saying nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    Stopped,
    Closed,
    Crashed,
    /// The emulator said it couldn't start the game, and why.
    Refused,
}

impl Ending {
    pub fn describe(self) -> &'static str {
        match self {
            Self::Stopped => "Stopped from Omoio",
            Self::Closed => "Closed normally",
            Self::Crashed => "Ended unexpectedly",
            Self::Refused => "Didn't start",
        }
    }
}

/// The machine this ran on, lifted from the header RPCS3 writes. Exactly what
/// anyone diagnosing a problem asks for first.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Machine {
    pub rpcs3: Option<String>,
    pub cpu: Option<String>,
    pub os: Option<String>,
    pub gpu: Option<String>,
    pub renderer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// Which console it ran on. Sessions kept before this was recorded were
    /// all PS3.
    #[serde(default)]
    pub console: crate::core::console::Console,
    pub title_id: String,
    pub title: String,
    pub started: String,
    pub seconds: u64,
    pub ending: Ending,
    pub machine: Machine,
    /// The lines worth reading from the emulator's own log. A session runs
    /// to thousands of lines and a handful matter.
    pub problems: Vec<String>,
    pub log_file: String,
    /// Its time is in the totals (playtime.rs), or is no play time. Not set in
    /// a session from before Omoio kept totals.
    #[serde(default)]
    pub counted: bool,
    /// The emulator's exit code, when Omoio read one. Sessions kept before
    /// Omoio read it have none.
    #[serde(default)]
    pub exit_code: Option<u32>,
    /// Omoio's own notes about how it ended: the exit code in words and
    /// what Windows logged about the emulator (`core::ending::notes`). They
    /// are in the kept log too.
    #[serde(default)]
    pub notes: Vec<String>,
    /// The line the Logs page shows for the session, in plain words
    /// (`core::ending::summary`). Sessions kept before it was written have
    /// none, and the page works theirs out as it always did.
    #[serde(default)]
    pub summary: Option<String>,
}

/// RPCS3's header is the first few lines, before any timestamped entry.
pub fn read_machine(log: &str) -> Machine {
    let mut machine = Machine::default();
    for line in log.lines().take(40) {
        let line = line.trim_start_matches('\u{feff}');
        if machine.rpcs3.is_none() && line.starts_with("RPCS3 v") {
            machine.rpcs3 = Some(line.trim().to_string());
        } else if line.starts_with("Operating system:") {
            machine.os = Some(after_colon(line));
        } else if line.contains(" Threads |") {
            // "AMD EPYC 7543P | 8 Threads | 27.98 GiB RAM | ... | AVX+ | FMA3"
            machine.cpu = Some(line.trim().to_string());
        } else if line.contains("Setting the default renderer to") {
            // "...renderer to Vulkan. Default GPU: '...'" - the sentence ends
            // at the stop, and the rest is about the card, not the renderer.
            machine.renderer = line
                .split_once("renderer to ")
                .map(|(_, rest)| rest.split('.').next().unwrap_or(rest).trim().to_string());
        }
    }
    machine.gpu = gpu_of(log);
    machine
}

/// The card the game was drawn on. RPCS3 lists every Vulkan device it finds,
/// Linux's software renderer (llvmpipe) after the real one, so the one the
/// renderer started on is taken, and a listed one only where it never did.
fn gpu_of(log: &str) -> Option<String> {
    let listed: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("Found Vulkan-compatible GPU:"))
        .filter_map(|line| line.split_once("GPU: "))
        .map(|(_, gpu)| gpu.trim())
        .collect();
    let used = log
        .lines()
        .filter_map(|line| line.split_once("Vulkan: Renderer initialized on device '"))
        .filter_map(|(_, rest)| rest.trim_end().strip_suffix('\''))
        .last();
    let gpu = match used {
        // The listed line adds the driver's version.
        Some(used) => {
            let quoted = format!("'{used}'");
            listed.iter().find(|gpu| gpu.starts_with(&quoted)).copied().unwrap_or(used)
        }
        None => listed.iter().find(|gpu| !gpu.contains("llvmpipe")).or(listed.first()).copied()?,
    };
    Some(gpu.to_string())
}

fn after_colon(line: &str) -> String {
    line.split_once(':')
        .map(|(_, rest)| rest.trim().to_string())
        .unwrap_or_else(|| line.trim().to_string())
}

pub fn count_warnings(log: &str) -> usize {
    log.lines().filter(|line| line.starts_with(WARNING)).count()
}

/// The prompt someone pastes into an assistant when a game misbehaves.
///
/// It has to carry more than the log. An assistant that does not know how this
/// machine is set up will answer with RPCS3 menu paths the user does not have,
/// or tell them to edit a config file by hand, or send them looking for game
/// files. So the prompt explains the setup first, says how advice should be
/// worded to be followable, and only then hands over the evidence.
///
/// `applied` is what the user has already changed for this game, as display
/// paths and values. An assistant that cannot see those will keep suggesting
/// settings that are already set. `scale` is the Resolution Scale the game runs
/// at, which Omoio may have set for every game.
pub fn troubleshooting_prompt(session: &Session, applied: &[(String, String)], scale: Option<&str>) -> String {
    let mut out = String::new();

    out.push_str(
        "I need help getting a PS3 game running properly. Please answer as a troubleshooter.\n\n",
    );

    out.push_str("## How my setup works\n\n");
    out.push_str(
        "I use Omoio, a launcher that manages RPCS3 for me. Before you advise anything:\n\n\
         - I never see the RPCS3 interface. Omoio starts the emulator and shows the game inside its own window, so RPCS3 menu paths are no use to me.\n\
         - Every setting RPCS3 has is available to me in Omoio, per game. I open the game and press Game settings. There is a Common tab for the usual ones and an Advanced tab holding all of them, with a search box.\n\
         - Advanced lists settings under RPCS3's own names and sections. Name a setting exactly as RPCS3 names it, like \"Video / Vulkan / Asynchronous Texture Streaming\", and I can paste that straight into the search box.\n\
         - Anything I change applies to this game alone. Anything I leave alone follows what Omoio and RPCS3 set for it.\n\
         - I do not edit configuration files by hand. I can go back to an earlier RPCS3 in Settings, under Emulators, if I have updated it, but I can't choose any other build.\n\
         - The game, the firmware and any updates are already installed. Do not tell me where to obtain any of them, and do not suggest anything involving decryption keys or copy protection.\n\n",
    );

    out.push_str("## How to answer\n\n");
    out.push_str(
        "- Change one thing at a time, so I can tell what actually fixed it, unless two settings genuinely only work together.\n\
         - For each change give the exact setting path, the value to set it to, and one line on why you think it helps.\n\
         - Tell me what I should see if it worked, and what to try next if it did not.\n\
         - Rank your suggestions, most likely first.\n\
         - If the log does not support a diagnosis, say so plainly and tell me what to capture instead. Do not guess to fill the space.\n\n",
    );

    out.push_str("## The game\n\n");
    out.push_str(&format!("- Title: {}\n", session.title));
    out.push_str(&format!("- Title ID: {}\n", session.title_id));
    out.push_str(&format!(
        "- This session {} after {}.\n",
        match session.ending {
            Ending::Crashed => "ended unexpectedly",
            Ending::Closed => "closed normally",
            Ending::Stopped => "was stopped by me from Omoio",
            Ending::Refused => "never started: the emulator refused the game",
        },
        format_duration(session.seconds)
    ));

    out.push_str("\n## The machine\n\n");
    for (label, value) in [
        ("RPCS3", &session.machine.rpcs3),
        ("CPU", &session.machine.cpu),
        ("GPU", &session.machine.gpu),
        ("Renderer", &session.machine.renderer),
        ("OS", &session.machine.os),
    ] {
        if let Some(value) = value {
            out.push_str(&format!("- {label}: {value}\n"));
        }
    }

    out.push_str("\n## Settings already changed for this game\n\n");
    if applied.is_empty() {
        out.push_str("I haven't changed any setting for this game.\n");
    } else {
        for (path, value) in applied {
            out.push_str(&format!("- {path} = {value}\n"));
        }
    }
    if let Some(scale) = scale {
        out.push_str(&format!("\nIt runs at Video / Resolution Scale = {scale}.\n"));
    }

    if session.problems.is_empty() {
        out.push_str("\n## What RPCS3 logged\n\nNothing. RPCS3 logged no warnings or errors for this session.\n");
    } else {
        out.push_str(&format!(
            "\n## What RPCS3 logged ({} lines, repeats collapsed)\n\n```\n",
            session.problems.len()
        ));
        for problem in &session.problems {
            out.push_str(&format!("{problem}\n"));
        }
        out.push_str("```\n");
    }

    out.push_str("\n## What I need\n\nWhat is most likely causing this, and which settings should I change, in what order?\n");
    out
}

pub fn format_duration(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like the real header, taken from an actual session on this machine.
    const HEADER: &str = "\u{feff}RPCS3 v0.0.42-19884-3ef20ebb Alpha | master\n\
Architecture: x64\n\
AMD EPYC 7543P 32-Core Processor | 8 Threads | 27.98 GiB RAM | TSC: 2.800GHz | AVX+ | FMA3\n\
Operating system: Windows, Major: 10, Minor: 0, Build: 22621, Service Pack: none\n\
Qt version: Compiled against Qt 6.11.2\n\
·A 0:00:00.155719 {Vulkan Device Enumeration Thread} RSX: Found Vulkan-compatible GPU: 'NVIDIA RTX A4500' running on driver 597.6.0.0\n\
·! 0:00:00.156589 CFG: Setting the default renderer to Vulkan. Default GPU: 'NVIDIA RTX A4500'\n";

    #[test]
    fn the_card_the_renderer_started_on_is_the_one_told_of() {
        let listed = "·A 0:00:00.0 RSX: Found Vulkan-compatible GPU: 'AMD Radeon RX 6650 XT (RADV NAVI23)' running on driver 26.3.2\n\
·A 0:00:00.0 RSX: Found Vulkan-compatible GPU: 'llvmpipe (LLVM 23.1.6, 256 bits)' running on driver 26.3.2\n";
        let used = format!("{listed}·! 0:00:01.0 RSX: Vulkan: Renderer initialized on device 'AMD Radeon RX 6650 XT (RADV NAVI23)'\n");
        let real = Some("'AMD Radeon RX 6650 XT (RADV NAVI23)' running on driver 26.3.2");
        assert_eq!(read_machine(&used).gpu.as_deref(), real);
        assert_eq!(read_machine(listed).gpu.as_deref(), real, "never drawn: the real card of those listed");
    }

    #[test]
    fn lifts_the_machine_out_of_the_header() {
        let machine = read_machine(HEADER);
        assert_eq!(machine.rpcs3.as_deref(), Some("RPCS3 v0.0.42-19884-3ef20ebb Alpha | master"));
        assert!(machine.cpu.as_deref().unwrap().contains("AVX+"));
        assert!(machine.os.as_deref().unwrap().starts_with("Windows"));
        assert!(machine.gpu.as_deref().unwrap().contains("RTX A4500"));
        assert!(machine.gpu.as_deref().unwrap().contains("597.6.0.0"));
        assert_eq!(machine.renderer.as_deref(), Some("Vulkan"));
    }

    #[test]
    fn a_header_it_cannot_read_leaves_the_fields_empty() {
        let machine = read_machine("nothing useful here\nnor here\n");
        assert!(machine.rpcs3.is_none());
        assert!(machine.gpu.is_none());
    }

    #[test]
    fn counts_warnings_without_counting_anything_else() {
        assert_eq!(count_warnings("·W a\n·E b\n·W c\n·! d\n"), 2);
    }

    #[test]
    fn writes_a_prompt_from_what_was_actually_recorded() {
        let session = Session {
            console: crate::core::console::Console::Ps3,
            title_id: "BCES00850".into(),
            title: "LittleBigPlanet 2".into(),
            started: "2026-08-31T09:20:01".into(),
            seconds: 754,
            ending: Ending::Crashed,
            machine: read_machine(HEADER),
            problems: vec!["·F 0:00:05.0 RSX: it fell over".into()],
            log_file: "logs/BCES00850-1.log".into(),
            exit_code: None,
            notes: Vec::new(),
            summary: None,
            counted: true,
        };
        let applied = [("Video / Renderer".to_string(), "OpenGL".to_string())];
        let prompt = troubleshooting_prompt(&session, &applied, Some("150"));

        assert!(prompt.contains("LittleBigPlanet 2"));
        assert!(prompt.contains("BCES00850"));
        assert!(prompt.contains("ended unexpectedly"));
        assert!(prompt.contains("12m 34s"));
        assert!(prompt.contains("RTX A4500"));
        assert!(prompt.contains("AVX+"));
        assert!(prompt.contains("it fell over"));
        // Whatever has already been tried has to be in there, or the advice
        // comes back telling us to set what is already set.
        assert!(prompt.contains("Video / Renderer = OpenGL"));
        assert!(prompt.contains("Video / Resolution Scale = 150"));
    }

    /// The prompt is worth little if the reader does not know that RPCS3's own
    /// interface is out of reach and that every setting is available here.
    #[test]
    fn explains_the_setup_before_handing_over_the_log() {
        let session = Session {
            console: crate::core::console::Console::Ps3,
            title_id: "BCES00850".into(),
            title: "LittleBigPlanet 2".into(),
            started: "2026-08-31T09:20:01".into(),
            seconds: 30,
            ending: Ending::Crashed,
            machine: Machine::default(),
            problems: vec!["·F 0:00:05.0 RSX: it fell over".into()],
            log_file: "logs/x.log".into(),
            exit_code: None,
            notes: Vec::new(),
            summary: None,
            counted: true,
        };
        let prompt = troubleshooting_prompt(&session, &[], None);

        assert!(prompt.contains("Omoio"));
        assert!(prompt.contains("never see the RPCS3 interface"));
        assert!(prompt.contains("Advanced"));
        assert!(prompt.contains("one thing at a time"));
        assert!(prompt.contains("I haven't changed any setting for this game."));
        // The setup has to come before the evidence, or it reads as an
        // afterthought and gets skimmed past.
        assert!(prompt.find("How my setup works") < prompt.find("it fell over"));
    }

    #[test]
    fn says_so_plainly_when_there_was_nothing_to_report() {
        let session = Session {
            console: crate::core::console::Console::Ps3,
            title_id: "BCES00850".into(),
            title: "LittleBigPlanet 2".into(),
            started: "2026-08-31T09:20:01".into(),
            seconds: 30,
            ending: Ending::Closed,
            machine: Machine::default(),
            problems: vec![],
            log_file: "logs/x.log".into(),
            exit_code: None,
            notes: Vec::new(),
            summary: None,
            counted: true,
        };
        assert!(troubleshooting_prompt(&session, &[], None).contains("logged no warnings or errors"));
    }

    #[test]
    fn reads_durations_the_way_a_person_would_say_them() {
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(754), "12m 34s");
        assert_eq!(format_duration(3661), "1h 1m");
    }
}
