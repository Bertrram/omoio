//! What every download and long wait of Omoio's shares: a server that stops
//! answering is given up on, and Stop is heard whatever the wait is for.

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How long a server may take to answer at first, and how long it may go
/// quiet part way. reqwest waits for ever on both unless told (0.13.4).
const CONNECT: Duration = Duration::from_secs(15);
const QUIET: Duration = Duration::from_secs(30);

pub fn client() -> reqwest::Client {
    with_limits(reqwest::Client::builder())
        .build()
        // `Client::new` stops the program on the same failure.
        .expect("Windows' network functions start")
}

/// The same limits for a client that needs more of its own, such as the one
/// that knows Sony's key (backends/rpcs3/updates.rs).
pub fn with_limits(client: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    client.connect_timeout(CONNECT).read_timeout(QUIET)
}

/// What `host` answers when asked for `what`, or why the player can't have
/// it. No answer and a refusal are told apart: a player whose VPN was in the
/// way was told to check an internet connection that worked (Discord,
/// December 2026). The reason itself goes to Omoio's log.
pub async fn answer(host: &str, what: &str, request: reqwest::RequestBuilder) -> Result<reqwest::Response, String> {
    let response = request.send().await.map_err(|why| {
        log(what, why);
        format!(
            "Couldn't reach {host} to get {what}. Check your internet connection. If other sites work, a VPN or \
             firewall may be in the way."
        )
    })?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    // GitHub's API answers an address only so many times an hour, and says
    // how many are left.
    let left = response.headers().get("x-ratelimit-remaining").and_then(|left| left.to_str().ok());
    let left = left.map(|left| format!(", {left} questions left")).unwrap_or_default();
    crate::omoio_log::line(&format!("{what}: {host} answered {status}{left}"));
    // Everyone on a VPN shares its addresses, and what is counted per
    // address with them.
    let or = if matches!(status.as_u16(), 403 | 429) { ", or without a VPN if you use one" } else { "" };
    Err(format!("{host} isn't handing out {what} right now. Try again in a while{or}."))
}

/// What a download that broke off part way says.
pub fn stopped(what: &str, why: reqwest::Error) -> String {
    log(what, why);
    "The download stopped part way. Try again.".to_string()
}

/// Writes down why a request failed, with every cause under it: the first is
/// only "error sending request". Without the address, which may hold a key.
pub fn log(what: &str, why: reqwest::Error) {
    let why = why.without_url();
    let mut told = why.to_string();
    let mut under = std::error::Error::source(&why);
    while let Some(cause) = under {
        told.push_str(&format!(": {cause}"));
        under = cause.source();
    }
    crate::omoio_log::line(&format!("{what}: {told}"));
}

/// Waits for `work`, or gives it up with `None` once `cancel` is set. Work
/// given up is dropped where it stands, except work already on a thread of
/// its own, which runs on unheard.
pub async fn or_cancelled<T>(cancel: &AtomicBool, work: impl Future<Output = T>) -> Option<T> {
    let mut work = std::pin::pin!(work);
    while !cancel.load(Ordering::Relaxed) {
        if let Ok(done) = tokio::time::timeout(Duration::from_millis(200), &mut work).await {
            return Some(done);
        }
    }
    None
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Arc;

    /// A server that takes the connection and then says nothing, or stops
    /// after the first bytes, as one behind a stuck proxy does.
    pub fn silent_server(says: &'static [u8]) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                // Asked first: an answer that comes before the question is
                // an error to the client.
                let _ = stream.read(&mut [0; 1024]);
                let _ = stream.write_all(says);
                held.push(stream);
            }
        });
        address
    }

    pub fn press_soon(cancel: &Arc<AtomicBool>) {
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            cancel.store(true, Ordering::Relaxed);
        });
    }

    #[test]
    fn stop_is_heard_while_a_server_says_nothing() {
        use futures_util::StreamExt;
        tauri::async_runtime::block_on(async {
            let started = std::time::Instant::now();
            let cancel = Arc::new(AtomicBool::new(false));
            press_soon(&cancel);
            assert!(or_cancelled(&cancel, client().get(silent_server(b"")).send()).await.is_none());

            let address = silent_server(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nfirst");
            let cancel = Arc::new(AtomicBool::new(false));
            let mut stream = client().get(address).send().await.unwrap().bytes_stream();
            assert!(or_cancelled(&cancel, stream.next()).await.unwrap().is_some());
            press_soon(&cancel);
            assert!(or_cancelled(&cancel, stream.next()).await.is_none());
            assert!(started.elapsed() < Duration::from_secs(5));
        });
    }

    fn logged() -> String {
        std::fs::read_to_string(crate::omoio_log::path().unwrap()).unwrap()
    }

    #[test]
    fn a_server_that_isnt_reached_is_named_and_the_reason_logged() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let request = client().get(format!("http://127.0.0.1:{port}/a?key=secret"));
        let said = tauri::async_runtime::block_on(answer("GitHub", "Unreached", request)).unwrap_err();
        assert!(said.starts_with("Couldn't reach GitHub to get Unreached.") && said.ends_with('.'), "{said}");
        assert!(said.contains("VPN"), "{said}");
        let log = logged();
        let line = log.lines().find(|line| line.contains("Unreached: ")).unwrap();
        assert!(line.matches(": ").count() > 1, "the cause under it is there too: {line}");
        assert!(!log.contains("key=secret"));
    }

    #[test]
    fn a_refusal_is_no_missing_connection() {
        let ask = |says: &'static [u8]| {
            tauri::async_runtime::block_on(answer("GitHub", "Refused", client().get(silent_server(says)))).unwrap_err()
        };
        assert_eq!(
            ask(b"HTTP/1.1 403 Forbidden\r\nx-ratelimit-remaining: 0\r\nContent-Length: 4\r\n\r\nbusy"),
            "GitHub isn't handing out Refused right now. Try again in a while, or without a VPN if you use one."
        );
        assert!(logged().contains("Refused: GitHub answered 403 Forbidden, 0 questions left"));
        assert_eq!(
            ask(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 4\r\n\r\nbusy"),
            "GitHub isn't handing out Refused right now. Try again in a while."
        );
    }

    #[test]
    fn a_download_cut_short_says_so() {
        // The server hangs up in the middle of what it promised.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 1024]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhello");
        });
        let said = tauri::async_runtime::block_on(async {
            let whole = answer("GitHub", "Cut short", client().get(address)).await.unwrap();
            whole.bytes().await.map_err(|why| stopped("Cut short", why)).unwrap_err()
        });
        assert_eq!(said, "The download stopped part way. Try again.");
        assert!(logged().contains("Cut short: "));
    }

    #[test]
    fn work_that_is_done_is_handed_back() {
        let cancel = AtomicBool::new(false);
        assert_eq!(tauri::async_runtime::block_on(or_cancelled(&cancel, async { 7 })), Some(7));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(tauri::async_runtime::block_on(or_cancelled(&cancel, async { 7 })), None);
    }
}
