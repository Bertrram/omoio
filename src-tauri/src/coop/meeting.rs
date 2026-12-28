//! Short codes: the requests both PCs send the server, the time each step
//! may take, and the new code a host gets when one is spoiled. What is said,
//! and the keys, are in core/coop/meet.rs.
//!
//! The server only carries closed messages from one PC to the other. It is
//! never trusted: whatever it answers, a code is used once, the invite is
//! written only once the player has let the friend in, and every wait ends.
//! Once the two are connected, it has no part in anything.
//!
//! Nothing here writes to the log. Codes, names and addresses pass through.

use crate::core::coop::code::{self, Invite, Name, Reply};
use crate::core::coop::meet::{self, Answer, End, Ended, Request};
use crate::core::coop::short::{NoRandom, Short};
use crate::core::coop::stopped::{FriendStopped, HostStopped, NotOn, Spoiled};
use futures_util::future::{select, Either};
use std::future::Future;
use std::pin::{pin, Pin};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tauri::async_runtime::spawn;
use tokio::sync::mpsc::Receiver;
use tokio::time::{sleep, timeout};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod standin;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests;

/// Where the server is. With none, Omoio offers long codes only.
const SERVER: Option<&str> = Some("https://omoio-meet.omoio.workers.dev/meet");

const CONTENT_TYPE: &str = "application/x-omoio-meet";

/// How many codes a host gets for one press before it has to press again.
/// Each is one guess for whoever is guessing.
const CODES: usize = 3;

/// How long each thing may take.
#[derive(Clone, Copy)]
struct Times {
    connect: Duration,
    /// Making a code or joining one, tries and all.
    start: Duration,
    /// How long the first try of that is alone, before one goes beside it.
    alone: Duration,
    /// A request the server holds until it has something, which it does for
    /// 25 seconds.
    held: Duration,
    /// How long to wait before each new try of a request that was lost.
    again: [Duration; 3],
    /// No new try is begun later than this after the first loss.
    again_in_all: Duration,
    /// "Nothing yet" sooner than this waits before asking again, so a server
    /// that never holds a request can't have this PC ask without a rest.
    rest: Duration,
    /// The friend, for the host's PC to answer.
    answered: Duration,
    /// The host, for the friend's PC to prove it has the code.
    proved: Duration,
    /// The host, for the friend's reply to the invite.
    replied: Duration,
    reply: Duration,
    reply_in_all: Duration,
    end: Duration,
    end_when_closing: Duration,
    /// How long a code can be joined, and how long it has in all.
    join: Duration,
    all: Duration,
}

const TIMES: Times = Times {
    connect: Duration::from_secs(4),
    start: Duration::from_secs(6),
    alone: Duration::from_secs(2),
    held: Duration::from_secs(32),
    again: [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)],
    again_in_all: Duration::from_secs(15),
    rest: Duration::from_secs(1),
    answered: Duration::from_secs(15),
    proved: Duration::from_secs(20),
    replied: Duration::from_secs(30),
    reply: Duration::from_secs(5),
    reply_in_all: Duration::from_secs(15),
    end: Duration::from_secs(2),
    end_when_closing: Duration::from_secs(1),
    join: Duration::from_secs(8 * 60),
    all: Duration::from_secs(10 * 60),
};

/// What the player does while a code is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    LetIn,
    DontLetIn,
    Cancel,
    /// Omoio is closing, so whoever sent this waits for the code to end.
    Closing,
}

pub type Presses = Receiver<Press>;

/// What the host's screen is to show.
pub enum HostSays {
    /// A code, how long it can be joined, and why the one before it went.
    Code { code: String, until: Instant, after: Option<Spoiled> },
    /// Someone with the code wants to join.
    Asked(Name),
}

/// The server, when this build has one.
pub fn server() -> Option<&'static Server> {
    static ONE: OnceLock<Option<Server>> = OnceLock::new();
    ONE.get_or_init(|| Server::new(SERVER?, reqwest::Client::builder(), TIMES)).as_ref()
}

#[derive(Clone)]
pub struct Server {
    client: reqwest::Client,
    address: String,
    times: Times,
}

/// Why a request got no answer that goes on.
enum Fault {
    Ended(Ended),
    /// Nothing came back, after every try.
    Lost,
    /// Something came back that our server doesn't say.
    NotOurs,
    /// The step's time is up.
    Time,
}

impl Server {
    /// The server at `address`, reached with `builder`. For a server of one's
    /// own, as the one meet/test/local.mjs starts, which `builder` has to
    /// trust.
    pub fn at(address: &str, builder: reqwest::ClientBuilder) -> Option<Server> {
        Server::new(address, builder, TIMES)
    }

    fn new(address: &str, builder: reqwest::ClientBuilder, times: Times) -> Option<Server> {
        let client = builder
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(times.connect)
            .user_agent(concat!("Omoio/", env!("CARGO_PKG_VERSION")))
            .build()
            .ok()?;
        Some(Server { client, address: address.to_string(), times })
    }

    /// Sends `body` once.
    async fn once(&self, body: &[u8]) -> Result<Answer, Fault> {
        let request = self.client.post(&self.address).header("Content-Type", CONTENT_TYPE).body(body.to_vec());
        let mut response = request.send().await.map_err(|_| Fault::Lost)?;
        let ours = response.status() == reqwest::StatusCode::OK
            && response.headers().get("Content-Type").is_some_and(|kind| kind.as_bytes() == CONTENT_TYPE.as_bytes());
        // Refused before a byte of it is read, when it says how long it is.
        if !ours || response.content_length().is_some_and(|length| length > meet::LONGEST_ANSWER as u64) {
            return Err(Fault::NotOurs);
        }
        let mut bytes = Vec::with_capacity(meet::LONGEST_ANSWER + 1);
        while let Some(part) = response.chunk().await.map_err(|_| Fault::Lost)? {
            bytes.extend(part.iter().take(meet::LONGEST_ANSWER + 1 - bytes.len()));
            if bytes.len() > meet::LONGEST_ANSWER {
                return Err(Fault::NotOurs);
            }
        }
        match meet::read_answer(&bytes) {
            Some(Answer::Ended(why)) => Err(Fault::Ended(why)),
            Some(answer) => Ok(answer),
            None => Err(Fault::NotOurs),
        }
    }

    /// Sends `body`, and the same bytes again when the connection is lost,
    /// which the server takes as one request.
    async fn ask(&self, body: &[u8], each: Duration, until: Instant) -> Result<Answer, Fault> {
        let mut again = self.times.again.iter();
        let mut lost = None;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Fault::Time);
            }
            match timeout(left.min(each), self.once(body)).await {
                Err(_) if left <= each => return Err(Fault::Time),
                Ok(Err(Fault::Lost)) | Err(_) => {}
                Ok(answer) => return answer,
            }
            let since = *lost.get_or_insert_with(Instant::now);
            let Some(pause) = again.next().filter(|pause| since.elapsed() + **pause < self.times.again_in_all) else {
                return Err(Fault::Lost);
            };
            sleep((*pause).min(until.saturating_duration_since(Instant::now()))).await;
        }
    }
}

/// One code on one PC, from its first request. Dropping it before it is over
/// tells the server that this PC has left.
struct Ticket {
    server: Server,
    id: meet::Ticket,
    over: AtomicBool,
}

/// The player gave up, and the server has been told.
struct Gone;

impl Ticket {
    fn new(server: &Server) -> Result<Ticket, NoRandom> {
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|_| NoRandom)?;
        Ok(Ticket { server: server.clone(), id, over: AtomicBool::new(false) })
    }

    /// The first request, answered at once. A connection kept from the last
    /// code may have died without a sign, so when nothing comes the same bytes
    /// go once more on another one. The first goes on, as it may only be slow.
    async fn start(&self, request: Request<'_>) -> Result<Answer, Fault> {
        let Times { start, alone, .. } = self.server.times;
        let (body, until) = (request.write(&self.id), Instant::now() + start);
        let beside = async {
            sleep(alone).await;
            self.server.ask(&body, start, until).await
        };
        let (Either::Left((answer, _)) | Either::Right((answer, _))) =
            select(pin!(self.server.ask(&body, start, until)), pin!(beside)).await;
        self.heard(answer)
    }

    /// Sends `request` and goes on asking until the other side's message
    /// after the first `have` is there.
    async fn next(&self, request: Request<'_>, have: u8, until: Instant) -> Result<Answer, Fault> {
        let mut body = request.write(&self.id);
        loop {
            let asked = Instant::now();
            let answer = self.server.ask(&body, self.server.times.held, until).await;
            if !matches!(answer, Ok(Answer::Nothing)) {
                return self.heard(answer);
            }
            if asked.elapsed() < self.server.times.rest {
                sleep(self.server.times.rest).await;
            }
            body = Request::Wait(have).write(&self.id);
        }
    }

    fn heard(&self, answer: Result<Answer, Fault>) -> Result<Answer, Fault> {
        if let Err(Fault::Ended(_)) = answer {
            self.leave_to_server();
        }
        answer
    }

    /// The server needs no word from this PC to be done with the code.
    fn leave_to_server(&self) {
        self.over.store(true, Ordering::Relaxed);
    }

    /// Tells the server it is over, once, without waiting for it.
    fn end(&self, why: End) {
        if let Some(telling) = self.telling(why, self.server.times.end) {
            spawn(telling);
        }
    }

    fn telling(&self, why: End, within: Duration) -> Option<impl Future<Output = ()> + Send + 'static> {
        if self.over.swap(true, Ordering::Relaxed) {
            return None;
        }
        let (server, body) = (self.server.clone(), Request::End(why).write(&self.id));
        Some(async move {
            let _ = timeout(within, server.once(&body)).await;
        })
    }

    async fn gone(&self, press: Press) -> Gone {
        if press == Press::Closing {
            if let Some(telling) = self.telling(End::Left, self.server.times.end_when_closing) {
                telling.await;
            }
        }
        self.end(End::Left);
        Gone
    }

    /// What `work` comes to, unless the player gives up first. Nobody is
    /// asking to be let in yet, so those presses mean nothing.
    async fn unless<T>(&self, presses: &mut Presses, work: impl Future<Output = T>) -> Result<T, Gone> {
        let mut work = pin!(work);
        loop {
            match first(work.as_mut(), presses).await {
                Either::Left(done) => return Ok(done),
                Either::Right(Press::LetIn | Press::DontLetIn) => {}
                Either::Right(press) => return Err(self.gone(press).await),
            }
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.end(End::Left);
    }
}

/// What `work` comes to or the next press, whichever is first. With nobody
/// left who could press, the player has gone.
async fn first<T>(work: Pin<&mut impl Future<Output = T>>, presses: &mut Presses) -> Either<T, Press> {
    // `select` looks at its first argument first, so a Cancel that is already
    // waiting keeps `work` from sending anything.
    match select(pin!(presses.recv()), work).await {
        Either::Left((press, _)) => Either::Right(press.unwrap_or(Press::Cancel)),
        Either::Right((done, _)) => Either::Left(done),
    }
}

impl From<Gone> for HostStopped {
    fn from(_: Gone) -> Self {
        HostStopped::Cancelled
    }
}

impl From<Gone> for FriendStopped {
    fn from(_: Gone) -> Self {
        FriendStopped::Cancelled
    }
}

impl From<Fault> for NotOn {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Ended(Ended::SwitchedOff) => NotOn::SwitchedOff,
            Fault::Ended(Ended::TooManyTries) => NotOn::TooManyTries,
            Fault::Ended(Ended::TooOld) => NotOn::TooOld,
            Fault::Ended(Ended::OtherVersions) => NotOn::OtherVersions,
            _ => NotOn::NotWorking,
        }
    }
}

// The host

/// How one code ended without a friend.
enum Over {
    Spoiled(Spoiled),
    Stopped(HostStopped),
}

impl<T: Into<HostStopped>> From<T> for Over {
    fn from(stopped: T) -> Self {
        Over::Stopped(stopped.into())
    }
}

impl From<NotOn> for HostStopped {
    fn from(server: NotOn) -> Self {
        HostStopped::Server(server)
    }
}

/// Why the host's side is over once a code was shown.
fn host_stopped(fault: Fault, name: Option<&Name>) -> HostStopped {
    match fault {
        Fault::Lost => HostStopped::Lost,
        Fault::Time | Fault::Ended(Ended::TimeRanOut) => HostStopped::TimeRanOut(name.cloned()),
        Fault::Ended(Ended::NoSuchCode) => HostStopped::CodeStopped,
        Fault::Ended(Ended::WrongCode | Ended::NotLetIn | Ended::OtherLeft) => HostStopped::Left(name.cloned()),
        other => HostStopped::Server(other.into()),
    }
}

/// The same while nobody has proved the code. Whoever joined and left may
/// have looked at a guess first, whatever they said, and a server that
/// started again knows none of its codes. The code is spent either way.
fn before_proved(fault: Fault) -> Over {
    match fault {
        Fault::Ended(Ended::WrongCode) => Over::Spoiled(Spoiled::WrongCode),
        Fault::Ended(Ended::NoSuchCode | Ended::NotLetIn | Ended::OtherLeft) => Over::Spoiled(Spoiled::Stopped),
        other => host_stopped(other, None).into(),
    }
}

/// A friend with the right code whom the player has let in.
pub struct Approved {
    ticket: Ticket,
    step: meet::Asked,
    name: Name,
    until: Instant,
}

/// Shows a code, and a new one when it is spoiled, until the player lets a
/// friend in who had it.
pub async fn host(
    server: &Server,
    presses: &mut Presses,
    says: impl Fn(HostSays) + Send + Sync,
) -> Result<Approved, HostStopped> {
    let mut after = None;
    for _ in 0..CODES {
        match one_code(server, presses, &says, after).await {
            Ok(approved) => return Ok(approved),
            Err(Over::Spoiled(how)) => after = Some(how),
            Err(Over::Stopped(why)) => return Err(why),
        }
    }
    Err(HostStopped::ThreeSpoiled)
}

async fn one_code(
    server: &Server,
    presses: &mut Presses,
    says: &(impl Fn(HostSays) + Send + Sync),
    after: Option<Spoiled>,
) -> Result<Approved, Over> {
    let ticket = Ticket::new(server).map_err(|_| NotOn::NotWorking)?;
    // This PC keeps the time itself, whatever the server says about it.
    let opened = Instant::now();
    let until = opened + server.times.all;

    let room = match ticket.unless(presses, ticket.start(Request::Open)).await? {
        Ok(Answer::Room(room)) => room,
        Ok(_) => return Err(NotOn::NotWorking.into()),
        Err(fault) => return Err(NotOn::from(fault).into()),
    };
    let code = Short::new(room).map_err(|_| NotOn::NotWorking)?;
    let step = meet::Host::new(&code).map_err(|_| NotOn::NotWorking)?;
    let joined_by = opened + server.times.join;
    says(HostSays::Code { code: code.show(), until: joined_by, after });

    let ke1 = match ticket.unless(presses, ticket.next(Request::Wait(0), 0, joined_by)).await? {
        Ok(Answer::Asked(ke1)) => ke1,
        Ok(_) => return Err(NotOn::NotWorking.into()),
        Err(Fault::Time | Fault::Ended(Ended::TimeRanOut)) => return Err(HostStopped::RanOut.into()),
        Err(fault) => return Err(before_proved(fault)),
    };

    // From here the code is spent, whoever this is and whatever they do.
    let Ok((step, ke2)) = step.answer(&ke1) else {
        ticket.end(End::WrongCode);
        return Err(Over::Spoiled(Spoiled::WrongCode));
    };
    let proved_by = until.min(Instant::now() + server.times.proved);
    let proved = match ticket.unless(presses, ticket.next(Request::Answer(&ke2), 1, proved_by)).await? {
        Ok(Answer::Proved(proved)) => proved,
        Ok(_) => return Err(NotOn::NotWorking.into()),
        Err(Fault::Time) => return Err(Over::Spoiled(Spoiled::Stopped)),
        Err(fault) => return Err(before_proved(fault)),
    };
    let Ok((step, name)) = step.name(&proved) else {
        ticket.end(End::WrongCode);
        return Err(Over::Spoiled(Spoiled::WrongCode));
    };

    question(ticket, step, name, until, presses, says).await
}

/// Asks the player about the friend who had the code.
async fn question(
    ticket: Ticket,
    step: meet::Asked,
    name: Name,
    until: Instant,
    presses: &mut Presses,
    says: &(impl Fn(HostSays) + Send + Sync),
) -> Result<Approved, Over> {
    // A press from before anyone asked isn't a yes to this friend.
    while let Ok(press) = presses.try_recv() {
        if !matches!(press, Press::LetIn | Press::DontLetIn) {
            return Err(ticket.gone(press).await.into());
        }
    }
    says(HostSays::Asked(name.clone()));
    {
        // Goes on asking meanwhile, which is how it hears that she has left.
        let mut waiting = pin!(ticket.next(Request::Wait(2), 2, until));
        match first(waiting.as_mut(), presses).await {
            Either::Right(Press::LetIn) => {}
            Either::Right(Press::DontLetIn) => {
                ticket.end(End::NotLetIn);
                return Err(HostStopped::NotLetIn(name).into());
            }
            Either::Right(press) => return Err(ticket.gone(press).await.into()),
            Either::Left(Ok(_)) => return Err(NotOn::NotWorking.into()),
            Either::Left(Err(fault)) => {
                if let Fault::Time = fault {
                    // The server's own 10 minutes are up a moment later, and
                    // from it the friend hears that it was the time.
                    ticket.leave_to_server();
                }
                return Err(host_stopped(fault, Some(&name)).into());
            }
        }
    }
    Ok(Approved { ticket, step, name, until })
}

impl Approved {
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// Sends the friend the invite and gets the reply. The friend's name in
    /// it is the one the player let in, whatever the reply says.
    pub async fn invite(self, invite: &Invite, presses: &mut Presses) -> Result<Reply, HostStopped> {
        let Approved { ticket, step, name, until } = self;
        let (step, locked) = step.let_in(&code::write_invite(invite)).map_err(|_| HostStopped::Lost)?;
        let times = &ticket.server.times;
        let replied_by = until.min(Instant::now() + times.replied);
        let locked = match ticket.unless(presses, ticket.next(Request::Invite(&locked), 2, replied_by)).await? {
            Ok(Answer::Replied(locked)) => locked,
            Ok(_) => return Err(NotOn::NotWorking.into()),
            Err(Fault::Time) if replied_by < until => return Err(HostStopped::Lost),
            Err(fault) => return Err(host_stopped(fault, Some(&name))),
        };
        let reply = step.reply(&locked).map_err(|_| HostStopped::Lost)?;
        let mut reply = code::read_reply(&reply, &invite.secret).map_err(|_| HostStopped::Lost)?;
        ticket.end(End::Finished);
        reply.name = name;
        Ok(reply)
    }
}

// The friend

/// The codes someone else answered for, kept until Omoio closes. A second
/// try at one would be a second guess for a server that is guessing.
static TRIED: Mutex<Vec<Short>> = Mutex::new(Vec::new());

fn tried() -> MutexGuard<'static, Vec<Short>> {
    TRIED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether this is the first answer looked at for `code`. It is written down
/// before it is looked at, so joining twice at once is no second guess.
fn first_try(code: &Short) -> bool {
    let mut tried = tried();
    let first = !tried.contains(code);
    if first {
        tried.push(code.clone());
    }
    first
}

impl From<NotOn> for FriendStopped {
    fn from(server: NotOn) -> Self {
        FriendStopped::Server(server)
    }
}

/// Why the friend's side is over.
fn friend_stopped(fault: Fault) -> FriendStopped {
    match fault {
        Fault::Lost => FriendStopped::Lost,
        Fault::Time | Fault::Ended(Ended::TimeRanOut) => FriendStopped::NoAnswer,
        Fault::Ended(Ended::WrongCode) => FriendStopped::WrongCode,
        Fault::Ended(Ended::NotLetIn) => FriendStopped::NotLetIn,
        Fault::Ended(Ended::NoSuchCode) => FriendStopped::CodeStopped,
        Fault::Ended(Ended::OtherLeft) => FriendStopped::StoppedAnswering,
        other => FriendStopped::Server(other.into()),
    }
}

/// The host has let this PC's player in.
pub struct LetIn {
    pub invite: Invite,
    ticket: Ticket,
    step: meet::Replying,
}

/// Joins with the code in `typed` as `name`. `waiting` is called once the
/// code was right and it is up to the host.
pub async fn join(
    server: &Server,
    typed: &str,
    name: &Name,
    presses: &mut Presses,
    waiting: impl FnOnce() + Send,
) -> Result<LetIn, FriendStopped> {
    let code = Short::read(typed).map_err(|_| FriendStopped::Mistyped)?;
    if tried().contains(&code) {
        return Err(FriendStopped::WrongCode);
    }
    let ticket = Ticket::new(server).map_err(|_| NotOn::NotWorking)?;
    let (step, ke1) = meet::Friend::new(&code).map_err(|_| NotOn::NotWorking)?;
    let times = &server.times;
    let until = Instant::now() + times.all;

    match ticket.unless(presses, ticket.start(Request::Join { room: code.room, ke1: &ke1 })).await? {
        Ok(Answer::Nothing) => {}
        Ok(_) => return Err(NotOn::NotWorking.into()),
        Err(Fault::Ended(Ended::NoSuchCode)) => return Err(FriendStopped::NoSuchCode),
        Err(fault) => return Err(NotOn::from(fault).into()),
    }

    let answered_by = Instant::now() + times.answered;
    let ke2 = match ticket.unless(presses, ticket.next(Request::Wait(0), 0, answered_by)).await? {
        Ok(Answer::Answered(ke2)) => ke2,
        Ok(_) => return Err(NotOn::NotWorking.into()),
        Err(Fault::Time) => return Err(FriendStopped::StoppedAnswering),
        Err(fault) => return Err(friend_stopped(fault)),
    };
    if !first_try(&code) {
        return Err(FriendStopped::WrongCode);
    }
    let Ok((step, prove)) = step.prove(&ke2, name) else {
        ticket.end(End::WrongCode);
        return Err(FriendStopped::WrongCode);
    };
    // It was right, so whoever answered knows the code and has nothing to guess.
    tried().retain(|one| *one != code);
    waiting();

    let locked = match ticket.unless(presses, ticket.next(Request::Prove(&prove), 1, until)).await? {
        Ok(Answer::Invited(locked)) => locked,
        Ok(_) => return Err(NotOn::NotWorking.into()),
        Err(fault) => return Err(friend_stopped(fault)),
    };
    let (step, invite) = step.invite(&locked).map_err(|_| FriendStopped::Lost)?;
    let invite = code::read_invite(&invite).map_err(|_| FriendStopped::Lost)?;
    Ok(LetIn { invite, ticket, step })
}

impl LetIn {
    /// Sends the host the reply. It goes by itself, and whoever calls this
    /// opens the path at once: that is what tells whether it arrived.
    pub fn reply(self, reply: &Reply) -> Result<(), FriendStopped> {
        let LetIn { invite, ticket, step } = self;
        let locked = step.reply(&code::write_reply(reply, &invite.secret)).map_err(|_| FriendStopped::Lost)?;
        ticket.leave_to_server();
        let (server, body) = (ticket.server.clone(), Request::Reply(&locked).write(&ticket.id));
        spawn(async move {
            let until = Instant::now() + server.times.reply_in_all;
            let _ = server.ask(&body, server.times.reply, until).await;
        });
        Ok(())
    }
}
