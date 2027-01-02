//! Films whose index leaves something out, is wrong or isn't there, files with holes in them, and servers that only send all of a file. Nobody may have to wait
//! while that is found out: one episode goes on for six minutes after its last picture, and reading through those took 23 seconds, every time.

use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

use pplay_reel::{Fault, Stop};

use super::formats::{Shown, lands, next, pictures, source};
use super::site::{Site, film, path};
use crate::places::Keeper;
use crate::seek::Way;
use crate::{Film, Step};

fn find(film: &[u8], what: &[u8], from: usize) -> usize { film[from..].windows(what.len()).position(|part| part == what).unwrap() + from }
/// Leaves these seconds out of an MKV's index, or names other places there.
fn change_index(film: &mut [u8], from: f64, to: f64, change: impl Fn(&mut [u8])) {
    let start = film.windows(4).rposition(|part| part == b"\x1C\x53\xBB\x6B").unwrap();
    let mut at = crate::matroska::element(&film[start..start + 12], 0).unwrap().body as usize + start;
    while let Some(one) = film.get(at..).and_then(|left| crate::matroska::element(left, 0)) {
        let (body, size) = (at + one.body as usize, one.size.unwrap() as usize);
        if one.id == 0xBB {
            let count = (film[body + 1] & 0x7F) as usize;
            let time = film[body + 2..body + 2 + count].iter().fold(0, |all, byte| all << 8 | *byte as u64) as f64 / 1000.0;
            if time >= from && time < to { change(&mut film[at..body + size]) }
        }
        at = body + size;
    }
}
/// Padding, which everybody skips
fn hide(film: &mut [u8], from: f64, to: f64) { change_index(film, from, to, |point| point[0] = 0xEC) }

fn all_of(name: &str) -> Vec<Shown> { pictures(&mut Film::open(&source(&path(name), 0.0), &Stop::new()).unwrap(), usize::MAX) }

/// Seconds 0 to 70 have pictures, and there is sound until 140. It has to start without most of the film, which can be 100 GB.
fn watch(name: &str, film: Vec<u8>, all: &[Shown], places: &[f64]) {
    let whole = film.len() as u64;
    let site = Site::new(film);
    site.stops.store(whole * 4 / 10, SeqCst);
    site.resumes.store(whole - (300 << 10), SeqCst);
    let mut film = Film::open(&source(&site.link(name), 0.0), &Stop::new()).unwrap();
    pictures(&mut film, 20);
    assert!(site.asked.load(SeqCst) < 6, "it asked too often before it could start");
    assert!((film.about().length - 140.0).abs() < 1.0);
    site.resumes.store(0, SeqCst);
    for at in places { let began = Instant::now(); lands(&mut film, all, *at).unwrap_or_else(|problem| panic!("at {at}: {problem}"));
        assert!(began.elapsed() < Duration::from_secs(1)) }
    // On from the pictures into what has none, and to the end.
    for (from, to) in [(20.0, 28.0), (67.5, 80.0), (110.0, 113.0), (138.0, 139.9)] {
        film.jump(from, true).unwrap();
        loop { let packet = next(&mut film).unwrap(); if packet.at > to { break } }
    }
    while next(&mut film).is_some() {}
    assert!(matches!(film.next(), Ok(Step::End)));
    lands(&mut film, all, 30.0).unwrap();
}

#[test]
fn an_index_with_a_hole_a_wrong_one_and_none() {
    let all = all_of("longsound.mkv");
    for what in ["as it is", "a hole", "none", "a wrong one"] {
        let mut film = film("longsound.mkv");
        match what {
            "a hole" => hide(&mut film, 3.0, 64.0),
            "none" => hide(&mut film, 0.0, 1000.0),
            // The places of all are some 200 KB too early.
            "a wrong one" => change_index(&mut film, 20.0, 1000.0, |point| { let place = find(point, &[0xF1], 0);
                point[place + 2] = point[place + 2].saturating_sub(3) }),
            _ => {}
        }
        println!("{what}");
        watch("longsound.mkv", film, &all, &[33.5, 12.5, 58.5, 64.5]);
    }
}
#[test]
fn a_broadcast_with_few_pictures_to_start_at() { watch("rarekeys.ts", film("rarekeys.ts"), &all_of("rarekeys.ts"), &[28.5, 3.5, 57.5, 64.5]) }

/// A film that was loaded with a hole in it: without its pictures from 25 to 26.3 seconds, one that needs no others among them.
#[test]
fn a_damaged_place_is_played_over_and_moves_nothing() {
    let all = all_of("longsound.mkv");
    let mut bytes = film("longsound.mkv");
    let mut at = 0;
    for _ in 0..15 { at = find(&bytes, b"\x1F\x43\xB6\x75", at + 1) }
    bytes[at - 10..at + 4000].fill(0xFF);
    let site = Site::new(bytes);
    let mut film = Film::open(&source(&site.link("longsound.mkv"), 0.0), &Stop::new()).unwrap();
    film.jump(22.0, true).unwrap();
    let mut last = 22.0;
    while last < 29.0 { let packet = next(&mut film).unwrap(); if packet.stream == film.lead { assert!(packet.at < last + 3.0); last = packet.at } }
    println!("{:?}", all.iter().filter(|one| one.is_key).map(|one| one.at).collect::<Vec<_>>());
    for first in [33.0, 26.5] {
        film.jump(first, true).unwrap();
        for at in [28.5, 25.6, 30.5] {
            film.jump(at, true).unwrap();
            let come = pictures(&mut film, 1).remove(0);
            assert!(come.at <= (at * 1000.0) as i64 && come.at > (at * 1000.0) as i64 - 4000, "{at}: {come:?}");
            assert!(all.iter().any(|one| one == &come));
        }
    }
}

#[test]
fn a_server_that_only_sends_all_of_it() {
    for name in ["h264.ts", "talk.mkv", "talk.mp4"] {
        let all = all_of(name);
        for thinks in [0, 30] {
            let site = Site::new(film(name));
            site.only_whole.store(true, SeqCst);
            site.thinks.store(thinks, SeqCst);
            let mut film = Film::open(&source(&site.link(name), 0.0), &Stop::new()).unwrap();
            assert!(pictures(&mut film, usize::MAX) == all);
            for to in [4.0, 9.0, 1.0] { lands(&mut film, &all, to).unwrap() }
            drop(film);
            lands(&mut Film::open(&source(&site.link(name), 8.0), &Stop::new()).unwrap(), &all, 3.0).unwrap();
        }
    }
}

/// Whoever goes on with a film has the part from there asked for along with the start, once the film was open before. If the start was kept as well, only the
/// part.
#[test]
fn it_goes_on_without_waiting_for_the_index() {
    let name = "a-film-with-a-name.mkv";
    let site = Site::new(film("anime.mkv"));
    let keeper = Keeper::new(&site.link(name));
    keeper.forget();
    let mut asked = [0; 3];
    for turn in 0..3 {
        if turn == 1 { keeper.forget_start() }
        // Of the start only the first bytes come, so what is asked for now doesn't follow from what it says.
        site.stops.store(1, SeqCst);
        site.resumes.store(3_000_000, SeqCst);
        site.ranges.lock().unwrap().clear();
        let link = site.link(name);
        let opening = std::thread::spawn(move || { let mut film = Film::open(&source(&link, 30.0), &Stop::new()).unwrap();
            (pictures(&mut film, 1).remove(0), film) });
        std::thread::sleep(Duration::from_millis(600));
        asked[turn] = site.ranges.lock().unwrap().drain(..).map(|(_, _, range)| range).collect::<std::collections::HashSet<_>>().len();
        site.resumes.store(0, SeqCst);
        let (first, film) = opening.join().unwrap();
        assert!(first.at <= 30_000 && first.at > 27_000);
        assert_eq!(film.map.way, Way::Clusters);
        std::thread::sleep(Duration::from_millis(300)); // it is written in the background
    }
    assert_eq!((asked[1], asked[2]), (asked[0] + 1, 1));
    // Another file under the same name is read as what it is.
    let other = Site::new(film("talk.mkv"));
    let mut film = Film::open(&source(&other.link(name), 20.0), &Stop::new()).unwrap();
    assert!((film.about().length - 36.0).abs() < 0.1);
    lands(&mut film, &all_of("talk.mkv"), 10.0).unwrap();
    keeper.forget();
}

#[test]
fn a_jump_while_it_waits_and_closing() {
    let site = Site::new(film("longsound.mkv"));
    (site.stops.store(200_000, SeqCst), site.resumes.store(700_000, SeqCst));
    let stop = Stop::new();
    let mut film = Film::open(&source(&site.link("film"), 0.0), &stop).unwrap();
    // It reads the index for its first jump.
    film.jump(0.5, true).unwrap();
    pictures(&mut film, 10);
    site.mutes.store(1, SeqCst);
    let (link, other) = (film.link(), stop.clone());
    let reading = std::thread::spawn(move || {
        let went = film.jump(60.0, true);
        (went, film.next().map(|step| matches!(step, Step::Waits)), Instant::now(), film)
    });
    std::thread::sleep(Duration::from_millis(700));
    assert!(link.asking() && link.silent_for() > Duration::from_millis(400));
    // Somewhere else, which is here already.
    let jumped = Instant::now();
    let serial = other.jumps();
    assert_eq!(serial, 3);
    let (went, waits, when, mut film) = reading.join().unwrap();
    assert!(went == Ok(serial - 1) && waits == Ok(true) && when - jumped < Duration::from_millis(100));
    assert_eq!(film.jump(1.0, true), Ok(serial));
    assert_eq!(next(&mut film).unwrap().serial, serial);
    let reading = std::thread::spawn(move || (film.jump(62.0, true), Instant::now()));
    std::thread::sleep(Duration::from_millis(100));
    let closed = Instant::now();
    stop.turn_on();
    let (went, when) = reading.join().unwrap();
    assert!(went == Err(Fault::Stopped) && when - closed < Duration::from_millis(50));
}

#[test]
fn what_is_no_film() {
    for (data, near) in [(b"<html>Not found</html>".to_vec(), 0.0), (vec![], 0.0), (vec![0; 300_000], 0.0), (film("talk.mp4")[..3000].to_vec(), 0.0)] {
        let site = Site::new(data);
        let began = Instant::now();
        let result = Film::open(&source(&site.link("film"), near), &Stop::new());
        assert!(matches!(result.as_ref().err(), Some(Fault::Unreadable(_) | Fault::Refused(416) | Fault::Silent)), "{:?}", result.err());
        assert!(began.elapsed() < Duration::from_secs(5));
    }
    assert!(Film::open(&source("/nowhere/film.mkv", 0.0), &Stop::new()).is_err());
}
