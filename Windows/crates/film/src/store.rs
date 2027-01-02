//! Hands out a film's bytes in any order, and fetches them in stretches that grow while they are read one after another. A film that is read straight through
//! needs few requests this way, and one that is searched fetches little for nothing. What is ahead comes by itself, up to a goal, and what was just read stays
//! for a while. Nobody here looks again and again: whoever waits sleeps until what they wait for has come.

use std::collections::VecDeque;
use std::fs::File;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use pplay_base::net::{Bytes, Work, go};
use pplay_reel::ff;
use pplay_reel::{Fault, Stop, Wakes, held};
use tokio::sync::Notify;

use crate::disk::{self, Disk};
use crate::link::Inner;

pub(crate) const FIRST: u64 = 512 << 10;
pub(crate) const MOST: u64 = 12 << 20;
/// So much is held at once until the film is open.
const HELD: u64 = 48 << 20;
/// The end of the file, where most films have their index.
const END: u64 = 1 << 20;
/// Of what comes only in order, how much stays behind and waits ahead.
const FLOW_BEHIND: u64 = 1 << 20;
const FLOW_AHEAD: u64 = 16 << 20;
/// A film that a server only hands out whole stays in memory up to this size, and goes to the disk beyond.
const IN_MEMORY: u64 = 96 << 20;
/// What is further away than this in such a one isn't waited for while the film is opened.
const NEAR_ENOUGH: u64 = 32 << 20;
/// Where nobody has said yet where that is.
const UNKNOWN: u64 = u64::MAX;

/// A part of the file that is there, or on its way.
pub(crate) struct Stretch {
    pub id: u32,
    /// What is there lies from `at` to before `have`, and more is to come up to `to`.
    at: u64, have: u64, to: u64,
    /// Where it was asked for, which `at` leaves behind as it lets go of what was read.
    from: u64,
    pieces: VecDeque<(u64, Bytes)>,
    is_over: bool,
    /// When it was read from last, by counting.
    used: u64,
    began: Instant,
    /// The server has said yes to it.
    is_answered: bool,
    /// Something else is read now. It goes as soon as that comes.
    is_left: bool,
    /// Why no more of it came.
    fault: Option<Fault>,
    work: Option<Work>,
}
impl Stretch {
    fn has(&self, at: u64) -> bool { at >= self.at && at < self.have }
    /// Bytes a second.
    fn pace(&self) -> f64 { (self.have.saturating_sub(self.from)) as f64 / self.began.elapsed().as_secs_f64().max(0.05) }
    fn held(&self) -> u64 { self.have - self.at }
    /// From a place on. It has to be there.
    fn pieces_from(&self, at: u64) -> impl Iterator<Item = &(u64, Bytes)> {
        let first = self.pieces.partition_point(|(start, piece)| start + piece.len() as u64 <= at);
        self.pieces.range(first..)
    }
}

/// How the bytes come.
enum Way {
    /// Any part can be asked for.
    Parts,
    /// In order, and nobody knows how many there are. `keeps`: it can be read again from anywhere, as it is small.
    Flow { keeps: bool },
    /// The server only hands out all of it, from the start. It goes to the disk, and is read from there.
    Disk { file: Arc<File> },
}

pub(crate) struct All {
    pub stretches: Vec<Stretch>,
    pub length: Option<u64>,
    way: Way,
    /// Where it is read now, and whether somebody waits for that.
    at: u64, is_waiting: bool,
    /// Where the film itself is read, as its index is read elsewhere beside that.
    film_at: u64,
    /// How much is fetched ahead, and how much stays behind.
    ahead: u64, behind: u64,
    /// Once the film is open it loads ahead. Until then it is searched.
    is_open: bool,
    /// Fetches the end as soon as the server gives its first sign. A server can take more than a second to answer each request, and it would only be asked
    /// once the start has been read.
    pub wants_end: bool,
    /// The same for the part that is probably read after the start and the index. See places.rs.
    pub expected: Option<(u64, u64)>,
    end: Option<u32>,
    uses: u64, ids: u32,
    is_closed: bool,
    /// How long the file was the last time, as long as no answer has shown that it is still the same. And whether it isn't.
    was: Option<u64>, is_other: bool,
    /// Places that are read as something else. See matroska.rs.
    masks: Vec<(u64, Vec<u8>)>,
}

pub(crate) enum Origin { Net, Disk(Disk) }

pub(crate) struct Store {
    pub link: Arc<Inner>,
    all: Mutex<All>,
    changed: Condvar,
    /// There is room again for what only comes in order.
    room: Notify,
    origin: Origin,
    /// Any answer will do, also one that holds all of it: a piece of a list, or the list.
    pub is_piece: bool,
    /// What of a piece is wanted ends here, or where it ends.
    to: Option<u64>,
    /// What is read while the film opens, for the next time. And whether anybody still writes that down.
    seen: Mutex<Vec<(u64, u64)>>, is_noted: AtomicBool,
}
impl Wakes for Store { fn wake(&self) { drop(held(&self.all)); self.changed.notify_all() } }

/// What a job still has to bring.
pub(crate) struct Wanted { pub from: u64, pub to: Option<u64> }

impl Store {
    pub fn new(link: Arc<Inner>, origin: Origin, stop: &Stop) -> Arc<Store> { Store::made(link, origin, false, None, stop) }
    /// - `to`: the first byte of it that isn't wanted any more.
    pub fn piece(link: Arc<Inner>, to: Option<u64>, stop: &Stop) -> Arc<Store> { Store::made(link, Origin::Net, true, to, stop) }
    fn made(link: Arc<Inner>, origin: Origin, is_piece: bool, to: Option<u64>, stop: &Stop) -> Arc<Store> {
        let length = match &origin { Origin::Disk(disk) => Some(disk.length()), Origin::Net => None };
        let store = Arc::new(Store {
            link, changed: Condvar::new(), room: Notify::new(), origin, is_piece, to, seen: Mutex::default(), is_noted: AtomicBool::new(false),
            all: Mutex::new(All {
                stretches: Vec::new(), length, way: Way::Parts, at: 0, is_waiting: false, film_at: 0, ahead: MOST, behind: MOST, is_open: false, wants_end: false,
                    expected: None, end: None, uses: 0,
                ids: 0, is_closed: false, was: None, is_other: false, masks: Vec::new(),
            }),
        });
        stop.wakes(&store);
        store
    }
    pub fn lock(&self) -> MutexGuard<'_, All> { held(&self.all) }
    fn is_file(&self) -> bool { matches!(self.origin, Origin::Disk(_)) }

    /// Ends all that is on its way. Nobody reads any more.
    pub fn close(&self) {
        let mut all = self.lock();
        all.is_closed = true;
        let gone = std::mem::take(&mut all.stretches);
        drop(all);
        drop(gone);
        self.changed.notify_all();
    }

    // For whoever opens the film

    pub fn note_seen(&self) { self.is_noted.store(true, Relaxed) }
    fn sees(&self, from: u64, count: usize) {
        let (mut seen, to) = (held(&self.seen), from + count as u64);
        match seen.last_mut() { Some(last) if last.1 == from => last.1 = to, _ => seen.push((from, to)) }
    }
    /// Which parts were read until now, put together where they meet.
    pub fn take_seen(&self) -> Vec<(u64, u64)> {
        self.is_noted.store(false, Relaxed);
        let mut seen = std::mem::take(&mut *held(&self.seen));
        seen.sort_unstable();
        let mut all: Vec<(u64, u64)> = Vec::new();
        for (from, to) in seen { match all.last_mut() { Some(last) if from <= last.1 => last.1 = last.1.max(to), _ => all.push((from, to)) } }
        all
    }
    pub fn mask(&self, at: u64, bytes: Vec<u8>) { self.lock().masks.push((at, bytes)) }
    /// It was so long the last time, and what is put into it is from then. That counts until an answer says otherwise.
    pub fn recalls(&self, length: u64) { let mut all = self.lock(); (all.length, all.was) = (Some(length), Some(length)) }
    /// It is another file than the last time, so nothing that was read counts.
    pub fn is_other(&self) -> bool { self.lock().is_other }
    /// A part that is known from the last time.
    pub fn put(self: &Arc<Self>, at: u64, bytes: Vec<u8>) {
        let mut all = self.lock();
        let (id, to) = (all.next_id(), at + bytes.len() as u64);
        all.stretches.push(Stretch {
            id, at, have: to, to, from: at, pieces: VecDeque::from([(at, Bytes::from(bytes))]), is_over: true, used: 0, began: Instant::now(),
                is_answered: true, is_left: false, fault: None, work: None,
        });
    }
    /// A part that is there already.
    pub fn take(&self, at: u64, to: u64) -> Option<Vec<u8>> {
        let all = self.lock();
        let mut bytes = Vec::with_capacity((to - at) as usize);
        while at + (bytes.len() as u64) < to {
            let now = at + bytes.len() as u64;
            let stretch = all.stretches.iter().find(|one| one.has(now))?;
            for (start, piece) in stretch.pieces_from(now) {
                let inside = (at + bytes.len() as u64 - start) as usize;
                bytes.extend_from_slice(&piece[inside..]);
                if at + bytes.len() as u64 >= to { break }
            }
        }
        bytes.truncate((to - at) as usize);
        Some(bytes)
    }
    /// Starts to fetch a part that will be read soon.
    pub fn fetch(self: &Arc<Self>, at: u64, size: u64) {
        let mut all = self.lock();
        if all.stretches.iter().any(|one| at >= one.at && at < one.to) { return }
        all.start(self, at, size);
    }
    /// The same from a place to the end, if that isn't far.
    pub fn fetch_rest(self: &Arc<Self>, at: u64) {
        let Some(length) = self.length() else { return };
        if length > at && length - at <= HELD / 2 { self.fetch(at, length - at) }
    }
    /// The same bytes for somebody who reads somewhere else for a while.
    pub fn another(&self, stop: &Stop) -> Arc<Store> {
        let origin = match &self.origin { Origin::Disk(disk) => Origin::Disk(disk.clone()), Origin::Net => Origin::Net };
        let store = Store::new(self.link.clone(), origin, stop);
        let mut all = store.lock();
        (all.length, all.is_open) = (self.length(), true);
        drop(all);
        store
    }
    /// From here on it is played, and loads ahead: so many bytes, and so many stay behind.
    pub fn goes_on(self: &Arc<Self>, ahead: u64, behind: u64) {
        let mut all = self.lock();
        (all.ahead, all.behind, all.is_open) = (ahead, behind, true);
        all.wants_end = false;
        all.expected = None;
        all.plan(self);
    }
    /// The next thing that is read is somewhere else. What is on its way for another place would only take up the line, and a stretch that brings this one goes
    /// on.
    pub fn leave(&self, for_place: Option<u64>) {
        let mut all = self.lock();
        if !matches!(all.way, Way::Parts) { return }
        // PPlay's own torrent server wants to hear of the new place before the old one ends, or it lets go of those who send it.
        let waits = self.link.is_here;
        for one in &mut all.stretches {
            if !one.is_over && !for_place.is_some_and(|at| at >= one.at && at <= one.have + FIRST && at < one.to) { one.is_left = true }
        }
        if !waits { all.let_go() }
    }

    pub fn is_busy(&self) -> bool { self.lock().stretches.iter().any(|one| !one.is_over) }
    pub fn held(&self) -> u64 { self.lock().stretches.iter().map(Stretch::held).sum() }
    /// How far it has come from where the film is read, and how long the file is.
    pub fn reach(&self) -> (u64, u64, Option<u64>) { let all = self.lock(); let at = all.film_at; (at, all.edge(at), all.length) }
    pub fn length(&self) -> Option<u64> { self.lock().length }
    pub fn can_jump(&self) -> bool { !matches!(self.lock().way, Way::Flow { keeps: false }) }
    pub fn is_flow(&self) -> bool { matches!(self.lock().way, Way::Flow { .. }) }
    pub fn is_open(&self) -> bool { self.lock().is_open }

    // For a job

    /// What it still has to bring. `None` once nobody wants any of it.
    pub fn wanted(&self, id: u32) -> Option<Wanted> {
        let all = self.lock();
        let one = all.stretches.iter().find(|one| one.id == id && !one.is_over)?;
        if one.at == UNKNOWN { return Some(Wanted { from: UNKNOWN, to: None }) }
        if one.have >= one.to { return None }
        Some(Wanted { from: one.have, to: Some(one.to).filter(|to| *to != UNKNOWN) })
    }
    /// The server has said yes, and how long the file is, if it knows that. `from` is where the answer begins.
    pub fn answered(self: &Arc<Self>, id: u32, from: u64, to: u64, total: Option<u64>) {
        let mut all = self.lock();
        if let Some(total) = total { all.learn_length(total) }
        if let Some(one) = all.stretches.iter_mut().find(|one| one.id == id) {
            if one.at == UNKNOWN { (one.at, one.have, one.from, one.to) = (from, from, from, to) }
            one.is_answered = true;
        }
        if let Some(one) = all.stretches.iter_mut().find(|one| one.id == id) { one.is_left = false }
        all.let_go();
        all.look_ahead(self, total);
        if all.is_waiting || all.is_other { self.changed.notify_all() }
    }
    /// It is known where the film really is, and the first answer from there is still to come.
    pub fn placed(self: &Arc<Self>) { self.lock().look_ahead(self, None) }

    /// Something came. Whether more is wanted.
    pub fn brings(self: &Arc<Self>, id: u32, mut bytes: Bytes) -> bool {
        let mut all = self.lock();
        let all = &mut *all;
        let Some(place) = all.stretches.iter().position(|one| one.id == id) else { return false };
        let one = &mut all.stretches[place];
        if one.is_over { return false }
        bytes.truncate((one.to - one.have).min(usize::MAX as u64) as usize);
        if bytes.is_empty() { return one.have < one.to }
        let (start, end) = (one.have, one.have + bytes.len() as u64);
        one.pieces.push_back((start, bytes));
        one.have = end;
        one.is_over = end >= one.to;
        let (goes_on, near) = (!one.is_over, one.to - end < MOST / 2);
        if near || !goes_on { all.plan(self) }
        // Whoever waits for the end can tell from its first bytes whether the rest would take longer than asking for the very place.
        let begins = all.end == Some(id) && start == all.stretches.get(place).map_or(0, |one| one.from);
        if all.is_waiting && (all.at >= start && all.at < end || begins) { self.changed.notify_all() }
        goes_on
    }
    /// It brings no more. Without a fault that is all there is.
    pub fn ends(self: &Arc<Self>, id: u32, fault: Option<Fault>) {
        let mut all = self.lock();
        let is_flow = matches!(all.way, Way::Flow { .. });
        if let Some(one) = all.stretches.iter_mut().find(|one| one.id == id) {
            one.is_over = true;
            one.to = one.have;
            let have = one.have;
            one.fault = fault.clone();
            if fault.is_none() && (is_flow || all.length.is_none()) && have != UNKNOWN { all.length = Some(have) }
        }
        // It can't do that, or not while it sends the start.
        if all.end == Some(id) && fault.is_some() { all.stretches.retain(|one| one.id != id) }
        // Nobody reads what is empty.
        all.stretches.retain(|one| !one.is_over || one.have > one.at || one.fault.is_some() || is_flow);
        self.changed.notify_all();
    }
    /// For what only comes in order: waits until there is room for more.
    pub async fn room(&self, id: u32) {
        loop {
            let waits = self.room.notified();
            tokio::pin!(waits);
            waits.as_mut().enable();
            {
                let all = self.lock();
                let most = match all.way {
                    Way::Flow { keeps: false } => FLOW_AHEAD,
                    Way::Parts if self.link.is_here => all.ahead,
                    _ => return,
                };
                let Some(one) = all.stretches.iter().find(|one| one.id == id) else { return };
                if one.have.saturating_sub(all.at.max(one.at)) < most { return }
            }
            waits.await;
        }
    }

    /// The server sends all of the file, whatever it is asked for. The answer to `id` is the one that counts from here on.
    /// - Gives: whether that can be read at all.
    pub fn comes_whole(&self, id: u32, total: Option<u64>) -> bool {
        let mut all = self.lock();
        let gone: Vec<Stretch>;
        {
            let all = &mut *all;
            all.way = match total {
                Some(total) if total > IN_MEMORY && !self.is_piece => match disk::scratch(total) {
                    Some(file) => Way::Disk { file: Arc::new(file) },
                    None => return false,
                },
                Some(_) => Way::Flow { keeps: true },
                None => Way::Flow { keeps: self.is_piece },
            };
            if let Some(total) = total { all.learn_length(total); all.length = Some(total) }
            (all.wants_end, all.expected) = (false, None);
            let (mine, others) = std::mem::take(&mut all.stretches).into_iter().partition(|one| one.id == id);
            (all.stretches, gone) = (mine, others);
            if let Some(one) = all.stretches.first_mut() {
                (one.at, one.have, one.from, one.to, one.is_answered, one.is_over) = (0, 0, 0, total.unwrap_or(UNKNOWN), true, false);
                one.pieces.clear();
            }
        }
        drop(all);
        drop(gone);
        self.changed.notify_all();
        true
    }
    /// Where the next piece of it goes, if it goes to the disk.
    pub fn disk(&self) -> Option<Arc<File>> { match &self.lock().way { Way::Disk { file } => Some(file.clone()), _ => None } }
    /// So much of it is on the disk now.
    pub fn is_on_disk(&self, id: u32, have: u64) -> bool {
        let mut all = self.lock();
        let (at, is_waiting) = (all.at, all.is_waiting);
        let Some(one) = all.stretches.iter_mut().find(|one| one.id == id) else { return false };
        one.have = have;
        one.is_over = have >= one.to;
        if is_waiting && at < have { self.changed.notify_all() }
        !one.is_over
    }
}

impl All {
    /// Ends what is on its way for another place. What has come of it stays.
    fn let_go(&mut self) {
        for one in &mut self.stretches { if one.is_left { (one.work, one.is_over, one.is_left, one.to) = (None, true, false, one.have) } }
        self.stretches.retain(|one| !one.is_over || one.have > one.at || one.fault.is_some());
    }
    fn next_id(&mut self) -> u32 { self.ids += 1; self.ids }
    fn learn_length(&mut self, total: u64) {
        if let Some(was) = self.was.take() && was != total { self.is_other = true }
        if self.length.is_some() { return }
        self.length = Some(total);
        for one in &mut self.stretches { if one.at != UNKNOWN { one.to = one.to.min(total).max(one.have); if one.have >= one.to { one.is_over = true } } }
    }
    /// How far it has come without a gap from a place on.
    fn edge(&self, from: u64) -> u64 {
        let mut edge = from;
        while let Some(next) = self.stretches.iter().filter(|one| one.has(edge)).map(|one| one.have).max() { edge = next }
        edge
    }
    /// Asks for the end of a file that is there, and for what is expected.
    fn look_ahead(&mut self, store: &Arc<Store>, length: Option<u64>) {
        if self.is_closed || !matches!(self.way, Way::Parts) { return }
        if std::mem::take(&mut self.wants_end) {
            match length {
                // All of that is here soon.
                Some(length) if length < 8 << 20 => {}
                Some(length) => self.end = Some(self.start(store, length - END, END)),
                None => {
                    let id = self.next_id();
                    self.end = Some(id);
                    self.spawn(store, id, UNKNOWN, UNKNOWN);
                }
            }
        }
        if let Some((from, size)) = self.expected.take()
            && length.is_none_or(|length| from < length) && !self.stretches.iter().any(|one| from >= one.at && from < one.to) { self.start(store, from, size); }
    }

    fn start(&mut self, store: &Arc<Store>, at: u64, size: u64) -> u32 {
        let id = self.next_id();
        let length = self.length.unwrap_or(UNKNOWN);
        let mut to = at.saturating_add(size).min(length);
        for one in &self.stretches { if one.at > at && one.at != UNKNOWN { to = to.min(one.at) } }
        // PPlay's own torrent server looks ahead from each open request, and wants one for all that is read. It waits when nobody takes more.
        if store.link.is_here && !store.is_file() { to = length }
        // Nobody reads just a part of a piece.
        if store.is_piece { to = store.to.unwrap_or(length).min(length).max(at + 1) }
        self.spawn(store, id, at, to);
        id
    }
    fn spawn(&mut self, store: &Arc<Store>, id: u32, at: u64, to: u64) {
        self.uses += 1;
        // The reader goes before what is only read ahead, where something has to go.
        let work = match &store.origin {
            Origin::Net => Some(go(crate::link::run(store.clone(), id))),
            Origin::Disk(disk) => { disk.ask(Arc::downgrade(store), id); None }
        };
        self.stretches.push(Stretch {
            id, at, have: at, to, from: at, pieces: VecDeque::new(), is_over: false, used: self.uses, began: Instant::now(), is_answered: false,
                is_left: false, fault: None, work,
        });
        self.make_room();
    }

    /// Fetches what is next, if there is room for it and the line is about to have nothing to do.
    fn plan(&mut self, store: &Arc<Store>) {
        if !matches!(self.way, Way::Parts) || self.is_closed || store.is_piece || store.link.is_here && !store.is_file() { return }
        let Some(length) = self.length else { return };
        let (at, mut end, mut last) = (self.at, self.at, None);
        loop {
            let next = self.stretches.iter().enumerate().filter(|(_, one)| end >= one.at && end < one.to).max_by_key(|(_, one)| one.to);
            let Some((place, one)) = next else { break };
            (end, last) = (one.to, Some(place));
        }
        let Some(last) = last.map(|last| &self.stretches[last]) else { return };
        if end >= length { return }
        let busy = self.stretches.iter().filter(|one| !one.is_over).count();
        if busy >= if store.link.is_crowded() || store.is_file() { 1 } else { 2 } { return }
        let size = (last.to - last.from) * 4;
        let size = if self.is_open {
            // In steps of a quarter, so that the line rests in between.
            let step = (self.ahead / 4).clamp(FIRST, MOST);
            if end - at + step > self.ahead { return }
            // The next one is asked for as soon as what is left takes no longer than an answer.
            if !last.is_over && last.to - last.have > ((last.pace() * store.link.usual_answer() * 1.5) as u64).clamp(128 << 10, 4 << 20) { return }
            size.clamp(FIRST, step)
        } else {
            // It starts early enough that nobody waits for it, and no earlier: most of what is searched isn't read on.
            if at.saturating_sub(last.from) < (last.to - last.from) / 2 { return }
            size.clamp(FIRST, MOST)
        };
        self.start(store, end, size);
    }

    /// Lets go of what was read a while ago, and of what was read elsewhere, the oldest first.
    fn make_room(&mut self) {
        if !matches!(self.way, Way::Parts | Way::Flow { keeps: false }) { return }
        let is_flow = matches!(self.way, Way::Flow { .. });
        let behind = if is_flow { FLOW_BEHIND } else { self.behind };
        let at = self.at;
        if self.is_open || is_flow {
            for one in &mut self.stretches {
                if at < one.at || at > one.have { continue }
                while one.pieces.front().is_some_and(|(start, piece)| start + (piece.len() as u64) + behind <= at) {
                    if let Some((start, piece)) = one.pieces.pop_front() { one.at = start + piece.len() as u64 }
                }
            }
        }
        if is_flow { return }
        let most = if self.is_open { self.ahead + self.behind } else { HELD };
        loop {
            let size = |one: &Stretch| if one.at == UNKNOWN { 0 } else if self.is_open || one.to == UNKNOWN { one.held() } else { one.to - one.at };
            let held: u64 = self.stretches.iter().map(size).sum();
            if held <= most && self.stretches.len() < 48 { return }
            // Never what is read now, nor what follows.
            let edge = self.edge(at);
            let oldest = self.stretches.iter().enumerate().filter(|(_, one)| one.at == UNKNOWN || one.have < at || one.at > edge)
                .filter(|(_, one)| one.used != self.uses).min_by_key(|(_, one)| one.used);
            let Some((place, _)) = oldest else { return };
            self.stretches.swap_remove(place);
        }
    }

    /// The stretch to wait for, if one will have this place sooner than another request would.
    fn coming(&self, at: u64, usual: f64) -> bool {
        self.stretches.iter().filter(|one| !one.is_over && !one.is_left && one.at != UNKNOWN && at >= one.have && at < one.to).any(|one| {
            // Some servers only send the end once the start is through. So that one doesn't count for long before it comes.
            if Some(one.id) == self.end && one.have == one.from { return one.began.elapsed().as_secs_f64() < (usual * 2.5 + 0.3).clamp(0.8, 2.0) }
            at <= one.have + ((one.pace() * 0.4) as u64).clamp(256 << 10, 8 << 20)
        })
    }
}

/// The jump that a film's readers read for.
#[derive(Default)]
pub(crate) struct Turn { pub serial: AtomicU32, /// What comes live is taken whatever anybody jumps to.
    pub is_live: AtomicBool }

/// The reader's side: a place in the film, which goes on by itself.
pub(crate) struct Reader {
    store: Arc<Store>, stop: Stop,
    at: u64,
    /// It is read by nobody else, so it goes when this does.
    is_main: bool,
    /// What is taken from the store and not yet read.
    taken: VecDeque<(u64, Bytes)>,
    /// An older jump than the newest one ends it.
    turn: Arc<Turn>,
}

impl Reader {
    pub fn new(store: Arc<Store>, stop: &Stop, turn: Arc<Turn>) -> Reader {
        Reader { store, stop: stop.clone(), at: 0, is_main: true, taken: VecDeque::new(), turn }
    }
    /// Another one for the same bytes, which has to go before the first.
    pub fn beside(&self) -> Reader {
        Reader { store: self.store.clone(), stop: self.stop.clone(), at: 0, is_main: false, taken: VecDeque::new(), turn: self.turn.clone() }
    }
    fn is_over(&self) -> bool { self.stop.is_on() || self.stop.serial() != self.turn.serial.load(Relaxed) && !self.turn.is_live.load(Relaxed) }
    /// All of it, or nothing where the file ends before.
    pub fn exactly(&mut self, count: usize) -> Result<Option<Vec<u8>>, Fault> {
        let mut all = vec![0; count];
        let mut come = 0;
        while come < count { match self.read(&mut all[come..])? { 0 => return Ok(None), some => come += some } }
        Ok(Some(all))
    }

    pub fn place(&mut self, at: u64) {
        self.at = at;
        while self.taken.front().is_some_and(|(start, piece)| at < *start || at >= start + piece.len() as u64) { self.taken.pop_front(); }
    }

    /// At least one byte, or 0 at the end.
    pub fn read(&mut self, into: &mut [u8]) -> Result<usize, Fault> {
        if into.is_empty() { return Ok(0) }
        if self.stop.is_on() { return Err(Fault::Stopped) }
        if self.taken.is_empty() && let Some((file, count)) = self.look(into.len())? {
            let Some(file) = file else { return Ok(0) };
            let count = disk::read_at(&file, &mut into[..count], self.at).map_err(|problem| Fault::Other(problem.to_string()))?;
            self.at += count as u64;
            return Ok(count);
        }
        let (mut count, from) = (0, self.at);
        while count < into.len() && let Some((start, piece)) = self.taken.front() {
            let inside = (self.at - start) as usize;
            let some = (piece.len() - inside).min(into.len() - count);
            into[count..count + some].copy_from_slice(&piece[inside..inside + some]);
            count += some;
            self.at += some as u64;
            if inside + some == piece.len() { self.taken.pop_front(); }
        }
        if self.store.is_noted.load(Relaxed) { self.store.sees(from, count) }
        Ok(count)
    }

    /// Takes what is there from here on, or waits for it. Gives something only where there is nothing to take: the end, or a file to read it from.
    #[allow(clippy::type_complexity)]
    fn look(&mut self, size: usize) -> Result<Option<(Option<Arc<File>>, usize)>, Fault> {
        let (store, at) = (self.store.clone(), self.at);
        let usual = store.link.usual_answer();
        let mut all = store.lock();
        all.at = at;
        if self.is_main { all.film_at = at }
        let mut waits = None;
        let result = loop {
            if all.is_closed || self.is_over() { break Err(Fault::Stopped) }
            if all.is_other { break Err(Fault::Other("this is another file than the last time".into())) }
            if let Some(place) = all.stretches.iter().position(|one| one.has(at)) {
                if let Way::Disk { file } = &all.way { break Ok(Some((Some(file.clone()), size.min((all.stretches[place].have - at) as usize)))) }
                // What one reader follows belongs together, and is as new as what is read of it now.
                all.uses += 1;
                let (uses, edge) = (all.uses, all.edge(at));
                for one in &mut all.stretches { if one.at != UNKNOWN && one.to > at && one.at <= edge { one.used = uses } }
                let mut count = 0;
                for (start, piece) in all.stretches[place].pieces_from(at) {
                    if count >= size.max(256 << 10) || self.taken.len() >= 64 { break }
                    count += piece.len();
                    self.taken.push_back((*start, piece.clone()));
                }
                // Another one was asked for the same place before this one came.
                let used = all.stretches[place].id;
                all.stretches.retain(|one| one.id == used || one.is_over || one.have > one.at || one.at == UNKNOWN || !(at >= one.at && at < one.to));
                for (place, bytes) in &all.masks { mask(&mut self.taken, *place, bytes) }
                all.plan(&store);
                all.make_room();
                store.room.notify_waiters();
                break Ok(None);
            }
            if let Some(length) = all.length && at >= length {
                // One that is still being written goes on once there is more.
                let Origin::Disk(disk) = &store.origin else { break Ok(Some((None, 0))) };
                match disk.grows(length) {
                    disk::Grows::To(more) => { all.length = Some(more); continue }
                    disk::Grows::Maybe => {
                        all.is_waiting = true;
                        all = store.changed.wait_timeout(all, Duration::from_millis(500)).unwrap_or_else(PoisonError::into_inner).0;
                        continue;
                    }
                    disk::Grows::No => break Ok(Some((None, 0))),
                }
            }
            match &all.way {
                Way::Parts => {
                    if let Some(place) = all.stretches.iter().position(|one| one.is_over && one.fault.is_some() && one.have == at) {
                        let one = &mut all.stretches[place];
                        let fault = one.fault.take();
                        if one.have == one.at { all.stretches.swap_remove(place); }
                        break Err(fault.unwrap_or(Fault::Silent));
                    }
                    if !all.coming(at, usual) && (!all.stretches.iter().any(|one| !one.is_over && !one.is_left && one.from == at && one.at != UNKNOWN)) {
                        let size = all.size_for(&store, at);
                        all.start(&store, at, size);
                    }
                }
                way => {
                    // Nothing of it is asked for again.
                    let Some(one) = all.stretches.first() else { break Err(Fault::Silent) };
                    if one.is_over { break match &one.fault { Some(fault) => Err(fault.clone()), None => Ok(Some((None, 0))) } }
                    if at < one.at { break Err(Fault::Other("that is gone already".into())) }
                    let is_far = matches!(way, Way::Disk { .. }) && !all.is_open && at > one.have + NEAR_ENOUGH;
                    if is_far && !store.link.waits() { break Err(Fault::Other("that comes too late".into())) }
                    store.room.notify_waiters();
                }
            }
            all.is_waiting = true;
            if waits.is_none() { waits = Some(store.link.enters()) }
            all = match store.link.patience_left(all.is_open) {
                None => store.changed.wait(all).unwrap_or_else(PoisonError::into_inner),
                Some(left) if left.is_zero() => break Err(Fault::Silent),
                Some(left) => store.changed.wait_timeout(all, left).unwrap_or_else(PoisonError::into_inner).0,
            };
            all.is_waiting = false;
        };
        all.is_waiting = false;
        drop(all);
        result
    }
}

impl All {
    /// How much to ask for where nothing is known to follow.
    fn size_for(&self, store: &Store, at: u64) -> u64 {
        if let Some(length) = self.length && !store.is_file() && !self.is_open && at > 0 {
            // An index at the end goes out in one request. In steps that grow, each would wait for an answer of its own.
            if length.saturating_sub(at) <= HELD / 2 { return length - at }
        }
        let before = self.stretches.iter().filter(|one| one.at != UNKNOWN && one.to == at).map(|one| (one.to - one.from) * 4).max();
        before.unwrap_or(if at == 0 && store.link.starts_here() { store.link.goal().0 } else { FIRST }).clamp(FIRST, MOST)
    }
}

/// Puts other bytes where a part is read as something else.
fn mask(taken: &mut VecDeque<(u64, Bytes)>, at: u64, bytes: &[u8]) {
    let end = at + bytes.len() as u64;
    for (start, piece) in taken {
        let stop = *start + piece.len() as u64;
        if *start >= end || stop <= at { continue }
        let mut changed = piece.to_vec();
        for place in at.max(*start)..end.min(stop) { changed[(place - *start) as usize] = bytes[(place - at) as usize] }
        *piece = Bytes::from(changed);
    }
}

impl ff::Reads for Reader {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, std::ffi::c_int> {
        Reader::read(self, into).map_err(|fault| {
            if fault == Fault::Stopped { return ff::STOPPED }
            self.store.link.fails(fault);
            ff::IO
        })
    }
    fn jump(&mut self, to: u64) -> Result<(), std::ffi::c_int> { self.place(to); Ok(()) }
    fn length(&mut self) -> Option<u64> { self.store.length() }
    fn can_jump(&self) -> bool { self.store.can_jump() }
}
impl Drop for Reader { fn drop(&mut self) { if self.is_main { self.store.close() } } }
