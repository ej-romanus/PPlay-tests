//! The network that a film has at the moment, and the change to a larger or a smaller one. The next is made ready on a thread of its own while this one goes
//! on, and takes over between two pictures, so nothing flickers and nothing waits.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use pplay_d3d::Graphics;
use windows::core::Result;

use super::Net;
use super::pace::{Pace, begins, ladder};

pub struct Line {
    graphics: Graphics,
    size: (u32, u32),
    /// The lightest first.
    names: Vec<&'static str>,
    /// What each is expected to take, 0 where nobody knows.
    takes: Vec<f64>,
    now: Option<(usize, Net)>,
    coming: Option<Receiver<Coming>>,
    wanted: usize,
    pace: Pace,
    /// The largest that could be made.
    most: usize,
    has_failed: bool,
    /// What is measured of the one in use, while nobody calls [`Line::look`].
    time: f64,
    watch: Option<Watch>,
}
struct Watch { since: Instant, took: f64, pictures: u32 }
enum Coming { Takes(Vec<f64>), Net(usize, Result<Net>) }

impl Line {
    /// - `which`: a shader file, such as `ArtCNN_C4F16_Film.glsl`. The largest that fits is found, and until then there is none.
    /// - `time`: milliseconds that there are for it in each picture.
    pub fn new(graphics: &Graphics, which: &str, size: (u32, u32), time: f64) -> Option<Line> {
        let names = ladder(which);
        if names.is_empty() { return None }
        let most = names.len() - 1;
        let (tell, coming) = channel();
        let (card, all) = (graphics.clone(), names.clone());
        let work = move || {
            let takes: Vec<f64> = all.iter().map(|name| Net::expected(&card, name, size)).collect();
            let mut level = begins(&takes, time);
            let _ = tell.send(Coming::Takes(takes));
            loop {
                let net = Net::open(&card, all[level], size);
                let works = net.is_ok();
                let _ = tell.send(Coming::Net(level, net));
                if works || level == 0 { break }
                level -= 1;
            }
        };
        let started = std::thread::Builder::new().name("networks".into()).spawn(work).is_ok();
        Some(Line { graphics: graphics.clone(), size, takes: vec![0.0; names.len()], names, now: None, coming: started.then_some(coming), wanted: 0,
            pace: Pace::default(), most, has_failed: !started, time, watch: Some(Watch { since: Instant::now(), took: 0.0, pictures: 0 }) })
    }

    /// The one for the next picture, or none while the first isn't ready. Call it once for each: here the next one takes over.
    /// The `bool` says that it is another than for the picture before.
    pub fn net(&mut self) -> Option<(&mut Net, bool)> {
        let mut is_new = false;
        while let Some(coming) = &self.coming {
            match coming.try_recv() {
                Ok(Coming::Takes(takes)) => self.takes = takes,
                Ok(Coming::Net(level, Ok(net))) => { (self.now, self.wanted, self.coming, is_new) = (Some((level, net)), level, None, true); }
                Ok(Coming::Net(level, Err(error))) => {
                    log::info!("the network {} can't be made: {error}", self.names[level]);
                    // What can't be made now can't in a minute.
                    self.most = self.most.min(level.saturating_sub(1));
                    self.wanted = self.now.as_ref().map_or(0, |now| now.0);
                    if level == 0 && self.now.is_none() { self.has_failed = true }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.coming = None,
            }
        }
        self.watches(is_new);
        self.now.as_mut().map(|(_, net)| (net, is_new))
    }

    /// Looks by itself, by what the card says about the pictures of the last second.
    fn watches(&mut self, is_new: bool) {
        let (Some(watch), Some((_, net))) = (&mut self.watch, &self.now) else { return };
        // A film that stood still or jumped says nothing.
        if is_new || watch.since.elapsed() > Duration::from_secs(3) { *watch = Watch { since: Instant::now(), took: 0.0, pictures: 0 }; return }
        let took = net.milliseconds();
        if took > 0.0 { watch.took += took; watch.pictures += 1 }
        if watch.since.elapsed() < Duration::from_secs(1) { return }
        let mean = if watch.pictures == 0 { 0.0 } else { watch.took / watch.pictures as f64 };
        *watch = Watch { since: Instant::now(), took: 0.0, pictures: 0 };
        if mean > 0.0 { self.judge(self.time, mean, 0, 0) }
    }

    /// Once a second while the film plays: whether it has the right one. See [`Pace`]. Who knows more than what the card takes calls this, and from then on
    /// nothing is judged without it.
    /// - `beside`: milliseconds that everything else takes of a picture.
    /// - `waiting`: pictures that are ready before their time. `late`: those that came too late since the last time.
    pub fn look(&mut self, time: f64, beside: f64, waiting: u32, late: u32) {
        self.watch = None;
        let Some((_, net)) = &self.now else { return };
        self.judge(time, net.milliseconds() + beside, waiting, late);
    }

    fn judge(&mut self, time: f64, took: f64, waiting: u32, late: u32) {
        let Some((level, _)) = &self.now else { return };
        if self.coming.is_some() { return }
        let level = *level;
        let next = self.takes.get(level + 1).filter(|takes| **takes > 0.0).map(|takes| takes / time.max(0.1));
        let wanted = self.pace.choose(level, self.most, Pace::used(took, time, waiting, late), late, next);
        if wanted != level { self.go(wanted) }
    }

    fn go(&mut self, level: usize) {
        let (tell, coming) = channel();
        let (card, name, size) = (self.graphics.clone(), self.names[level], self.size);
        let work = move || { let _ = tell.send(Coming::Net(level, Net::open(&card, name, size))); };
        if std::thread::Builder::new().name("networks".into()).spawn(work).is_ok() { self.coming = Some(coming); self.wanted = level }
    }

    /// The one in use broke: the next smaller one takes over, and there is none until then.
    pub fn lost(&mut self) {
        let Some((level, _)) = self.now.take() else { return };
        if level == 0 { self.has_failed = true; return }
        self.most = level - 1;
        self.go(level - 1);
    }
    /// There will never be one for this film.
    pub fn has_failed(&self) -> bool { self.has_failed }
    /// Such as "PPlay_Film", for the panel that says what runs.
    pub fn name(&self) -> Option<&'static str> { self.now.as_ref().map(|now| self.names[now.0]) }
}
