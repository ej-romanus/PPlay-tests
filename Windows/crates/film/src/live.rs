//! What comes live has to be taken as it comes, whether anybody watches or not. What came in is kept for a while, and can be jumped to.

use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use pplay_reel::{Fault, Packet, Seconds, Serial, Stop, Wakes, held};

use crate::store::{Store, Turn};
use crate::{Film, Step};

/// How much of it is kept.
const LONGEST: Seconds = 300.0;
const LARGEST: usize = 192 << 20;

struct Kept {
    packets: VecDeque<Packet>,
    /// How many were let go of, and how many bytes are here.
    gone: u64, size: usize,
    /// Nothing more comes, and why.
    over: Option<Option<Fault>>,
}
struct Shared { kept: Mutex<Kept>, changed: Condvar, lead: usize }
impl Wakes for Shared { fn wake(&self) { drop(held(&self.kept)); self.changed.notify_all() } }

pub(crate) struct Live { shared: Arc<Shared>, stop: Stop, serial: Serial, /// The next one to hand on, counted from the first that ever came.
    next: u64, /// What whoever takes it reads for, and from.
    from: (Arc<Turn>, Option<Arc<Store>>) }
impl Drop for Live {
    fn drop(&mut self) {
        // No jump has this number, so it reads no more.
        self.from.0.serial.store(Serial::MAX, Relaxed);
        self.from.0.is_live.store(false, Relaxed);
        if let Some(store) = &self.from.1 { store.close() }
    }
}

impl Live {
    pub fn new(mut film: Film, stop: &Stop, serial: Serial, from: (Arc<Turn>, Option<Arc<Store>>)) -> Result<Live, Fault> {
        let lead = film.lead;
        let shared = Arc::new(Shared { kept: Mutex::new(Kept { packets: VecDeque::new(), gone: 0, size: 0, over: None }), changed: Condvar::new(), lead });
        stop.wakes(&shared);
        let (ours, turn) = (shared.clone(), from.0.clone());
        std::thread::Builder::new().name("live film".into()).spawn(move || {
            let mut keys: VecDeque<u64> = VecDeque::new();
            loop {
                let step = film.next();
                if !turn.is_live.load(Relaxed) { return }
                let mut kept = held(&ours.kept);
                match step {
                    Ok(Step::Packet(packet)) => {
                        let place = kept.gone + kept.packets.len() as u64;
                        if packet.stream == lead && packet.is_key { keys.push_back(place) }
                        kept.size += packet.data.bytes().len();
                        kept.packets.push_back(packet);
                        // It goes up to a picture that needs no others.
                        while keys.len() > 2 && let Some(next) = keys.get(1).copied() {
                            let at = |place: u64| kept.packets.get((place - kept.gone) as usize).map_or(0.0, |one| one.at);
                            if kept.size <= LARGEST && at(place) - at(next) <= LONGEST { break }
                            while kept.gone < next && let Some(old) = kept.packets.pop_front() { kept.size -= old.data.bytes().len(); kept.gone += 1 }
                            keys.pop_front();
                        }
                    }
                    Ok(Step::End) => kept.over = Some(film.link.cut_off().then_some(Fault::Silent)),
                    Ok(_) => continue,
                    Err(fault) => kept.over = Some(Some(fault)),
                }
                let is_over = kept.over.is_some();
                drop(kept);
                ours.changed.notify_all();
                if is_over { return }
            }
        }).map_err(|problem| Fault::Other(problem.to_string()))?;
        Ok(Live { shared, stop: stop.clone(), serial, next: 0, from })
    }

    pub fn kept(&self) -> (Seconds, Seconds) {
        let kept = held(&self.shared.kept);
        let of = |one: Option<&Packet>| one.map_or(0.0, |one| one.at);
        let lead = self.shared.lead;
        (of(kept.packets.iter().find(|one| one.stream == lead)), of(kept.packets.iter().rev().find(|one| one.stream == lead)))
    }

    pub fn jump(&mut self, to: Seconds, serial: Serial) {
        self.serial = serial;
        let kept = held(&self.shared.kept);
        let mut first = None;
        for (place, one) in kept.packets.iter().enumerate() {
            if one.stream != self.shared.lead || !one.is_key { continue }
            if first.is_none() || one.at <= to { first = Some(place) }
        }
        self.next = kept.gone + first.unwrap_or(0) as u64;
    }

    pub fn next(&mut self, chosen: &[bool]) -> Result<Step, Fault> {
        let mut kept = held(&self.shared.kept);
        loop {
            self.stop.check()?;
            if self.stop.serial() != self.serial {
                drop(kept);
                std::thread::sleep(std::time::Duration::from_millis(1));
                return Ok(Step::Waits);
            }
            // What it paused at can be gone by now.
            self.next = self.next.max(kept.gone);
            while let Some(one) = kept.packets.get((self.next - kept.gone) as usize) {
                self.next += 1;
                if !chosen.get(one.stream).copied().unwrap_or(false) { continue }
                return Ok(Step::Packet(Packet { stream: one.stream, at: one.at, decoded_at: one.decoded_at, length: one.length, is_key: one.is_key,
                    serial: self.serial, data: one.data.clone() }));
            }
            if let Some(over) = &kept.over { return match over { Some(fault) => Err(fault.clone()), None => Ok(Step::End) } }
            kept = self.shared.changed.wait(kept).unwrap_or_else(PoisonError::into_inner);
        }
    }
}
