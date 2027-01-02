//! A web site with one file, or a few, which can be as slow and as awkward as real ones. Any part can be asked for.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Site {
    data: Vec<u8>,
    others: HashMap<String, Vec<u8>>,
    port: u16,
    /// bytes a second for each connection, or 0 for as fast as it goes
    pub speed: AtomicU64,
    /// it sends nothing that lies between those two places, until they are changed
    pub stops: AtomicU64, pub resumes: AtomicU64,
    /// and refuses whoever asks for a part that begins there, or hangs up where it begins on the way
    pub denies: AtomicBool,
    /// so many more requests get "busy, come back in two seconds"
    pub refusals: AtomicUsize,
    /// all requests get this instead
    pub says: AtomicUsize,
    /// it serves so many requests at once and refuses the others like that, or 0 for all of them
    pub most: AtomicUsize,
    pub refused: AtomicUsize,
    /// milliseconds before each answer, and before it lets somebody in
    pub thinks: AtomicU64, pub greets: AtomicU64,
    /// every so many requests one gets no answer at all, as from real sites, and one stops in the middle
    pub mutes: AtomicUsize, pub halves: AtomicUsize,
    /// how many of both there were
    pub quiet: AtomicUsize,
    pub hides_length: AtomicBool,
    /// sends all of the file, whatever part is asked for, and doesn't say how long it is
    pub only_whole: AtomicBool, pub endless: AtomicBool,
    /// sends people on to another name first
    pub moves: AtomicBool,
    /// a new connection for each request
    pub closes: AtomicBool,
    pub asked: AtomicUsize, pub visitors: AtomicUsize, pub sent: AtomicU64,
    /// what parts were asked for
    pub ranges: Mutex<Vec<(Duration, String, String)>>,
    guests: AtomicUsize,
    is_closing: AtomicBool,
    began: Option<Instant>,
}

pub struct Open(pub Arc<Site>);
impl std::ops::Deref for Open { type Target = Site; fn deref(&self) -> &Site { &self.0 } }
impl Drop for Open { fn drop(&mut self) { self.0.is_closing.store(true, SeqCst); let _ = TcpStream::connect(("127.0.0.1", self.0.port)); } }

impl Site {
    pub fn new(data: Vec<u8>) -> Open { Site::with(data, HashMap::new()) }
    pub fn with(data: Vec<u8>, others: HashMap<String, Vec<u8>>) -> Open {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = Arc::new(Site { data, others, port: listener.local_addr().unwrap().port(), began: Some(Instant::now()), ..Site::default() });
        let door = site.clone();
        std::thread::spawn(move || for visitor in listener.incoming() {
            if door.is_closing.load(SeqCst) { return }
            let (site, Ok(visitor)) = (door.clone(), visitor) else { continue };
            std::thread::spawn(move || { site.visitors.fetch_add(1, SeqCst); let _ = site.welcome(visitor); });
        });
        Open(site)
    }
    /// Not 127.0.0.1, which stands for a torrent.
    pub fn link(&self, name: &str) -> String { format!("http://localhost:{}/{name}", self.port) }
    pub fn torrent(&self, name: &str) -> String { format!("http://127.0.0.1:{}/{name}", self.port) }

    /// Until the visitor hangs up.
    fn stay_quiet(&self, visitor: &mut TcpStream) {
        self.quiet.fetch_add(1, SeqCst);
        let _ = visitor.set_read_timeout(Some(Duration::from_millis(50)));
        let mut part = [0; 256];
        while !self.is_closing.load(SeqCst) {
            match std::io::Read::read(visitor, &mut part) { Ok(0) => return, Ok(_) =>
                {} Err(problem) if matches!(problem.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {} Err(_) => return }
        }
    }
    fn welcome(&self, mut visitor: TcpStream) -> std::io::Result<()> {
        visitor.set_nodelay(true)?;
        std::thread::sleep(Duration::from_millis(self.greets.load(SeqCst)));
        let mut reader = BufReader::new(visitor.try_clone()?);
        loop {
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line)? == 0 { return Ok(()) }
                if line.trim().is_empty() { break }
                head.push(line.trim().to_owned());
            }
            let name = head[0].split(' ').nth(1).unwrap_or("/").trim_start_matches('/').to_owned();
            let range = head.iter().find_map(|line| line.to_ascii_lowercase().strip_prefix("range: bytes=").map(str::to_owned));
            self.ranges.lock().unwrap().push((self.began.unwrap().elapsed(), name.clone(), range.clone().unwrap_or_default()));
            let number = self.asked.fetch_add(1, SeqCst) + 1;
            let mutes = self.mutes.load(SeqCst);
            if mutes > 0 && number % mutes == 0 { self.stay_quiet(&mut visitor); return Ok(()) }
            self.guests.fetch_add(1, SeqCst);
            let result = self.serve(&mut visitor, &name, range.as_deref(), number);
            self.guests.fetch_sub(1, SeqCst);
            if !result? || self.closes.load(SeqCst) { return Ok(()) }
        }
    }
    /// Whether it may ask for more.
    fn serve(&self, visitor: &mut TcpStream, name: &str, range: Option<&str>, number: usize) -> std::io::Result<bool> {
        // One that is just over still counts for a moment.
        let most = self.most.load(SeqCst);
        for turn in 0.. {
            if most == 0 || self.guests.load(SeqCst) <= most { break }
            if turn == 30 { self.refused.fetch_add(1, SeqCst); write!(visitor, "HTTP/1.1 503 Busy\r\nContent-Length: 0\r\n\r\n")?; return Ok(true) }
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(self.thinks.load(SeqCst)));
        if self.refusals.load(SeqCst) > 0 { self.refusals.fetch_sub(1, SeqCst);
            write!(visitor, "HTTP/1.1 503 Busy\r\nRetry-After: 2\r\nContent-Length: 0\r\n\r\n")?; return Ok(true) }
        let says = self.says.load(SeqCst);
        if says > 0 { write!(visitor, "HTTP/1.1 {says} No\r\nContent-Length: 0\r\n\r\n")?; return Ok(true) }
        if self.moves.load(SeqCst) && !name.starts_with("there/") { write!(visitor,
            "HTTP/1.1 302 Found\r\nLocation: /there/{name}\r\nContent-Length: 0\r\n\r\n")?; return Ok(true) }
        let data = self.others.get(name.trim_start_matches("there/")).unwrap_or(&self.data);
        let (whole, endless) = (self.only_whole.load(SeqCst), self.endless.load(SeqCst));
        let length = data.len() as u64;
        let (mut from, mut to, mut is_part) = (0, length, false);
        if let Some(range) = range && !whole && !endless {
            let (first, last) = range.split_once('-').unwrap();
            is_part = true;
            if first.is_empty() { from = length.saturating_sub(last.parse().unwrap()) } else {
                from = first.parse().unwrap(); to = last.parse().map_or(length, |last: u64| (last + 1).min(length)) }
        }
        let (stops, resumes) = (self.stops.load(SeqCst), self.resumes.load(SeqCst));
        if self.denies.load(SeqCst) && from >= stops && from < resumes { write!(visitor, "HTTP/1.1 404 No\r\nContent-Length: 0\r\n\r\n")?; return Ok(true) }
        if from >= to { write!(visitor, "HTTP/1.1 416 No\r\nContent-Length: 0\r\n\r\n")?; return Ok(true) }
        let total = if self.hides_length.load(SeqCst) { "*".to_owned() } else { length.to_string() };
        if endless { write!(visitor, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")? }
        else if is_part { write!(visitor, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{total}\r\nContent-Length: {}\r\n\r\n", to - 1,
            to - from)? }
        else { write!(visitor, "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n")? }
        let halves = self.halves.load(SeqCst);
        let breaks = halves > 0 && number % halves == 0;
        let mut at = from;
        while at < to && !self.is_closing.load(SeqCst) {
            if at >= self.stops.load(SeqCst) && at < self.resumes.load(SeqCst) {
                if self.denies.load(SeqCst) { return Ok(false) } std::thread::sleep(Duration::from_millis(10)); continue }
            if breaks && at - from > (to - from) / 2 { self.stay_quiet(visitor); return Ok(false) }
            let count = (to - at).min(16384);
            visitor.write_all(&data[at as usize..(at + count) as usize])?;
            at += count;
            self.sent.fetch_add(count, SeqCst);
            let speed = self.speed.load(SeqCst);
            if speed > 0 { std::thread::sleep(Duration::from_micros(count * 1_000_000 / speed)) }
        }
        Ok(!endless)
    }
}

/// One of the films that the Swift app's tests have.
pub fn film(name: &str) -> Vec<u8> { std::fs::read(path(name)).unwrap_or_else(|_| panic!("{name} is missing")) }
pub fn path(name: &str) -> String { format!("{}/../../../Tests/Films/{name}", env!("CARGO_MANIFEST_DIR")) }
