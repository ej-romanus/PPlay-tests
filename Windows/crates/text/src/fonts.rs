//! Which font draws which letter: the app's own files, then the system's for what they lack.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use fontique::{Attributes, Blob, CharmapIndex, Collection, CollectionOptions, FamilyId, FontInfoOverride, FontStyle, FontWeight, FontWidth, GenericFamily, Language, QueryFont, Script, SourceCache};
use parley_engine::itemize::Segment;
use parley_engine::shape::{CharCluster, Coverage};
use parley_engine::{FontData, FontInstance, FontInstanceRef, FontSelector, ShapeOptions};
use pplay_draw::text::{Face, FontFile};
use rustc_hash::FxHashMap;
use skrifa::MetadataProvider;
use skrifa::raw::TableProvider;

use crate::system::{self, Found};

/// The files of [`crate::add_font`], for all threads.
static ADDED: RwLock<Vec<Added>> = RwLock::new(Vec::new());
/// How many they are, so that nobody has to take the lock to see that there is nothing new.
static COUNT: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
struct Added { name: Arc<str>, data: Blob<u8>, weight: f32 }

pub fn add(name: &str, data: &'static [u8]) {
    let weight = match skrifa::FontRef::new(data) {
        Ok(font) => font.os2().map_or(400.0, |table| table.us_weight_class() as f32),
        Err(error) => return log::error!("The font {name} can't be read: {error}"),
    };
    let mut added = ADDED.write().unwrap_or_else(PoisonError::into_inner);
    if added.iter().any(|one| &*one.name == name) { return }
    added.push(Added { name: name.into(), data: Blob::new(Arc::new(data)), weight });
    COUNT.store(added.len(), Ordering::Release);
}

/// What a font from the system should look like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wish { weight: u16, width: u16, italic: bool }

impl Wish {
    fn attributes(self) -> Attributes {
        Attributes {
            width: FontWidth::from_percentage(self.width as f32),
            style: if self.italic { FontStyle::Italic } else { FontStyle::Normal },
            weight: FontWeight::new(self.weight as f32),
        }
    }
}

/// A font that is in use.
pub struct Loaded {
    pub file: FontFile,
    instance: FontInstance,
    charmap: CharmapIndex,
    /// Which of the first 128 letters it has.
    ascii: u128,
    wish: Wish,
    /// In parts of the size, as are all measures here. The descent is positive.
    pub ascent: f64,
    pub descent: f64,
    /// The upper edge of a line under the letters, below their foot, and how thick it is.
    pub underline: (f64, f64),
    pub strike: (f64, f64),
    /// See [`pplay_draw::text::GlyphRun`]. In parts of the size.
    pub bolder: f64,
    pub leans: f32,
    pub is_colored: bool,
    /// The width of the widest digit, where the font has no digits of one width of its own.
    pub digit: Option<f32>,
}

impl Loaded {
    fn new(font: QueryFont, wish: Wish, bolder: f64) -> Option<Loaded> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let parsed = skrifa::FontRef::from_index(font.blob.data(), font.index).ok()?;
        let location = parsed.axes().location(font.synthesis.variation_settings().map(|(tag, value)| (skrifa::Tag::new(&tag.to_bytes()), value)));
        let metrics = parsed.metrics(skrifa::instance::Size::new(1.0), &location);
        let widths = parsed.glyph_metrics(skrifa::instance::Size::new(1.0), &location);
        let letters = font.charmap()?;
        let has = |letter: char| letters.map(letter).is_some_and(|glyph| glyph != 0);
        let ascii = (0..128_u8).filter(|&letter| has(letter as char)).fold(0, |all, letter| all | 1_u128 << letter);
        let has_even_digits = parsed.gsub().and_then(|table| table.feature_list()).is_ok_and(|list| list.feature_records().iter().any(|one| one.feature_tag() == skrifa::Tag::new(b"tnum")));
        let digit = ('0'..='9').filter_map(|digit| widths.advance_width(letters.map(digit)?.into())).reduce(f32::max).filter(|_| !has_even_digits);
        let is_colored = [b"COLR", b"CBDT", b"sbix"].iter().any(|tag| parsed.table_data(skrifa::Tag::new(tag)).is_some());
        let coords: Rc<[i16]> = if location.coords().iter().all(|at| at.to_bits() == 0) { Rc::new([]) } else { location.coords().iter().map(|at| at.to_bits()).collect() };
        // What HarfBuzz takes where a font doesn't say.
        let line = |own: Option<skrifa::metrics::Decoration>, other: f64| own.filter(|own| own.thickness > 0.0).map_or((other, 1.0 / 18.0), |own| (-own.offset as f64, own.thickness as f64));
        let (ascent, descent) = (exact(metrics.ascent, metrics.units_per_em), exact(-metrics.descent, metrics.units_per_em));
        let (underline, strike) = (line(metrics.underline, 1.0 / 18.0), line(metrics.strikeout, -ascent / 2.0));
        let (blob, index) = (font.blob.clone(), font.index);
        let data: Arc<dyn AsRef<[u8]> + Send + Sync> = blob.into_raw_parts().0;
        let bolder = if is_colored { 0.0 } else { bolder };
        Some(Loaded {
            file: FontFile { id: NEXT.fetch_add(1, Ordering::Relaxed), data, index, coords },
            ascii, wish, ascent, descent, underline, strike, bolder, is_colored, digit,
            leans: font.synthesis.skew().unwrap_or(0.0),
            charmap: font.charmap_index,
            instance: FontInstance { font: FontData { data: font.blob, index }, synthesis: font.synthesis },
        })
    }

    pub fn has(&self, letter: char) -> bool {
        if (letter as u32) < 128 { return self.ascii >> letter as u32 & 1 == 1 }
        self.charmap.charmap(self.instance.font.data.data()).and_then(|map| map.map(letter)).is_some_and(|glyph| glyph != 0)
    }

}

/// A measure as the font's units say it, without what is lost when it is brought to parts of one.
fn exact(part: f32, units: u16) -> f64 { let units = units.max(1) as f64; (part as f64 * units).round() / units }

/// The families that one script's letters come from, in their order, each looked at only when it is needed.
struct Chain { families: Vec<FamilyId>, loaded: Vec<Option<Option<usize>>> }

pub struct Fonts {
    /// Only the app's own.
    collection: Collection,
    sources: SourceCache,
    seen: usize,
    weights: Vec<(Arc<str>, f32)>,
    loaded: Vec<Rc<Loaded>>,
    faces: Vec<(Face, bool, usize)>,
    /// Names that were asked for and that nobody added yet.
    has_missed: bool,
    /// Without a script: for emoji.
    chains: FxHashMap<(Option<Script>, Option<Language>, Wish), Chain>,
    picked: FxHashMap<(char, bool, Script, Option<Language>, Wish), Option<usize>>,
    /// The app's.
    pub language: Option<Language>,
}

const SYSTEM: [&str; 6] = ["Segoe UI", "Inter", "Noto Sans", "DejaVu Sans", "Liberation Sans", "Tahoma"];
/// Those with narrow letters.
const NARROW: [&str; 4] = ["Bahnschrift", "Roboto Condensed", "Liberation Sans Narrow", "DejaVu Sans Condensed"];
const ORDINARY: [&str; 4] = ["Arial", "Liberation Sans", "Helvetica", "DejaVu Sans"];
const MONO: [&str; 6] = ["Cascadia Mono", "Consolas", "JetBrains Mono", "DejaVu Sans Mono", "Liberation Mono", "Courier New"];

impl Fonts {
    pub fn new() -> Fonts {
        Fonts {
            collection: Collection::new(CollectionOptions { shared: false, system_fonts: false }), sources: SourceCache::default(), seen: 0, weights: vec![], loaded: vec![], faces: vec![],
            has_missed: false, chains: FxHashMap::default(), picked: FxHashMap::default(), language: None,
        }
    }

    /// Takes up what was added since the last time. Says whether something that was laid out may look different now.
    pub fn refresh(&mut self) -> bool {
        if COUNT.load(Ordering::Acquire) == self.seen { return false }
        let added = ADDED.read().unwrap_or_else(PoisonError::into_inner);
        for one in &added[self.seen..] {
            // Its own family, of one font. Whatever weight is asked for, this one is found.
            let about = FontInfoOverride { family_name: Some(&one.name), weight: Some(FontWeight::new(one.weight)), width: Some(FontWidth::NORMAL), ..FontInfoOverride::default() };
            self.collection.register_fonts(one.data.clone(), Some(about));
            self.weights.push((one.name.clone(), one.weight));
        }
        self.seen = added.len();
        if !std::mem::take(&mut self.has_missed) { return false }
        self.faces.clear();
        true
    }

    pub fn set_language(&mut self, language: Option<Language>) { self.language = language; }

    pub fn get(&self, number: usize) -> &Rc<Loaded> { &self.loaded[number] }

    /// The font that was chosen for letters of a style with the font `own`.
    pub fn chosen(&self, instance: &FontInstance, own: usize) -> Option<&Rc<Loaded>> {
        let own = &self.loaded[own];
        if own.instance == *instance { return Some(own) }
        self.loaded.iter().find(|one| one.wish == own.wish && one.instance == *instance)
    }

    /// One of the app's own, always with the weight it has.
    pub fn named(&mut self, name: &str) -> Option<usize> { self.own(name, false) }

    fn own(&mut self, name: &str, italic: bool) -> Option<usize> {
        let weight = self.weights.iter().find(|one| &*one.0 == name)?.1;
        let wish = Wish { weight: weight as u16, width: 100, italic };
        let family = self.collection.family_id(name)?;
        let found = system::find(&mut self.collection, &mut self.sources, family, wish.attributes())?;
        self.keep(found, wish)
    }

    /// The font for a face. `None` only when the system has no fonts at all.
    pub fn face(&mut self, face: &Face, italic: bool) -> Option<usize> {
        if let Some(known) = self.faces.iter().find(|one| one.1 == italic && one.0 == *face) { return Some(known.2) }
        let found = match face {
            Face::Named(name) => match self.own(name, italic) {
                Some(own) => own,
                None => {
                    log::warn!("The font {name} was never added");
                    self.has_missed = true;
                    let weight = [("Title", 800), ("SemiBold", 600), ("Bold", 700), ("Medium", 500)].iter().find(|one| name.ends_with(one.0)).map_or(400, |one| one.1);
                    self.find_system(&[], &SYSTEM, GenericFamily::SansSerif, Wish { weight, width: 100, italic })?
                }
            },
            &Face::System { weight, width } => self.find_system(if width < 90 { &NARROW } else { &[] }, &SYSTEM, GenericFamily::SystemUi, Wish { weight, width, italic })?,
            Face::Family { name, weight } => {
                let (name, wish) = (name.to_string(), Wish { weight: *weight, width: 100, italic });
                let found = system::ask(move |system| { let wish = wish.attributes(); system.first(&[&name], wish).or_else(|| system.any(&ORDINARY, GenericFamily::SansSerif, wish)) })?;
                self.keep(found, wish)?
            }
            &Face::Mono { weight } => self.find_system(&[], &MONO, GenericFamily::Monospace, Wish { weight, width: 100, italic })?,
        };
        self.faces.push((face.clone(), italic, found));
        Some(found)
    }

    fn find_system(&mut self, better: &'static [&'static str], names: &'static [&'static str], generic: GenericFamily, wish: Wish) -> Option<usize> {
        let found = system::ask(move |system| { let wish = wish.attributes(); system.first(better, wish).or_else(|| system.any(names, generic, wish)) })?;
        self.keep(found, wish)
    }

    fn keep(&mut self, Found { font, weight, has_weights }: Found, wish: Wish) -> Option<usize> {
        // A font without bold letters is drawn bolder, by as much as Skia does. Only the app's own never are: each is asked for with its own weight.
        let lacks = if has_weights || wish.weight < 600 { 0.0 } else { wish.weight as f64 - weight as f64 };
        let bolder = if lacks >= 200.0 { (lacks / 300.0).min(1.0) / 26.0 } else { 0.0 };
        let known = |one: &Rc<Loaded>| one.wish == wish && one.instance.font.data.id() == font.blob.id() && one.instance.font.index == font.index && one.instance.synthesis == font.synthesis;
        if let Some(known) = self.loaded.iter().position(known) { return Some(known) }
        self.loaded.push(Rc::new(Loaded::new(font, wish, bolder)?));
        Some(self.loaded.len() - 1)
    }

    /// Goes through the fonts for a script, or through those for emoji, until one has it all.
    fn search(&mut self, script: Option<Script>, language: Option<Language>, wish: Wish, mut has_all: impl FnMut(&Fonts, usize) -> bool) -> Option<usize> {
        let key = (script, if script.is_some() { language } else { None }, wish);
        if !self.chains.contains_key(&key) {
            let families = system::ask(move |system| Some(system.families(key.0, key.1))).unwrap_or_default();
            self.chains.insert(key, Chain { loaded: vec![None; families.len()], families });
        }
        for place in 0..self.chains[&key].families.len() {
            let chain = &self.chains[&key];
            let number = match chain.loaded[place] {
                Some(known) => known,
                None => {
                    let family = chain.families[place];
                    let number = system::ask(move |system| system.load(family, wish.attributes())).and_then(|found| self.keep(found, wish));
                    if let Some(chain) = self.chains.get_mut(&key) { chain.loaded[place] = Some(number); }
                    number
                }
            };
            if let Some(number) = number && has_all(self, number) { return Some(number) }
        }
        None
    }

    /// The system's font for letters that the text's own font lacks.
    fn other(&mut self, own: usize, script: Script, language: Option<Language>, cluster: &mut CharCluster) -> usize {
        let wish = self.loaded[own].wish;
        let is_emoji = cluster.is_emoji();
        let alone = match cluster.chars() { [one] => Some((one.ch, is_emoji, script, language, wish)), _ => None };
        if let Some(known) = alone.and_then(|alone| self.picked.get(&alone)) { return known.unwrap_or(own) }

        let mut best = (Coverage::NONE, None);
        // Says whether that font has all of it.
        let mut look = |fonts: &Fonts, number: usize| {
            let font = &fonts.loaded[number];
            let coverage = cluster.calculate_coverage(|letter| font.has(letter));
            if coverage > best.0 { best = (coverage, Some(number)); }
            coverage.is_complete()
        };
        let found = if is_emoji { self.search(None, None, wish, &mut look) } else { None }
            .or_else(|| look(self, own).then_some(own)).or_else(|| self.search(Some(script), language, wish, &mut look)).or(best.1);
        if let Some(alone) = alone {
            if self.picked.len() >= 4096 { self.picked.clear(); }
            self.picked.insert(alone, found);
        }
        found.unwrap_or(own)
    }
}

/// Chooses a font for every letter of a paragraph.
/// - `own`: the font of each style.
pub struct Picker<'a> { pub fonts: &'a mut Fonts, pub own: &'a [usize] }

impl FontSelector for Picker<'_> {
    fn select_font(&mut self, segment: &Segment, options: &ShapeOptions, cluster: &mut CharCluster) -> Option<FontInstanceRef<'_>> {
        let own = self.own[cluster.style_index() as usize];
        let number = if !cluster.is_emoji() && cluster.calculate_coverage(|letter| self.fonts.loaded[own].has(letter)).is_complete() { own }
            else { self.fonts.other(own, segment.script, options.language, cluster) };
        Some(self.fonts.loaded[number].instance.as_ref())
    }
}

#[cfg(test)]
impl Fonts {
    /// Whether this machine has a font for a letter at all.
    pub fn has_any(&mut self, letter: char) -> bool {
        let wish = Wish { weight: 400, width: 100, italic: false };
        self.search(Some(Script::COMMON), None, wish, |fonts, number| fonts.loaded[number].has(letter)).is_some()
    }
}
