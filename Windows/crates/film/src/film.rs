//! One film: opening it, its packets one after the other, and jumps.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pplay_base::net::Url;
use pplay_reel::ff::{self, Dictionary, FormatContext, Kind, NO_TIME, number};
use pplay_reel::{Fault, Packet, Seconds, Serial, Stop, held};

use crate::disk::Disk;
use crate::live::Live;
use crate::parts::{Here, Pieces, whole};
use crate::places::{Keeper, Spot, Start};
use crate::seek::{Map, Place, Way};
use crate::store::{Origin, Reader, Store, Turn};
use crate::{About, Font, Link, Source, Step, describe, matroska};

/// From here on a film is played from somewhere else than its start.
const ELSEWHERE: Seconds = 1.0;
/// So many packets go by before an index that nobody needed yet is read.
const UNTIL_INDEX: u32 = 400;
/// After so many broken places in a row nothing good comes any more.
const MOST_BROKEN: u32 = 200;
/// No film is longer.
const LONGEST: Seconds = 1e6;

/// A film that is open. One thread reads it, and any thread may have its [`Link`].
pub struct Film {
    /// Goes before the file, whose bytes it reads as well.
    pub(crate) side: Option<Reader>,
    live: Option<Live>,
    file: Option<FormatContext>,
    pub(crate) store: Option<Arc<Store>>,
    pub(crate) link: Link,
    stop: Stop,
    turn: Arc<Turn>,
    pub(crate) about: About,
    /// When it starts by the file's own clock, also in each stream's own steps.
    pub(crate) zero: Seconds, zeros: Vec<i64>,
    /// The stream that says where the others go: the pictures, or the sound if there are none.
    pub(crate) lead: usize,
    is_chosen: Vec<bool>,
    pub(crate) map: Map,
    /// Read already, and still to be handed on.
    pub(crate) kept: VecDeque<ff::Packet>,
    clock: Clock,
    pub(crate) has_ended: bool,
    /// How many were handed on.
    count: u32,
    keeper: Option<Keeper>,
    /// Fonts that came later than the film.
    fonts: Arc<Mutex<Option<Vec<Font>>>>, late: Option<Arc<Store>>,
}
impl Drop for Film { fn drop(&mut self) { if let Some(store) = &self.late { store.close() } } }

/// What makes up for times that a file doesn't say.
#[derive(Default)]
pub(crate) struct Clock {
    /// When what came before ends, for each stream.
    last: Vec<Option<i64>>,
    /// When the last pictures are shown.
    lately: VecDeque<i64>,
    /// Discs put several small pictures into one packet, and FFmpeg can't say which one its time belongs to. So theirs are counted, and only led by it.
    counts: bool,
    /// Its pictures only have the times when they are decoded, and whoever decodes them puts them in order.
    is_undated: bool,
}

enum Kindred { Matroska, Mp4, Playlist, List, Other }

impl Film {
    /// Opens it and reads what is in it, up to the first picture at the place where it is wanted.
    pub fn open(source: &Source, stop: &Stop) -> Result<Film, Fault> { Film::open_on(&Link::new(source), source, stop) }

    /// The same with a link that somebody else watches meanwhile, such as to ask another server when this one stays silent.
    pub fn open_on(link: &Link, source: &Source, stop: &Stop) -> Result<Film, Fault> {
        ff::is_ready()?;
        stop.check()?;
        link.0.opens();
        let is_net = Url::parse(&source.url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
        // What of it was read the last time. It starts a second sooner when nobody has to wait for the index first.
        let keeper = (is_net && !link.0.is_here).then(|| Keeper::new(&source.url));
        // Only together with a place that has to come from the server, whose answer shows that it is still the same file.
        let recalled = keeper.as_ref().filter(|_| source.near >= ELSEWHERE).and_then(Keeper::recall)
            .filter(|start| keeper.as_ref().and_then(|keeper| keeper.find(source.near))
                .is_some_and(|(at, _)| !start.parts.iter().any(|(from, bytes)| at >= *from && at < from + bytes.len() as u64)));
        let mut result = Film::begin(link, source, stop, keeper.clone(), recalled.as_ref());
        if let (Err(Again::Other), Some(keeper)) = (&result, &keeper) {
            keeper.forget_start();
            link.0.take_failed();
            result = Film::begin(link, source, stop, Some(keeper.clone()), None);
        }
        match result {
            Ok(film) => { link.0.is_opened(); Ok(film) }
            Err(_) if stop.is_on() => Err(Fault::Stopped),
            Err(Again::Other) => Err(Fault::Other("it changes while it is read".into())),
            Err(Again::Fault(fault)) => Err(fault),
        }
    }

    fn begin(link: &Link, source: &Source, stop: &Stop, keeper: Option<Keeper>, recalled: Option<&Start>) -> Result<Film, Again> {
        // Nobody can jump in what isn't open. So until then only closing it ends what it waits for.
        let turn = Arc::new(Turn::default());
        turn.serial.store(stop.serial(), Relaxed);
        turn.is_live.store(true, Relaxed);
        let path = path_of(&source.url);
        let origin = match &path { Some(path) => Origin::Disk(Disk::open(path)?), None if keeper.is_some() || link.0.is_here => Origin::Net,
            None => return Film::on_its_own(link, source, stop, turn) };
        let store = Store::new(link.0.clone(), origin, stop);
        link.0.reads(&store);
        let mut reader = Reader::new(store.clone(), stop, turn.clone());
        let is_elsewhere = source.near >= ELSEWHERE;
        let place = keeper.as_ref().filter(|_| is_elsewhere).and_then(|keeper| keeper.find(source.near));
        if let Some(start) = recalled {
            store.recalls(start.length);
            for (at, bytes) in &start.parts { store.put(*at, bytes.clone()) }
            if let Some((at, size)) = place { store.fetch(at, size) }
        } else if keeper.is_some() {
            let mut all = store.lock();
            (all.wants_end, all.expected) = (true, place);
        }
        store.note_seen();
        let (store_then, is_recalled) = (store.clone(), recalled.is_some());
        let again = |fault: Fault| {
            let fault = link.0.take_failed().unwrap_or(fault);
            // A shorter file than the last time has nothing where that had its index.
            if is_recalled && (store_then.is_other() || matches!(fault, Fault::Refused(416) | Fault::Unreadable(_))) { Again::Other } else {
                Again::Fault(fault) }
        };

        let mut head = vec![0; 4096];
        let count = reader.read(&mut head).map_err(&again)?;
        head.truncate(count);
        let kind = kind_of(&head);
        // What was taken is read once more, as parts of it can be read as something else by then.
        reader.place(u64::MAX);
        reader.place(0);
        let is_over = is_over_for(stop, &turn);
        let options = Dictionary::new().with("scan_all_pmts", 0);
        let mut mkv = None;
        let side = reader.beside();
        let opened = match kind {
            Kindred::Playlist | Kindred::List => {
                let text = whole(&mut reader).map_err(&again)?;
                let address = link.place().unwrap_or_else(|| source.url.clone());
                let mut pieces = Pieces::new(link.0.clone(), stop, turn.clone());
                let (name, text, options) = if matches!(kind, Kindred::Playlist) {
                    ("hls", pieces.list(&address, text), options.with("allowed_extensions", "ALL").with("extension_picky", 0).with("http_persistent", 0)
                        .with("http_multiple", 0))
                } else { ("dash", text, options) };
                FormatContext::open(&address, Some(Box::new(Here::new(text))), Some(Box::new(pieces)), is_over, Some(name), options, |_| {})
            }
            _ => {
                // Everything in front of an MKV's films is there when this returns, and the file's far end isn't asked for remarks.
                if matches!(kind, Kindred::Matroska) {
                    let mut early = reader.beside();
                    mkv = matroska::look(&mut early).map_err(&again)?;
                    if let Some(head) = &mut mkv { for (at, bytes) in head.masks.drain(..) { store.mask(at, bytes) } }
                    // Nobody has to wait for it, and whoever does gets it sooner.
                    if let Some(cues) = mkv.as_ref().and_then(|head| head.cues) && is_elsewhere && keeper.is_some() { store.fetch_rest(cues) }
                } else { link.0.set_waits(true) }
                let format = match kind { Kindred::Matroska => Some("matroska"), Kindred::Mp4 => Some("mov"), _ => None };
                let name = path.as_deref().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| source.name.clone());
                FormatContext::open(&name, Some(Box::new(reader)), None, is_over, format, options, |context| context.error_recognition = 0)
            }
        };
        let file = opened.map_err(|error| again(ff::fault(error, "opening the film")))?;
        let mut film = Film {
            side: Some(side), live: None, file: Some(file), store: Some(store), link: link.clone(), stop: stop.clone(), turn, about: About::default(),
                zero: 0.0, zeros: Vec::new(), lead: 0, is_chosen: Vec::new(),
            map: Map::new(Way::Own, mkv), kept: VecDeque::new(), clock: Clock::default(), has_ended: false, count: 0, keeper, fonts: Arc::default(), late: None,
        };
        film.describe(matches!(kind, Kindred::Playlist | Kindred::List)).map_err(&again)?;
        film.settle(source.near).map_err(&again)?;
        Ok(film)
    }

    /// What FFmpeg reaches by itself, such as RTMP and RTSP.
    fn on_its_own(link: &Link, source: &Source, stop: &Stop, turn: Arc<Turn>) -> Result<Film, Again> {
        // Without these it waits for a silent server for ever. Millionths of a second.
        let mut options = Dictionary::new().with("rw_timeout", 15_000_000).with("tls_verify", if source.trusts { 0 } else { 1 });
        // The other way loses pictures on Wi-Fi, and most routers don't let it in.
        if source.url.starts_with("rtsp") { options = options.with("timeout", 15_000_000).with("rtsp_flags", "prefer_tcp") }
        let waits = link.0.enters();
        let is_over = is_over_for(stop, &turn);
        let opened = FormatContext::open(&source.url, None, None, is_over, None, options, |_| {});
        drop(waits);
        let file = opened.map_err(|error| Again::Fault(match ff::fault(error, "opening the stream") { Fault::Other(_) => Fault::Silent, fault => fault }))?;
        link.0.came(0);
        let mut film = Film {
            side: None, live: None, file: Some(file), store: None, link: link.clone(), stop: stop.clone(), turn, about: About::default(), zero: 0.0,
                zeros: Vec::new(), lead: 0, is_chosen: Vec::new(),
            map: Map::new(Way::Own, None), kept: VecDeque::new(), clock: Clock::default(), has_ended: false, count: 0, keeper: None, fonts: Arc::default(),
                late: None,
        };
        film.describe(true)?;
        film.settle(source.near)?;
        Ok(film)
    }

    pub(crate) fn file(&mut self) -> Result<&mut FormatContext, Fault> { self.file.as_mut().ok_or(Fault::Stopped) }
    /// Somebody wants it closed or to be elsewhere, so whatever is read now is for nothing.
    pub(crate) fn is_elsewhere(&self) -> bool { self.stop.is_on() || !self.turn.is_live.load(Relaxed) && self.stop.serial() != self.turn.serial.load(Relaxed) }

    /// - `is_list`: it comes in pieces, or as a stream that isn't a file.
    fn describe(&mut self, is_list: bool) -> Result<(), Fault> {
        let store = self.store.clone();
        let size = if is_list { 0 } else { store.as_ref().and_then(|store| store.length()).unwrap_or(0) };
        let head = self.map.head.take();
        let Some(file) = self.file.as_mut() else { return Err(Fault::Stopped) };
        let container = file.format();
        let is_mkv = container.contains("matroska");
        let is_listed = is_mkv || container.contains("mp4") || is_list;
        let picked = (container == "dash").then(|| pick(file));
        let is_complete = (is_mkv && head.is_some() || container.contains("mp4") && file.streams().iter().any(|stream| stream.nb_frames > 1))
            && describe::is_complete(file);
        // Some only learn it while they are read.
        let has_index = (0..file.streams().len()).any(|index| file.index_count(index) >= 2);
        if !is_complete {
            let raw = file.raw_mut();
            raw.probesize = if is_listed { 2 << 20 } else { 6 << 20 };
            // RTMP and RTSP come no faster than they play, and say what they are ahead.
            raw.max_analyze_duration = if is_listed && store.is_some() { 1_000_000 } else if store.is_some() { 5_000_000 } else { 2_000_000 };
            let looked = file.look_inside();
            file.forget_error();
            if self.is_elsewhere() { return Err(Fault::Stopped) }
            if let Some(fault) = self.link.0.take_failed() { return Err(fault) }
            if let Err(error) = looked { return Err(ff::fault(error, "reading what is in the film")) }
        }
        let Some(file) = self.file.as_mut() else { return Err(Fault::Stopped) };
        let raw = file.raw();
        let longest = || file.streams().iter().filter(|stream| stream.duration > 0).map(|stream| stream.duration as f64 * number(stream.time_base))
            .fold(0.0, f64::max);
        let mut length = if raw.duration > 0 { raw.duration as f64 / 1e6 } else { longest() };
        self.zero = match &head {
            _ if !is_complete && raw.start_time != NO_TIME => raw.start_time as f64 / 1e6,
            Some(head) => Some(matroska::seconds(head.start, head.step)).filter(|start| *start > 1.0).unwrap_or(0.0),
            None => file.streams().iter().filter(|stream| stream.start_time != NO_TIME).map(|stream| stream.start_time as f64 * number(stream.time_base))
                .min_by(f64::total_cmp).filter(|start| *start > 1.0).unwrap_or(0.0),
        };
        // Some were never finished, and FFmpeg then guesses by the size.
        if let Some(head) = &head && !head.has_length && size > 0 && let Some(side) = &mut self.side {
            length = matroska::ending(side, size)?.map_or(length, |end| matroska::seconds(end, head.step) - self.zero + 1.0);
        }
        // Only what isn't a file can be live. A file without a length isn't whole, and is taken as it comes as well.
        if size > 0 && !(length > 0.0 && length < LONGEST) { return Err(Fault::Unreadable("this film doesn’t say how long it is".into())) }
        self.about = describe::about(file, self.zero);
        // The same film and sound in other sizes are nothing that anybody chooses from.
        if let Some(picked) = &picked { for (stream, is_picked) in self.about.streams.iter_mut().zip(picked) { if !is_picked { stream.kind = Kind::Other } } }
        (self.about.length, self.about.size, self.about.is_live) = (length, size, length <= 0.0);
        self.about.can_jump = true;
        if length > 60.0 { self.about.megabits = size as f64 * 8.0 / length / 1e6 }
        let sound = || self.about.streams.iter().find(|one| one.kind == Kind::Sound && one.setup.raw().sample_rate > 0).map(|one| one.index);
        let Some(lead) = self.about.picture.or_else(sound) else { return Err(Fault::Unreadable("there are no pictures in this file".into())) };
        self.lead = lead;
        self.zeros = self.about.streams.iter().map(|stream| { let step = number(stream.time_base);
            if step > 0.0 { (self.zero / step).round() as i64 } else { 0 } }).collect();
        self.map.way = if head.is_some() && size > 0 { Way::Clusters } else if size > 0
            && (container.starts_with("mpeg") || container == "flv" && !has_index) { Way::Bytes } else { Way::Own };
        self.map = Map::new(self.map.way, head);
        let codec = self.about.streams[lead].codec_name();
        self.clock.counts = container == "mpeg" && matches!(codec, "mpeg2video" | "mpeg1video");
        self.clock.is_undated = self.clock.counts || container == "avi" && codec != "av1";
        self.clock.last = vec![None; self.about.streams.len()];
        if self.map.way == Way::Own && !self.about.is_live {
            let step = number(self.about.streams[lead].time_base);
            self.map.index = file.index(lead).filter(|one| one.is_key).map(|one| Place {
                at: one.time as f64 * step - self.zero, time: one.time, byte: one.byte }).collect();
            // What only grows while it is read isn't an index.
            if self.map.index.last().is_none_or(|last| length - last.at > 60.0) && !container.contains("mp4") || is_list { self.map.index.clear() }
        }
        // Everything that could matter until somebody has chosen. Posters and fonts never do.
        self.is_chosen = self.about.streams.iter().map(|one| one.index == lead || matches!(one.kind, Kind::Sound | Kind::Words)
            || one.second_layer_of.is_some()).collect();
        self.use_chosen();
        Ok(())
    }

    /// Goes to where the film is wanted, and begins to load ahead.
    fn settle(&mut self, near: Seconds) -> Result<(), Fault> {
        self.link.0.set_megabits(self.about.megabits);
        // As far as the bytes are, until the index says more.
        held(&self.link.0.times).set(Vec::new(), self.about.length);
        if self.about.is_live {
            // RTSP only says what time it is after its first picture, which then counts as earlier than the start.
            self.first_of_live()?;
            return self.go_live();
        }
        // Until the film is open, whoever reads it can only be stopped. From here on a jump counts as well, and there was none yet.
        if near >= ELSEWHERE { self.land(near.min(self.about.length - 1.0).max(0.0), true)? }
        self.link.0.set_waits(true);
        self.turn.is_live.store(false, Relaxed);
        if let Some(store) = &self.store {
            let (ahead, behind) = self.link.0.goal();
            store.goes_on(ahead, behind);
        }
        if self.map.is_read && !self.map.index.is_empty() { self.index_is_there() }
        self.fetch_fonts();
        Ok(())
    }

    /// The fonts that nobody waited for.
    fn fetch_fonts(&mut self) {
        let Some((at, size)) = self.map.head.as_ref().and_then(|head| head.files) else { return };
        let turn = Arc::new(Turn::default());
        turn.is_live.store(true, Relaxed);
        let store = match &self.store { Some(store) => store.another(&self.stop), None => return };
        self.late = Some(store.clone());
        let (stop, fonts) = (self.stop.clone(), self.fonts.clone());
        let _ = std::thread::Builder::new().name("film fonts".into()).spawn(move || {
            let mut reader = Reader::new(store, &stop, turn);
            if let Ok(all) = matroska::files(&mut reader, at, size) && !all.is_empty() { *held(&fonts) = Some(all) }
        });
    }

    /// Keeps where its parts start, for the next time.
    pub(crate) fn keep(&mut self) {
        let (Some(keeper), Some(store)) = (&self.keeper, &self.store) else { return };
        let seen = store.take_seen();
        if store.is_flow() || self.map.index.is_empty() { return }
        let mut spots: Vec<Spot> = Vec::new();
        for one in &self.map.index {
            if spots.last().is_some_and(|last| one.at - last.start < 2.5 || one.byte <= last.from) { continue }
            if let Some(last) = spots.last_mut() { last.to = one.byte }
            spots.push(Spot { start: one.at, from: one.byte, to: self.about.size });
        }
        let last = self.map.index.partition_point(|one| one.at < 0.0);
        // Its start and its index are all that is read before the first picture. What was read of the film itself isn't of use the next time.
        let first = self.map.index.get(last).map_or(0, |one| one.byte);
        let end = self.map.index.last().map_or(0, |one| one.byte);
        let parts = seen.into_iter().filter(|(from, _)| *from <= first || *from > end)
            .filter_map(|(from, to)| Some((from, store.take(from, to.min(self.about.size))?))).collect();
        keeper.keep(spots, Some(Start { length: self.about.size, parts }));
    }

    pub fn about(&self) -> &About { &self.about }
    /// Any thread may have it.
    pub fn link(&self) -> Link { self.link.clone() }
    /// For what comes live: from when to when it is there.
    pub fn kept(&self) -> Option<(Seconds, Seconds)> { self.live.as_ref().map(Live::kept) }

    /// Which streams are wanted, by their places in [`About::streams`]. All others are thrown away unread. One that wasn't wanted until now comes from where
    /// the film is read, so whoever wants it from where it is heard jumps there.
    pub fn choose(&mut self, streams: &[usize]) {
        self.is_chosen = (0..self.about.streams.len()).map(|index| streams.contains(&index)).collect();
        self.use_chosen();
    }
    pub(crate) fn use_chosen(&mut self) {
        // What comes live is taken whole, so that another sound has its past as well.
        if self.live.is_some() || self.about.is_live { return }
        // Nobody finds a place without the lead.
        let (lead, chosen) = (self.lead, &self.is_chosen);
        let Some(file) = &mut self.file else { return };
        for (index, is_chosen) in chosen.iter().enumerate() { file.use_stream(index, *is_chosen || index == lead) }
    }

    /// What comes next. It waits until there is something, or until somebody jumps.
    pub fn next(&mut self) -> Result<Step, Fault> {
        self.stop.check()?;
        if let Some(live) = &mut self.live { return live.next(&self.is_chosen) }
        if self.is_elsewhere() {
            // The jump is on its way to this thread.
            std::thread::sleep(Duration::from_millis(1));
            return Ok(Step::Waits);
        }
        if let Ok(mut fonts) = self.fonts.try_lock() && let Some(fonts) = fonts.take() { return Ok(Step::Fonts(fonts)) }
        self.count = self.count.saturating_add(1);
        if self.count == UNTIL_INDEX && !self.map.is_read && self.read_index() == Err(Fault::Stopped) { return Ok(Step::Waits) }
        loop {
            let packet = match self.kept.pop_front() {
                Some(packet) => Some(packet),
                None => match self.fetch() {
                    Ok(packet) => packet,
                    Err(Fault::Stopped) if !self.stop.is_on() => return Ok(Step::Waits),
                    Err(fault) => return Err(fault),
                },
            };
            let Some(packet) = packet else { return Ok(Step::End) };
            if let Some(packet) = self.made(packet)? { return Ok(Step::Packet(packet)) }
        }
    }

    /// As others get it. Nothing if nobody wants it.
    fn made(&mut self, mut packet: ff::Packet) -> Result<Option<Packet>, Fault> {
        let index = packet.raw().stream_index as usize;
        if !self.is_chosen.get(index).copied().unwrap_or(false) { return Ok(None) }
        if index == self.lead && self.about.picture.is_some() {
            if packet.pts().is_none() && !self.clock.is_undated { self.guess(&mut packet) }
            if let Some(shown) = packet.pts() { self.clock.lately.push_back(shown); if self.clock.lately.len() > 16 { self.clock.lately.pop_front(); } }
        }
        let (at, decoded_at) = (self.moment(&packet), self.decoded(&packet));
        let (zero, step) = (self.zeros[index], number(self.about.streams[index].time_base));
        let serial = self.turn.serial.load(Relaxed);
        let raw = packet.raw_mut();
        for time in [&mut raw.pts, &mut raw.dts] { if *time != NO_TIME { *time -= zero } }
        Ok(Some(Packet { stream: index, at, decoded_at, length: raw.duration.max(0) as f64 * step, is_key: packet.is_key(), serial, data: packet }))
    }

    /// When it is shown.
    pub(crate) fn moment(&self, packet: &ff::Packet) -> Seconds { self.at(packet, packet.pts().or(packet.dts())) }
    pub(crate) fn decoded(&self, packet: &ff::Packet) -> Seconds { self.at(packet, packet.dts().or(packet.pts())) }
    fn at(&self, packet: &ff::Packet, time: Option<i64>) -> Seconds {
        let index = packet.raw().stream_index as usize;
        let (Some(time), Some(stream)) = (time, self.about.streams.get(index)) else { return 0.0 };
        (time - self.zeros[index]) as f64 * number(stream.time_base)
    }
    /// A moment of the film in the steps of the stream that leads.
    pub(crate) fn steps(&self, at: Seconds) -> i64 { let step = number(self.about.streams[self.lead].time_base);
        ((at + self.zero) / step.max(1e-9)).round() as i64 }

    /// The next one that the file has of the streams that are wanted. `None` at the end. [`Fault::Stopped`] if somebody jumps or closes it.
    pub(crate) fn fetch(&mut self) -> Result<Option<ff::Packet>, Fault> {
        if self.has_ended { return Ok(None) }
        let mut broken = 0;
        let mut packet = ff::Packet::new();
        loop {
            let went = self.file()?.next(&mut packet);
            let Err(error) = went else {
                let index = packet.raw().stream_index as usize;
                if index >= self.zeros.len() || packet.is_empty() || !(self.is_chosen[index] || index == self.lead) { continue }
                self.date(index, &mut packet);
                return Ok(Some(packet));
            };
            let is_over = self.is_elsewhere();
            self.file()?.forget_error();
            if is_over { return Err(Fault::Stopped) }
            if let Some(fault) = self.link.0.take_failed() { return Err(fault) }
            if error == ff::AGAIN { std::thread::sleep(Duration::from_millis(5)); continue }
            broken += 1;
            // A damaged place doesn't end a film.
            if error == ff::ENDED || broken > MOST_BROKEN || self.store.is_none() {
                self.has_ended = true;
                return Ok(None);
            }
        }
    }

    /// Gives it the times that can be known before the next ones have come.
    fn date(&mut self, index: usize, packet: &mut ff::Packet) {
        let stream = &self.about.streams[index];
        let step = number(stream.time_base).max(1e-9);
        let each = if packet.raw().duration > 0 { packet.raw().duration } else if stream.fps > 0.0 { ((1.0 / stream.fps / step).round() as i64).max(1) } else {
            ((0.04 / step) as i64).max(1) };
        let has_order = stream.setup.raw().video_delay > 0;
        if index == self.lead && self.about.picture.is_some() {
            if self.clock.counts { self.count_on(packet, each, has_order, (0.15 / step) as i64) }
            let (at, decoded) = (self.moment(packet), packet.dts().map(|_| self.decoded(packet)));
            let byte = u64::try_from(packet.raw().pos).ok();
            self.map.saw(byte, decoded, at, packet.is_key());
            if packet.is_key() && self.map.index.is_empty() && let Some(byte) = byte && self.map.way != Way::Own { held(&self.link.0.times).learn(byte, at) }
        } else {
            // Broadcasts say the time of the first packet of several.
            if packet.pts().is_none() { let time = packet.dts().or(self.clock.last[index]); if let Some(time) = time { packet.raw_mut().pts = time } }
            if let Some(time) = packet.pts() { self.clock.last[index] = Some(time + packet.raw().duration.max(0)) }
        }
    }
    /// - `usual`: how far what it says may be from what was counted.
    fn count_on(&mut self, packet: &mut ff::Packet, each: i64, has_order: bool, usual: i64) {
        // They are stored one picture earlier than they are shown, if any leans on a later one.
        let says = packet.dts().map(|time| time + if has_order { each } else { 0 });
        let mut now = self.clock.last[self.lead].or(says).unwrap_or(0);
        if let Some(says) = says && (says - now).abs() > usual { now = if says > now || now - says > 5 * usual { says } else { now - each / 2 } }
        let raw = packet.raw_mut();
        (raw.pts, raw.dts) = (NO_TIME, now);
        self.clock.last[self.lead] = Some(now + each);
    }
    /// Some films only give a time to some pictures. One that others lean on is shown after them, in the gap that they leave.
    fn guess(&mut self, packet: &mut ff::Packet) {
        let stream = &self.about.streams[self.lead];
        let step = number(stream.time_base).max(1e-9);
        let each = if packet.raw().duration > 0 { packet.raw().duration } else if stream.fps > 0.0 { ((1.0 / stream.fps / step).round() as i64).max(1) } else {
            1 };
        let mut others: Vec<i64> = self.clock.lately.iter().copied().collect();
        let (mut near, mut place) = (0, 0);
        while near < 4 && place < 400 {
            if place == self.kept.len() { match self.fetch() { Ok(Some(more)) => self.kept.push_back(more), _ => break } }
            let one = &self.kept[place];
            place += 1;
            if one.raw().stream_index as usize != self.lead { continue }
            near += 1;
            others.extend(one.pts());
        }
        let mut time = packet.dts().unwrap_or_else(|| self.clock.lately.iter().max().map_or(0, |last| last + each));
        for _ in 0..16 {
            if others.iter().all(|one| (one - time).abs() * 2 >= each) { break }
            time += each;
        }
        packet.raw_mut().pts = time;
    }

    /// Nothing that was read until now counts.
    pub(crate) fn forget(&mut self) {
        self.kept.clear();
        self.clock.lately.clear();
        self.clock.last.fill(None);
        self.map.forget();
        self.has_ended = false;
        if let Some(file) = &mut self.file { file.forget_error() }
    }

    /// Goes to the last picture that needs no others before a moment, which then comes first. Everything that was handed on before is from another time, and
    /// has an older number than what this returns.
    /// - `exact`: if not, it is the nearest such picture, which can also be a later one.
    pub fn jump(&mut self, to: Seconds, exact: bool) -> Result<Serial, Fault> {
        self.stop.check()?;
        let now = self.stop.serial();
        // Whoever wants to be elsewhere may have said so already, so that nobody waits for the old place any more.
        let serial = if now == self.turn.serial.load(Relaxed) { self.stop.jumps() } else { now };
        self.turn.serial.store(serial, Relaxed);
        if let Some(live) = &mut self.live { live.jump(to, serial); return Ok(serial) }
        self.link.0.take_failed();
        match self.land(to, exact) {
            // It is to be somewhere else again already, and the next one says where.
            Err(Fault::Stopped) if !self.stop.is_on() => { self.forget(); Ok(serial) }
            Err(fault) => Err(fault),
            Ok(()) => Ok(serial),
        }
    }

    // ---- What comes live

    fn first_of_live(&mut self) -> Result<(), Fault> {
        let (mut first, mut seen) = (0.0f64, 0);
        let mut read = Vec::new();
        while seen < 3 && read.len() < 2000 {
            let Some(packet) = self.fetch()? else { break };
            if packet.raw().stream_index as usize == self.lead { seen += 1; first = first.min(self.moment(&packet)) }
            read.push(packet);
        }
        if first < 0.0 {
            self.zero += first;
            for (zero, stream) in self.zeros.iter_mut().zip(&self.about.streams) { *zero += (first / number(stream.time_base).max(1e-9)).round() as i64 }
        }
        self.kept = read.into();
        Ok(())
    }
    fn go_live(&mut self) -> Result<(), Fault> {
        let serial = self.turn.serial.load(Relaxed);
        if let Some(store) = &self.store { let (ahead, behind) = self.link.0.goal(); store.goes_on(ahead, behind) }
        // Another one reads it from here on, as it has to be taken as it comes, whether anybody watches or not.
        let about = self.about.clone();
        let count = about.streams.len();
        let (turn, store) = (self.turn.clone(), self.store.clone());
        let reading = Film {
            side: self.side.take(), live: None, file: self.file.take(), store: self.store.take(), link: self.link.clone(), stop: self.stop.clone(),
                turn: self.turn.clone(), about, zero: self.zero, zeros: self.zeros.clone(),
            lead: self.lead, is_chosen: vec![true; count], map: Map::new(Way::Own, None), kept: std::mem::take(&mut self.kept),
                clock: std::mem::take(&mut self.clock), has_ended: false, count: UNTIL_INDEX,
            keeper: None, fonts: Arc::default(), late: None,
        };
        // The jumps of whoever watches it are none of whoever reads it.
        self.turn = Arc::new(Turn::default());
        self.turn.serial.store(serial, Relaxed);
        self.live = Some(Live::new(reading, &self.stop, serial, (turn, store))?);
        Ok(())
    }
}

enum Again { /// It is another file than the last time.
    Other, Fault(Fault) }
impl From<Fault> for Again { fn from(fault: Fault) -> Again { Again::Fault(fault) } }

/// Whether FFmpeg should stop waiting.
fn is_over_for(stop: &Stop, turn: &Arc<Turn>) -> Box<dyn Fn() -> bool + Send + Sync> {
    let (stop, turn) = (stop.clone(), turn.clone());
    Box::new(move || stop.is_on() || !turn.is_live.load(Relaxed) && turn.serial.load(Relaxed) != stop.serial())
}

/// Where it is on the disk, if it is there.
fn path_of(url: &str) -> Option<PathBuf> {
    if url.starts_with("file://") { return Url::parse(url).ok()?.to_file_path().ok() }
    (!url.contains("://")).then(|| PathBuf::from(url))
}

fn kind_of(head: &[u8]) -> Kindred {
    let text = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) { return Kindred::Matroska }
    if head.get(4..8) == Some(b"ftyp") { return Kindred::Mp4 }
    if text.trim_ascii_start().starts_with(b"#EXTM3U") { return Kindred::Playlist }
    if text.trim_ascii_start().starts_with(b"<") && text.windows(4).any(|four| four == b"<MPD") { return Kindred::List }
    Kindred::Other
}

/// DASH offers the same film in many sizes. The best one, and each sound once.
fn pick(file: &mut FormatContext) -> Vec<bool> {
    let all = describe::streams(file);
    let worth = |one: &ff::Stream| (one.setup.raw().width as i64 * one.setup.raw().height as i64, one.bit_rate);
    let mut wanted = vec![false; all.len()];
    if let Some(best) = all.iter().filter(|one| one.kind == Kind::Picture && !one.flags.is_cover).max_by_key(|one| worth(one)) { wanted[best.index] = true }
    for one in &all {
        let is_same = |other: &&ff::Stream| other.kind == one.kind && other.language == one.language && other.codec() == one.codec() && other.name == one.name;
        match one.kind {
            Kind::Sound => wanted[one.index] = all.iter().filter(is_same).max_by_key(|other| (other.bit_rate, usize::MAX - other.index))
                .is_some_and(|best| best.index == one.index),
            Kind::Words => wanted[one.index] = true,
            _ => {}
        }
    }
    for (index, is_wanted) in wanted.iter().enumerate() { file.use_stream(index, *is_wanted) }
    wanted
}
