use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

use pplay_base::exec::{run_until, within};
use pplay_logic::core::Url;

use super::Folder;
use crate::{CopyProblem, FileCopy};

fn nowhere() -> Url { Url::parse("http://127.0.0.1:1/none").unwrap() }

/// Answers each request with the next of these, and gives what was asked.
fn serving(answers: Vec<Vec<u8>>) -> (Url, std::thread::JoinHandle<Vec<String>>) {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/film", door.local_addr().unwrap())).unwrap();
    let asked = std::thread::spawn(move || answers.into_iter().map(|answer| {
        let (mut line, _) = door.accept().unwrap();
        let (mut head, mut byte) = (Vec::new(), [0]);
        while !head.ends_with(b"\r\n\r\n") { line.read_exact(&mut byte).unwrap(); head.push(byte[0]); }
        line.write_all(&answer).unwrap();
        String::from_utf8(head).unwrap().to_lowercase()
    }).collect());
    (url, asked)
}

fn answer(status: &str, says: usize, body: &[u8]) -> Vec<u8> {
    [format!("HTTP/1.1 {status}\r\nContent-Length: {says}\r\nConnection: close\r\n\r\n").as_bytes(), body].concat()
}

#[test]
fn a_copy_goes_on_where_it_stopped() {
    let folder = Folder::new();
    let file = folder.0.join("film.part");
    std::fs::write(&file, vec![1; 1000]).unwrap();
    let copy = FileCopy::new(file.clone());
    let complete = copy.clone();
    run_until(async move { complete.run(nowhere(), 1000).await }).unwrap(); // complete, so it isn't asked for
    assert_eq!(copy.written(), 1000);
    let more = copy.clone();
    assert!(matches!(run_until(async move { more.run(nowhere(), 2000).await }), Err(CopyProblem::Net(_))));

    let (url, asked) = serving(vec![answer("206 Partial Content", 1000, &[2; 1000])]);
    let more = copy.clone();
    run_until(async move { more.run(url, 2000).await }).unwrap();
    assert!(asked.join().unwrap()[0].contains("range: bytes=1000-"));
    assert_eq!(copy.written(), 2000);
    assert_eq!(std::fs::read(&file).unwrap(), [vec![1; 1000], vec![2; 1000]].concat());
}

#[test]
fn a_copy_begins_anew_where_it_has_to() {
    let folder = Folder::new();
    let file = folder.0.join("film.part");
    std::fs::write(&file, vec![1; 100]).unwrap();
    // Longer than the film, a server without ranges, one that refuses, and one that hangs up too soon.
    let (url, asked) = serving(vec![answer("200 OK", 50, &[2; 50]), answer("200 OK", 80, &[3; 80]), answer("404 Not Found", 0, b""), answer("206 Partial Content", 20, &[4; 10])]);
    let run = |length| { let (copy, url) = (FileCopy::new(file.clone()), url.clone()); run_until(async move { copy.run(url, length).await }) };
    run(50).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), [2; 50]);
    run(80).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), [3; 80]);
    assert!(matches!(run(100), Err(CopyProblem::Refused(404))));
    assert!(run(100).is_err());
    assert!(std::fs::read(&file).unwrap().len() >= 80);
    let asked = asked.join().unwrap();
    assert!(!asked[0].contains("range:") && asked[1].contains("range: bytes=50-"));
}

#[test]
fn a_copy_that_is_stopped_at_once_ends() {
    let folder = Folder::new();
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = Url::parse(&format!("http://{}/film", door.local_addr().unwrap())).unwrap();
    for number in 0..20 {
        let (copy, url) = (FileCopy::new(folder.0.join(format!("copy{number}"))), url.clone());
        assert!(run_until(async move { within(Duration::from_millis(number % 4), copy.run(url, 1000)).await }).is_none());
    }
    // The threads are gone too, although the server never said a word.
    #[cfg(target_os = "linux")]
    {
        let begun = Instant::now();
        let are_there = || std::fs::read_dir("/proc/self/task").unwrap().flatten()
            .any(|task| std::fs::read_to_string(task.path().join("comm")).is_ok_and(|name| name.trim() == "torrent copy"));
        while are_there() { assert!(begun.elapsed() < Duration::from_secs(5)); std::thread::sleep(Duration::from_millis(5)) }
    }
    let _ = Instant::now();
}
