//! Films in pieces, and what comes live.

use std::collections::HashMap;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

use pplay_reel::Stop;
use pplay_reel::ff::Kind;

use super::formats::{lands, next, pictures, source};
use super::site::{Site, film};
use crate::{Film, Step};

fn parts() -> HashMap<String, Vec<u8>> {
    let mut all = HashMap::new();
    for (name, count) in [("dash_0", 3), ("dash_1", 4)] {
        all.insert(format!("{name}.mp4"), film(&format!("{name}.mp4")));
        for part in 1..=count { let name = format!("{name}_{part}.m4s"); all.insert(name.clone(), film(&name)); }
    }
    all
}
fn list(name: &str, lengths: &[f64], is_over: bool) -> Vec<u8> {
    let mut all = format!("#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:5\n#EXT-X-MAP:URI=\"{name}.mp4\"\n");
    for (place, length) in lengths.iter().enumerate() { all += &format!("#EXTINF:{length},\n{name}_{}.m4s\n", place + 1) }
    if is_over { all += "#EXT-X-ENDLIST\n" }
    all.into_bytes()
}

#[test]
fn dash() {
    let site = Site::with(film("film.mpd"), parts());
    let mut film = Film::open(&source(&site.link("film.mpd"), 0.0), &Stop::new()).unwrap();
    assert!((film.about().length - 12.0).abs() < 0.2 && !film.about().is_live, "{}", film.about().length);
    let all = pictures(&mut film, usize::MAX);
    assert_eq!(all.len(), 300);
    for to in [6.0, 1.0, 9.5, 0.0] { lands(&mut film, &all, to).unwrap() }
}

#[test]
fn hls() {
    let mut files = parts();
    files.insert("pictures.m3u8".into(), list("dash_0", &[5.0, 5.0, 2.0], true));
    files.insert("sound.m3u8".into(), list("dash_1", &[4.0, 4.0, 4.0, 0.1], true));
    files.insert("small.m3u8".into(), list("nowhere", &[5.0], true));
    let master = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"en\",NAME=\"English\",DEFAULT=YES,URI=\"sound.m3u8\"\n#EXT-X-STREAM-INF:BANDWIDTH=100,RESOLUTION=160x90,AUDIO=\"a\"\nsmall.m3u8\n\
        #EXT-X-STREAM-INF:BANDWIDTH=9000,RESOLUTION=320x180,AUDIO=\"a\"\npictures.m3u8\n";
    let site = Site::with(master.into(), files);
    site.moves.store(true, SeqCst);
    // All of the list comes from there, wherever that is.
    let mut film = Film::open(&source(&site.link("film.m3u8"), 0.0), &Stop::new()).unwrap();
    assert!((film.about().length - 12.0).abs() < 0.2 && !film.about().is_live);
    assert!(film.about().streams.iter().any(|one| one.kind == Kind::Sound && one.language == "en"));
    assert!(!site.ranges.lock().unwrap().iter().any(|(_, name, _)| name.contains("small") || name.contains("nowhere")), "it opened the small one");
    let link = film.link();
    let all = pictures(&mut film, usize::MAX);
    assert_eq!(all.len(), 300);
    assert!(link.buffered(3.0) > 8.0, "{}", link.buffered(3.0));
    for to in [6.0, 1.0, 9.5, 0.0] { lands(&mut film, &all, to).unwrap() }
    // Without a word from the server for a while it goes on by itself.
    film.jump(0.0, true).unwrap();
    site.mutes.store(2, SeqCst);
    assert_eq!(pictures(&mut film, usize::MAX).len(), 300);
}

/// Nobody says how long it is, so what came in is all there is.
#[test]
fn live() {
    let site = Site::new(film("h264.ts"));
    site.endless.store(true, SeqCst);
    site.speed.store(60_000, SeqCst);
    let mut film = Film::open(&source(&site.link("live"), 0.0), &Stop::new()).unwrap();
    assert!(film.about().is_live && film.about().length == 0.0);
    let began = Instant::now();
    let first = pictures(&mut film, 100);
    assert!(first[0].is_key && first[0].at < 100 && first[99].at > 3500, "{first:?}");
    // Back to what was there, without asking for it.
    let asked = site.asked.load(SeqCst);
    let serial = film.jump(1.9, true).unwrap();
    let again = next(&mut film).unwrap();
    assert!(again.serial == serial && again.at <= 1.9 && again.is_key);
    assert_eq!(site.asked.load(SeqCst), asked);
    assert!(film.kept().unwrap().1 > 3.5 && began.elapsed() < Duration::from_secs(5));
    while !matches!(film.next(), Ok(Step::End) | Err(_)) {}
    assert!(film.kept().unwrap().1 > 11.5);
}

#[test]
fn a_live_list_goes_on_as_it_grows() {
    let mut files = parts();
    files.insert("live.m3u8".into(), list("dash_0", &[5.0, 5.0, 2.0], false));
    let site = Site::with(list("dash_0", &[5.0, 5.0, 2.0], false), files);
    let stop = Stop::new();
    let mut film = Film::open(&source(&site.link("live.m3u8"), 0.0), &stop).unwrap();
    assert!(film.about().is_live);
    assert!(pictures(&mut film, 100).len() == 100);
    let closing = Instant::now();
    drop(film);
    assert!(closing.elapsed() < Duration::from_millis(50));
}

#[test]
fn only_sound() {
    let mut files = parts();
    files.insert("sound.m3u8".into(), list("dash_1", &[4.0, 4.0, 4.0, 0.1], true));
    let site = Site::with(film("film.mpd"), files);
    let mut film = Film::open(&source(&site.link("sound.m3u8"), 5.0), &Stop::new()).unwrap();
    assert!(film.about().picture.is_none());
    let first = next(&mut film).unwrap();
    assert!(first.at <= 5.0 && first.at > 2.9, "{}", first.at);
    film.jump(9.0, true).unwrap();
    assert!((7.0..=9.0).contains(&next(&mut film).unwrap().at));
    while next(&mut film).is_some() {}
    film.jump(0.0, true).unwrap();
    assert!(next(&mut film).unwrap().at < 0.1);
}

#[test]
fn nobody_is_there() {
    for link in ["rtmp://localhost:1/live/a", "rtsp://localhost:1/a", "nonsense://a"] {
        let began = Instant::now();
        assert!(Film::open(&source(link, 0.0), &Stop::new()).is_err());
        println!("{link} {:?}", began.elapsed());
    }
}

/// Somebody is there and says nothing. Whoever closes the film meanwhile doesn't wait for that.
#[test]
fn a_silent_broadcast_is_given_up_at_once() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    for scheme in ["rtmp", "rtsp"] {
        let stop = Stop::new();
        let other = stop.clone();
        let closing = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); other.turn_on(); Instant::now() });
        assert!(Film::open(&source(&format!("{scheme}://{}/live/a", silent.local_addr().unwrap()), 0.0), &stop).is_err());
        let late = closing.join().unwrap().elapsed();
        assert!(late < Duration::from_millis(600), "{scheme} {late:?}");
    }
}
