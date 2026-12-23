//! One side of a session with the other on a PC elsewhere, over the internet
//! and met by a short code from the real server. Each side writes what it
//! measured to a file of its own, and `report` puts the two together.
//!
//! | far ... | |
//! |---|---|
//! | street | what kind of network this is |
//! | host (code file) (file) (seconds) [(second):(line) ...] | invites, writes the code to a file and plays, with the line changed at those seconds |
//! | friend (file) (seconds) | joins with the code in OMOIO_TRY_CODE and plays |
//! | report (host's file) (friend's file) | the numbers |
//!
//! Codes and addresses go into none of the files and nothing printed. The
//! friend's clock is set by the quickest of the last ten answers of the host,
//! so one way is told from the other only as well as both take as long.

use super::pair::{column, mean, middle, numbers, Copy, Rows};
use super::*;
use omoio_lib::coop::meeting::{self, HostSays, Press};
use std::fs::File;
use tauri::async_runtime::block_on;

/// Longer than either side waits before it gives up.
const MEETS_IN: Duration = Duration::from_secs(50);

pub fn run(args: &[&str]) {
    match args {
        ["street"] => street(),
        ["host", code, file, seconds, lines @ ..] => host(code, &mut Notes::new(file), seconds.parse().unwrap(), lines),
        ["friend", file, seconds] => friend(&mut Notes::new(file), seconds.parse().unwrap()),
        ["report", host, friend] => report(host, friend),
        _ => println!("street, host, friend or report"),
    }
}

/// The file, a value on each line.
struct Notes(File);

impl Notes {
    fn new(file: &str) -> Notes {
        Notes(File::create(file).unwrap())
    }

    fn put(&mut self, what: &str, value: &Value) {
        writeln!(self.0, "{}", json!({ what: value })).unwrap();
    }

    fn say(&mut self, words: &str) {
        println!("{words}");
        self.put("said", &json!([now_ms(), words]));
    }
}

fn router(router: Router) -> &'static str {
    match router {
        Router::Keeps => "keeps a port for every address",
        Router::Changes => "picks a new port for each address",
        Router::Unknown => "couldn't be told",
    }
}

fn kinds(at: &[SocketAddr]) -> String {
    let four = at.iter().filter(|at| at.is_ipv4()).count();
    format!("{four} IPv4 and {} IPv6", at.len() - four)
}

fn street() {
    match Path::open(Place::Elsewhere) {
        Ok((_, found, _)) => {
            println!("the router       {}", router(found.router));
            println!("from outside     {}", kinds(&found.at));
                    }
        Err(why) => println!("{why}"),
    }
}

fn host(code_file: &str, notes: &mut Notes, seconds: u64, lines: &[&str]) {
    let mut lines: Vec<(u64, &str)> = lines.iter().map(|one| one.split_once(':').unwrap()).map(|(at, line)| (at.parse().unwrap(), line)).collect();
    lines.sort_by_key(|(at, _)| *at);
    let mut copy = Copy::start("Host", Options { aside: true, short: true, ..Options::default() });

    let server = meeting::server().expect("there is a server");
    let (press, mut pressed) = tokio::sync::mpsc::channel(4);
    // Kept, since with no one left to press the session counts as given up.
    let kept = press.clone();
    let (began, file) = (Instant::now(), code_file.to_string());
    let says = move |what| match what {
        HostSays::Code { code, after, .. } => {
            println!("a code came      {:.0} ms after it was asked for{}", began.elapsed().as_secs_f64() * 1000.0, if after.is_some() { ", in place of a spoiled one" } else { "" });
            // Whole at once for whoever waits for it.
            let half = format!("{file}.part");
            std::fs::write(&half, code).unwrap();
            std::fs::rename(half, &file).unwrap();
        }
        HostSays::Asked(name) => {
            println!("{} asked to be let in", name.as_str());
            let _ = press.try_send(Press::LetIn);
        }
    };
    let approved = match block_on(meeting::host(server, &mut pressed, says)) {
        Ok(approved) => approved,
        Err(why) => return notes.say(&format!("the code ended: {}", why.words())),
    };
    let let_in = Instant::now();
    copy.press("elsewhere");
    let invite = code_of(&copy, "invited").and_then(|text| code::read_invite(&text).ok());
    let Some(invite) = invite else { return notes.say(&format!("no invite: {}", copy.over().unwrap_or_default())) };
    let reply = match block_on(approved.invite(&invite, &mut pressed)) {
        Ok(reply) => reply,
        Err(why) => return notes.say(&format!("no reply: {}", why.words())),
    };
    drop(kept);
    notes.say(&format!("the host's network {}, with {}", router(invite.router), kinds(&invite.at)));
    notes.say(&format!("the friend's network {}, with {}", router(reply.router), kinds(&reply.at)));
    notes.say(&format!("the reply came {:.0} ms after Let in", let_in.elapsed().as_secs_f64() * 1000.0));
    copy.paste(&code::write_reply(&reply, &invite.secret));
    let began = Instant::now();
    copy.press("let-in");

    let mut next = lines.into_iter().peekable();
    let mut told = String::new();
    while began.elapsed() < Duration::from_secs(seconds) {
        while let Some((_, line)) = next.next_if(|(at, _)| began.elapsed() >= Duration::from_secs(*at)) {
            copy.tell(json!({ "line": line }));
            notes.put("line", &json!([now_ms(), line]));
        }
        std::thread::sleep(Duration::from_millis(250));
        let seen = copy.seen();
        notes.put("host", &seen);
        for event in seen["events"].as_array().unwrap() {
            println!("  {:>8.0} ms     {}", event[0].as_f64().unwrap() - seen["side"]["letIn"].as_f64().unwrap_or(0.0), event[1].as_str().unwrap());
        }
        let text = copy.text();
        // The count in "Waiting for" changes every second.
        if text != told && !text.starts_with("Waiting") {
            notes.say(&format!("{:.1} s: the host reads: {text}", began.elapsed().as_secs_f64()));
            told = text;
        }
        if copy.over().is_some() {
            break;
        }
    }
    notes.say(&format!("the host's side ended after {:.0} s", began.elapsed().as_secs_f64()));
}

fn friend(notes: &mut Notes, seconds: u64) {
    let typed = std::env::var("OMOIO_TRY_CODE").expect("a code");
    let mut copy = Copy::start("Friend", Options { short: true, ..Options::default() });
    let server = meeting::server().expect("there is a server");
    let (_press, mut pressed) = tokio::sync::mpsc::channel(4);
    let began = Instant::now();
    let right = move || println!("the code was right {:.0} ms after it was given", began.elapsed().as_secs_f64() * 1000.0);
    let let_in = match block_on(meeting::join(server, typed.trim(), &Name::clean("Friend"), &mut pressed, right)) {
        Ok(let_in) => let_in,
        Err(why) => return notes.say(&format!("the code ended: {}", why.words())),
    };
    notes.say(&format!("let in {:.0} ms after the code was given", began.elapsed().as_secs_f64() * 1000.0));
    copy.paste(&code::write_invite(&let_in.invite));
    let began = Instant::now();
    copy.press("reply");
    let secret = let_in.invite.secret;
    let reply = code_of(&copy, "waiting").and_then(|text| code::read_reply(&text, &secret).ok());
    let Some(reply) = reply else { return notes.say(&format!("{:.1} s: the friend reads: {}", began.elapsed().as_secs_f64(), copy.over().unwrap_or_default())) };
    if let Err(why) = let_in.reply(&reply) {
        return notes.say(&format!("the reply didn't go: {}", why.words()));
    }
    let began = Instant::now();
    while copy.step() != "watching" {
        if copy.over().is_some() || began.elapsed() > MEETS_IN {
            return notes.say(&format!("{:.1} s after the reply, the friend reads: {}", began.elapsed().as_secs_f64(), copy.text()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    notes.say(&format!("{:.0} ms after the reply, the friend plays", began.elapsed().as_secs_f64() * 1000.0));
    copy.tell(json!({ "watch": true }));
    let (mut told, mut looked) = (copy.text(), Instant::now());
    while began.elapsed() < Duration::from_secs(seconds) {
        if let Ok(said) = copy.said.recv_timeout(Duration::from_millis(100)) {
            if let Some(measured) = said.get("measured") {
                println!("{}", line(measured));
                notes.put("friend", measured);
            }
        }
        if looked.elapsed() > Duration::from_secs(10) {
            looked = Instant::now();
            notes.put("busy", &json!(busy()));
        }
        let text = copy.text();
        if text != told && !text.starts_with("Waiting") {
            notes.say(&format!("{:.1} s: the friend reads: {text}", began.elapsed().as_secs_f64()));
            told = text;
        }
        if copy.over().is_some() {
            break;
        }
    }
    for event in copy.seen()["events"].as_array().unwrap() {
        notes.put("event", event);
    }
    notes.say(&format!("the friend's side ended after {:.0} s", began.elapsed().as_secs_f64()));
}

/// The code it shows at `step`, or nothing when it went back to the start.
fn code_of(copy: &Copy, step: &str) -> Option<String> {
    let until = Instant::now() + MEETS_IN;
    while Instant::now() < until {
        if copy.step() == step {
            return copy.shown.lock().unwrap()["code"].as_str().map(String::from);
        }
        // It is at the start before the press as well.
        if copy.over().is_some_and(|text| !text.starts_with("Two PCs")) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

/// How busy this PC is, in percent.
fn busy() -> f32 {
    static SYSTEM: Mutex<Option<sysinfo::System>> = Mutex::new(None);
    let mut system = SYSTEM.lock().unwrap();
    let system = system.get_or_insert_with(sysinfo::System::new);
    system.refresh_cpu_usage();
    system.global_cpu_usage()
}

/// Ten seconds of the friend's, in one line.
fn line(measured: &Value) -> String {
    let one = |name: &str| measured[name].as_f64().unwrap_or(0.0);
    let (pictures, pongs) = (numbers(&measured["pictures"]), numbers(&measured["pongs"]));
    let seconds = (one("to") - one("from")) / 1000.0;
    format!("{:.1} s: {:.1} pictures shown a second, {:.1} came, {:.1} decoded in {:.1} ms, drawn to shown {} ms, there and back {} ms, {} beeps, {:.1} Mbit/s, {:.0} lines",
        seconds, pictures.len() as f64 / seconds, one("received") / seconds, one("decoded") / seconds, one("decodeMs") / one("decoded").max(1.0),
        middle(column(&pictures, 1)), middle(column(&pongs, 0)), measured["beeps"].as_array().map_or(0, Vec::len), one("bytes") * 8.0 / seconds / 1e6, one("height"))
}

fn read(file: &str) -> Vec<Value> {
    BufReader::new(File::open(file).unwrap()).lines().map_while(Result::ok).filter_map(|line| serde_json::from_str(&line).ok()).collect()
}

/// Every row of `name` in those of `list` that are a `what`.
fn rows(list: &[Value], what: &str, name: &str) -> Rows {
    list.iter().filter_map(|one| one.get(what)).flat_map(|one| numbers(&one[name])).collect()
}

fn report(host: &str, friend: &str) {
    let (host, friend) = (read(host), read(friend));
    for said in friend.iter().chain(&host).filter_map(|one| one["said"][1].as_str()) {
        println!("{said}");
    }
    let sum = |name: &str| friend.iter().filter_map(|one| one["friend"][name].as_f64()).sum::<f64>();
    let watched = (sum("to") - sum("from")) / 1000.0;
    let [pictures, beeps, pongs, sent, presses, backs] = ["pictures", "beeps", "pongs", "pads", "presses", "backs"].map(|name| rows(&friend, "friend", name));
    let (pads, rates) = (rows(&host, "host", "pads"), rows(&host, "host", "rates"));
    let gaps: Vec<_> = pictures.windows(2).map(|two| (two[1][0], two[1][0] - two[0][0])).collect();
    let came: std::collections::HashMap<u64, f64> = pads.iter().map(|pad| (pad[0] as u64, pad[1])).collect();
    let trips: Vec<_> = sent.iter().filter_map(|pad| Some(came.get(&(pad[0] as u64))? - pad[1])).collect();
    let beat = |beeps: &Rows| -> Vec<f64> { column(beeps, 0).iter().map(|at| (at + 500.0).rem_euclid(1000.0) - 500.0).collect() };
    let half = |mut all: Vec<f64>| { all.sort_by(f64::total_cmp); all.get(all.len() / 2).copied().unwrap_or(f64::NAN) };

    println!("\nwatched for      {watched:.0} s\n                 median / 95 / 99 / most");
    println!("there and back   {} ms, {} asked", middle(column(&pongs, 0)), pongs.len());
    println!("drawn to shown   {} ms", middle(column(&pictures, 1)));
    println!("shown            {:.1} a second; {:.1} came, {:.1} decoded, {:.0} dropped by the page, {:.0} freezes", pictures.len() as f64 / watched, sum("received") / watched, sum("decoded") / watched, sum("dropped"), sum("freezes"));
    println!("between two      {} ms, {} gaps over 100 ms, {} over 300", middle(gaps.iter().map(|gap| gap.1).collect()), gaps.iter().filter(|gap| gap.1 > 100.0).count(), gaps.iter().filter(|gap| gap.1 > 300.0).count());
    println!("decoding         {:.1} ms each, held {:.1} ms", sum("decodeMs") / sum("decoded"), sum("held") / sum("emitted"));
    println!("sound            {} ms after its beat, {} beeps, {:.3}% made up, held {:.0} ms, {:.0} ms behind the picture", middle(beat(&beeps)), beeps.len(), 100.0 * sum("soundMadeUp") / sum("soundSamples"), sum("soundHeld") / sum("soundEmitted"), half(beat(&beeps)) - half(column(&pictures, 1)));
    println!("pad to the host  {} ms, {:.2}% of {} came", middle(trips.clone()), 100.0 * trips.len() as f64 / sent.len().max(1) as f64, sent.len());
    println!("press to picture {} ms, {} presses", middle(column(&presses, 0)), presses.len());
    println!("figure and back  {} ms, {} of {:.0} whole, {:.0} changed", middle(column(&backs, 0)), backs.len(), sum("figuresSent"), sum("spoiled"));
    println!("the line         {:.3}% never came and was mended, {:.3}% was lost for good", 100.0 * mean(&column(&rates, 6)), 100.0 * mean(&column(&rates, 5)));
    println!("the page         {:.0} asked again, {:.0} whole pictures asked for, {:.0} came", sum("nacks"), sum("asked"), sum("keys"));
    println!("received         {:.1} Mbit/s, the friend's PC {:.0}% busy", sum("bytes") * 8.0 / watched / 1e6, mean(&friend.iter().filter_map(|one| one["busy"].as_f64()).collect::<Vec<_>>()));

    let from = friend.iter().find_map(|one| one["friend"]["from"].as_f64()).unwrap_or(0.0);
    println!("\nminute  back  shown/s  drawn to shown (95)  gaps>100/300  sound  pad (95)  mended  lost  kbit/s  lines");
    for minute in 0..(watched / 60.0).ceil() as u32 {
        let within = |row: &&Vec<f64>, at: usize| ((row[at] - from) / 60_000.0).floor() == f64::from(minute);
        let of = |rows: &Rows, at: usize| -> Rows { rows.iter().filter(|row| within(row, at)).cloned().collect() };
        let (pictures, pongs_until, beeps, rates) = (of(&pictures, 0), 60 * minute as usize..60 * (minute as usize + 1), of(&beeps, 0), of(&rates, 0));
        let mut late = column(&pictures, 1);
        late.sort_by(f64::total_cmp);
        let mut trips: Vec<_> = of(&sent, 1).iter().filter_map(|pad| Some(came.get(&(pad[0] as u64))? - pad[1])).collect();
        trips.sort_by(f64::total_cmp);
        let at = |all: &[f64], part: usize| all.get(all.len() * part / 100).copied().unwrap_or(f64::NAN);
        let gaps = |over: f64| gaps.iter().filter(|gap| ((gap.0 - from) / 60_000.0).floor() == f64::from(minute) && gap.1 > over).count();
        let pongs: Vec<_> = pongs.iter().enumerate().filter(|(at, _)| pongs_until.contains(at)).map(|(_, one)| one[0]).collect();
        println!("{minute:>6} {:>5.1} {:>8.1} {:>8.1} ({:.0}) {:>12} / {} {:>8.0} {:>6.1} ({:.0}) {:>6.2}% {:.2}% {:>7.0} {:>5.0}", half(pongs), pictures.len() as f64 / 60.0, at(&late, 50), at(&late, 95), gaps(100.0), gaps(300.0), half(beat(&beeps)), at(&trips, 50), at(&trips, 95), 100.0 * mean(&column(&rates, 6)), 100.0 * mean(&column(&rates, 5)), mean(&column(&rates, 1)), mean(&column(&rates, 4)));
    }

    let lines: Vec<_> = host.iter().filter_map(|one| Some((one["line"][0].as_f64()?, one["line"][1].as_str()?.to_string()))).collect();
    for two in lines.windows(2).filter(|two| two[0].1 == "cut") {
        let (cut, back) = (two[0].0, two[1].0);
        let after = |rows: &Rows, at: usize| rows.iter().map(|row| row[at]).filter(|at| *at > back).fold(f64::INFINITY, f64::min) - back;
        // One from before the cut may still be shown first.
        let new = pictures.iter().find(|one| one[0] > back && one[0] - one[1] > back).map_or(f64::NAN, |one| one[0] - back);
        println!("\ncut for {:.1} s: after the return a new picture in {new:.0} ms, sound in {:.0}, the pad in {:.0}", (back - cut) / 1000.0, after(&beeps, 0), after(&pads, 1));
        println!("  the last pad came {:.0} ms after the cut", pads.iter().map(|pad| pad[1]).filter(|at| *at < back).fold(f64::NEG_INFINITY, f64::max) - cut);
        for event in host.iter().filter_map(|one| one["host"]["events"].as_array()).flatten() {
            let at = event[0].as_f64().unwrap();
            if (cut..back + 10_000.0).contains(&at) {
                println!("  {:>7.0} ms after the cut: {}", at - cut, event[1].as_str().unwrap());
            }
        }
    }
}
