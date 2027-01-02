//! What a sound track or subtitle is, in words that fit the tracks of other files too.

use std::sync::LazyLock;

use pplay_base::{kept_enum, tr};
use serde::{Deserialize, Serialize};
use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::player::pattern::Pattern;
use crate::player::tracks::Spoken;

kept_enum!(
    pub enum TrackKind {
        /// All that is said.
        Dialogue = "dialogue",
        /// The same for someone who can't hear the rest.
        Deaf = "deaf",
        /// Only signs, songs, and what is said in another language.
        Signs = "signs",
        Commentary = "commentary",
        Described = "described",
    }
);

impl TrackKind {
    pub fn has_dialogue(self) -> bool { matches!(self, TrackKind::Dialogue | TrackKind::Deaf) }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct TrackLabel {
    /// As in `Spoken`. Empty if it isn't known.
    pub language: String,
    pub title: String,
    pub kind: TrackKind,
    /// The file marks it as what to show over sound in its own language.
    pub is_forced: bool,
    /// The file asks players to start with it.
    pub is_usual: bool,
    /// The file marks it as the language that the film was made in.
    pub is_original: bool,
    /// From an add-on or a file, and not in the film.
    pub is_added: bool,
    /// The add-on that found it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addon: Option<String>,
    /// Which kind of a language that is spoken or written in more than one way, as in `Spoken::variant`. `None` if nobody says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// Only of a sound track, and `None` if it isn't known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<i64>,
    /// Its place among those of the same film that are like it, from 0. Episodes of one release have them all in the same order. Only of what was chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<i64>,
    /// Where the file is that was chosen, for one from the internet. The same film can have it again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

impl Default for TrackLabel {
    fn default() -> TrackLabel {
        TrackLabel {
            language: String::new(), title: String::new(), kind: TrackKind::Dialogue, is_forced: false, is_usual: false, is_original: false, is_added: false,
            addon: None, variant: None, channels: None, place: None, address: None,
        }
    }
}

/// What a file says about a track besides its language and title.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackMarks {
    pub is_forced: bool,
    pub is_usual: bool,
    pub is_added: bool,
    pub addon: Option<String>,
    /// 0 if it isn't known.
    pub channels: i64,
    /// What the file itself marks it as, for a title that says nothing.
    pub marked: TrackKind,
    pub is_original: bool,
}

impl Default for TrackMarks {
    fn default() -> TrackMarks {
        TrackMarks { is_forced: false, is_usual: false, is_added: false, addon: None, channels: 0, marked: TrackKind::Dialogue, is_original: false }
    }
}

macro_rules! says {
    ($pattern:literal, $title:expr) => {{
        static PATTERN: LazyLock<Pattern> = LazyLock::new(|| Pattern::new($pattern));
        !$title.is_empty() && PATTERN.is_in($title)
    }};
}

fn kind_of(title: &str, language: &str) -> TrackKind {
    if title.is_empty() { return TrackKind::Dialogue }
    // An accent can be a letter of its own.
    let whole: String;
    let title = if is_nfc(title) { title } else { whole = title.nfc().collect(); &whole };
    if is_commentary(title) || TrackLabel::is_extra(title) { return TrackKind::Commentary }
    if says!(r"descripti(ve|on)|\bAD\b|visually impaired|\bDVS\b|audio ?descri|audiodeskription|h(ö|oe)rfilm", title) { return TrackKind::Described }
    if is_forced(title, language) { return TrackKind::Signs }
    // "Dialogue, signs and songs" is everything.
    if says!(r"\bsigns?\b|\bsongs?\b|\bS\s?&\s?S\b", title) && !is_all(title) { return TrackKind::Signs }
    let is_for_deaf = says!(r"\bSDH\b|\bCC\b|hearing|\bHoH\b|closed caption|malentendant|sourds|h(ö|oe)rgesch|geh(ö|oe)rlos|sordos|non udenti|surdos", title);
    if is_for_deaf { return TrackKind::Deaf }
    // Small letters are a greeting, and in Hindi it is the language.
    static HEARING: LazyLock<Pattern> = LazyLock::new(|| Pattern::exact(r"\bHI\b"));
    if language != "hi" && HEARING.is_in(title) { TrackKind::Deaf } else { TrackKind::Dialogue }
}

fn is_all(title: &str) -> bool { says!(r"\bfull\b|dialog", title) }

/// The director's cut is the film itself.
fn is_commentary(title: &str) -> bool {
    says!(r"comment(ary|aires?|ario)|coment[aá]rio|kommentar|commento|\bdirector(?!['’]?s?\s+(cut|edition|version))", title)
}

fn is_forced(title: &str, language: &str) -> bool {
    if says!(r"\bforced\b", title) && !says!(r"\b(non|not|un)[- ]?forced\b", title) { return true }
    if says!(r"\bforcée?s?\b|\bforzad[oa]s?\b|\bforzat[io]\b|\bforçad[oa]s?\b|\berzwungen\b|foreign (parts|lines)|foreign language only", title) { return true }
    // An English film can have forces in it.
    language == "fr" && says!(r"\bforces?\b", title)
}

impl TrackLabel {
    pub fn new(language: &str, title: &str) -> TrackLabel { TrackLabel::marked(language, title, TrackMarks::default()) }

    pub fn marked(language: &str, title: &str, marks: TrackMarks) -> TrackLabel {
        let code = Spoken::code(language);
        let spoken = if code.is_empty() { Spoken::code_in_title(title) } else { code };
        let mut kind = kind_of(title, &spoken);
        if kind == TrackKind::Dialogue {
            // Some releases mark all of the dialogue as forced.
            let is_part = marks.is_forced && !is_all(title);
            kind = if is_part && marks.marked.has_dialogue() { TrackKind::Signs } else { marks.marked };
        }
        let variant = Spoken::variant(&spoken, &format!("{language} {title}")).map(str::to_owned);
        TrackLabel {
            language: spoken, title: title.chars().take(120).collect(), kind, is_forced: marks.is_forced, is_usual: marks.is_usual,
            is_original: marks.is_original,
            is_added: marks.is_added, addon: marks.addon, variant, channels: (marks.channels > 0).then_some(marks.channels), place: None, address: None,
        }
    }

    /// Without the film's words, but nobody talks about it either.
    pub fn is_extra(title: &str) -> bool { says!(r"trivia track|isolated score|music (and|&) effects|\bM&E\b", title) }

    pub fn has_dialogue(&self) -> bool { self.kind.has_dialogue() }

    /// What it is for, unless its title says that already.
    pub fn note(&self) -> String {
        if self.kind == TrackKind::Dialogue || kind_of(&self.title, &self.language) != TrackKind::Dialogue { return String::new() }
        match self.kind {
            TrackKind::Dialogue => String::new(),
            TrackKind::Signs => tr!("Only signs and other languages"),
            TrackKind::Deaf => tr!("For the hard of hearing"),
            TrackKind::Commentary => tr!("Commentary"),
            TrackKind::Described => tr!("Describes the picture"),
        }
    }

    /// How well a track of another file is the same choice. 0 for not at all.
    pub fn fit(&self, track: &TrackLabel) -> i64 {
        let same_title = !self.title.is_empty() && self.title.to_lowercase() == track.title.to_lowercase();
        // Without a language only the name can tell.
        if !(if self.language.is_empty() { same_title } else { self.language == track.language }) { return 0 }
        if !(self.kind == track.kind || self.has_dialogue() && track.has_dialogue()) { return 0 }
        let mut fit = 100;
        // Portuguese from Brazil isn't what someone from Portugal chose.
        if let (Some(variant), Some(other)) = (&self.variant, &track.variant) { fit += if variant == other { 50 } else { -50 } }
        // Those of an add-on are often worded in another way, or come at another time.
        if self.is_added == track.is_added { fit += 40 }
        if self.kind == track.kind { fit += 20 }
        if let (Some(channels), Some(other)) = (self.channels, track.channels) {
            fit += if channels == other { 8 } else if (channels > 2) == (other > 2) { 5 } else { 0 };
        }
        if self.addon == track.addon { fit += 6 }
        fit + if same_title { 12 } else { self.words_in_common(track) }
    }

    /// Up to 10, for names that differ a little from one episode to the next.
    fn words_in_common(&self, track: &TrackLabel) -> i64 {
        fn words(title: &str) -> Vec<&str> {
            let mut words: Vec<&str> = title.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
            words.sort_unstable();
            words.dedup();
            words
        }
        let (title, other) = (self.title.to_lowercase(), track.title.to_lowercase());
        let (mine, theirs) = (words(&title), words(&other));
        let common = mine.iter().filter(|word| theirs.binary_search(word).is_ok()).count();
        let all = mine.len() + theirs.len() - common;
        if all == 0 { 0 } else { (10 * common / all) as i64 }
    }

    /// Which of a film's tracks is the same choice, or `None` if none is.
    pub fn best(&self, tracks: &[TrackLabel]) -> Option<usize> {
        let fits: Vec<i64> = tracks.iter().map(|track| self.fit(track)).collect();
        let Some(most) = fits.iter().copied().max().filter(|most| *most > 0) else {
            // Some files say nothing at all about their tracks, and then only the order is left.
            let place = self.place.filter(|_| self.language.is_empty() && self.title.is_empty())?;
            return (0..tracks.len()).find(|at| {
                let track = &tracks[*at];
                track.language.is_empty() && track.title.is_empty() && self.is_like(track) && track.place_at(*at, tracks) == place
            });
        };
        let same: Vec<usize> = (0..tracks.len()).filter(|at| fits[*at] == most).collect();
        let Some(place) = self.place.filter(|_| same.len() > 1 && !self.is_added) else { return same.first().copied() };
        same.iter().copied().find(|at| tracks[*at].place_at(*at, tracks) == place).or_else(|| same.first().copied())
    }

    /// The same, with its place among a film's tracks.
    pub fn chosen(&self, index: usize, tracks: &[TrackLabel]) -> TrackLabel { TrackLabel { place: Some(self.place_at(index, tracks)), ..self.clone() } }

    fn place_at(&self, index: usize, tracks: &[TrackLabel]) -> i64 { tracks.iter().take(index).filter(|track| self.is_like(track)).count() as i64 }
    fn is_like(&self, track: &TrackLabel) -> bool { self.language == track.language && self.kind == track.kind && self.is_added == track.is_added }
}
