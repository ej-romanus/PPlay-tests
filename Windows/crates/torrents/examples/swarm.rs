//! Plays a film from a swarm on this PC and measures it: how soon it starts and jumps, what loading and resting cost. Asks nobody outside.
//!
//!     cd Libraries/Torrents && go run -tags nowebtorrent,nosqlite,noboltdb,purego_utp ./cmd/seed film.mkv 6969 4401 1024 6000000
//!     cargo run -p pplay-torrents --example swarm -- film.mkv <the fingerprint that seed says> 6969
//!
//! The film itself is needed to compare what arrives with.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pplay_base::exec::{blocking, run_until, seconds};
use pplay_torrents::{FileCopy, Library, Machine, Magnet, Player, TorrentEngine, TorrentSource};

/// The library, without a word to anybody outside this PC.
struct AtHome;

impl Machine for AtHome {
    fn start(&self, config: &str) -> Result<u16, String> {
        let begun = Instant::now();
        let port = Library.start(&format!(r#"{{"noDHT":true,"allowLocalPeers":true,{}"#, &config[1..]));
        println!("loading the library and starting: {:.0} ms", begun.elapsed().as_secs_f64() * 1000.0);
        port
    }
    fn stop(&self) { let begun = Instant::now(); Library.stop(); println!("stopping: {:.0} ms", begun.elapsed().as_secs_f64() * 1000.0) }
    fn set_upload(&self, bytes_per_second: i64) { Library.set_upload(bytes_per_second) }
}

/// Reads so much from there, compares it, and gives how long the first 256 KB took.
fn read(film: &str, url: &str, from: u64, count: u64) -> Duration {
    let begun = Instant::now();
    let (place, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let mut line = TcpStream::connect(place).unwrap();
    write!(line, "GET /{path} HTTP/1.1\r\nHost: {place}\r\nRange: bytes={from}-{}\r\nConnection: close\r\n\r\n", from + count - 1).unwrap();
    let mut line = BufReader::with_capacity(256 << 10, line);
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") { assert!(line.read_line(&mut head).unwrap() > 0, "{head}") }
    assert!(head.starts_with("HTTP/1.1 206"), "{head}");
    let (mut film, mut soon) = (File::open(film).unwrap(), None);
    film.seek(SeekFrom::Start(from)).unwrap();
    let (mut came, mut known, mut done) = (vec![0; 64 << 10], vec![0; 64 << 10], 0);
    while done < count {
        let size = (count - done).min(64 << 10) as usize;
        line.read_exact(&mut came[..size]).unwrap();
        film.read_exact(&mut known[..size]).unwrap();
        assert!(came[..size] == known[..size], "other bytes at {}", from + done);
        done += size as u64;
        if done >= 256 << 10 { soon.get_or_insert_with(|| begun.elapsed()); }
    }
    soon.unwrap_or_else(|| begun.elapsed())
}

/// Seconds of the processor's time, and MB of memory. Under Wine it has to be looked at from outside.
#[cfg(target_os = "linux")]
fn cost() -> (f64, f64, f64) {
    let all = std::fs::read_to_string("/proc/self/stat").unwrap();
    let ticks: Vec<f64> = all.rsplit_once(')').unwrap().1.split_whitespace().skip(11).take(2).map(|ticks| ticks.parse().unwrap()).collect();
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let memory = |name: &str| status.lines().find_map(|line| line.strip_prefix(name)?.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0;
    ((ticks[0] + ticks[1]) / 100.0, memory("VmRSS:"), memory("VmHWM:"))
}
#[cfg(not(target_os = "linux"))]
fn cost() -> (f64, f64, f64) { (f64::NAN, f64::NAN, f64::NAN) }

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [film, hash, tracker] = &words[..] else { panic!("swarm <film> <fingerprint> <port of the tracker>") };
    let (film, length) = (film.clone(), std::fs::metadata(film).unwrap().len());
    let magnet = Magnet::read(&format!("magnet:?xt=urn:btih:{hash}&tr=http://127.0.0.1:{tracker}/announce")).unwrap();
    let folder = std::env::temp_dir().join(format!("pplay-swarm-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let engine = TorrentEngine::with(Arc::new(AtHome));
    engine.use_folder(folder.clone());
    println!("before: {:.0} MB", cost().1);
    let kept = folder.clone();
    run_until(async move {
        let player = Player::new();
        let begun = Instant::now();
        let torrent = engine.open(&magnet, player).await.unwrap();
        println!("the files are known after {:.0} ms", begun.elapsed().as_secs_f64() * 1000.0);
        let (mut link, file) = (magnet.clone(), torrent.chosen.clone().unwrap());
        link.file = Some(file.index);
        let url = torrent.link(&file).to_string();
        let reads = |from: u64, count: u64| { let (film, url) = (film.clone(), url.clone()); blocking(move || read(&film, &url, from, count.min(length - from))) };
        println!("the start: {:.0} ms", reads(0, 1 << 20).await.as_secs_f64() * 1000.0);
        for part in [60, 25, 90, 45] { println!("a jump to {part}%: {:.0} ms", reads(length / 100 * part, 4 << 20).await.as_secs_f64() * 1000.0) }
        let (before, begun) = (cost(), Instant::now());
        reads(0, 48 << 20).await;
        let (after, took) = (cost(), begun.elapsed().as_secs_f64());
        println!("48 MB in a row: {took:.1} s, {:.2} s of the processor, {:.0} MB now, {:.0} MB at most", after.0 - before.0, after.1, after.2);
        println!("{}", engine.activity(&link).await.unwrap().words());
        println!("resting with its peers ({}) …", std::process::id());
        let before = cost();
        seconds(20.0).await;
        println!("20 s at rest: {:.0} ms of the processor, {:.0} MB", (cost().0 - before.0) * 1000.0, cost().1);

        let copy = FileCopy::new(folder.join("copy"));
        let (begun, size) = (Instant::now(), file.length as u64);
        copy.run(torrent.link(&file), size).await.unwrap();
        println!("a copy of all: {:.1} s", begun.elapsed().as_secs_f64());
        let (one, other) = (std::fs::read(folder.join("copy")).unwrap(), std::fs::read(&film).unwrap());
        assert!(one == other, "the copy is another film");

        engine.close(player).await;
        let before = cost();
        seconds(10.0).await;
        println!("10 s stopped: {:.0} ms of the processor, {:.0} MB", (cost().0 - before.0) * 1000.0, cost().1);
        // What is there already needs nobody.
        let begun = Instant::now();
        let again = engine.open(&magnet, player).await.unwrap();
        assert_eq!(again.link(&file).to_string(), url);
        println!("opened again after {:.0} ms, and the start: {:.0} ms", begun.elapsed().as_secs_f64() * 1000.0, reads(0, 1 << 20).await.as_secs_f64() * 1000.0);
        engine.close(player).await;
    });
    let _ = std::fs::remove_dir_all(kept);
}
