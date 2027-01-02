//! Sites whose requests hang now and then. On an iPad each hung request once stopped the film for 13 seconds.

use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

use pplay_reel::{Fault, Stop};

use super::site::{Site, film};
use crate::store::{Origin, Reader, Store};
use crate::{Link, Source};

struct Bytes { reader: Reader, store: Arc<Store>, link: Link, stop: Stop }

fn open(link: &str) -> Bytes {
    let source = Source { url: link.into(), near: 100.0, ..Source::default() };
    let (link, stop) = (Link::new(&source), Stop::new());
    let store = Store::new(link.0.clone(), Origin::Net, &stop);
    link.0.reads(&store);
    Bytes { reader: Reader::new(store.clone(), &stop, Arc::default()), store, link, stop }
}
impl Bytes {
    fn read(&mut self, at: u64, count: usize) -> Result<Vec<u8>, Fault> {
        let mut all = vec![0; count];
        let mut come = 0;
        self.reader.place(at);
        while come < count { match self.reader.read(&mut all[come..])? { 0 => break, some => come += some } }
        all.truncate(come);
        Ok(all)
    }
}

#[test]
fn a_hung_request_is_asked_again_elsewhere() {
    let film = film("anime.mkv");
    let site = Site::new(film.clone());
    site.mutes.store(3, SeqCst);
    let mut longest = Duration::ZERO;
    let mut passed = 0;
    for turn in 0..4 {
        let mut bytes = open(&site.link("film"));
        for part in 0..3 {
            let (at, began) = ((turn + part * 4) * 150_000, Instant::now());
            bytes.store.leave(Some(at as u64));
            assert!(bytes.read(at as u64, 150_000).unwrap() == film[at..at + 150_000], "part {at} is another");
            longest = longest.max(began.elapsed());
        }
        passed += bytes.link.hung();
    }
    assert!(site.quiet.load(SeqCst) > 2 && passed > 1, "{} {passed}", site.quiet.load(SeqCst));
    assert!(longest < Duration::from_secs(5), "it waited for a request that hangs: {longest:?}");
}

#[test]
fn one_that_stops_in_the_middle_goes_on_elsewhere() {
    let film = film("anime.mkv");
    let site = Site::new(film.clone());
    site.halves.store(2, SeqCst);
    let mut bytes = open(&site.link("film"));
    for part in 0..4 {
        let (at, began) = (part * 500_000, Instant::now());
        assert!(bytes.read(at as u64, 500_000).unwrap() == film[at..at + 500_000]);
        assert!(began.elapsed() < Duration::from_secs(8), "it waited for one that had stopped");
    }
    assert!(site.quiet.load(SeqCst) > 0);
}

#[test]
fn it_says_how_a_silent_server_was_and_closing_takes_no_time() {
    let site = Site::new(film("anime.mkv"));
    site.mutes.store(1, SeqCst);
    let mut bytes = open(&site.link("film"));
    let (link, stop) = (bytes.link.clone(), bytes.stop.clone());
    let other = std::thread::spawn(move || (bytes.read(0, 1000), Instant::now()));
    std::thread::sleep(Duration::from_millis(1800));
    assert!(link.asking() && !link.has_answered() && link.silent_for() > Duration::from_millis(1500));
    assert!(link.account().contains("asked again") && !link.explain().contains("localhost"));
    let stopped = Instant::now();
    stop.turn_on();
    let (result, when) = other.join().unwrap();
    assert_eq!(result, Err(Fault::Stopped));
    assert!(when - stopped < Duration::from_millis(50));
    assert_eq!(link.silent_for(), Duration::ZERO);
}

#[test]
fn a_film_goes_on_at_a_new_address() {
    let film = film("anime.mkv");
    let (old, site, other) = (Site::new(film.clone()), Site::new(film.clone()), Site::new([&film[..], &[0; 1000]].concat()));
    let mut bytes = open(&old.link("film"));
    bytes.store.lock().length = None;
    assert!(bytes.read(0, 100_000).unwrap() == film[..100_000]);
    old.mutes.store(1, SeqCst); // from now on it answers nobody
    let mut part = |from: usize, to: &str, wakes: Option<&Site>| {
        bytes.store.lock().stretches.clear();
        let (link, source) = (bytes.link.clone(), Source { url: to.into(), ..Source::default() });
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                assert!(link.asking() && link.silent_for() > Duration::from_millis(1500));
                link.renew(&source);
                std::thread::sleep(Duration::from_secs(2));
                if let Some(site) = wakes { site.mutes.store(0, SeqCst) }
            });
            let began = Instant::now();
            assert!(bytes.read(from as u64, 100_000).unwrap() == film[from..from + 100_000], "it isn’t what is at {from}");
            assert!(began.elapsed() < Duration::from_secs(12));
        });
    };
    part(700_000, &site.link("film"), None);
    assert!(site.asked.load(SeqCst) > 0);
    // One that leads to another file isn't used, and the one before it counts again.
    site.mutes.store(1, SeqCst);
    part(1_400_000, &other.link("film"), Some(&site));
    assert!(other.asked.load(SeqCst) > 0);
    // Nor is one that says no.
    let closed = Site::new(film.clone());
    closed.refusals.store(1000, SeqCst);
    site.mutes.store(1, SeqCst);
    part(2_000_000, &closed.link("film"), Some(&site));
    assert!(closed.refusals.load(SeqCst) < 1000);
}

#[test]
fn closed_films_leave_nothing_open() {
    let (silent, site) = (Site::new(film("anime.mkv")), Site::new(film("anime.mkv")));
    silent.mutes.store(1, SeqCst);
    let mut left = Vec::new();
    for turn in 0..20 {
        let mut bytes = open(&if turn % 2 == 0 { silent.link("a") } else { site.link("a") });
        bytes.store.fetch(300_000, 500_000);
        if turn % 2 == 1 { bytes.read(0, 100_000).unwrap(); } else { std::thread::sleep(Duration::from_millis(50)) }
        left.push((Arc::downgrade(&bytes.store), Arc::downgrade(&bytes.link.0)));
    }
    for _ in 0..50 { if left.iter().all(|(store, link)| store.strong_count() + link.strong_count() == 0) {
        return } std::thread::sleep(Duration::from_millis(20)) }
    panic!("some are still there");
}

#[test]
fn what_a_server_says_is_told() {
    let site = Site::new(film("anime.mkv"));
    site.says.store(404, SeqCst);
    let mut bytes = open(&site.link("film"));
    let began = Instant::now();
    assert_eq!(bytes.read(0, 1000), Err(Fault::Refused(404)));
    assert!(began.elapsed() < Duration::from_secs(4));
    site.says.store(0, SeqCst);
    site.refusals.store(1, SeqCst);
    assert_eq!(bytes.read(0, 1000).unwrap().len(), 1000);
    // Nobody is there at all.
    assert_eq!(open("http://localhost:1/film").read(0, 1000), Err(Fault::Silent));
}
