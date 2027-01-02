//! Puts words on lines and letters in their places, and draws single letters. See [`pplay_draw::text`] for what goes in and out.
//!
//! Shaping, which finds the glyph for every letter and what stands beside what, is the slow part. It is done once for each text and font,
//! on one endless line and at full size. Breaking that into lines, shrinking it and cutting it off is only arithmetic. Both are kept: a
//! page that asks again for what it had gets the same `Rc`, and another width only breaks the lines again.
//!
//! Everything is kept for each thread by itself, so there are no locks. Only the system's fonts are looked for on a thread of their own. Fonts that were added are known to all threads.

mod carets;
mod emoji;
mod fonts;
pub mod glyph;
mod kept;
mod lines;
mod shape;
mod system;

use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use icu_normalizer::ComposingNormalizerBorrowed;
use pplay_draw::text::{Font, Laid, Setting, Words};
use pplay_draw::Size;

pub use carets::Carets;
use fonts::Fonts;
use kept::Kept;
use lines::arrange;
use shape::{Shaped, Shaping};

struct ShapedEntry { words: Words, font: Font, capitals: bool, shaped: Rc<Shaped> }
struct LaidEntry { words: Words, setting: Setting, room: [u64; 3], laid: Rc<Laid>, carets: Option<Rc<Carets>> }

struct State { fonts: Fonts, shaping: Shaping, shaped: Kept<ShapedEntry>, laid: Kept<LaidEntry> }

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { fonts: Fonts::new(), shaping: Shaping::default(), shaped: Kept::new(512), laid: Kept::new(1024) });
}

/// Adds a font file under a name, for [`pplay_draw::text::Face::Named`]. It is the same file for all threads. A name can't get another file later.
pub fn add_font(name: &str, data: &'static [u8]) { fonts::add(name, data); }

/// The app's language, such as "de" or "zh-Hans". Chinese and Japanese share signs that each writes differently, and where a text doesn't say
/// which it is, this does.
pub fn set_language(language: &str) {
    with(|state| {
        state.fonts.set_language(fontique::Language::parse(language).ok());
        state.shaped.clear();
        state.laid.clear();
    });
}

/// Begins to look for the system's fonts, which takes up to 40 milliseconds, on a thread of its own. Returns at once. Best called when the app
/// starts: a page with only the app's own fonts never waits for it, but one with the first Japanese title or emoji otherwise does.
pub fn prepare() { system::prepare(); }

/// Whether a font that was added has every letter of a text. Spaces, digits and signs don't count. A font that wasn't added has them all.
pub fn covers(name: &str, text: &str) -> bool {
    with(|state| {
        let Some(font) = state.fonts.named(name) else { return true };
        let font = state.fonts.get(font);
        let has = |letter: char| !letter.is_alphabetic() || font.has(letter);
        if text.is_ascii() { text.chars().all(has) } else { ComposingNormalizerBorrowed::new_nfc().normalize_iter(text.chars()).all(has) }
    })
}

/// How wide a text is on one line, in points, not rounded.
pub fn width(text: &str, font: &Font) -> f64 {
    with(|state| state.shape(&Words::plain(text), font, false).map_or(0.0, |shaped| shaped.paragraphs.iter().fold(0.0_f32, |widest, one| widest.max(one.width(0, one.end()))) as f64))
}

/// Puts a text on lines.
/// - `width`, `height`: the room it has, in points. `None` for as much as it likes.
/// - `scale`: pixels for each point. The size is rounded up to whole ones.
pub fn lay_out(words: &Words, setting: &Setting, width: Option<f64>, height: Option<f64>, scale: f64) -> Rc<Laid> {
    with(|state| state.lay_out(words, setting, width, height, scale, false).0)
}

/// Where the caret goes, and what a click means, in the same text on the same lines. A text without letters has one line here, for its caret.
pub fn carets(words: &Words, setting: &Setting, width: Option<f64>, height: Option<f64>, scale: f64) -> Rc<Carets> {
    with(|state| state.lay_out(words, setting, width, height, scale, true).1).unwrap_or_else(|| Rc::new(Carets::nothing(setting.font.size * 1.3)))
}

/// Each letter of a short text as a shape, in points, y down from the foot of the line, and each at its own start. Empty for one without anything to see.
pub fn outlines(text: &str, font: &Font) -> Vec<pplay_draw::Path> {
    with(|state| text.chars().map(|letter| {
        let words = Words::plain(letter.to_string());
        let laid = state.lay_out(&words, &Setting { font: font.clone(), ..Setting::default() }, None, None, 1.0, false).0;
        let run = laid.runs.first()?;
        glyph::outline(&run.font, run.glyphs.first()?.id, run.size, run.bolder, run.leans)
    }).map(Option::unwrap_or_default).collect())
}

/// How high one line of a font is, in points, not rounded: its ascent and its descent.
pub fn line_height(font: &Font) -> f64 { metrics(font).map_or(font.size * 1.3, |(ascent, descent)| ascent + descent) }

/// How far a font's letters go up from their foot, and down from it, in points.
fn metrics(font: &Font) -> Option<(f64, f64)> {
    with(|state| { let number = state.fonts.face(&font.face, font.italic)?; let loaded = state.fonts.get(number); Some((loaded.ascent * font.size, loaded.descent * font.size)) })
}

fn with<T>(work: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(|state| {
        if state.fonts.refresh() { state.shaped.clear(); state.laid.clear(); }
        work(state)
    })
}

fn is_same(one: &Words, other: &Words) -> bool { Rc::ptr_eq(&one.0, &other.0) || one == other }

impl State {
    fn shape(&mut self, words: &Words, font: &Font, capitals: bool) -> Option<Rc<Shaped>> {
        let hash = { let mut hasher = rustc_hash::FxHasher::default(); hash(words, font, &mut hasher); hasher.finish() };
        self.shape_hashed(hash, words, font, capitals)
    }

    fn shape_hashed(&mut self, hash: u64, words: &Words, font: &Font, capitals: bool) -> Option<Rc<Shaped>> {
        if let Some(known) = self.shaped.get(hash, |one| one.capitals == capitals && is_same(&one.words, words) && one.font == *font) { return Some(known.shaped.clone()) }
        let shaped = Rc::new(self.shaping.shape(&mut self.fonts, words, font, capitals)?);
        self.shaped.add(hash, ShapedEntry { words: words.clone(), font: font.clone(), capitals, shaped: shaped.clone() });
        Some(shaped)
    }

    fn lay_out(&mut self, words: &Words, setting: &Setting, width: Option<f64>, height: Option<f64>, scale: f64, with_carets: bool) -> (Rc<Laid>, Option<Rc<Carets>>) {
        // No limit is the same as an endless one.
        let room = [width.unwrap_or(f64::INFINITY).to_bits(), height.unwrap_or(f64::INFINITY).to_bits(), scale.to_bits()];
        let mut hasher = rustc_hash::FxHasher::default();
        hash(words, &setting.font, &mut hasher);
        let words_hash = hasher.finish();
        (room, setting.lines).hash(&mut hasher);
        let hash = hasher.finish();
        let is_it = |one: &LaidEntry| one.room == room && is_same(&one.words, words) && one.setting == *setting;
        if let Some(known) = self.laid.get(hash, is_it) && (!with_carets || known.carets.is_some()) { return (known.laid.clone(), known.carets.clone()) }

        let Some(shaped) = self.shape_hashed(words_hash, words, &setting.font, setting.capitals) else { return (Rc::new(nothing()), None) };
        let arranged = arrange(&shaped, setting, width, height, scale, |style| self.shaping.ellipsis(&mut self.fonts, &shaped, style));
        let carets = with_carets.then(|| Rc::new(Carets::new(&shaped, &arranged, setting, scale)));
        if let Some(known) = self.laid.get(hash, is_it) { known.carets = carets.clone(); return (known.laid.clone(), carets) }
        let laid = Rc::new(arranged.place(&shaped, setting, scale));
        self.laid.add(hash, LaidEntry { words: words.clone(), setting: setting.clone(), room, laid: laid.clone(), carets: carets.clone() });
        (laid, carets)
    }
}

/// For a machine without any font.
fn nothing() -> Laid { Laid { size: Size::ZERO, first_baseline: 0.0, last_baseline: 0.0, runs: vec![], strokes: vec![], is_cut: false, line_count: 0 } }

fn hash(words: &Words, font: &Font, hasher: &mut impl Hasher) {
    for run in words.0.iter() { hasher.write(run.text.as_bytes()); hasher.write_usize(run.text.len()); }
    hasher.write_u64(font.size.to_bits());
}

#[cfg(test)]
mod tests;
