//! A local HTTP/1.1 server standing in for GitHub in tests; no internet.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Condvar, Mutex};

/// How the test server answers one path.
#[derive(Clone, Default)]
pub struct Reply {
    pub status: u16,
    pub body: Arc<Vec<u8>>,
    /// Pause after each 4 kB chunk, to make progress and Cancel observable.
    pub pace: std::time::Duration,
    /// A `Location` header (for a redirect status).
    pub location: Option<String>,
    /// Holds the body until the test opens the gate, so the test sees the
    /// download running however fast the machine is.
    pub gate: Option<Gate>,
}

/// A gate a reply's body waits at until [`Gate::open`] is called. It opens
/// on its own after 600 s, so a test that never opens it cannot hang.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    pub fn open(&self) {
        *self.0 .0.lock().unwrap() = true;
        self.0 .1.notify_all();
    }

    fn wait(&self) {
        let (open, changed) = &*self.0;
        let _ = changed
            .wait_timeout_while(
                open.lock().unwrap(),
                std::time::Duration::from_secs(600),
                |open| !*open,
            )
            .unwrap();
    }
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
                if let Some(gate) = &reply.gate {
                    gate.wait();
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
