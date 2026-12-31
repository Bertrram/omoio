//! Starts two or three copies of the program on this PC, presses their
//! buttons, passes the codes from one to the other as two people would, and
//! prints what came of it. They talk over this PC's own network card, with
//! the line laid over the host's end.

use super::*;
use scene::PATCHES;

/// One copy of the program and what it has said.
pub struct Copy {
    child: Child,
    /// Its input. It leaves as a player would when this ends.
    to: Option<ChildStdin>,
    pub said: Receiver<Value>,
    /// What its window shows now.
    pub shown: Arc<Mutex<Value>>,
    name: &'static str,
}

impl Copy {
    pub fn start(name: &'static str, options: Options) -> Copy {
        let options = Options { driven: true, name: name.into(), ..options };
        let this = std::env::current_exe().unwrap();
        let mut child = Command::new(this).args(["driven", &serde_json::to_string(&options).unwrap()]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (tell, said) = channel();
        let out = child.stdout.take().unwrap();
        let shown = Arc::new(Mutex::new(Value::Null));
        let now = shown.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let Ok(said) = serde_json::from_str::<Value>(&line) else { continue };
                if let Some(line) = said["log"].as_str() {
                    println!("  {name}'s page: {line}");
                }
                if !said["shown"].is_null() {
                    *now.lock().unwrap() = said["shown"].clone();
                }
                if tell.send(said).is_err() {
                    break;
                }
            }
        });
        let copy = Copy { to: child.stdin.take(), child, said, shown, name };
        copy.wait("idle");
        copy
    }

    pub fn tell(&mut self, what: Value) {
        writeln!(self.to.as_mut().unwrap(), "{what}").unwrap();
    }

    pub fn press(&mut self, what: &str) {
        self.tell(json!({ "press": what }));
    }

    /// The next thing it says that `takes` takes, or nothing in that time.
    pub fn next<T>(&self, within: Duration, takes: impl Fn(&Value) -> Option<T>) -> Option<T> {
        let until = Instant::now() + within;
        loop {
            let said = self.said.recv_timeout(until.saturating_duration_since(Instant::now())).ok()?;
            if let Some(taken) = takes(&said) {
                return Some(taken);
            }
        }
    }

    /// Waits until it shows a step, and gives what it shows.
    fn wait(&self, step: &str) -> Value {
        self.next(Duration::from_secs(60), |said| (said["shown"]["step"] == step).then(|| said["shown"].clone())).unwrap_or_else(|| panic!("{} never came to {step}", self.name))
    }

    /// Waits until it shows words with `part` in them, and gives them.
    fn words(&self, within: u64, part: &str) -> Option<String> {
        self.next(Duration::from_secs(within), |said| said["shown"]["text"].as_str().filter(|text| text.contains(part)).map(String::from))
    }

    pub fn step(&self) -> String {
        self.shown.lock().unwrap()["step"].as_str().unwrap_or_default().to_string()
    }

    pub fn text(&self) -> String {
        self.shown.lock().unwrap()["text"].as_str().unwrap_or_default().to_string()
    }

    /// What it shows, once that is a step for someone it goes on for no more.
    pub fn over(&self) -> Option<String> {
        let shown = self.shown.lock().unwrap();
        (shown["step"] == "idle").then(|| shown["text"].as_str().unwrap_or_default().to_string())
    }

    /// Pastes a text and gives the words it answers with.
    pub fn paste(&mut self, text: &str) -> String {
        while self.said.try_recv().is_ok() {}
        self.tell(json!({ "paste": text }));
        self.words(10, "").unwrap_or_else(|| "nothing".into())
    }

    pub fn seen(&mut self) -> Value {
        self.tell(json!({ "seen": true }));
        self.next(Duration::from_secs(10), |said| said.get("seen").cloned()).expect("it answers")
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.to = None;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn run(args: &[&str]) {
    let number = |at: usize, or: u64| args.get(at).map_or(or, |text| text.parse().unwrap());
    match args {
        ["pair", line, rest @ ..] => pair(line, number(2, 30), rest.contains(&"soft"), rest.contains(&"weak")),
        ["cut", ..] => cut(number(1, 20)),
        ["wrong", who] => wrong(who),
        ["codes"] => codes(),
        ["far", rest @ ..] => far::run(rest),
        ["cost", ..] => cost(number(1, 30), args.contains(&"soft")),
        _ => println!("pair, cut, wrong, codes, cost, far, or nothing"),
    }
}

/// The host invites and the friend answers, up to where the host may let the
/// friend in.
fn asked(host: &mut Copy, friend: &mut Copy) {
    host.press("home");
    let invite = host.wait("invited")["code"].as_str().unwrap().to_string();
    friend.tell(json!({ "paste": format!("Come and play!\n{invite}\nHurry") }));
    println!("Mia reads        {}", friend.wait("read")["text"].as_str().unwrap());
    friend.press("reply");
    let reply = friend.wait("waiting")["code"].as_str().unwrap().to_string();
    println!("the codes        {} and {} characters", invite.len(), reply.len());
    host.tell(json!({ "paste": reply }));
    println!("Bertram reads    {}", host.wait("asked")["text"].as_str().unwrap());
}

/// Two copies with a picture between them.
fn joined(options: impl Fn() -> Options) -> (Copy, Copy) {
    let (mut host, mut friend) = (Copy::start("Bertram", options()), Copy::start("Mia", Options { weak: options().weak, ..Options::default() }));
    asked(&mut host, &mut friend);
    std::thread::sleep(Duration::from_secs(2));
    let before = friend.seen()["side"]["first"].as_f64().unwrap();
    println!("before Let in    {}", if before == 0.0 { "nothing came to Mia" } else { "SOMETHING CAME TO MIA" });
    let began = now_ms();
    host.press("let-in");
    friend.wait("watching");
    println!("connected        {:.0} ms after Let in was pressed", now_ms() - began);
    (host, friend)
}

fn pair(name: &str, seconds: u64, soft: bool, weak: bool) {
    let narrows = name == "narrow";
    let line: String = if narrows { "wide".into() } else { name.into() };
    let (mut host, mut friend) = joined(|| Options { line: line.clone(), soft, weak, ..Options::default() });
    // The page settles, and the rate climbs as far as it does.
    std::thread::sleep(Duration::from_secs(if narrows { 45 } else { 6 }));
    host.seen();
    let load = Load::start();
    friend.tell(json!({ "measure": seconds }));
    let mut fell = None;
    if narrows {
        std::thread::sleep(Duration::from_secs(10));
        host.tell(json!({ "line": "narrow" }));
        fell = Some(now_ms());
    }
    let measured = friend.next(Duration::from_secs(seconds + 60), |said| said.get("measured").cloned()).expect("the page measured");
    println!("PC load          {}", load.end());
    let seen = host.seen();
    report(&measured, &seen, seconds as f64);
    if let Some(fell) = fell {
        after(&measured, &numbers(&seen["rates"]), fell);
    }
}

pub type Rows = Vec<Vec<f64>>;

pub fn numbers(list: &Value) -> Rows {
    list.as_array().into_iter().flatten().map(|row| match row {
        Value::Array(row) => row.iter().map(|one| one.as_f64().unwrap_or(f64::NAN)).collect(),
        one => vec![one.as_f64().unwrap_or(f64::NAN)],
    }).collect()
}

pub fn column(rows: &Rows, at: usize) -> Vec<f64> {
    rows.iter().map(|row| row[at]).collect()
}

/// The median, 95 and 99 of 100, and the most.
pub fn middle(mut all: Vec<f64>) -> String {
    all.sort_by(f64::total_cmp);
    match all.len() {
        0 => "nothing".into(),
        n => format!("{:.1} / {:.1} / {:.1} / {:.1}", all[n / 2], all[n * 95 / 100], all[n * 99 / 100], all[n - 1]),
    }
}

pub fn mean(all: &[f64]) -> f64 {
    all.iter().sum::<f64>() / all.len().max(1) as f64
}

pub fn report(measured: &Value, seen: &Value, seconds: f64) {
    let one = |name: &str| measured[name].as_f64().unwrap_or(f64::NAN);
    let (pictures, each) = (numbers(&measured["pictures"]), numbers(&measured["each"]));
    let (shown, late) = (column(&pictures, 0), column(&pictures, 1));
    let gaps: Vec<_> = shown.windows(2).map(|two| two[1] - two[0]).collect();
    println!("                 median / 95 / 99 / most");
    println!("drawn to shown   {} ms", middle(late.clone()));
    // The page can say when it drew a picture and when it expects the screen
    // to have it. Neither counts what the screen itself takes.
    println!("drawn to screen  {} ms", middle(column(&pictures, 3)));
    println!("shown            {:.1} a second, {} ms between two, {} gaps over 100 ms, {} over 300", late.len() as f64 / seconds, middle(gaps.clone()), gaps.iter().filter(|gap| **gap > 100.0).count(), gaps.iter().filter(|gap| **gap > 300.0).count());

    // The nearest start of a second is the one the beep belongs to.
    let beeps: Vec<_> = column(&numbers(&measured["beeps"]), 0).iter().map(|at| (at + 500.0).rem_euclid(1000.0) - 500.0).collect();
    let mut sorted = (beeps.clone(), late.clone());
    sorted.0.sort_by(f64::total_cmp);
    sorted.1.sort_by(f64::total_cmp);
    println!("sound            {} ms after its beat, {} of {seconds} beeps, {:.2}% made up, held {:.0} ms", middle(beeps.clone()), beeps.len(), one("soundMadeUp"), one("soundHeld"));
    if let (Some(sound), Some(picture)) = (sorted.0.get(beeps.len() / 2), sorted.1.get(late.len() / 2)) {
        println!("sound to picture {:.0} ms behind it", sound - picture);
    }

    let pads = numbers(&measured["pads"]);
    let came: std::collections::HashMap<u64, f64> = numbers(&seen["pads"]).iter().map(|pad| (pad[0] as u64, pad[1])).collect();
    let trips: Vec<_> = pads.iter().filter_map(|pad| Some(came.get(&(pad[0] as u64))? - pad[1])).collect();
    println!("pad to the host  {} ms, {:.1}% of {} came, {:.0} a second", middle(trips.clone()), 100.0 * trips.len() as f64 / pads.len().max(1) as f64, pads.len(), trips.len() as f64 / seconds);
    println!("press to picture {} ms, {} presses", middle(column(&numbers(&measured["presses"]), 0)), measured["presses"].as_array().map_or(0, Vec::len));
    println!("figure and back  {} ms, {} of {} whole, {} changed", middle(column(&numbers(&measured["backs"]), 0)), measured["backs"].as_array().map_or(0, Vec::len), measured["figuresSent"], measured["spoiled"]);
    println!("ping             {} ms, and the clocks told apart {:.1} ms wrong by it", middle(column(&numbers(&measured["pongs"]), 0)), one("clockOff"));
    println!("received         {:.1} Mbit/s, grain left {:.0}%", mean(&column(&each, 3)) / 1000.0, mean(&column(&each, 1)));
    println!("the page         decodes in {:.2} ms, holds {:.1} ms, dropped {}, froze {}, asked for {} whole and got {}, asked again {} times, clock to {:.2} ms",
        one("decodeMs"), one("held"), one("dropped"), one("freezes"), one("asked"), one("keys"), one("nacks"), one("clockTrip") / 2.0);
    let encoded = column(&numbers(&seen["side"]["encoded"]), 0);
    println!("captured to encoded {} ms", middle(encoded));
    if let Some(last) = numbers(&seen["rates"]).last() {
        println!("sent at the end  {} kbit/s in all, {} of it picture, a repair to each {}, {} lines", last[1], last[2], last[3], last[4]);
    }
    let off = PATCHES.iter().enumerate().flat_map(|(at, colour)| {
        let seen = &measured["colours"][at];
        (0..3).map(move |part| (seen[part].as_i64().unwrap_or(-255) - i64::from(colour[part])).abs())
    });
    println!("colours          off by {} of 255 at most", off.max().unwrap_or(0));
}

/// How the picture came through the line getting narrower.
fn after(measured: &Value, rates: &Rows, fell: f64) {
    let (pictures, each, beeps) = (numbers(&measured["pictures"]), numbers(&measured["each"]), numbers(&measured["beeps"]));
    // The first moment from which on no picture in the next two seconds is
    // late, since the PC's own load makes one late now and then.
    let late: Vec<_> = pictures.iter().filter(|one| one[0] > fell && one[1] > 100.0).map(|one| one[0] - fell).collect();
    let back = late.iter().find(|at| !late.iter().any(|other| *other > **at && *other < **at + 2_000.0)).copied().unwrap_or(0.0);
    println!("under 100 ms     {:.1} s after the line got narrower, {} late pictures after that", back / 1000.0, late.iter().filter(|at| **at > back).count());
    for (from, to) in [(-5.0, 0.0), (0.0, 1.0), (1.0, 2.0), (2.0, 5.0), (5.0, 10.0), (10.0, 20.0), (20.0, 30.0), (30.0, 40.0)] {
        let within = |row: &&Vec<f64>| (from..to).contains(&((row[0] - fell) / 1000.0));
        let some: Vec<_> = pictures.iter().filter(within).collect();
        if some.is_empty() {
            continue;
        }
        let small = some.iter().filter(|one| one[2] < 720.0).count();
        let grain: Vec<_> = each.iter().filter(within).map(|one| one[1]).collect();
        let sent: Vec<_> = rates.iter().filter(within).map(|one| one[1]).collect();
        let mut sound: Vec<_> = beeps.iter().filter(within).map(|one| (one[0] + 500.0).rem_euclid(1000.0) - 500.0).collect();
        sound.sort_by(f64::total_cmp);
        println!("  {from:>3} to {to:>2} s  {:>5.1} a second, {} ms, {:.0}% in 540p, {:.0}% of the grain, {:.0} kbit/s, sound {:.0} ms",
            some.len() as f64 / (to - from), middle(some.iter().map(|one| one[1]).collect()), 100.0 * small as f64 / some.len() as f64, mean(&grain), mean(&sent),
            sound.get(sound.len() / 2).copied().unwrap_or(f64::NAN));
    }
}

/// The line gone for `seconds`, with a button held all the while.
fn cut(seconds: u64) {
    if seconds > WAITS.as_secs() {
        return gone(seconds);
    }
    let (mut host, mut friend) = joined(|| Options { line: "far".into(), beeps_often: true, ..Options::default() });
    std::thread::sleep(Duration::from_secs(5));
    let load = Load::start();
    friend.tell(json!({ "hold": true }));
    friend.tell(json!({ "measure": seconds + 16 }));
    std::thread::sleep(Duration::from_secs(6));
    host.seen();
    host.tell(json!({ "line": "cut" }));
    let cut = now_ms();
    std::thread::sleep(Duration::from_secs(seconds));
    host.tell(json!({ "line": "far" }));
    let back = now_ms();
    let measured = friend.next(Duration::from_secs(90), |said| said.get("measured").cloned()).expect("the page measured");
    println!("PC load          {}", load.end());
    let pictures = numbers(&measured["pictures"]);
    let last = pictures.iter().rfind(|one| one[0] < back).map_or(f64::NAN, |one| one[0] - cut);
    println!("the last picture {last:.0} ms after the cut");
    // One from before the cut may still be shown first.
    match pictures.iter().find(|one| one[0] > back && one[0] - one[1] > back) {
        Some(first) => println!("the first new    {:.0} ms after the return, {:.0} ms old", first[0] - back, first[1]),
        None => println!("the first new    NEVER"),
    }
    let calm: Vec<_> = pictures.iter().filter(|one| one[0] > back + 3_000.0).map(|one| one[1]).collect();
    println!("from 3 s on      {} ms, {:.1} a second", middle(calm.clone()), calm.len() as f64 / ((pictures.last().map_or(back, |one| one[0]) - back) / 1000.0 - 3.0));
    let beeps = column(&numbers(&measured["beeps"]), 0);
    let after: Vec<_> = beeps.iter().copied().filter(|at| *at > back).collect();
    // A beep comes every 100 ms, so the sound itself is back up to that much
    // earlier.
    println!("the sound        {} ms after the return", after.first().map_or("NEVER".into(), |at| format!("{:.0}", at - back)));
    for two in after.windows(2).filter(|two| two[1] - two[0] > 150.0) {
        println!("  and nothing    from {:.0} to {:.0} ms", two[0] - back, two[1] - back);
    }
    let seen = host.seen();
    let pads = column(&numbers(&seen["pads"]), 1);
    let after: Vec<_> = pads.iter().copied().filter(|at| *at > back).collect();
    println!("the pad          {} ms after the return", after.first().map_or("NEVER".into(), |at| format!("{:.0}", at - back)));
    for two in after.windows(2).filter(|two| two[1] - two[0] > 100.0) {
        println!("  and nothing    from {:.0} to {:.0} ms", two[0] - back, two[1] - back);
    }
    let most = after.iter().map(|from| after.iter().filter(|at| (*from..*from + 100.0).contains(*at)).count()).max();
    println!("  at most        {} in a tenth of a second", most.unwrap_or(0));
    for (who, seen) in [("Bertram", seen), ("Mia", friend.seen())] {
        for event in seen["events"].as_array().unwrap() {
            let at = event[0].as_f64().unwrap();
            if at > cut - 1.0 {
                println!("  {who:<8} {:>7.0} ms after the {}  {}", at - if at > back { back } else { cut }, if at > back { "return" } else { "cut   " }, event[1].as_str().unwrap());
            }
        }
    }
}

/// The line gone for longer than anyone waits.
fn gone(seconds: u64) {
    let (mut host, friend) = joined(|| Options { line: "far".into(), ..Options::default() });
    std::thread::sleep(Duration::from_secs(3));
    host.tell(json!({ "line": "cut" }));
    let cut = Instant::now();
    let mut told = [None, None];
    while cut.elapsed() < Duration::from_secs(seconds) {
        for (copy, told) in [&host, &friend].into_iter().zip(&mut told) {
            if let (None, Some(words)) = (&told, copy.over()) {
                println!("{:<16} {:.1} s after the cut: {words}", copy.name, cut.elapsed().as_secs_f64());
                *told = Some(());
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("both were told   {}", told.iter().all(Option::is_some));
}

/// One of them has every code right and another certificate than it says.
fn wrong(who: &str) {
    let wrong = |this: &str| Options { wrong: who == this, ..Options::default() };
    let (mut host, mut friend) = (Copy::start("Bertram", wrong("host")), Copy::start("Mia", wrong("friend")));
    asked(&mut host, &mut friend);
    host.press("let-in");
    let began = Instant::now();
    let (mut pictures, mut inputs, mut connected) = (false, 0, 0);
    while began.elapsed() < Duration::from_secs(40) && (host.over().is_none() || friend.over().is_none()) {
        let seen = host.seen();
        inputs += seen["pads"].as_array().unwrap().len();
        connected += seen["side"]["connected"].as_u64().unwrap_or(0);
        pictures |= friend.shown.lock().unwrap()["step"] == "watching";
        for event in seen["events"].as_array().unwrap() {
            println!("  Bertram  {}", event[1].as_str().unwrap());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    println!("after            {:.1} s", began.elapsed().as_secs_f64());
    println!("connected        {connected} times, {inputs} pads came in, a picture came: {pictures}");
    println!("Bertram reads    {}", host.over().unwrap_or("NOTHING".into()));
    println!("Mia reads        {}", friend.over().unwrap_or("NOTHING".into()));
}

/// `code` with the character at `at` another one that may stand there.
fn altered(code: &str, at: usize) -> String {
    let mut bytes = code.as_bytes().to_vec();
    bytes[at] = if bytes[at] == b'A' { b'B' } else { b'A' };
    String::from_utf8(bytes).unwrap()
}

/// What is said of codes that shouldn't work.
fn codes() {
    let mut host = Copy::start("Bertram", Options::default());
    let mut friend = Copy::start("Mia", Options::default());
    let mut other = Copy::start("Leo", Options::default());

    host.press("home");
    let invite = host.wait("invited")["code"].as_str().unwrap().to_string();
    let mut refused = 0;
    let places: Vec<usize> = (7..invite.len()).step_by(11).collect();
    let mut words = String::new();
    for at in &places {
        words = friend.paste(&altered(&invite, *at));
        refused += usize::from(!words.contains("invites you"));
    }
    println!("invite, altered  {refused} of {} refused: {words}", places.len());
    println!("invite, cut off  {}", friend.paste(&invite[..invite.len() - 9]));
    println!("no code          {}", friend.paste("see you at eight"));

    let mut replies = Vec::new();
    for copy in [&mut friend, &mut other] {
        let words = copy.paste(&invite);
        println!("{:<16} {words}", copy.name);
        copy.press("reply");
        replies.push(copy.wait("waiting")["code"].as_str().unwrap().to_string());
    }
    let places: Vec<usize> = (7..replies[0].len()).step_by(11).collect();
    let refused = places.iter().filter(|at| {
        words = host.paste(&altered(&replies[0], **at));
        !words.contains("wants to join")
    }).count();
    println!("reply, altered   {refused} of {} refused: {words}", places.len());
    println!("its own invite   {}", host.paste(&invite));
    println!("Mia's reply      {}", host.paste(&replies[0]));
    host.press("let-in");
    friend.wait("watching");
    println!("Mia              is in");

    println!("Leo's reply now  {}", host.paste(&replies[1]));
    std::thread::sleep(Duration::from_secs(5));
    let seen = other.seen();
    println!("to Leo came      {}", if seen["side"]["first"] == json!(0.0) { "nothing at all" } else { "SOMETHING" });
    println!("Leo sees         {}", if other.next(Duration::from_millis(100), |said| (said["shown"]["step"] == "watching").then_some(())).is_some() { "THE PICTURE" } else { "no picture" });
    friend.tell(json!({ "measure": 5 }));
    let measured = friend.next(Duration::from_secs(30), |said| said.get("measured").cloned()).expect("the page measured");
    println!("Mia meanwhile    {:.1} pictures a second", measured["pictures"].as_array().unwrap().len() as f64 / 5.0);

    host.press("back");
    println!("Mia, removed     {}", friend.words(10, "ended").unwrap_or_else(|| "NOTHING".into()));
    host.wait("idle");
    println!("her reply again  {}", host.paste(&replies[0]));
    host.press("elsewhere");
    let another = host.wait("invited")["code"].as_str().unwrap().to_string();
    println!("and to another   {}", host.paste(&replies[0]));
    println!("each invite new  {}", another != invite);
    drop((host, friend, other));

    let (mut host, mut friend) = (Copy::start("Bertram", Options { lasts: Some(4), ..Options::default() }), Copy::start("Mia", Options::default()));
    host.press("home");
    let invite = host.wait("invited")["code"].as_str().unwrap().to_string();
    friend.paste(&invite);
    friend.press("reply");
    let reply = friend.wait("waiting")["code"].as_str().unwrap().to_string();
    std::thread::sleep(Duration::from_secs(5));
    println!("too late         {}", host.paste(&reply));
}

/// Counts what it is sent and drops it.
#[derive(Default)]
struct Nowhere {
    pictures: std::sync::atomic::AtomicUsize,
    bytes: std::sync::atomic::AtomicUsize,
}

impl Out for Nowhere {
    fn video(&self, frame: Encoded) {
        self.pictures.fetch_add(1, Relaxed);
        self.bytes.fetch_add(frame.bytes.len(), Relaxed);
    }

    fn sound(&self, _opus: &[u8], _at_us: u64) {}
}

fn cost(seconds: u64, soft: bool) {
    let game = Game::start(0.01, 1_000_000, false);
    let setting = Arc::new(Mutex::new(Setting { video_kbps: 10_000, k: 10, height: 720, fps: 60 }));
    let out = Arc::new(Nowhere::default());
    let picture = picture_by(encoders(soft), game.window, game.child.id(), setting, out.clone());
    let sound = sound(game.child.id(), out.clone(), || ());
    for why in [picture.as_ref().err(), sound.as_ref().err()].into_iter().flatten() {
        println!("{}", why.says());
    }
    std::thread::sleep(Duration::from_secs(2));
    let (load, began, used, pictures) = (Load::start(), Instant::now(), used(), out.pictures.load(Relaxed));
    out.bytes.store(0, Relaxed);
    std::thread::sleep(Duration::from_secs(seconds));
    let took = began.elapsed().as_secs_f64();
    println!("PC load          {}", load.end());
    println!("picture and sound {:.1}% of one core, {:.1} pictures a second, {:.1} Mbit/s", 100.0 * (self::used() - used) / took, (out.pictures.load(Relaxed) - pictures) as f64 / took, out.bytes.load(Relaxed) as f64 * 8.0 / took / 1e6);
}

/// The seconds of processor time this process has used.
fn used() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user).unwrap() };
    let seconds = |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)) as f64 / 1e7;
    seconds(kernel) + seconds(user)
}

/// How busy the PC was, since other things run on it too.
struct Load(Arc<Mutex<Vec<f32>>>, #[allow(dead_code)] Running);

impl Load {
    fn start() -> Load {
        let all = Arc::new(Mutex::new(Vec::new()));
        let kept = all.clone();
        Load(all, Running::start(move |stop| {
            let mut system = sysinfo::System::new();
            system.refresh_cpu_usage();
            while !stop.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(500));
                system.refresh_cpu_usage();
                kept.lock().unwrap().push(system.global_cpu_usage());
            }
        }))
    }

    fn end(self) -> String {
        let all = self.0.lock().unwrap();
        format!("{:.0}% on average, {:.0}% at most", all.iter().sum::<f32>() / all.len().max(1) as f32, all.iter().copied().fold(0.0, f32::max))
    }
}
