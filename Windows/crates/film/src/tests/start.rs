//! How soon a film starts: how often it asks, how much comes, and how long that takes, until the first picture and the first sound are there to be decoded. The
//! server takes 50 ms for each answer and then sends 4 MB a second.

use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

use pplay_reel::Stop;
use pplay_reel::ff::Kind;

use super::formats::{next, source};
use super::site::{Site, film};
use crate::Film;
use crate::places::Keeper;

/// Ten megabytes of nothing between a film and its index, as there would be of film.
const MORE: usize = 10 << 20;

fn large_mp4() -> Vec<u8> {
    let film = film("talk.mp4");
    let mut at = 0;
    loop {
        let size = u32::from_be_bytes(film[at..at + 4].try_into().unwrap()) as usize;
        if &film[at + 4..at + 8] == b"moov" { break }
        at += size;
    }
    let mut free = vec![0; MORE];
    free[..4].copy_from_slice(&(MORE as u32).to_be_bytes());
    free[4..8].copy_from_slice(b"free");
    [&film[..at], &free, &film[at..]].concat()
}
fn large_mkv() -> Vec<u8> {
    let mut film = film("longsound.mkv");
    let cues = film.windows(4).rposition(|part| part == b"\x1C\x53\xBB\x6B").unwrap();
    // The table in front says where the index is, in three bytes, and the film how large it is, in eight.
    let named = film.windows(7).position(|part| part == b"\x53\xAB\x84\x1C\x53\xBB\x6B").unwrap() + 7;
    assert_eq!(film[named..named + 3], [0x53, 0xAC, 0x83]);
    let place = film[named + 3..named + 6].iter().fold(0, |all, byte| all << 8 | *byte as usize) + MORE;
    film[named + 3..named + 6].copy_from_slice(&place.to_be_bytes()[5..]);
    let segment = film.windows(4).position(|part| part == b"\x18\x53\x80\x67").unwrap() + 4;
    assert_eq!(film[segment], 1);
    let size = u64::from_be_bytes(film[segment..segment + 8].try_into().unwrap()) + MORE as u64;
    film[segment..segment + 8].copy_from_slice(&size.to_be_bytes());
    let mut free = vec![0; MORE];
    free[0] = 0xEC;
    free[1..9].copy_from_slice(&((1u64 << 56) | (MORE - 9) as u64).to_be_bytes());
    [&film[..cues], &free, &film[cues..]].concat()
}

/// How often it asked, how many kilobytes came, and how long that took.
fn start(site: &Site, name: &str, near: f64) -> (usize, u64, Duration) {
    site.ranges.lock().unwrap().clear();
    site.sent.store(0, SeqCst);
    let began = Instant::now();
    let mut film = Film::open(&source(&site.link(name), near), &Stop::new()).unwrap();
    let (mut has_picture, mut has_sound) = (false, false);
    while !has_picture || !has_sound {
        let packet = next(&mut film).unwrap();
        match film.about().streams[packet.stream].kind { Kind::Picture => has_picture = true, Kind::Sound => has_sound = true, _ => {} }
    }
    let result = (site.ranges.lock().unwrap().len(), site.sent.load(SeqCst) >> 10, began.elapsed());
    println!("{name} at {near}: {} requests, {} KB, {:?}", result.0, result.1, result.2);
    drop(film);
    std::thread::sleep(Duration::from_millis(300)); // it is written in the background
    result
}

#[test]
fn a_film_starts_soon() {
    for (name, bytes) in [("start-speed-test.mkv", large_mkv()), ("start-speed-test.mp4", large_mp4())] {
        let is_mkv = name.ends_with("mkv");
        let site = Site::new(bytes);
        site.thinks.store(50, SeqCst);
        site.speed.store(4_000_000, SeqCst);
        let keeper = Keeper::new(&site.link(name));
        keeper.forget();
        // From its start an MKV needs one answer, and an MP4 another one for its index. That one is asked for as soon as the first begins,
        // and once more from the very place if that comes sooner.
        let first = start(&site, name, 0.0);
        assert!(first.0 <= if is_mkv { 2 } else { 3 } && first.1 < if is_mkv { 200 } else { 900 }
            && first.2 < Duration::from_millis(if is_mkv { 150 } else { 300 }), "{first:?}");
        keeper.forget();
        // From elsewhere the first time: its start, its end, its index, the place, and what follows that as soon as it is open.
        let elsewhere = start(&site, name, 20.0);
        assert!(elsewhere.0 <= 6 && elsewhere.1 < 1500 && elsewhere.2 < Duration::from_millis(350), "{elsewhere:?}");
        let began = Instant::now();
        while keeper.recall().is_none() { assert!(began.elapsed() < Duration::from_secs(5), "its start wasn’t kept");
            std::thread::sleep(Duration::from_millis(20)) }
        // After that all that is missing is the place.
        let again = start(&site, name, 20.0);
        if is_mkv { assert!(again.0 <= 2 && again.1 < 500 && again.2 < Duration::from_millis(150), "{again:?}") }
        keeper.forget();
    }
}
