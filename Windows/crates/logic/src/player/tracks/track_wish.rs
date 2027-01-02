//! What the viewer wants to hear and read, and which of a film's tracks that is.

use pplay_base::{kept_enum, tr};

use crate::player::tracks::{KeptTracks, Origin, TrackKind, TrackLabel};

kept_enum!(
    /// When a film starts with subtitles.
    pub enum SubtitleChoice {
        Always = "always",
        /// Only when the sound is in another language.
        Foreign = "foreign",
        Never = "never",
    }
);

impl SubtitleChoice {
    pub fn name(self) -> String {
        match self {
            SubtitleChoice::Always => tr!("Always"),
            SubtitleChoice::Foreign => tr!("For other languages"),
            SubtitleChoice::Never => tr!("Off"),
        }
    }
}

/// What the viewer wants to hear and read, for as long as they haven't chosen in the player. Numbers are places in the
/// lists, from 0.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackWish {
    /// `None` for the one that the film starts with by itself.
    pub sound: Option<String>,
    pub subtitles: String,
    /// Which kind of those two languages is theirs, as in `Spoken::variant`. `None` where the device says nothing.
    pub sound_variant: Option<&'static str>,
    pub subtitle_variant: Option<&'static str>,
    pub shows: SubtitleChoice,
    /// Add-ons may fill in for subtitles that the film doesn't have.
    pub finds_missing: bool,
    /// They need the sounds in words, too, as those who can't hear them do.
    pub wants_sounds: bool,
    pub wants_japanese_anime: bool,
    /// `None` while nobody knows.
    pub is_anime: Option<bool>,
    pub is_drawn: Option<bool>,
    pub is_series: bool,
    /// The number of the film or series at IMDb, for sites and lists that go by it.
    pub imdb: Option<String>,
    /// What it was made in is better than a dub in `sound`.
    pub prefers_original: bool,
    /// The languages it was most likely made in, or none while nobody knows.
    pub origins: Vec<&'static str>,
    /// What they chose by hand in the same film or series before.
    pub kept: KeptTracks,
}

impl Default for TrackWish {
    fn default() -> TrackWish {
        TrackWish {
            sound: None, subtitles: "en".to_owned(), sound_variant: None, subtitle_variant: None, shows: SubtitleChoice::Always, finds_missing: true,
            wants_sounds: false, wants_japanese_anime: true, is_anime: None, is_drawn: None, is_series: false, imdb: None, prefers_original: true,
            origins: Vec::new(), kept: KeptTracks::default(),
        }
    }
}

/// The track that the film starts with.
fn beginning(tracks: &[TrackLabel]) -> &str { tracks.iter().find(|track| track.is_usual).or(tracks.first()).map_or("", |track| &track.language) }

impl TrackWish {
    // MARK: Sound

    /// `None` for a film without sound.
    pub fn sound_among(&self, tracks: &[TrackLabel]) -> Option<usize> {
        if let Some(place) = self.kept.sound.as_ref().and_then(|last| last.best(tracks)) { return Some(place) }
        let japanese = self.starts_in_japanese(tracks).then_some("ja");
        for language in japanese.into_iter().chain(self.originals(tracks)).chain(self.sound.as_deref()) {
            let variant = if Some(language) == self.sound.as_deref() { self.sound_variant } else { None };
            if let Some(place) = first_sound(tracks, language, variant) { return Some(place) }
        }
        let Some(start) = first(tracks, None, TrackLabel::has_dialogue) else {
            return tracks.iter().position(|track| track.is_usual).or(if tracks.is_empty() { None } else { Some(0) });
        };
        first_sound(tracks, &tracks[start].language, None)
    }

    /// The best sound in the viewer's own language, whatever the film was made in.
    pub fn dub_among(&self, tracks: &[TrackLabel]) -> Option<usize> { first_sound(tracks, self.sound.as_deref()?, self.sound_variant) }

    fn starts_in_japanese(&self, tracks: &[TrackLabel]) -> bool {
        if !self.wants_japanese_anime { return false }
        if let Some(is_anime) = self.is_anime { return is_anime }
        // Nobody answered yet. Films that are dubbed for the whole world have many more languages than anime.
        let mut spoken: Vec<&str> = tracks.iter().map(|track| track.language.as_str()).filter(|language| !language.is_empty()).collect();
        spoken.sort_unstable();
        spoken.dedup();
        spoken.contains(&"ja") && spoken.len() <= 3 && self.is_drawn.unwrap_or_else(|| beginning(tracks) == "ja")
    }

    /// What comes before a dub in the viewer's language, the best first. Nothing if the film was made in theirs.
    fn originals<'a>(&'a self, tracks: &'a [TrackLabel]) -> Vec<&'a str> {
        // Off in the settings means that they want a dub. Turning them off in the player says nothing about the sound.
        let Some(sound) = self.sound.as_deref().filter(|_| self.prefers_original && self.shows != SubtitleChoice::Never) else { return Vec::new() };
        let start = beginning(tracks);
        if !self.wants_japanese_anime && self.is_anime.or(self.is_drawn).unwrap_or(start == "ja") { return Vec::new() }
        // Some files say it themselves.
        let mut marked: Vec<&str> = tracks.iter().filter(|track| track.is_original && !track.language.is_empty()).map(|track| track.language.as_str())
            .collect();
        marked.sort_unstable();
        marked.dedup();
        if marked.len() == 1 { marked.retain(|language| *language != sound); return marked }
        let Some(first) = self.origins.first().copied() else { return if Origin::NEVER_DUBS.contains(&start) { vec![start] } else { Vec::new() } };
        let is_from = |language: &str| self.origins.iter().any(|origin| *origin == language);
        // Made in several countries, so the file has to tell which language it was.
        if start != sound && first != sound && is_from(start) { return vec![start] }
        if is_from(sound) { return Vec::new() }
        // Many films from Europe are shot in English, but hardly any series that only one country made.
        if sound == "en" && start == "en" && !Origin::OWN.contains(&first)
            && !(self.is_series && self.is_drawn != Some(true) && self.origins.len() == 1) { return Vec::new() }
        self.origins.clone()
    }

    // MARK: Subtitles

    /// `None` for none. The film's own come before those of files and add-ons.
    /// - `heard`: the language of the sound, or nothing if it isn't known.
    pub fn subtitles_among(&self, tracks: &[TrackLabel], heard: &str) -> Option<usize> {
        if self.kept.hides_subtitles { return None }
        if let Some(place) = self.kept.subtitles.as_ref().and_then(|last| last.best(tracks)) { return Some(place) }
        // Someone who chose some in this series wants to read, also where the same ones aren't there.
        let asked = self.kept.subtitles.as_ref().filter(|last| last.has_dialogue());
        if asked.is_some() || self.shows == SubtitleChoice::Always || self.shows == SubtitleChoice::Foreign && heard != self.subtitles {
            let languages = [asked.map(|last| last.language.as_str()), Some(self.subtitles.as_str())];
            for language in languages.into_iter().flatten().filter(|language| !language.is_empty()) {
                if let Some(place) = self.dialogue(language, tracks).or_else(|| self.signs(language, tracks)) { return Some(place) }
            }
            // Those without a language are most likely theirs.
            return first(tracks, None, |track| track.language.is_empty() && track.has_dialogue() && !track.is_added);
        }
        // Off is for what the viewer understands. What a film says in yet another language still gets its words.
        if self.shows == SubtitleChoice::Foreign { return self.signs(&self.subtitles, tracks) }
        first(tracks, None, |track| track.is_forced && !heard.is_empty() && track.language == heard)
    }

    /// The language that they want to read over that sound. `None` for nothing.
    pub fn reads(&self, heard: &str) -> Option<&str> {
        if self.kept.hides_subtitles { return None }
        if let Some(last) = self.kept.subtitles.as_ref().filter(|last| last.has_dialogue()) {
            return Some(if last.language.is_empty() { &self.subtitles } else { &last.language });
        }
        (self.shows == SubtitleChoice::Always || self.shows == SubtitleChoice::Foreign && heard != self.subtitles).then_some(&self.subtitles)
    }

    /// Whether these are what was chosen by hand in this film or series, and those that are shown are only what there was before an
    /// add-on had answered. A little closer isn't worth a change while someone reads.
    pub fn is_choice(&self, found: &TrackLabel, shown: &TrackLabel) -> bool {
        if self.kept.hides_subtitles { return false }
        self.kept.subtitles.as_ref().is_some_and(|last| last.fit(found) >= last.fit(shown) + 20)
    }

    /// The second language below those at `first`. Only one that was chosen by hand in this film or series.
    pub fn second_among(&self, tracks: &[TrackLabel], first: Option<usize>) -> Option<usize> {
        let first = first?;
        self.kept.second.as_ref()?.best(tracks).filter(|place| *place != first)
    }

    /// For someone who missed a line, or has the sound off. `None` if there are none that they can read.
    pub fn help_among(&self, tracks: &[TrackLabel], heard: &str) -> Option<usize> {
        self.dialogue(&self.subtitles, tracks).or_else(|| if heard.is_empty() { None } else { self.dialogue(heard, tracks) })
    }

    fn dialogue(&self, language: &str, tracks: &[TrackLabel]) -> Option<usize> {
        let kinds = if self.wants_sounds { [TrackKind::Deaf, TrackKind::Dialogue] } else { [TrackKind::Dialogue, TrackKind::Deaf] };
        kinds.into_iter().find_map(|kind| self.first_of(language, tracks, kind))
    }

    fn signs(&self, language: &str, tracks: &[TrackLabel]) -> Option<usize> { self.first_of(language, tracks, TrackKind::Signs) }

    fn first_of(&self, language: &str, tracks: &[TrackLabel], kind: TrackKind) -> Option<usize> {
        let variant = if language == self.subtitles { self.subtitle_variant } else { None };
        first(tracks, variant, |track| track.language == language && track.kind == kind && self.allows(track))
    }

    fn allows(&self, track: &TrackLabel) -> bool { self.finds_missing || track.addon.is_none() }
}

// MARK: Which of several

/// The one that the file asks for goes before the others.
fn first(tracks: &[TrackLabel], variant: Option<&str>, fits: impl Fn(&TrackLabel) -> bool) -> Option<usize> {
    let places = places(tracks, variant, fits);
    places.iter().copied().find(|place| tracks[*place].is_usual).or_else(|| places.first().copied())
}

/// Many files ask for all of their tracks or for none, which says nothing. Then stereo doesn't go before surround.
fn first_sound(tracks: &[TrackLabel], language: &str, variant: Option<&str>) -> Option<usize> {
    let places = places(tracks, variant, |track| track.language == language && track.has_dialogue());
    let mut usual = places.iter().copied().filter(|place| tracks[*place].is_usual);
    let (one, other) = (usual.next(), usual.next());
    if one.is_some() && other.is_none() { return one }
    places.iter().copied().find(|place| tracks[*place].channels.unwrap_or(0) > 2).or(one).or_else(|| places.first().copied())
}

/// Those that fit: the film's own if there are any, and of these the viewer's kind of the language. One that says nothing about its kind
/// is more likely theirs than one that says another.
fn places(tracks: &[TrackLabel], variant: Option<&str>, fits: impl Fn(&TrackLabel) -> bool) -> Vec<usize> {
    let mut places: Vec<usize> = (0..tracks.len()).filter(|place| fits(&tracks[*place])).collect();
    if places.iter().any(|place| !tracks[*place].is_added) { places.retain(|place| !tracks[*place].is_added) }
    let Some(variant) = variant else { return places };
    let theirs: Vec<usize> = places.iter().copied().filter(|place| tracks[*place].variant.as_deref() == Some(variant)).collect();
    if !theirs.is_empty() { return theirs }
    let unsaid: Vec<usize> = places.iter().copied().filter(|place| tracks[*place].variant.is_none()).collect();
    if unsaid.is_empty() { places } else { unsaid }
}
