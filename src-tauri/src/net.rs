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
    reqwest::Client::builder()
        .connect_timeout(CONNECT)
        .read_timeout(QUIET)
        .build()
        // `Client::new` stops the program on the same failure.
        .expect("Windows' network functions start")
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

    #[test]
    fn work_that_is_done_is_handed_back() {
        let cancel = AtomicBool::new(false);
        assert_eq!(tauri::async_runtime::block_on(or_cancelled(&cancel, async { 7 })), Some(7));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(tauri::async_runtime::block_on(or_cancelled(&cancel, async { 7 })), None);
    }
}
