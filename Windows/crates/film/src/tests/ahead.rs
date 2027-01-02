//! What is fetched before anybody reads it and how much of it is kept, servers that go quiet in the middle of a film, and files on a disk.

use std::io::Write;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

use pplay_base::net::Url;
use pplay_reel::{Fault, Stop};

use super::formats::{lands, next, pictures, source};
use super::site::{Site, film, path};
use crate::{Film, Link, Step};

fn rest(milliseconds: u64) { std::thread::sleep(Duration::from_millis(milliseconds)) }

/// A server can take a second to answer, and nobody should have to wait for that.
#[test]
fn what_comes_next_is_there_before_anybody_asks_for_it_and_no_more() {
    let site = Site::new(film("anime.mkv").repeat(40)); // the first is the film, and the rest is only there to be loaded
    let given = source(&site.link("film"), 0.0);
    let link = Link::new(&given);
    link.load_ahead(30.0, 8 << 20);
    let mut film = Film::open_on(&link, &given, &Stop::new()).unwrap();
    pictures(&mut film, 30);
    rest(500);
    let (held, asked) = (link.held(), site.asked.load(SeqCst));
    assert!((6 << 20..=12 << 20).contains(&held), "{held}");
    println!("{} {} {:?} {:?}", link.buffered(1.0), link.asking(), link.silent_for(), site.ranges.lock().unwrap());
    assert!(link.buffered(1.0) > 1.0 && !link.asking() && link.silent_for() == Duration::ZERO);
    // All of it would come although nobody watches it.
    rest(300);
    assert_eq!(site.asked.load(SeqCst), asked);
    // The film is there already, without another request.
    assert!(pictures(&mut film, 700).len() == 700);
    assert!(link.held() <= (8 << 20) * 4 / 3 + (12 << 20), "{}", link.held());
    assert!(link.arriving() && link.has_answered() && link.repeats() && !link.cut_off() && !link.interrupted() && link.fault().is_none());
    println!("{} | {}", link.account(), link.explain());
}

/// Some servers only allow one request at a time. Each that comes too early would be refused, and has to wait for two seconds then.
#[test]
fn a_busy_server_is_asked_for_nothing_ahead() {
    let site = Site::new(film("anime.mkv"));
    site.most.store(1, SeqCst);
    site.speed.store(700_000, SeqCst);
    site.thinks.store(100, SeqCst);
    let mut film = Film::open(&source(&site.link("film"), 0.0), &Stop::new()).unwrap();
    assert_eq!(pictures(&mut film, usize::MAX).len(), 864);
    assert!(site.refused.load(SeqCst) < 3, "the first refusal says enough: {}", site.refused.load(SeqCst));
}

/// The server goes quiet for good in the middle, and the add-on knows the file somewhere else. Nobody notices.
#[test]
fn a_film_goes_on_elsewhere_when_its_server_goes_quiet() {
    let all = pictures(&mut Film::open(&source(&path("longsound.mkv"), 0.0), &Stop::new()).unwrap(), usize::MAX);
    for denies in [false, true] {
        let (quiet, other) = (Site::new(film("longsound.mkv")), Site::new(film("longsound.mkv")));
        quiet.stops.store(350_000, SeqCst);
        quiet.resumes.store(577_000, SeqCst);
        quiet.denies.store(denies, SeqCst);
        let mut film = Film::open(&source(&quiet.link("film"), 0.0), &Stop::new()).unwrap();
        let link = film.link();
        let reading = std::thread::spawn(move || pictures(&mut film, usize::MAX));
        let began = Instant::now();
        while !(link.silent_for() > Duration::from_secs(2) || link.cut_off()) { rest(20); assert!(began.elapsed() < Duration::from_secs(20)) }
        // One that is well again after a while needs no other.
        if denies { rest(1000); quiet.denies.store(false, SeqCst); quiet.resumes.store(0, SeqCst) } else { link.renew(&source(&other.link("film"), 0.0)) }
        assert!(reading.join().unwrap() == all, "{denies}");
        assert!(!link.cut_off());
    }
}

#[test]
fn a_link_that_never_answers_is_silent_and_another_helps() {
    let (silent, site) = (Site::new(film("anime.mkv")), Site::new(film("anime.mkv")));
    silent.mutes.store(1, SeqCst);
    let began = Instant::now();
    let silence = std::thread::spawn({ let link = silent.link("film"); move || Film::open(&source(&link, 0.0), &Stop::new()).err() });
    let given = source(&silent.link("film"), 0.0);
    let link = Link::new(&given);
    let opening = std::thread::spawn({ let link = link.clone(); move || Film::open_on(&link, &given, &Stop::new())
        .map(|mut film| pictures(&mut film, 5).len()) });
    rest(1500);
    assert!(link.silent_for() > Duration::from_secs(1) && silent.asked.load(SeqCst) >= 3);
    link.renew(&source(&site.link("film"), 0.0));
    assert_eq!(opening.join().unwrap().ok(), Some(5));
    assert!(began.elapsed() < Duration::from_secs(3));
    assert_eq!(silence.join().unwrap(), Some(Fault::Silent));
    assert!((14..18).contains(&began.elapsed().as_secs()));
}

/// Fonts can be larger than an hour of the film.
#[test]
fn large_fonts_come_after_the_film_has_started() {
    let bytes = film("anime.mkv");
    // One element of files in front of the first cluster, as others have them.
    let files = |fonts: &[(&str, usize)]| {
        let element = |id: &[u8], body: &[u8]| [id, &(1u64 << 56 | body.len() as u64).to_be_bytes(), body].concat();
        let all: Vec<u8> = fonts.iter().flat_map(|(name, size)| element(&[0x61, 0xA7],
            &[element(&[0x46, 0x6E], name.as_bytes()), element(&[0x46, 0x60], b"font/ttf"), element(&[0x46, 0x5C], &vec![7; *size])].concat())).collect();
        element(&[0x19, 0x41, 0xA4, 0x69], &all)
    };
    let cluster = bytes.windows(4).position(|part| part == b"\x1F\x43\xB6\x75").unwrap();
    let segment = bytes.windows(4).position(|part| part == b"\x18\x53\x80\x67").unwrap() + 4;
    let more = files(&[("one.ttf", 3 << 20), ("two.ttf", 2 << 20), ("three.ttf", 100)]);
    let mut all = [&bytes[..cluster], &more, &bytes[cluster..]].concat();
    // Nobody says how long it is, and its index is off by that much, which both are found out.
    all[segment..segment + 8].copy_from_slice(&[1, 255, 255, 255, 255, 255, 255, 255]);
    let site = Site::new(all);
    site.thinks.store(20, SeqCst);
    site.speed.store(8_000_000, SeqCst);
    let whole = pictures(&mut Film::open(&source(&path("anime.mkv"), 0.0), &Stop::new()).unwrap(), usize::MAX);
    let began = Instant::now();
    let mut film = Film::open(&source(&site.link("film"), 0.0), &Stop::new()).unwrap();
    assert!(pictures(&mut film, 10) == whole[..10]);
    assert!(began.elapsed() < Duration::from_millis(400), "{:?}", began.elapsed());
    let early = film.about().fonts.len();
    let fonts = loop { match film.next().unwrap() { Step::Fonts(fonts) => break fonts, Step::End => panic!("they never came"), _ => rest(2) } };
    assert_eq!(fonts.iter().map(|font| (font.name.as_str(), font.data.len())).collect::<Vec<_>>(),
        [("one.ttf", 3 << 20), ("two.ttf", 2 << 20), ("three.ttf", 100)]);
    println!("{early} fonts came with the film");
    lands(&mut film, &whole, 20.0).unwrap();
}

#[test]
fn a_file_that_is_still_written_goes_on() {
    let bytes = film("h264.ts");
    let place = std::env::temp_dir().join(format!("pplay-growing-{}.ts", std::process::id()));
    let mut file = std::fs::File::create(&place).unwrap();
    file.write_all(&bytes[..120_000]).unwrap();
    let writing = std::thread::spawn(move || for part in bytes[120_000..].chunks(20_000) { rest(150); file.write_all(part).unwrap() });
    let mut film = Film::open(&source(place.to_str().unwrap(), 0.0), &Stop::new()).unwrap();
    let all = pictures(&mut film, usize::MAX);
    writing.join().unwrap();
    std::fs::remove_file(&place).unwrap();
    assert_eq!(all.len(), 300);
}

/// Reading a whole film from the disk costs next to nothing.
#[test]
fn a_file_is_read_at_once() {
    let link = Url::from_file_path(std::path::absolute(path("anime.mkv")).unwrap()).unwrap();
    let began = Instant::now();
    let mut film = Film::open(&source(link.as_str(), 20.0), &Stop::new()).unwrap();
    assert!(film.about().fonts.iter().all(|font| !font.data.is_empty()));
    film.choose(&[film.about().picture.unwrap()]);
    while let Some(packet) = next(&mut film) { assert_eq!(Some(packet.stream), film.about().picture) }
    assert!(began.elapsed() < Duration::from_millis(300));
}

/// PPlay's own torrent server looks ahead from each request, and wants one for all that is read.
#[test]
fn a_torrent_gets_one_request_that_waits() {
    let bytes = film("anime.mkv").repeat(40);
    let whole = pictures(&mut Film::open(&source(&path("anime.mkv"), 0.0), &Stop::new()).unwrap(), usize::MAX);
    let site = Site::new(bytes);
    let mut film = Film::open(&source(&site.torrent("film"), 0.0), &Stop::new()).unwrap();
    let link = film.link();
    assert!(pictures(&mut film, 100) == whole[..100]);
    let began = Instant::now();
    while link.held() < 30 << 20 && began.elapsed() < Duration::from_secs(5) { rest(20) }
    // It stops there by itself.
    rest(300);
    assert!(site.asked.load(SeqCst) == 1 && !link.repeats(), "{:?}", site.ranges.lock().unwrap());
    assert!((30 << 20..40 << 20).contains(&link.held()), "{}", link.held());
    for at in [20.0, 5.0, 33.0] { lands(&mut film, &whole, at).unwrap() }
    assert!(link.held() < 70 << 20);
    // It takes its time, and nobody asks again meanwhile.
    drop(film);
    site.thinks.store(2500, SeqCst);
    site.asked.store(0, SeqCst);
    let mut film = Film::open(&source(&site.torrent("film"), 0.0), &Stop::new()).unwrap();
    assert!(pictures(&mut film, 5) == whole[..5]);
    assert_eq!(site.asked.load(SeqCst), 1);
}
