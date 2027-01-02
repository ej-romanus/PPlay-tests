//! What a player does with its torrent, from App/Player/PlayerModel.swift: everything there that only torrents need.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pplay_base::{Task, spawn, tr_known};
use tokio::sync::watch;

use crate::{Magnet, Player, Torrent, TorrentProblem, TorrentSource, TorrentStats};

/// How far the player is with its film.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage { Opening, Ready, Ended, Failed }

/// One player's place at the engine. The engine is let go when this is dropped.
pub struct TorrentSeat(Rc<Inside>);

struct Inside {
    source: Rc<dyn TorrentSource>,
    player: Player,
    finding: RefCell<Option<Task>>,
    /// The last stop, until the engine is done with it.
    stopping: RefCell<Option<watch::Receiver<bool>>>,
    /// The torrent was stopped because the app is away.
    is_asleep: Cell<bool>,
}

impl TorrentSeat {
    pub fn new(source: Rc<dyn TorrentSource>) -> TorrentSeat {
        TorrentSeat(Rc::new(Inside {
            source, player: Player::new(), finding: RefCell::default(), stopping: RefCell::default(), is_asleep: Cell::new(false),
        }))
    }

    /// Looks for the torrent's files, and hands over what it found, unless it is called off before that. Searching again calls off the search before.
    pub fn find(&self, magnet: &Magnet, found: impl FnOnce(Result<Torrent, TorrentProblem>) + 'static) {
        self.call_off();
        self.0.is_asleep.set(false);
        let (inside, magnet) = (self.0.clone(), magnet.clone());
        let task = spawn(async move {
            // The engine could otherwise hear about the stop last, and end this search too.
            let stopping = inside.stopping.borrow().clone();
            if let Some(mut stopping) = stopping { let _ = stopping.wait_for(|is_over| *is_over).await; }
            let torrent = inside.source.open(&magnet, inside.player).await;
            *inside.finding.borrow_mut() = None;
            // Whoever gets it may look for another one at once.
            drop(inside);
            found(torrent);
        });
        *self.0.finding.borrow_mut() = Some(task);
    }

    /// Whether the files aren't known yet. Until then, what the player says is about the film before.
    pub fn is_finding(&self) -> bool { self.0.finding.borrow().is_some() }

    /// Whether the torrent was stopped because the app is away. What the player says meanwhile is about that and doesn't count.
    pub fn is_asleep(&self) -> bool { self.0.is_asleep.get() }

    fn call_off(&self) { let task = self.0.finding.borrow_mut().take(); if let Some(task) = task { task.cancel() } }

    /// Calls off the search and lets go of the engine.
    pub fn stop(&self) {
        self.call_off();
        let (is_over, stopping) = watch::channel(false);
        *self.0.stopping.borrow_mut() = Some(stopping);
        let closing = self.0.source.close(self.0.player);
        spawn(async move { closing.await; let _ = is_over.send(true); });
    }

    /// While nobody sees the film and it doesn't play, the torrent stops: others would get parts of it for nothing. It goes on for as long as the film
    /// plays or stands in the small window. To be asked as the viewer leaves, and while they are away when the film pauses, ends or fails, or leaves the
    /// small window. Not when it opens: the keys of a keyboard can start it out of sight.
    /// - Returns: whether it stopped just now.
    pub fn rest(&self, is_away: bool, stage: Stage, plays: bool, in_small_window: bool) -> bool {
        // Nothing starts to play out of sight, so one that is still opening stops too, and opens again on return.
        let is_idle = stage != Stage::Ready || !plays;
        if !is_away || !is_idle || in_small_window || self.is_asleep() { return false }
        self.0.is_asleep.set(true);
        self.stop();
        true
    }

    /// The viewer is back: whether the film has to be opened again where it was. One that ended or failed waits for the viewer.
    pub fn wakes(&self, stage: Stage) -> bool { self.is_asleep() && matches!(stage, Stage::Opening | Stage::Ready) }

    /// The viewer is back, and the torrent was never stopped. Calls `lost` if the engine is gone all the same, as after the PC slept.
    pub fn look_after(&self, lost: impl FnOnce() + 'static) {
        if self.is_asleep() { return }
        let (answers, inside) = (self.0.source.answers(), Rc::downgrade(&self.0));
        spawn(async move {
            if answers.await { return }
            let Some(inside) = inside.upgrade() else { return };
            if inside.finding.borrow().is_some() || inside.is_asleep.get() { return }
            inside.is_asleep.set(true);
            drop(inside);
            lost();
        });
    }

    /// How many people send it, and how fast.
    pub fn activity(&self, magnet: &Magnet) -> impl Future<Output = Option<TorrentStats>> + use<> { self.0.source.activity(magnet) }

    /// The engine can know better what went wrong than the player, such as that the disk is full. In the viewer's language.
    pub fn reason(&self, magnet: &Magnet) -> impl Future<Output = Option<String>> + use<> {
        let activity = self.0.source.activity(magnet);
        async move { activity.await?.error.map(|why| tr_known(&why)) }
    }
}

impl Drop for TorrentSeat { fn drop(&mut self) { self.stop() } }
