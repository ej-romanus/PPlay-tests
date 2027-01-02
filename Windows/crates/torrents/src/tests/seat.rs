use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pplay_base::exec::{millis, run_until};
use pplay_logic::core::Url;

use super::{HASH, stats};
use crate::*;

/// Stands in for the engine, so nothing is downloaded.
struct Torrents {
    answer: RefCell<Result<TorrentStats, TorrentProblem>>,
    alive: Cell<bool>,
    /// Keeps `open` waiting, like a film that nobody has.
    holds: Cell<bool>,
    /// Keeps `close` waiting, like an engine that is slow to stop.
    stops_slowly: Cell<bool>,
    opened: Cell<usize>,
    closed: Cell<usize>,
    activity: RefCell<TorrentStats>,
}

#[derive(Clone)]
struct Source(Rc<Torrents>);

impl TorrentSource for Source {
    fn open(&self, magnet: &Magnet, _: Player) -> Later<Result<Torrent, TorrentProblem>> {
        let (this, magnet) = (self.0.clone(), magnet.clone());
        Box::pin(async move {
            this.opened.set(this.opened.get() + 1);
            while this.holds.get() { millis(1).await }
            Torrent::new(&this.answer.borrow().clone()?, magnet.file, Url::parse("http://127.0.0.1:1/x").unwrap())
        })
    }
    fn close(&self, _: Player) -> Later<()> {
        let this = self.0.clone();
        Box::pin(async move { while this.stops_slowly.get() { millis(1).await } this.closed.set(this.closed.get() + 1) })
    }
    fn answers(&self) -> Later<bool> { let alive = self.0.alive.get(); Box::pin(async move { alive }) }
    fn activity(&self, _: &Magnet) -> Later<Option<TorrentStats>> { let activity = self.0.activity.borrow().clone(); Box::pin(async move { Some(activity) }) }
}

type Found = Rc<RefCell<Vec<Result<Torrent, TorrentProblem>>>>;

struct Scene { torrents: Rc<Torrents>, seat: TorrentSeat, magnet: Magnet, found: Found }

fn scene() -> Scene {
    let torrents = Rc::new(Torrents {
        answer: RefCell::new(Ok(stats(&["Film.mkv"]))), alive: Cell::new(true), holds: Cell::default(), stops_slowly: Cell::default(), opened: Cell::default(),
        closed: Cell::default(), activity: RefCell::new(TorrentStats { peers: 3, ..TorrentStats::default() }),
    });
    Scene { seat: TorrentSeat::new(Rc::new(Source(torrents.clone()))), torrents, magnet: Magnet::read(HASH).unwrap(), found: Found::default() }
}

impl Scene {
    fn find(&self) { let found = self.found.clone(); self.seat.find(&self.magnet, move |torrent| found.borrow_mut().push(torrent)) }
    async fn play(&self) { self.find(); wait(|| self.found.borrow().len() == 1).await }
}

async fn wait(until: impl Fn() -> bool) {
    for _ in 0..2000 { if until() { return } millis(1).await }
    assert!(until());
}

#[test]
fn opens_what_the_engine_serves() {
    run_until(async {
        let mut scene = scene();
        scene.find();
        assert!(scene.seat.is_finding());
        wait(|| !scene.found.borrow().is_empty()).await;
        assert!(!scene.seat.is_finding());
        let torrent = scene.found.borrow_mut().remove(0).unwrap();
        let (film, url) = torrent.play(&mut scene.magnet).unwrap();
        assert_eq!((url.as_str(), film.title().as_str()), ("http://127.0.0.1:1/x/0", "Film"));
        assert_eq!(scene.seat.activity(&scene.magnet).await.unwrap().peers, 3);
    });
}

#[test]
fn closing_stops_the_search() {
    run_until(async {
        let Scene { torrents, seat, magnet, found } = scene();
        torrents.holds.set(true);
        seat.find(&magnet, { let found = found.clone(); move |torrent| found.borrow_mut().push(torrent) });
        wait(|| torrents.opened.get() == 1).await;
        drop(seat);
        wait(|| torrents.closed.get() == 1).await;
        torrents.holds.set(false);
        millis(20).await;
        assert!(found.borrow().is_empty());
    });
}

#[test]
fn tries_again_after_failing() {
    run_until(async {
        let scene = scene();
        *scene.torrents.answer.borrow_mut() = Err(TorrentProblem::Nobody);
        scene.play().await;
        assert_eq!(scene.found.borrow()[0], Err(TorrentProblem::Nobody));
        *scene.torrents.answer.borrow_mut() = Ok(stats(&["Film.mkv"]));
        scene.find();
        wait(|| scene.found.borrow().len() == 2).await;
        assert!(scene.found.borrow()[1].is_ok());
    });
}

#[test]
fn says_that_the_device_is_full() {
    run_until(async {
        let scene = scene();
        assert_eq!(scene.seat.reason(&scene.magnet).await, None);
        scene.torrents.activity.borrow_mut().error = Some("No room.".into());
        assert_eq!(scene.seat.reason(&scene.magnet).await.as_deref(), Some("No room."));
    });
}

#[test]
fn sleeps_while_paused_out_of_sight() {
    run_until(async {
        let scene = scene();
        scene.play().await;
        assert!(!scene.seat.rest(true, Stage::Ready, true, false));
        millis(20).await;
        assert_eq!(scene.torrents.closed.get(), 0);
        assert!(scene.seat.rest(true, Stage::Ready, false, false));
        assert!(!scene.seat.rest(true, Stage::Ready, false, false), "once is enough");
        wait(|| scene.torrents.closed.get() == 1).await;
        assert!(scene.seat.wakes(Stage::Ready) && scene.seat.wakes(Stage::Opening));
        assert!(!scene.seat.wakes(Stage::Ended) && !scene.seat.wakes(Stage::Failed));
        scene.find();
        assert!(!scene.seat.is_asleep() && !scene.seat.wakes(Stage::Ready));
        wait(|| scene.found.borrow().len() == 2).await;
    });
}

#[test]
fn rests_only_out_of_sight() {
    run_until(async {
        for (is_away, stage, plays, in_small_window, rests) in [
            (false, Stage::Ready, false, false, false), (true, Stage::Ready, true, false, false), (true, Stage::Ready, false, false, true),
            (true, Stage::Opening, true, false, true), (true, Stage::Ended, true, false, true), (true, Stage::Failed, true, false, true),
            (true, Stage::Ready, false, true, false),
        ] {
            assert_eq!(scene().seat.rest(is_away, stage, plays, in_small_window), rests, "{is_away} {stage:?} {plays} {in_small_window}");
        }
    });
}

#[test]
fn waits_for_the_stop_before_it_opens_again() {
    run_until(async {
        let scene = scene();
        scene.play().await;
        scene.torrents.stops_slowly.set(true);
        scene.seat.rest(true, Stage::Ready, false, false);
        // Called off and begun anew, it still waits.
        scene.find();
        scene.find();
        millis(20).await;
        assert_eq!(scene.torrents.opened.get(), 1);
        scene.torrents.stops_slowly.set(false);
        wait(|| scene.torrents.opened.get() == 2).await;
        assert_eq!(scene.torrents.closed.get(), 1);
    });
}

#[test]
fn opens_again_when_the_engine_was_cut_off() {
    run_until(async {
        let scene = scene();
        scene.play().await;
        let lost = Rc::new(Cell::new(0));
        let look = || { let lost = lost.clone(); scene.seat.look_after(move || lost.set(lost.get() + 1)) };
        look();
        millis(20).await;
        assert_eq!(lost.get(), 0);
        scene.torrents.alive.set(false);
        look();
        wait(|| lost.get() == 1).await;
        assert!(scene.seat.wakes(Stage::Ready));
        // Not while it is looking for the film anyway.
        scene.torrents.holds.set(true);
        scene.find();
        look();
        millis(20).await;
        assert_eq!(lost.get(), 1);
    });
}
