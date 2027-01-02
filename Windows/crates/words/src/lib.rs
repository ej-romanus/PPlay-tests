//! Subtitles, drawn by libass or as the pictures they are. See `docs/engine.md`.
//!
//! One thread draws them, some moments before they have to be there. What it made waits with the times that it is right for, and the thread that shows the film
//! takes it from there without waiting. Nothing is drawn twice: a line that stands still is drawn once, and as long as nothing of it changes its page stays.

mod ass;
mod decode;
mod files;
mod free;
mod letters;
mod limits;
mod look;
mod motion;
mod mp4;
mod page;
mod pictures;
mod spoken;
mod store;
#[cfg(test)]
mod tests;
mod track;
mod worker;

use std::path::PathBuf;
use std::sync::Arc;

use pplay_reel::values::held;
use pplay_reel::{Packet, Seconds, ff};

pub use ass::version as libass_version;
pub use files::read_lines;
pub use letters::{only_said, read_aloud};
pub use look::{Around, Choice, Free, News, Place, REST, SECOND_SIZE, Said, Style, Styled, What, WordsScreen, colour};
pub use page::{Page, Patch, Sheet};
use worker::{Order, Shared};

/// A font that is in the film. Its name is the file's.
#[derive(Clone)]
pub struct Font { pub name: String, pub data: Arc<[u8]> }

/// The subtitles of a film. One handle for any thread: cloning it is cheap, and nothing in it waits for what is being drawn. When the last one goes, so does
/// the thread behind it.
#[derive(Clone)]
pub struct Words(Arc<Handle>);
struct Handle { shared: Arc<Shared> }
impl Drop for Handle { fn drop(&mut self) { held(&self.shared.state).is_over = true; self.shared.wakes.notify_all() } }

impl Words {
    /// - `folders`: fonts of the app's own and of the viewer's.
    /// - `tell`: is called on the thread that draws, with nothing locked.
    pub fn new(folders: Vec<PathBuf>, tell: impl Fn(News) + Send + Sync + 'static) -> Words {
        let shared = Arc::new(Shared::new(Box::new(tell)));
        let theirs = shared.clone();
        if let Err(problem) = std::thread::Builder::new().name("words".into())
            .spawn(move || worker::work(&theirs, folders)) { log::warn!("Subtitles have no thread: {problem}") }
        Words(Arc::new(Handle { shared }))
    }

    /// Another film. Forgets all about the last one, and what was shown of it.
    /// - `streams`: all of them, or only those with words.
    pub fn set_film(&self, streams: &[ff::Stream], fonts: Vec<Font>) {
        let streams: Vec<ff::Stream> = streams.iter().filter(|stream| stream.kind == ff::Kind::Words).cloned().collect();
        self.0.shared.change(|state| {
            state.store.set(streams.iter().map(|stream| (stream.index, decode::is_pictures(stream.codec()), stream.codec())));
            state.orders.retain(|order| !matches!(order, Order::Packet(..)));
            state.orders.push_back(Order::Film(streams, fonts));
            state.forget()
        });
    }

    /// More of the film's fonts, which came later than the film.
    pub fn add_fonts(&self, fonts: Vec<Font>) { self.0.shared.change(|state| { state.orders.push_back(Order::Fonts(fonts)); state.forget() }); }

    /// What to show in one of the two places, or nothing. Other delays, other speeds and another height count at once.
    pub fn show(&self, place: Place, what: Option<Choice>) {
        self.0.shared.change(|state| {
            let now = &mut state.choices[place as usize];
            if *now == what { return false }
            let is_same = now.as_ref().map(|choice| &choice.what) == what.as_ref().map(|choice| &choice.what);
            // Only its times are others: what is drawn goes by the subtitle's own.
            let keeps = is_same && now.as_ref().zip(what.as_ref()).is_some_and(|(now, what)| now.height == what.height && now.is_hidden == what.is_hidden);
            *now = what;
            if !is_same { state.lines[place as usize].clear(); state.orders.retain(|order| !matches!(order, Order::Open(one) if *one == place));
                state.orders.push_back(Order::Open(place)) }
            if !keeps { state.forget(); }
            state.misses = state.has_asked;
            true
        });
    }

    /// A packet of any of the film's subtitles, also of those that nobody chose: then a choice shows at once. Costs no copy, and no more than 48 MB are kept.
    pub fn give(&self, packet: &Packet) {
        let (start, length) = ((packet.at * 1000.0).round() as i64, if packet.length > 0.0 { (packet.length * 1000.0).round() as i64 } else { -1 });
        let mut state = held(&self.0.shared.state);
        let Some(kept) = state.store.add(packet.stream, start, length, &packet.data) else { return };
        let wanted = state.choices.iter().flatten().any(|choice| choice.what == What::Stream(packet.stream));
        if !wanted { return }
        state.orders.push_back(Order::Packet(packet.stream, kept));
        drop(state);
        self.0.shared.wakes.notify_one();
    }

    pub fn set_style(&self, style: &Style) {
        self.0.shared.change(|state| { if state.style == *style { return false } state.style = style.clone(); state.forget(); true });
    }
    pub fn set_screen(&self, screen: &WordsScreen) {
        self.0.shared.change(|state| { if state.screen == *screen { return false } state.screen = *screen; state.forget(); true });
    }

    /// The words for the picture of that moment, if they aren't the same as what this gave last. For the thread that shows the film, with the picture's own
    /// time and once for each: it never waits for anything that is being drawn. Where a moment isn't ready, what was there stays, and [`News::Changed`] says
    /// when it is.
    pub fn at(&self, at: Seconds) -> Option<Arc<Sheet>> {
        let mut state = held(&self.0.shared.state);
        let (sheet, wants) = state.ask(at);
        drop(state);
        if wants { self.0.shared.wakes.notify_one() }
        sheet
    }

    /// When lines of one of the film's streams begin, as far as it has been read.
    pub fn starts(&self, stream: usize) -> Vec<Seconds> { held(&self.0.shared.state).store.starts(stream) }

    /// What is said between two moments of the film, as somebody would read it. Nothing for pictures.
    pub fn said(&self, place: Place, from: Seconds, to: Seconds) -> Vec<Said> {
        let state = held(&self.0.shared.state);
        let Some(choice) = state.choices[place as usize].clone() else { return Vec::new() };
        let (begin, end) = ((choice.moment_at(from) * 1000.0) as i64, (choice.moment_at(to) * 1000.0) as i64);
        let mut found: Vec<track::Text> = state.lines[place as usize].iter().filter(|line| line.start < end && line.end > begin).cloned().collect();
        drop(state);
        found.sort_by_key(|line| line.start);
        let mut all: Vec<Said> = Vec::with_capacity(found.len());
        for line in found {
            let one = Said { from: choice.film_at(line.start as f64 / 1000.0), to: choice.film_at(line.end as f64 / 1000.0), text: read_aloud(&line.text) };
            // Signs are drawn in layers, each with the same words.
            if !one.text.is_empty() && !all.iter().rev().take(20)
                .any(|other| other.text == one.text && other.from <= one.from && other.to >= one.to) { all.push(one) }
        }
        all
    }
}
