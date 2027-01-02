//! The thread that draws words, and what it shares with the others.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use pplay_reel::values::held;
use pplay_reel::{Seconds, ff};

use crate::ass::Library;
use crate::files::{self, File};
use crate::look::{Choice, Look, News, Place, Style, Styled, What, WordsScreen};
use crate::page::{Page, Part, Sheet, together};
use crate::pictures::Pictures;
use crate::store::{Kept, Store};
use crate::track::{Drawn, Frame, Plain, Text, Track};
use crate::{Font, decode};

/// Seconds a subtitle file's server may say nothing before others are shown instead.
const PATIENCE: Duration = Duration::from_secs(20);
/// How far ahead things are drawn, and how near it may get before the thread is woken again. So it draws some at once and then sleeps for a while.
const AHEAD: Seconds = 0.45;
const NEAR: Seconds = 0.2;
/// Large signs that move take some megabytes for each picture of the film.
const MOST_AHEAD: usize = 96 << 20;
const PLACES: [Place; 2] = [Place::First, Place::Second];

pub(crate) enum Order {
    Film(Vec<ff::Stream>, Vec<Font>),
    /// More fonts of the same film.
    Fonts(Vec<Font>),
    Open(Place),
    Packet(usize, Arc<Kept>),
    /// A file came, for a choice that was counted so.
    Came(Place, u64, Option<Box<File>>),
}

/// What is ready, and from when to when in the times of both places.
struct Ready { from: [i64; 2], to: [i64; 2], sheet: Arc<Sheet> }
impl Ready {
    fn has(&self, ticks: [i64; 2]) -> bool { (0..2).all(|at| self.from[at] <= ticks[at] && ticks[at] < self.to[at]) }
    fn is_over(&self, ticks: [i64; 2]) -> bool { (0..2).any(|at| self.to[at] <= ticks[at]) }
}

pub(crate) struct Shared { pub state: Mutex<State>, pub wakes: Condvar, tell: Box<dyn Fn(News) + Send + Sync> }

#[derive(Default)]
pub(crate) struct State {
    pub is_over: bool,
    pub orders: VecDeque<Order>,
    pub store: Store,
    pub choices: [Option<Choice>; 2],
    pub lines: [Vec<Text>; 2],
    pub style: Style, pub screen: WordsScreen,
    /// Counts what makes everything that is drawn another thing.
    round: u64,
    ready: VecDeque<Ready>,
    /// What is over. Giving some megabytes back takes a while, and the thread that shows the film has none.
    gone: Vec<Ready>,
    /// What the last question was given.
    shown: Option<Arc<Sheet>>,
    /// The moment of the last question, when it came, and how far it is from one picture to the next.
    now: Seconds, asked: Option<Instant>, step: Seconds, pub has_asked: bool, moved: bool,
    /// Somebody asked for something that wasn't there, or would get something else now.
    pub misses: bool,
}

impl State {
    /// Nothing that is ready counts any more.
    pub fn forget(&mut self) -> bool { self.round += 1; self.ready.clear(); self.misses = self.has_asked; true }
    fn ticks(&self, at: Seconds) -> [i64; 2] { std::array::from_fn(|place| self.choices[place].as_ref().map_or(0, |choice| choice.tick_at(at))) }
    fn is_ready(&self, at: Seconds) -> bool { let ticks = self.ticks(at); self.ready.iter().any(|one| one.has(ticks)) }
    fn step(&self) -> Seconds { if self.step > 0.0 { self.step } else { 1.0 / 24.0 } }

    /// What to show, if that is something else, and whether there is something to draw.
    pub fn ask(&mut self, at: Seconds) -> (Option<Arc<Sheet>>, bool) {
        let step = at - self.now;
        // Not a pause and not a jump. Pictures that were left out count for no more than they are.
        if self.has_asked && step > 0.004 && step < 0.13 { self.step = if self.step > 0.0 && step > self.step * 1.5 { self.step } else { step } }
        self.moved = self.has_asked && step > 0.0 && step < 0.5;
        (self.now, self.asked, self.has_asked) = (at, Some(Instant::now()), true);
        let ticks = self.ticks(at);
        if step < 0.0 && !self.ready.iter().any(|one| one.has(ticks)) { self.ready.clear() }
        while let Some(one) = self.ready.pop_front_if(|one| one.is_over(ticks)) { self.gone.push(one) }
        let Some(found) = self.ready.iter().find(|one| one.has(ticks)) else { self.misses = true; return (None, true) };
        self.misses = false;
        let wants = !self.is_ready(at + NEAR);
        if self.shown.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, &found.sheet)) { return (None, wants) }
        self.shown = Some(found.sheet.clone());
        (self.shown.clone(), wants)
    }

    /// Which moment to draw next, or `None` if all is ready for a while.
    /// - `cost`: seconds that the last ones took that move.
    fn next(&self, cost: Seconds) -> Option<Seconds> {
        if !self.has_asked { return None }
        let (step, is_now) = (self.step(), self.is_ready(self.now));
        let mut from = self.now;
        // Where drawing takes longer than pictures last, what is drawn for now comes too late every time.
        if !is_now && self.is_running() && cost > step * 0.7 { from += (cost / step).ceil() * step }
        let mut room = MOST_AHEAD;
        for one in &self.ready { room = room.saturating_sub(one.sheet.page.bytes.len()) }
        let to = self.now + if room == 0 { 2.0 * step } else if is_now || from > self.now { AHEAD } else { 0.0 };
        let mut at = from;
        while at <= to + 1e-6 { if !self.is_ready(at) { return Some(at) } at += step }
        None
    }
    fn is_running(&self) -> bool { self.moved && self.asked.is_some_and(|asked| asked.elapsed() < Duration::from_millis(150)) }

    fn keep(&mut self, one: Ready) {
        // In the order of the film. What doesn't fit in there is from before a jump.
        if self.ready.back().is_some_and(|last| (0..2).any(|at| last.from[at] > one.from[at])) { self.ready.retain(|other| (0..2)
            .all(|at| other.from[at] <= one.from[at])) }
        self.ready.push_back(one);
    }
    /// A track has something new between those.
    fn changed(&mut self, place: usize, from: i64, to: i64) {
        let has = self.has_asked && self.is_ready(self.now);
        self.ready.retain_mut(|one| {
            if one.to[place] <= from || one.from[place] >= to { return true }
            one.to[place] = from;
            one.from[place] < from
        });
        if has && !self.is_ready(self.now) { self.misses = true }
    }
}

impl Shared {
    pub fn new(tell: Box<dyn Fn(News) + Send + Sync>) -> Shared { Shared { state: Mutex::default(), wakes: Condvar::new(), tell } }
    /// - `work`: says whether anything is another now.
    pub fn change(&self, work: impl FnOnce(&mut State) -> bool) { if work(&mut held(&self.state)) { self.wakes.notify_one() } }
}

/// What is open in one of the two places.
enum Open { Words(Box<Track>), Pictures(Box<Pictures>) }
impl Open {
    fn draw(&mut self, now: i64) -> Drawn { match self { Open::Words(track) => track.draw(now), Open::Pictures(pictures) => pictures.draw(now) } }
}
struct Seat {
    what: Option<What>,
    open: Option<Open>, plain: Plain,
    file: Option<Box<File>>,
    /// Counts what was asked for, so that a file that comes late doesn't take the place of another.
    count: u64,
    /// What was drawn last. It holds as long as nothing new comes.
    last: Option<(u64, Drawn)>,
}

struct Worker<'a> {
    shared: &'a Arc<Shared>,
    folders: Vec<PathBuf>,
    /// Fonts of the app's own, and with them those of the film. Only its own styled lines use those: one that is called as the viewer's would take its place.
    library: Option<Rc<Library>>, film_library: Option<Rc<Library>>,
    found: Vec<(PathBuf, Option<std::time::SystemTime>)>,
    streams: Vec<ff::Stream>, fonts: Vec<Font>,
    seats: [Seat; 2],
    style: Style, screen: WordsScreen,
    /// The last sheet, and what it is made of.
    sheet: Option<(Vec<Part>, Arc<Sheet>)>, nothing: Option<Arc<Sheet>>,
    cost: Seconds,
}

pub(crate) fn work(shared: &Arc<Shared>, folders: Vec<PathBuf>) {
    let seat = || Seat { what: None, open: None, plain: Plain::default(), file: None, count: 0, last: None };
    let mut worker = Worker { shared, folders, library: None, film_library: None, found: Vec::new(), streams: Vec::new(), fonts: Vec::new(),
        seats: [seat(), seat()], style: Style::default(),
        screen: WordsScreen::default(), sheet: None, nothing: None, cost: 0.0 };
    worker.run();
    Page::forget_spare();
}

impl Worker<'_> {
    fn run(&mut self) {
        loop {
            let mut state = held(&self.shared.state);
            let job = loop {
                if state.is_over { return }
                if !state.orders.is_empty() || state.style != self.style || state.screen != self.screen { break None }
                if state.misses && state.is_ready(state.now) {
                    state.misses = false;
                    drop(state);
                    (self.shared.tell)(News::Changed);
                    state = held(&self.shared.state);
                    continue;
                }
                if let Some(at) = state.next(self.cost) { break Some((at, state.round, state.ticks(at), state.step(), std::mem::take(&mut state.gone))) }
                // It may stop at a picture that was left out because drawing takes so long.
                let waits = state.misses && state.is_running();
                state = if waits { self.shared.wakes.wait_timeout(state, Duration::from_millis(160)).unwrap_or_else(PoisonError::into_inner).0 }
                    else { self.shared.wakes.wait(state).unwrap_or_else(PoisonError::into_inner) };
            };
            match job {
                Some((at, round, ticks, step, gone)) => { drop(state); drop(gone); self.draw(at, round, ticks, step) }
                None => {
                    let orders = std::mem::take(&mut state.orders);
                    let (style, screen) = ((state.style != self.style).then(|| state.style.clone()), (state.screen != self.screen).then_some(state.screen));
                    drop(state);
                    if style.is_some() || screen.is_some() { self.restyle(style, screen) }
                    let choices = held(&self.shared.state).choices.clone();
                    self.reseat(&choices);
                    for order in orders { self.follow(order) }
                }
            }
        }
    }

    fn plain(&self, place: Place) -> Plain { Plain { is_plain: place == Place::Second || self.style.styled == Styled::Plain,
        is_quiet: self.style.hides_sounds } }
    fn look(&self, place: Place, choice: &Choice) -> Look { Look::of(&self.style, place, choice, self.screen.is_ordinary_hd) }

    fn restyle(&mut self, style: Option<Style>, screen: Option<WordsScreen>) {
        if let Some(screen) = screen { self.screen = screen }
        if let Some(style) = style {
            let has_font = style.font != self.style.font;
            self.style = style;
            // The viewer may have added it just now.
            if has_font && self.library.is_some() && self.find_fonts() {
                for seat in &mut self.seats { if let Some(Open::Words(track)) = &mut seat.open { track.fonts_changed() } } }
        }
        for place in PLACES { if self.seats[place as usize].what.is_some()
            && self.seats[place as usize].plain != self.plain(place) { self.open(place, false) } }
    }
    /// What counts for each place may have changed with any order.
    fn reseat(&mut self, choices: &[Option<Choice>; 2]) {
        let frame = Frame::of(&self.screen);
        for place in PLACES {
            let Some(choice) = &choices[place as usize] else { continue };
            let look = self.look(place, choice);
            let seat = &mut self.seats[place as usize];
            match &mut seat.open {
                Some(Open::Words(track)) => { track.set_look(&look); track.set_frame(frame) }
                Some(Open::Pictures(pictures)) => { pictures.set_look(&look); pictures.set_frame(frame) }
                None => {}
            }
            seat.last = None;
        }
    }

    fn follow(&mut self, order: Order) {
        match order {
            Order::Film(streams, fonts) => {
                (self.streams, self.fonts) = (streams, fonts);
                self.film_library = None;
                // What was chosen was for the last one. A file goes on.
                for place in PLACES { if matches!(self.seats[place as usize].what, Some(What::Stream(_))) { self.open(place, false) } }
            }
            Order::Fonts(fonts) => {
                self.fonts.extend(fonts);
                self.film_library = None;
                for place in PLACES { if matches!(self.seats[place as usize].what, Some(What::Stream(_))) { self.open(place, false) } }
            }
            Order::Open(place) => {
                self.seats[place as usize].file = None;
                self.open(place, true);
            }
            Order::Packet(stream, kept) => {
                for place in PLACES { if self.seats[place as usize].what == Some(What::Stream(stream)) {
                    let range = self.add(place, &kept);
                    self.publish(place, range);
                } }
            }
            Order::Came(place, count, file) => {
                let seat = &mut self.seats[place as usize];
                if seat.count != count { return }
                seat.file = file;
                self.fill(place);
            }
        }
    }

    /// Opens what is chosen.
    /// - `is_new`: a file has to be fetched, and whoever asked wants to hear how it went.
    fn open(&mut self, place: Place, is_new: bool) {
        let choice = held(&self.shared.state).choices[place as usize].clone();
        let plain = self.plain(place);
        let seat = &mut self.seats[place as usize];
        seat.count += 1;
        (seat.open, seat.last, seat.plain, seat.what) = (None, None, plain, choice.as_ref().map(|choice| choice.what.clone()));
        self.nothing = None;
        let Some(choice) = choice else { let mut state = held(&self.shared.state); state.lines[place as usize].clear(); state.forget(); return };
        match &choice.what {
            What::File(_) if self.seats[place as usize].file.is_some() => self.fill(place),
            What::File(file) => if is_new {
                let (file, count, shared) = (file.clone(), self.seats[place as usize].count, self.shared.clone());
                let work = move || {
                    let read = fetched(&file).and_then(|(bytes, about)| files::read(&bytes, ending(&file), about.as_deref()));
                    shared.change(|state| { state.orders.push_back(Order::Came(place, count, read.map(Box::new))); true });
                };
                // A server can take a while, and the other subtitles go on.
                if std::thread::Builder::new().name("words file".into()).spawn(work).is_err() { (self.shared.tell)(News::Missed(place)) }
            },
            What::Stream(stream) => {
                let found = self.streams.iter().find(|one| one.index == *stream).cloned();
                let open = found.and_then(|stream| self.opened(place, &choice, stream.codec(), stream.setup.raw().codec_tag, Some(&stream.setup), true));
                self.seats[place as usize].open = open;
                // Those that come while it reads these are known to it already, and don't count twice.
                let lines = held(&self.shared.state).store.of(*stream);
                for kept in &lines { self.add(place, kept); }
                self.ready(place, is_new);
            }
        }
    }
    /// With what is in the file.
    fn fill(&mut self, place: Place) {
        let choice = held(&self.shared.state).choices[place as usize].clone();
        let Some((choice, file)) = choice.zip(self.seats[place as usize].file.take()) else { return self.ready(place, true) };
        let mut open = self.opened(place, &choice, file.codec, 0, file.setup.as_ref(), false);
        for line in &file.lines {
            match &mut open {
                Some(Open::Words(track)) => { track.add(line.packet.bytes(), line.start, line.length, line.key); }
                Some(Open::Pictures(pictures)) => { pictures.add(&line.packet, line.start, line.length); }
                None => {}
            }
        }
        let seat = &mut self.seats[place as usize];
        (seat.open, seat.file) = (open, Some(file));
        self.ready(place, true);
    }
    fn opened(&mut self, place: Place, choice: &Choice, codec: ff::CodecId, tag: u32, setup: Option<&ff::Parameters>, is_own: bool) -> Option<Open> {
        let (plain, look, frame) = (self.plain(place), self.look(place, choice), Frame::of(&self.screen));
        if decode::is_pictures(codec) {
            let mut pictures = Pictures::open(codec, setup, plain.is_plain, &look)?;
            pictures.set_frame(frame);
            return Some(Open::Pictures(Box::new(pictures)));
        }
        let library = self.library(is_own && !plain.is_plain && !self.fonts.is_empty()
            && matches!(codec, ff::ffi::AVCodecID::AV_CODEC_ID_ASS | ff::ffi::AVCodecID::AV_CODEC_ID_SSA))?;
        let mut track = Track::open(codec, tag, setup, plain, &look, &library)?;
        track.set_frame(frame);
        // While nobody waits for a line yet.
        track.find_fonts();
        Some(Open::Words(Box::new(track)))
    }
    fn add(&mut self, place: Place, kept: &Kept) -> Option<(i64, i64)> {
        let seat = &mut self.seats[place as usize];
        let range = match seat.open.as_mut()? {
            Open::Words(track) => track.add(kept.packet.bytes(), kept.start, kept.length,
                kept.packet.side_data(ff::ffi::AVPacketSideDataType::AV_PKT_DATA_WEBVTT_SETTINGS).map_or(2, crate::letters::place_of)),
            Open::Pictures(pictures) => pictures.add(&kept.packet, kept.start, kept.length),
        };
        if range.is_some() { seat.last = None }
        range
    }
    /// Everything of it is another now.
    fn ready(&mut self, place: Place, tells: bool) {
        let seat = &mut self.seats[place as usize];
        seat.last = None;
        let lines = match &seat.open { Some(Open::Words(track)) => track.lines().to_vec(), _ => Vec::new() };
        let is_there = seat.open.is_some();
        { let mut state = held(&self.shared.state); state.lines[place as usize] = lines; state.forget(); }
        if tells { (self.shared.tell)(if is_there { News::Ready(place) } else { News::Missed(place) }) }
    }
    /// - `range`: where something is new.
    fn publish(&mut self, place: Place, range: Option<(i64, i64)>) {
        let Some((from, to)) = range else { return };
        let mut state = held(&self.shared.state);
        if let Some(Open::Words(track)) = &self.seats[place as usize].open {
            let (new, had) = (track.lines(), &mut state.lines[place as usize]);
            // Captions can say something else about what was there.
            if track.changes_lines() || new.len() < had.len() { *had = new.to_vec() } else { had.extend_from_slice(&new[had.len()..]) }
        }
        // A line can close a gap to the one before it.
        let least = if self.style.closes_gaps { 210 } else { 0 };
        state.changed(place as usize, from.saturating_sub(least), to.saturating_add(least));
    }

    fn library(&mut self, for_film: bool) -> Option<Rc<Library>> {
        let known = if for_film { &self.film_library } else { &self.library };
        if let Some(library) = known { return Some(library.clone()) }
        let library = Library::new()?;
        if for_film { for font in &self.fonts { library.add_font(&font.name, &font.data) } self.film_library = Some(library.clone()) } else {
            self.library = Some(library.clone()) }
        self.found.clear();
        if for_film && let Some(other) = self.library.take() { self.find_fonts(); self.library = Some(other) } else { self.find_fonts(); }
        Some(library)
    }
    /// Gives what is new in the folders to those who draw. Says whether there was anything.
    fn find_fonts(&mut self) -> bool {
        let mut has = false;
        for folder in &self.folders {
            let Ok(files) = std::fs::read_dir(folder) else { continue };
            for file in files.flatten() {
                let path = file.path();
                let is_font = path.extension().and_then(|ending| ending.to_str())
                    .is_some_and(|ending| ["ttf", "otf", "ttc", "otc"].iter().any(|one| ending.eq_ignore_ascii_case(one)));
                let one = (path, file.metadata().ok().and_then(|about| about.modified().ok()));
                if !is_font || self.found.contains(&one) { continue }
                let Ok(bytes) = std::fs::read(&one.0) else { continue };
                let name = one.0.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                for library in [&self.library, &self.film_library].into_iter().flatten() { library.add_font(&name, &bytes) }
                self.found.push(one);
                has = true;
            }
        }
        has
    }

    fn draw(&mut self, at: Seconds, round: u64, ticks: [i64; 2], step: Seconds) {
        let began = Instant::now();
        let hidden = { let state = held(&self.shared.state); [0, 1].map(|place| state.choices[place].as_ref().is_none_or(|choice| choice.is_hidden)) };
        let (mut from, mut to, mut parts, mut moves) = ([i64::MIN; 2], [i64::MAX; 2], Vec::new(), false);
        for place in 0..2 {
            let (seat, now) = (&mut self.seats[place], ticks[place]);
            if hidden[place] { continue }
            let Some(open) = &mut seat.open else { continue };
            let known = seat.last.as_ref().filter(|last| last.0 == round && !last.1.moves && last.1.from <= now && now < last.1.to);
            if known.is_none() { seat.last = Some((round, open.draw(now))) }
            let Some((_, drawn)) = &seat.last else { continue };
            (from[place], to[place]) = (drawn.from, drawn.to);
            parts.extend(drawn.parts.iter().cloned());
            if drawn.moves {
                moves = true;
                // Half a picture to both sides, for times that aren't even. With more than one to go if drawing takes longer than they last.
                let half = (step * 500.0).ceil() as i64;
                let lasts = if self.cost > step * 0.7 { ((self.cost / step).ceil() * step * 1000.0) as i64 } else { 0 };
                (from[place], to[place]) = (from[place].max(now - half), to[place].min(now + half.max(lasts + half - (step * 1000.0) as i64) + 1));
            }
        }
        let sheet = self.sheet_of(parts);
        // One slow picture, such as the first with new letters, says little.
        if moves { let took = began.elapsed().as_secs_f64();
            self.cost += (took - self.cost) * if took > self.cost { 0.3 } else { 0.5 } } else { self.cost = 0.0 }
        let mut state = held(&self.shared.state);
        if state.round != round { return }
        state.keep(Ready { from, to, sheet });
        if log::log_enabled!(log::Level::Trace) { log::trace!("words for {at:.3} took {:.1} ms", began.elapsed().as_secs_f64() * 1000.0) }
    }
    /// The same one as before if it has the same in it.
    fn sheet_of(&mut self, parts: Vec<Part>) -> Arc<Sheet> {
        let brightness = self.style.brightness as f32;
        if let Some((before, sheet)) = &self.sheet && sheet.brightness == brightness && before.len() == parts.len()
            && before.iter().zip(&parts).all(|(a, b)| Arc::ptr_eq(&a.page, &b.page) && a.patches == b.patches) { return sheet.clone() }
        let sheet = match together(&parts.iter().collect::<Vec<_>>()) {
            // Its parts are the same, and only stand elsewhere.
            Some((_, patches)) if parts.len() > 1 && self.sheet.as_ref()
                .is_some_and(|(before, _)| before.len() == parts.len() && before.iter().zip(&parts).all(|(a, b)| Arc::ptr_eq(&a.page, &b.page))) =>
                Arc::new(Sheet { page: self.sheet.as_ref().map_or_else(Page::empty, |(_, sheet)| sheet.page.clone()), patches, brightness }),
            Some((page, patches)) => Arc::new(Sheet { page, patches, brightness }),
            None => self.nothing.get_or_insert_with(|| Arc::new(Sheet { page: Page::empty(), patches: Vec::new(), brightness: 1.0 })).clone(),
        };
        self.sheet = Some((parts, sheet.clone()));
        sheet
    }
}

// Files

/// Only the end of a path or an address, which tells what kind it is.
fn ending(file: &str) -> &str {
    let path = if file.contains("://") { file.split(['?', '#']).next().unwrap_or(file) } else { file };
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The bytes of a file, and what came along with a VobSub.
fn fetched(file: &str) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
    if file.starts_with("http://") || file.starts_with("https://") { return downloaded(file).map(|bytes| (bytes, None)) }
    let own = if file.starts_with("file://") { pplay_base::net::Url::parse(file).ok().and_then(|url| url.to_file_path().ok())? } else { PathBuf::from(file) };
    let (path, beside) = match own.extension().and_then(|ending| ending.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("idx") => (own.with_extension("sub"), Some(own)),
        Some("sub") => { let beside = own.with_extension("idx"); (own, Some(beside)) }
        _ => (own, None),
    };
    // No subtitles are as large as that. A film that somebody took for some would fill the memory.
    let small = |path: &Path| std::fs::metadata(path).is_ok_and(|about| about.is_file() && about.len() < 512 << 20).then(|| std::fs::read(path).ok()).flatten();
    Some((small(&path)?, beside.and_then(|path| small(&path)).filter(|bytes| bytes.len() < 1 << 20)))
}

/// A file that doesn't come is asked for once more, unless the server says that there is none, or nothing at all.
fn downloaded(url: &str) -> Option<Vec<u8>> {
    use pplay_base::net::{Ask, NetError, fetch};
    for again in [false, true] {
        if again { std::thread::sleep(Duration::from_secs(2)) }
        match wait_for(fetch(Ask::get(url).timeout(PATIENCE).most(512 << 20))) {
            Ok(answer) if answer.status < 400 => return Some(answer.body.to_vec()),
            Ok(answer) if answer.status < 500 && answer.status != 429 => return None,
            Err(NetError::TimedOut) => return None,
            _ => {}
        }
    }
    None
}
/// Waits on this thread, which has nothing else to do.
fn wait_for<T>(work: impl Future<Output = T>) -> T {
    struct Here(std::thread::Thread);
    impl Wake for Here { fn wake(self: Arc<Self>) { self.0.unpark() } }
    let (waker, mut work) = (Waker::from(Arc::new(Here(std::thread::current()))), pin!(work));
    loop {
        match work.as_mut().poll(&mut Context::from_waker(&waker)) { Poll::Ready(answer) => return answer, Poll::Pending => std::thread::park() }
    }
}
