//! How a place in a film is found, also where its file has no index, a wrong one or one with holes. FFmpeg goes where the index says, and nobody trusts that
//! until the first picture there has shown that it is no later than what was asked for.

use std::collections::BTreeMap;

use pplay_reel::ff::{self, Index, ffi};
use pplay_reel::{Fault, Seconds};

use crate::film::Film;
use crate::matroska::{self, Head};

/// An index that says nothing for so long has a hole there.
const HOLE: Seconds = 20.0;
/// How much earlier it looks each time the first picture was too late.
const BACK: [Seconds; 8] = [0.0, 1.0, 4.0, 10.0, 30.0, 120.0, 600.0, f64::INFINITY];
/// Files write times in thousandths of a second, and whoever asks for one of their own may have it a little rounded.
const LATE: Seconds = 0.002;
/// About what comes in the time of another look.
const NEAR: f64 = (8 << 20) as f64;

/// How places are found in this kind of file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Way {
    /// FFmpeg knows how.
    Own,
    /// An MKV: by the index that is read here, and by the clusters where that has holes.
    Clusters,
    /// MPEG that was made for sending. There is no index, and none is needed to start anywhere.
    Bytes,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place { pub at: Seconds, /// In the stream's own steps.
    pub time: i64, pub byte: u64 }

/// What is known about where things are.
pub(crate) struct Map {
    pub way: Way,
    pub head: Option<Head>,
    /// Where pictures are that need no others, in order.
    pub index: Vec<Place>,
    /// An MKV's index is only read once somebody needs it.
    pub is_read: bool,
    /// It was found to be wrong.
    is_wrong: bool,
    /// Which time was seen where in the file, and where pictures start that were seen, by thousandths of a second.
    known: BTreeMap<u64, Seconds>, pub starts: BTreeMap<i64, u64>,
    /// The longest from one such picture to the next, as far as anybody has seen.
    pub apart: Seconds, before: Option<Seconds>,
    has_end: bool,
}
impl Map {
    pub fn new(way: Way, head: Option<Head>) -> Map {
        Map { way, head, index: Vec::new(), is_read: way != Way::Clusters, is_wrong: false, known: BTreeMap::new(), starts: BTreeMap::new(), apart: 0.0,
            before: None, has_end: false }
    }
    /// A picture went by.
    pub fn saw(&mut self, byte: Option<u64>, decoded: Option<Seconds>, at: Seconds, is_key: bool) {
        if is_key {
            if let Some(before) = self.before && at > before && at - before < 60.0 { self.apart = self.apart.max(at - before) }
            self.before = Some(at);
        }
        let (Way::Bytes, Some(byte)) = (self.way, byte) else { return };
        if let Some(decoded) = decoded { self.known.insert(byte, decoded); }
        if is_key { self.starts.insert((at * 1000.0) as i64, byte); }
        // Two hours of it are a few thousand. What lasts for days isn't to fill the memory.
        if self.known.len() > 1 << 18 { self.known.clear() }
    }
    pub fn forget(&mut self) { self.before = None }
    /// Between which two places a time lies, by what was seen: byte and time of both.
    fn around(&self, to: Seconds, size: u64, length: Seconds) -> (Option<(u64, Seconds)>, (u64, Seconds)) {
        let mut after = None;
        for (byte, time) in &self.known { if *time <= to { after = Some((*byte, *time)) } else { return (after, (*byte, *time)) } }
        (after, (size, length))
    }
}

impl Film {
    /// Goes to the last picture that needs no others before a moment, and has read that when it returns.
    pub(crate) fn land(&mut self, to: Seconds, exact: bool) -> Result<(), Fault> {
        let to = if self.about.length > 0.0 { to.clamp(0.0, self.about.length) } else { to.max(0.0) };
        if self.map.way == Way::Clusters { self.read_index()? }
        // The nearest will do, so that a small jump ahead doesn't end up behind.
        if !exact && !self.map.is_wrong && let Some(next) = self.map.index.get(self.map.index.partition_point(|one| one.at <= to))
            && let Some(before) = self.map.index[..].iter().rev().find(|one| one.at <= to) && next.at - to < to - before.at && next.at - before.at <= HOLE {
            let at = next.at;
            return self.land(at + LATE, true);
        }
        let (mut last, mut most) = (Ok(()), to);
        let (mut backs, mut steps) = (BACK.iter().copied(), 0);
        let mut next = backs.next();
        while let Some(back) = next {
            let back = if back > 0.0 { back.max(self.map.apart.min(20.0)) } else { 0.0 };
            self.forget();
            let from = (most - back).max(0.0);
            let is_start = from <= LATE;
            let exactly = match self.go(from, is_start) {
                Ok(exactly) => exactly,
                Err(Fault::Stopped) => return Err(Fault::Stopped),
                Err(fault) => { if let Some(fault) = self.link.0.take_failed() { return Err(fault) } last = Err(fault);
                    if is_start { return last } next = backs.next(); continue }
            };
            let first = self.first(is_start)?;
            if let Some(known) = exactly && let Some(first) = first && (first - known).abs() > 2.0 && !self.map.is_wrong && self.map.way == Way::Clusters {
                // The index names places where something else is.
                log::info!("The film’s index is wrong by {:.1} s", first - known);
                self.map.is_wrong = true;
                self.map.index.clear();
                return self.land(to, exact);
            }
            if is_start || first.is_some_and(|first| first <= to + LATE) {
                // Where nothing lists them there can be a later one that is early enough as well.
                if exactly.is_none() && !is_start && (self.map.way != Way::Own || self.map.index.is_empty()) { self.skip(to + LATE)? }
                return Ok(());
            }
            // Its index has the one before as well.
            if let Some(known) = exactly && steps < 8 { (most, steps) = (known - 2.0 * LATE, steps + 1); continue }
            next = backs.next();
            // The sound can go on for minutes after the last picture.
            if first.is_none() && self.map.way != Way::Own && let (Some((_, then)), _) = self.map.around(to, self.about.size, self.about.length) {
                most = most.min(then) }
        }
        last
    }

    /// - `is_start`: nothing is before it, so whatever comes first will do.
    /// - Gives: when the first picture is due, where an index says it.
    fn go(&mut self, from: Seconds, is_start: bool) -> Result<Option<Seconds>, Fault> {
        match self.map.way {
            Way::Own => {
                let place = self.map.index.partition_point(|one| one.at <= from + LATE).checked_sub(1).map(|place| self.map.index[place]);
                if let Some(store) = &self.store { store.leave(place.map(|place| place.byte)) }
                let to = if is_start { self.steps(0.0) } else { self.steps(from + LATE) };
                // FFmpeg takes no start that is later than the place.
                // At its end DASH lets go of what it read.
                self.use_chosen();
                let lead = self.lead;
                let mut went = self.file()?.jump(Some(lead), i64::MIN, to, to, 0);
                if went.is_err() && is_start { went = self.file()?.jump(Some(lead), i64::MIN, to, i64::MAX, 0) }
                match went {
                    Ok(()) => Ok(None),
                    Err(_) if is_start && self.store.is_some() => self.to_byte(0).map(|()| None),
                    Err(error) => Err(self.fault_of(error, "jumping")),
                }
            }
            Way::Clusters => {
                let place = self.map.index.partition_point(|one| one.at <= from + LATE);
                let listed = place.checked_sub(1).map(|place| self.map.index[place]);
                let next = self.map.index.get(place).map_or(self.about.length, |one| one.at);
                if let Some(own) = listed && (next - own.at <= HOLE || from - own.at < 2.0) { self.to_cluster(own.byte, own.time)?; return Ok(Some(own.at)) }
                let (byte, time) = if is_start { self.map.head.as_ref().map_or((0, 0), |head| (head.cluster, head.start)) } else { self.cluster(from - 0.25)? };
                self.to_cluster(byte, time)?;
                Ok(None)
            }
            Way::Bytes if is_start => self.to_byte(0).map(|()| None),
            Way::Bytes => {
                // One that was seen not long before it
                let seen = self.map.starts.range(..=((from + LATE) * 1000.0) as i64).next_back().map(|(at, byte)| (*at as f64 / 1000.0, *byte));
                if let Some((at, byte)) = seen && from - at <= self.map.apart + 1.0 { self.to_byte(byte)?; return Ok(None) }
                self.search(from - 0.25).map(|()| None)
            }
        }
    }

    fn to_cluster(&mut self, byte: u64, time: i64) -> Result<(), Fault> {
        if let Some(store) = &self.store { store.leave(Some(byte)) }
        let (lead, size) = (self.lead, self.about.size);
        let has_end = std::mem::replace(&mut self.map.has_end, true);
        let file = self.file()?;
        file.know(lead, Index { byte, time, is_key: true });
        // It doesn't trust the last one it knows of, and would read on from there.
        if !has_end { file.know(lead, Index { byte: size.max(byte + 1), time: i64::MAX / 4, is_key: true }) }
        let went = file.jump(Some(lead), i64::MIN, time, time, 0);
        went.map_err(|error| self.fault_of(error, "jumping"))
    }
    fn to_byte(&mut self, byte: u64) -> Result<(), Fault> {
        if let Some(store) = &self.store { store.leave(Some(byte)) }
        let went = self.file()?.jump(None, i64::MIN, byte as i64, i64::MAX, ffi::AVSEEK_FLAG_BYTE as i32);
        went.map_err(|error| self.fault_of(error, "jumping"))
    }

    /// Reads up to the first picture that needs no others, and keeps it and the sound around it. `None` if none comes.
    fn first(&mut self, is_start: bool) -> Result<Option<Seconds>, Fault> {
        let (mut early, mut looked) = (Vec::new(), 0);
        while let Some(packet) = self.fetch()? {
            let is_lead = packet.raw().stream_index as usize == self.lead;
            let at = self.moment(&packet);
            if is_lead && (packet.is_key() || self.about.picture.is_none()) {
                self.kept.push_back(packet);
                return Ok(Some(at));
            }
            if !is_lead { self.kept.push_back(packet); continue }
            looked += 1;
            // Some say it of no picture at all. Their decoders find out by themselves.
            if is_start { early.push((self.kept.len(), packet)) }
            if looked > 4000 { break }
        }
        for (count, (place, packet)) in early.into_iter().enumerate() { self.kept.insert(place + count, packet) }
        Ok(is_start.then_some(0.0))
    }

    /// Reads on to a moment, and keeps only what belongs to the last picture before it that needs no others.
    fn skip(&mut self, to: Seconds) -> Result<(), Fault> {
        if self.about.picture.is_none() { return Ok(()) }
        loop {
            let Some(packet) = self.fetch()? else { return Ok(()) };
            let (is_lead, at) = (packet.raw().stream_index as usize == self.lead, self.moment(&packet));
            if is_lead && packet.is_key() && at <= to {
                // Its sound can lie a little before it.
                let lead = self.lead;
                let kept = std::mem::take(&mut self.kept);
                self.kept = kept.into_iter().filter(|one| one.raw().stream_index as usize != lead && self.moment(one) > at - 1.0).collect();
            }
            // None that is stored later is shown before that.
            let is_past = at > to + 0.7 || packet.dts().is_some_and(|_| packet.pts() != packet.dts() && self.decoded(&packet) > to);
            self.kept.push_back(packet);
            if is_lead && is_past { return Ok(()) }
        }
    }

    // ---- Without an index

    /// Goes to somewhere before a moment, but not far before. Going by how much film there is in how much file finds the place in two or three looks, where
    /// halving the file each time takes a dozen.
    fn search(&mut self, to: Seconds) -> Result<(), Fault> {
        let (size, length) = (self.about.size, self.about.length);
        if size == 0 || length <= 0.0 { return self.to_byte(0) }
        let mut from = 0;
        for look in 0..12 {
            let (after, (before, until)) = self.map.around(to, size, length);
            let (after, then) = after.unwrap_or((0, 0.0));
            let each = before.saturating_sub(after) as f64 / (until - then).max(0.001);
            // Near enough to read on from there. A second of the largest films is 15 MB.
            if then >= to - 3.0 && each * (to - then) < NEAR || before.saturating_sub(after) < 1 << 20 { from = after; break }
            let early = each.min(NEAR / 2.0);
            from = if look < 8 { after + (each * (to - then) - early).clamp(0.0, (before - after) as f64) as u64 } else { after + (before - after) / 2 };
            if from <= after { from = after; break }
            self.forget();
            self.to_byte(from)?;
            let mut is_found = false;
            for _ in 0..20_000 {
                let Some(packet) = self.fetch()? else { break };
                if packet.raw().stream_index as usize == self.lead && packet.dts().is_some() { is_found = true; break }
            }
            // Nothing to see from here on
            if !is_found { self.map.known.insert(from, until); }
        }
        self.forget();
        self.to_byte(from)
    }

    /// Finds a cluster that isn't far before a moment. As above, but only clusters can be told apart from the rest.
    fn cluster(&mut self, to: Seconds) -> Result<(u64, i64), Fault> {
        let (size, length) = (self.about.size, self.about.length);
        let Some((first, start, step)) = self.map.head.as_ref().map(|head| (head.cluster, head.start, head.step)) else {
            return Err(Fault::Unreadable("it has no clusters".into())) };
        let zero = self.zero;
        if !self.map.is_wrong { for one in &self.map.index { self.map.known.entry(one.byte).or_insert(one.at); } }
        self.map.known.entry(first).or_insert(matroska::seconds(start, step) - zero);
        let mut best = (first, matroska::seconds(start, step) - zero);
        let Some(mut reader) = self.side.take() else { return Err(Fault::Stopped) };
        if let Some(store) = &self.store { store.leave(None) }
        let mut result = Ok(());
        for look in 0..14 {
            let (after, (before, until)) = self.map.around(to, size, length);
            let Some((after, then)) = after else { break };
            best = (after, then);
            if then >= to - 3.0 || before.saturating_sub(after) < 1 << 20 { break }
            let part = (to - 1.0 - then) / (until - then).max(0.001);
            let gap = (before - after) as f64;
            let from = after + if look < 9 { (gap * part.clamp(0.0, 1.0)) as u64 } else { (before - after) / 2 };
            if from <= after + 4 { break }
            match matroska::cluster(&mut reader, from, before) {
                Ok(Some((found, time))) => { self.map.known.insert(found, matroska::seconds(time, step) - zero); }
                // No cluster starts from here on.
                Ok(None) => { self.map.known.insert(from, until); }
                Err(fault) => { result = Err(fault); break }
            }
        }
        self.side = Some(reader);
        result?;
        Ok((best.0, ((best.1 + zero) * 1e9 / step as f64).round() as i64))
    }

    /// Reads an MKV's index, and waits for it.
    pub(crate) fn read_index(&mut self) -> Result<(), Fault> {
        if std::mem::replace(&mut self.map.is_read, true) { return Ok(()) }
        let (Some(head), Some(mut reader)) = (self.map.head.take(), self.side.take()) else { return Ok(()) };
        let track = self.about.streams.get(self.lead).map_or(1, |stream| stream.id as u64);
        let found = matroska::index(&mut reader, &head, track);
        (self.side, self.map.head) = (Some(reader), Some(head));
        match found {
            Ok(found) => self.set_index(found),
            Err(Fault::Stopped) => { self.map.is_read = false; return Err(Fault::Stopped) }
            // It is at the end, and that can't be had. The film goes without.
            Err(fault) => { log::info!("The film’s index can’t be read: {fault}"); self.link.0.take_failed(); }
        }
        Ok(())
    }
    fn set_index(&mut self, found: Vec<(i64, u64)>) {
        let Some(head) = &self.map.head else { return };
        let (step, size, cluster, zero) = (head.step, self.about.size, head.cluster, self.zero);
        self.map.index = found.into_iter().filter(|(_, byte)| *byte >= cluster && (size == 0 || *byte < size))
            .map(|(time, byte)| Place { at: matroska::seconds(time, step) - zero, time, byte }).collect();
        self.index_is_there();
    }
    /// What is listed tells how much of the film is here, and where it starts the next time.
    pub(crate) fn index_is_there(&mut self) {
        if self.map.index.len() > 1 { pplay_reel::held(&self.link.0.times).set(self.map.index.iter().map(|one| (one.byte, one.at)).collect(),
            self.about.length) }
        self.keep();
    }

    pub(crate) fn fault_of(&self, error: i32, doing: &str) -> Fault {
        if self.is_elsewhere() { return Fault::Stopped }
        ff::fault(error, doing)
    }
}
