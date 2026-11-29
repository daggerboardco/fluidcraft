//! A local HTTP/1.1 server standing in for GitHub in tests; no internet.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;

/// How the test server answers one path.
#[derive(Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub body: Arc<Vec<u8>>,
    /// Pause after each 4 kB chunk, to make progress and Cancel observable.
    pub pace: std::time::Duration,
    /// A `Location` header (for a redirect status).
    pub location: Option<String>,
}

/// A local HTTP/1.1 server standing in for GitHub; no internet is used.
pub fn serve(routes: Vec<(String, Reply)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let routes = routes.clone();
            std::thread::spawn(move || {
                let mut line = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let _ = reader.read_line(&mut line);
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                        break;
                    }
                }
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let reply = routes
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, r)| r.clone());
                let reply = reply.unwrap_or(Reply {
                    status: 404,
                    body: Arc::new(b"Not Found".to_vec()),
                    ..Default::default()
                });
                let location = reply
                    .location
                    .as_ref()
                    .map(|l| format!("Location: {l}\r\n"))
                    .unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 {} X\r\n{location}Content-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.status,
                    reply.body.len()
                );
                if stream.write_all(head.as_bytes()).is_err() {
                    return;
                }
                for chunk in reply.body.chunks(4096) {
                    if stream.write_all(chunk).is_err() {
                        return;
                    }
                    std::thread::sleep(reply.pace);
                }
            });
        }
    });
    base
}
