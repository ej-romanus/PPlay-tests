//! A server on this device for films that come in.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub struct Asked { pub path: String, head: String }

impl Asked {
    /// What the request says under a name, in small letters.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| line.split_once(':').filter(|(one, _)| one.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim()))
    }
    /// Where in the film it begins.
    pub fn from(&self) -> usize {
        self.header("range").and_then(|range| range.strip_prefix("bytes=")?.split('-').next()?.parse().ok()).unwrap_or(0)
    }
}

pub struct Server { port: u16, is_over: Arc<AtomicBool> }

impl Server {
    /// Each request has a thread and a connection of its own.
    pub fn new(answer: impl Fn(Asked, &mut TcpStream) + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, is_over, answer) = (listener.local_addr().unwrap().port(), Arc::new(AtomicBool::new(false)), Arc::new(answer));
        let over = is_over.clone();
        std::thread::spawn(move || for visitor in listener.incoming().flatten() {
            if over.load(Ordering::Relaxed) { return }
            let answer = answer.clone();
            std::thread::spawn(move || { let mut visitor = visitor; if let Some(asked) = hear(&mut visitor) { answer(asked, &mut visitor) } });
        });
        Server { port, is_over }
    }

    pub fn base(&self) -> String { format!("http://127.0.0.1:{}", self.port) }
    pub fn stop(&self) { self.is_over.store(true, Ordering::Relaxed); let _ = TcpStream::connect(("127.0.0.1", self.port)); }
}

impl Drop for Server { fn drop(&mut self) { self.stop() } }

fn hear(visitor: &mut TcpStream) -> Option<Asked> {
    let (mut asked, mut part) = (Vec::new(), [0; 4096]);
    while !asked.windows(4).any(|four| four == b"\r\n\r\n") {
        match visitor.read(&mut part) { Ok(0) | Err(_) => return None, Ok(count) => asked.extend_from_slice(&part[..count]) }
    }
    let head = String::from_utf8_lossy(&asked).into_owned();
    Some(Asked { path: head.split(' ').nth(1)?.to_owned(), head })
}

pub fn send(to: &mut TcpStream, status: &str, r#type: &str, more: &str, body: &[u8]) { send_part(to, status, r#type, more, body, body.len()) }

/// - `length`: what it says it sends. With less than that the connection breaks.
pub fn send_part(to: &mut TcpStream, status: &str, r#type: &str, more: &str, body: &[u8], length: usize) {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {type}\r\nContent-Length: {length}\r\nConnection: close\r\n{more}\r\n");
    let _ = to.write_all(head.as_bytes()).and_then(|()| to.write_all(body));
}

/// - `speed`: bytes a second.
pub fn drip(to: &mut TcpStream, body: &[u8], speed: usize) {
    for part in body.chunks((speed / 10).max(1)) {
        if to.write_all(part).is_err() { return }
        std::thread::sleep(Duration::from_millis(100));
    }
}
