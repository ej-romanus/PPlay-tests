//! Which source Play starts, and the order of the list.

use super::{DataLimit, FrameRange, Making, OpenedFile, Picture, Quality, Reader, SourceAim, SourceFacts, SourceTaste, StrayFiles, WantedFile};
use crate::anime::Rank;
use crate::core::{LoadState, Source, SourceGroup, SourceKind, Sources, Words};
use crate::player::{Codec, FilmCodec, PlayerPick, Screen};
use pplay_base::dates::language_name;
use pplay_base::{blocking, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::borrow::Cow;
use std::sync::Arc;

/// A source with what is known about it and where it came from. What is large in it is shared, so a copy of it costs little.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceChoice {
    pub source: Arc<Source>,
    pub facts: Arc<SourceFacts>,
    pub addon: Arc<str>,
    /// How an anime stands on SeaDex.
    pub advice: Option<Rank>,
    /// Its file is from another series with a similar name, or from another film. Only the viewer can start it.
    pub is_stray: bool,
    /// When the other film came out.
    pub stray_year: Option<i64>,
    /// It is only in languages that the viewer didn't ask for, such as a film from Hollywood in Hindi.
    pub is_foreign: bool,
    /// The same file from other add-ons. The list has one row for all of them.
    pub also: Vec<SourceChoice>,
}

impl SourceChoice {
    pub fn new(source: Source, facts: SourceFacts, addon: &str) -> SourceChoice {
        SourceChoice { source: source.into(), facts: facts.into(), addon: addon.into(), advice: None, is_stray: false, stray_year: None, is_foreign: false,
            also: vec![] }
    }

    pub fn id(&self) -> &str { &self.source.id }

    /// Itself, and the same file from other add-ons.
    pub fn copies(&self) -> impl Iterator<Item = &SourceChoice> { std::iter::once(self).chain(&self.also) }

    /// Who has this file, each once.
    pub fn addons(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::with_capacity(1 + self.also.len());
        for choice in self.copies() { if !names.contains(&&*choice.addon) { names.push(&choice.addon) } }
        names
    }

    /// It is this one, or the same file from another add-on.
    pub fn holds(&self, id: Option<&str>) -> bool { id.is_some_and(|id| self.copies().any(|choice| choice.id() == id)) }

    /// The same for the same file, whichever add-on it is from. Some say its size to the byte, and others only "14.2 GB". A short name
    /// without a size could be any film's, so there it is the source's own id.
    pub fn file_key(&self) -> String {
        let Some(file) = self.source.file.as_deref().filter(|file| self.facts.size.is_some() || file.chars().count() >= 16)
            else { return self.id().to_owned() };
        let megabytes = megabytes(self.facts.size.unwrap_or(0));
        format!("{}/{}", file.to_lowercase(), if megabytes < 1000.0 { megabytes.round() as i64 } else { 1000 + (megabytes / 1024.0 * 10.0).round() as i64 })
    }

    /// "4K Dolby Vision WEB-DL from Home Cloud"
    pub fn summary(&self) -> String { if self.addon.is_empty() { self.facts.described.clone() } else { tr!("%@ from %@", self.facts.described, self.addon) } }

    /// "4K Dolby Vision WEB-DL, 14.2 GB"
    pub fn short(&self) -> String {
        let spoken = if self.is_foreign { self.spoken() } else { None };
        [Some(self.facts.described.clone()), self.facts.edition.map(|edition| edition.name().to_owned()), self.size_name(), spoken]
            .into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    /// "In English and Italian", or "Only in Hindi" for one that the viewer may not follow. `None` when its name says nothing sure.
    pub fn spoken(&self) -> Option<String> {
        let facts = &self.facts;
        if facts.languages.is_empty() || facts.has_several && facts.languages.len() <= 1 { return None }
        let mut names: Vec<&str> = facts.languages.iter().map(|code| language_name(code).unwrap_or(code)).collect();
        names.sort_unstable();
        let names = Words::list(&names);
        Some(if self.is_foreign { tr!("Only in %@", names) } else { tr!("In %@" ; "language", names) })
    }

    /// "14.2 GB" or "640 MB", counted as add-ons do, so that both say the same.
    pub fn size_name(&self) -> Option<String> {
        let megabytes = megabytes(self.facts.size?);
        if megabytes < 1000.0 { return Some(tr!("%@ MB", (megabytes.round() as i64).max(1))) }
        let tenths = (megabytes / 1024.0 * 10.0).round() as i64;
        Some(if tenths % 10 == 0 || tenths >= 1000 { tr!("%@ GB", (tenths as f64 / 10.0).round() as i64) } else { tr!("%@.%@ GB", tenths / 10, tenths % 10) })
    }
}

fn megabytes(size: i64) -> f64 { size as f64 / f64::from(1 << 20) }

/// Every source for the list, and the two that lead it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceList {
    /// What Play would start first, then the rest. After those come the ones that open elsewhere, and those that can't play.
    pub all: Vec<SourceChoice>,
    /// Their ids. `None` when there is nothing to choose between.
    pub quality: Option<String>,
    pub compatibility: Option<String>,
    /// Both are the best one under the limit on mobile data.
    pub is_limited: bool,
}

impl SourceList {
    /// The picks, with the one that the viewer goes for first.
    pub fn picks(&self, aim: SourceAim) -> Vec<&str> {
        let mut both: Vec<&str> = [&self.quality, &self.compatibility].into_iter().flatten().map(String::as_str).collect();
        both.dedup();
        if aim != SourceAim::Quality { both.reverse() }
        both
    }

    /// "Best quality", or `None` for one that isn't a pick.
    pub fn pick_name(&self, id: &str) -> Option<String> {
        match (self.quality.as_deref() == Some(id), self.compatibility.as_deref() == Some(id)) {
            (true, true) if self.is_limited => Some(tr!("Best for mobile data")),
            (true, true) => Some(tr!("Best quality and compatibility")),
            (true, false) => Some(SourceAim::Quality.name()),
            (false, true) => Some(SourceAim::Compatibility.name()),
            (false, false) => None,
        }
    }
}

/// Which source Play starts, and the order of the list.
pub struct SourceChooser;

const PLAYABLE: &[SourceKind] = &[SourceKind::Link, SourceKind::Torrent];

type Ids = FxHashSet<String>;

impl SourceChooser {
    /// What PPlay can play itself, the best first.
    pub fn ranked(sources: &Sources, screen: &Screen, taste: &SourceTaste, tried: &Ids) -> Vec<SourceChoice> {
        let strays = strays(sources, taste);
        let last = StrayFiles::kept(sources.last.as_deref(), sources, &strays, taste.film.as_ref());
        ordered(choices(sources, PLAYABLE, screen, taste, |id| !tried.contains(id) && !strays.contains(id)), taste, last, screen)
    }

    /// Everything the add-ons sent.
    pub fn listed(sources: &Sources, screen: &Screen, taste: &SourceTaste) -> SourceList {
        let strays = strays(sources, taste);
        let fitting = choices(sources, PLAYABLE, screen, taste, |id| !strays.contains(id));
        let mut others = if strays.is_empty() { vec![] } else { choices(sources, PLAYABLE, screen, taste, |id| strays.contains(id)) };
        for other in &mut others {
            other.is_stray = true;
            other.stray_year = taste.film.as_ref().and_then(|film| StrayFiles::year(&other.source, film));
        }
        let is_limited = taste.limit != DataLimit::None;
        // The same one leads them under a limit, whatever the aim.
        let picks = if is_limited { [Some(taste.aim), None] } else { [Some(SourceAim::Quality), Some(SourceAim::Compatibility)] };
        let picks = picks.map(|aim| {
            let taste = SourceTaste { advice: taste.advice.clone(), limit: taste.limit, film: taste.film.clone(), tongues: taste.tongues.clone(),
                ..SourceTaste::new(aim?) };
            first(&fitting, &taste, screen).map(|choice| choice.id().to_owned())
        });
        let last = StrayFiles::kept(sources.last.as_deref(), sources, &strays, taste.film.as_ref());
        let mut rows = joined(ordered(fitting, taste, last, screen));
        let best = |id: &Option<String>| if rows.len() > 1 { rows.iter().find(|row| row.holds(id.as_deref())).map(|row| row.id().to_owned()) } else { None };
        let quality = best(&picks[0]);
        let compatibility = if is_limited { quality.clone() } else { best(&picks[1]) };
        rows.extend(joined(others));
        rows.extend(choices(sources, &[SourceKind::Page], screen, taste, |_| true));
        rows.extend(choices(sources, &[SourceKind::Unsupported], screen, taste, |_| true));
        SourceList { all: rows, quality, compatibility, is_limited }
    }

    // Reading hundreds of sources takes a few milliseconds.

    pub async fn ranked_away(sources: Arc<Sources>, taste: SourceTaste, tried: Ids) -> Vec<SourceChoice> {
        blocking(move || SourceChooser::ranked(&sources, &Screen::current(), &taste, &tried)).await
    }

    pub async fn listed_away(sources: Arc<Sources>, taste: SourceTaste) -> SourceList {
        blocking(move || SourceChooser::listed(&sources, &Screen::current(), &taste)).await
    }

    /// Nothing better is to be expected, so there is no need to wait for the other add-ons.
    pub fn is_settled(sources: &Sources, best: &SourceChoice, taste: &SourceTaste) -> bool {
        if SourceChooser::has_answered(sources) { return true }
        if taste.keeps_last && sources.last_waits { return false }
        let facts = &best.facts;
        if !SourceChooser::is_easy(best) || taste.limit.excess(facts) != 0 { return false }
        if taste.keeps_last && sources.last.as_deref() == Some(best.id()) && !facts.is_recording { return true }
        if doubt(best, taste.film.as_ref()) != 0 || best.is_foreign { return false }
        if taste.aim == SourceAim::Quality && best.advice == Some(Rank::Best) && best.source.kind == SourceKind::Link { return true }
        // Another add-on can always have a larger file.
        if taste.aim != SourceAim::Compatibility || taste.is_kept { return false }
        best.source.kind == SourceKind::Link && facts.quality == taste.limit.quality() && !facts.is_upscaled && !is_large(facts)
    }

    /// Whether the best so far may start, though add-ons that still have to answer could bring a better one.
    /// - `patience`: 1 to 3, the longer the viewer has waited. The longer, the less will do. 0 waits for all of them.
    pub fn may_start(best: &SourceChoice, patience: usize, taste: &SourceTaste) -> bool {
        match patience {
            0 => false,
            1 => SourceChooser::is_easy(best) && scarcity(&best.facts) == 0 && doubt(best, taste.film.as_ref()) == 0 && !best.is_foreign
                && taste.given_up.level(best) == 0
                && detail(&best.facts) >= taste.limit.quality().min(Quality::P1080),
            2 => SourceChooser::is_easy(best),
            _ => !best.facts.is_not_ready,
        }
    }

    pub fn has_answered(sources: &Sources) -> bool { !sources.groups.iter().any(is_asking) }

    /// The add-ons that haven't answered yet.
    pub fn still_asking(sources: &Sources) -> Vec<&str> {
        let mut names = vec![];
        for group in sources.groups.iter().filter(|group| is_asking(group) && !group.addon.is_empty()) {
            if !names.contains(&group.addon.as_str()) { names.push(&group.addon) }
        }
        names
    }

    /// Plays at once, and mostly with a hardware decoder. The best copies of older anime are H.264 with 10 bits, which no
    /// hardware here takes. Up to 1080p the processor keeps up with it.
    pub fn is_easy(choice: &SourceChoice) -> bool { !choice.facts.is_not_ready && (!choice.facts.is_heavy || choice.facts.is_manageable) }
}

/// Add-ons that look in the same places have the same files. Each has one row, where its best source is.
fn joined(choices: Vec<SourceChoice>) -> Vec<SourceChoice> {
    let (mut rows, mut places) = (Vec::<SourceChoice>::with_capacity(choices.len()), FxHashMap::default());
    for choice in choices {
        // Without a size, two files with one name can be different ones.
        if choice.source.file.is_none() || choice.facts.size.is_none() {
            rows.push(choice);
            continue;
        }
        let place = *places.entry((choice.file_key(), choice.source.kind, choice.facts.is_not_ready)).or_insert(rows.len());
        if let Some(row) = rows.get_mut(place) { row.also.push(choice) } else { rows.push(choice) }
    }
    rows
}

fn strays(sources: &Sources, taste: &SourceTaste) -> Ids { taste.film.as_ref().map(|film| StrayFiles::ids(sources, film)).unwrap_or_default() }

fn choices(sources: &Sources, kinds: &[SourceKind], screen: &Screen, taste: &SourceTaste, fits: impl Fn(&str) -> bool) -> Vec<SourceChoice> {
    let wanted = |source: &&Source| kinds.contains(&source.kind) && fits(&source.id);
    let count = sources.groups.iter().flat_map(|group| &group.items).filter(wanted).count();
    if count == 0 { return vec![] }
    let (pick, opened, advice) = (PlayerPick::saved(), OpenedFile::known(), taste.advice.as_ref().filter(|_| kinds == PLAYABLE));
    let mut all = Vec::with_capacity(count);
    for group in &sources.groups {
        let addon: Arc<str> = group.addon.as_str().into();
        for source in group.items.iter().filter(wanted) {
            let opened = if opened.is_empty() { None } else { opened.get(source) };
            let facts = SourceFacts::read(source,
                Reader { screen, pick, listed_as: advice.and_then(|advice| advice.name_of(source)), opened: opened.as_ref() });
            let (advice, is_foreign) = (advice.and_then(|advice| advice.rank_of(source)), facts.is_foreign(&taste.tongues));
            all.push(SourceChoice { source: source.clone().into(), facts: facts.into(), addon: addon.clone(), advice, is_stray: false, stray_year: None,
                is_foreign, also: vec![] });
        }
    }
    all
}

/// The places of the choices, the best first, and the one that leads.
fn order(choices: &[SourceChoice], taste: &SourceTaste, last: Option<&str>, screen: &Screen) -> Vec<usize> {
    let losses = PictureLoss::new(choices.iter().map(|choice| &*choice.facts));
    let mut ranks: Vec<([i64; RANKS], usize)> = choices.iter().enumerate().map(|(at, choice)| (rank(choice, taste, &losses, screen), at)).collect();
    ranks.sort_unstable();
    let mut ranked: Vec<usize> = ranks.into_iter().map(|(_, at)| at).collect();

    let lead = |ranked: &mut Vec<usize>, at: Option<usize>| if let Some(at) = at { ranked[..=at].rotate_right(1) };
    let (excess, film) = (|choice: &SourceChoice| taste.limit.excess(&choice.facts), taste.film.as_ref());
    if let Some(first) = ranked.first().map(|at| &choices[*at]) && first.facts.is_heavy && !SourceChooser::is_easy(first) {
        let (most, poor, given_up) = (excess(first), doubt(first, film), taste.given_up.level(first));
        // A blurry picture isn't worth it. The processor gets by with the larger one, only not as long on battery.
        let easy = ranked.iter().map(|at| &choices[*at]).position(|choice| {
            SourceChooser::is_easy(choice) && detail(&choice.facts) >= Quality::P720 && !(choice.facts.is_torrent && choice.facts.seeders == Some(0))
                && excess(choice) <= most
                && doubt(choice, film) <= poor && (first.is_foreign || !choice.is_foreign) && taste.given_up.level(choice) <= given_up
        });
        lead(&mut ranked, easy);
    }
    if taste.keeps_last && let Some(last) = last && let Some(place) = ranked.iter().position(|at| choices[*at].id() == last) {
        let (last, first) = (&choices[ranked[place]], &choices[ranked[0]]);
        if (SourceChooser::is_easy(last) || !SourceChooser::is_easy(first))
            // Nobody stays with what was filmed in a cinema once there is a real copy.
            && (!last.facts.is_recording || first.facts.is_recording)
            && excess(last) <= excess(first) { lead(&mut ranked, Some(place)) }
    }
    ranked
}

fn ordered(choices: Vec<SourceChoice>, taste: &SourceTaste, last: Option<&str>, screen: &Screen) -> Vec<SourceChoice> {
    let order = order(&choices, taste, last, screen);
    let mut choices: Vec<Option<SourceChoice>> = choices.into_iter().map(Some).collect();
    order.into_iter().filter_map(|at| choices[at].take()).collect()
}

fn first<'a>(choices: &'a [SourceChoice], taste: &SourceTaste, screen: &Screen) -> Option<&'a SourceChoice> {
    order(choices, taste, None, screen).first().map(|at| &choices[*at])
}

/// 2 for what isn't the film, or not all of it, and 1 for a copy that nobody wants to see while there is another.
fn doubt(choice: &SourceChoice, film: Option<&WantedFile>) -> i64 {
    let facts = &choice.facts;
    if facts.is_no_film || facts.is_half || is_tiny(facts, film) || is_extra(facts, film) { return 2 }
    i64::from(facts.is_recording || facts.is_3d)
}

/// A sample, a trailer or a hoax. No film fits in so little, and hardly any episode.
fn is_tiny(facts: &SourceFacts, film: Option<&WantedFile>) -> bool {
    let Some(size) = facts.size else { return false };
    facts.quality >= Quality::P720 && size < 100 << 20 || film.is_some_and(|film| film.is_film) && facts.quality >= Quality::P1080 && size < 300 << 20
}

/// Its file is called "sample" or "trailer", and the film isn't. Episodes have titles of their own, and those can have such words.
fn is_extra(facts: &SourceFacts, film: Option<&WantedFile>) -> bool {
    let Some(word) = facts.extra_word else { return false };
    film.is_none_or(|film| (film.is_film || word == "sample") && !film.name.to_lowercase().contains(word))
}

fn is_asking(group: &SourceGroup) -> bool { group.state == LoadState::Waiting || group.state == LoadState::Loading }

/// Every connection that is good enough for films keeps up with less.
fn is_large(facts: &SourceFacts) -> bool { facts.size.is_some_and(|size| size > 25 << 30) }

/// As many as tell two apart at most.
const RANKS: usize = 24;

/// Compared from left to right. Less is better.
fn rank(choice: &SourceChoice, taste: &SourceTaste, losses: &PictureLoss, screen: &Screen) -> [i64; RANKS] {
    let facts = &*choice.facts;
    let (quality, is_stretched) = (-(detail(facts) as i64), i64::from(facts.is_upscaled || facts.quality == Quality::P8K));
    let (is_heavy, is_dull) = (i64::from(facts.is_heavy), i64::from(screen.hdr && facts.picture == Picture::Plain && !facts.is_likely_hdr()));
    let is_written_on = i64::from(facts.has_burned_in_subtitles);
    let ((is_hopeless, too_much), given_up) = (fit(facts, taste.too_large), taste.given_up.level(choice));
    let mut rank = [0; RANKS];
    rank[..7].copy_from_slice(&[i64::from(facts.is_not_ready), i64::from(given_up == 2), doubt(choice, taste.film.as_ref()), scarcity(facts),
        taste.limit.excess(facts),
                                i64::from(is_hopeless), i64::from(choice.is_foreign)]);
    match taste.aim {
        SourceAim::Quality => {
            let (is_torrent, is_plainer) = (i64::from(facts.is_torrent), i64::from(!(screen.dolby_vision && facts.picture == Picture::DolbyVision)));
            let (loss, sound) = (losses.of(facts), sound_loss(facts));
            // The pictures of all untouched copies are the same, and what makes one larger is mostly more languages.
            let poorer = if facts.making.is_some_and(Making::is_untouched) { sound } else { 0 };
            // People compared all of an anime's copies. That tells more than how one was made.
            let advice = choice.advice.map_or(9, |advice| advice as i64);
            rank[7..].copy_from_slice(&[advice, quality, given_up, too_much, is_stretched, is_written_on, is_heavy, is_dull, loss, is_torrent, poorer,
                -weight(facts, screen),
                                        is_plainer, sound, i64::from(facts.sound.as_ref().is_none_or(|sound| sound.height.is_none())),
                                        -facts.sound.as_ref().map_or(0, |sound| sound.speakers), reach(facts)]);
        }
        SourceAim::Compatibility => {
            let (is_small, size) = (i64::from(facts.quality < Quality::P1080), facts.size.unwrap_or(0));
            // On the device a large file stops as little as a light one, so there 4K goes first for as long as there is room.
            let overflow = match taste.cap {
                Some(_) if facts.size.is_none() => 1,
                Some(cap) => if size > cap { (size >> 30).max(1) } else { 0 },
                None => if !is_large(facts) || taste.is_kept && size <= taste.room { 0 } else { size >> 30 },
            };
            let excess = if size > taste.light { size >> 30 } else { 0 };
            rank[7..19].copy_from_slice(&[is_heavy, is_stretched, is_written_on, is_small, overflow, reach(facts), quality, given_up, excess, too_much,
                is_dull, losses.of(facts)]);
            rank[19] = if taste.is_kept { -weight(facts, screen) } else { 0 };
        }
    }
    rank
}

/// Whether a file can arrive in time where one of the size `large` didn't: if there is no hope, and by how much it is too large. How fast the
/// connection is isn't known, only that it was too slow for that one, so what is as large has no hope, and what isn't clearly smaller comes
/// after the others.
fn fit(facts: &SourceFacts, large: Option<i64>) -> (bool, i64) {
    let Some(large) = large.filter(|large| *large > 0) else { return (false, 0) };
    let Some(size) = facts.size.filter(|size| *size > 0) else { return (false, i64::MAX) };
    (size > large / 10 * 9, ((size - large / 10 * 6) >> 20).max(0))
}

/// How much there is of picture and sound, in megabytes. All sources of a title are about as long, so among those made alike
/// the size says how good the copy is. Dolby Vision and better sound make up for a somewhat smaller file.
fn weight(facts: &SourceFacts, screen: &Screen) -> i64 {
    let mut size = (facts.size.unwrap_or(0) >> 20) as f64;
    if screen.dolby_vision && facts.picture == Picture::DolbyVision { size *= 1.15 }
    if facts.sound.as_ref().is_some_and(|sound| sound.height.is_some()) { size *= 1.05 }
    (size * (1.0 + 0.025 * (10 - sound_loss(facts)).max(0) as f64)) as i64
}

/// How much there is to see. An upscale counts for the size below its own, and comes after what really has that size.
fn detail(facts: &SourceFacts) -> Quality {
    // No screen of these devices shows more than 4K, so a larger picture only takes longer to arrive.
    let shown = facts.quality.min(Quality::P4K);
    if !facts.is_upscaled { return shown }
    match shown {
        Quality::P4K | Quality::P1440 | Quality::P8K => Quality::P1080,
        Quality::P1080 => Quality::P720,
        Quality::P720 | Quality::Sd => Quality::Sd,
        Quality::Unknown => Quality::Unknown,
    }
}

/// 0 for sound without loss, and more the more was lost.
fn sound_loss(facts: &SourceFacts) -> i64 {
    // Nearly every disc has a track without loss. Elsewhere sound that isn't mentioned is nothing to boast of.
    let unsaid = || if facts.making.is_some_and(Making::is_untouched) { 0 } else { Codec::Aac.loss() };
    facts.sound.as_ref().and_then(|sound| sound.codec).map_or_else(unsaid, Codec::loss)
}

/// A torrent that few people share takes minutes to start and stops on the way, however good its picture is. The larger
/// it is, the more of them it needs.
fn scarcity(facts: &SourceFacts) -> i64 {
    let Some(seeders) = facts.seeders.filter(|_| facts.is_torrent) else { return 0 };
    if seeders <= 0 { return 2 }
    i64::from(seeders < (facts.size.unwrap_or(0) >> 30).max(5))
}

/// How surely it arrives: a link, then a torrent by how many share it.
fn reach(facts: &SourceFacts) -> i64 {
    if !facts.is_torrent { return 0 }
    match facts.seeders { Some(10..) => 1, None | Some(3..) => 2, Some(_) => 3 }
}

/// How much was lost of each copy's picture, compared with the others of the same title.
///
/// An untouched copy comes first, then one made from the disc, from a streaming service's own file, from what such a service
/// shows, from television, and from another copy. What says nothing of this, or can't be true, goes by its size.
#[derive(Default)]
struct PictureLoss {
    /// The largest file of each place, for each size of picture. 0 for none.
    largest: [[f64; 6]; 7],
    /// Where any copy says how it was made.
    told: [bool; 7],
}

impl PictureLoss {
    /// From nothing lost to the most. What is ranked counts in twos, so that there is a place behind each.
    fn place(making: Making) -> usize {
        match making {
            Making::Disc | Making::Remux => 0,
            Making::Encode | Making::Dvd => 1,
            Making::Web => 2,
            Making::WebRip => 3,
            Making::Tv => 4,
            Making::CopyOfCopy => 5,
        }
    }

    fn new<'a>(all: impl Iterator<Item = &'a SourceFacts>) -> PictureLoss {
        let mut losses = PictureLoss::default();
        // An upscale is large without having more in it, so the others aren't measured by it.
        for facts in all.filter(|facts| !facts.is_upscaled) {
            let Some(making) = facts.making else { continue };
            losses.told[facts.quality as usize] = true;
            let Some(size) = PictureLoss::size(facts) else { continue };
            let largest = &mut losses.largest[facts.quality as usize][PictureLoss::place(making)];
            *largest = largest.max(size);
        }
        losses
    }

    /// Less is better.
    fn of(&self, facts: &SourceFacts) -> i64 {
        let (size, others) = (PictureLoss::size(facts), &self.largest[facts.quality as usize]);
        let web = PictureLoss::place(Making::Web);
        if let Some(making) = facts.making {
            let place = PictureLoss::place(making);
            // Less than half of what the streaming service sends was squeezed harder than that, whatever it was made from.
            if place < web && size.is_some_and(|size| size * 2.0 < others[web]) { return 2 * web as i64 + 1 }
            return 2 * place as i64;
        }
        if !self.told[facts.quality as usize] { return 0 }
        // Behind all that are larger.
        let Some(size) = size else { return 2 * PictureLoss::place(Making::WebRip) as i64 + 1 };
        others.iter().rposition(|other| *other > size).map_or(0, |place| 2 * place as i64 + 1)
    }

    /// What it would take in H.264, which needs about half as much again as the newer codecs for the same picture.
    fn size(facts: &SourceFacts) -> Option<f64> {
        facts.size.map(|size| size as f64 * if matches!(facts.likely_codec, FilmCodec::Hevc | FilmCodec::Av1) { 1.5 } else { 1.0 })
    }
}

/// An ordinary copy and one with HDR of the same film.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FramePair<'a> { pub ordinary: &'a SourceChoice, pub hdr: &'a SourceChoice }

/// What failed already, and isn't tried again.
#[derive(Clone, Debug, Default)]
pub struct FrameFailures { pub ids: Ids, pub files: Ids, pub pairs: Ids }

impl FrameFailures {
    /// Whether pictures can be taken from it, and it hasn't failed already.
    fn allow(&self, choice: &SourceChoice) -> bool {
        if self.ids.contains(choice.id()) { return false }
        let facts = &choice.facts;
        PLAYABLE.contains(&choice.source.kind) && !choice.is_stray
            && !facts.is_not_ready && !facts.is_recording && !facts.is_3d && !facts.is_no_film && !facts.is_upscaled
            && !(facts.is_torrent && facts.seeders == Some(0))
            && (self.files.is_empty() || !self.files.contains(&OpenedFile::key_of(&choice.source)))
    }
}

impl SourceList {
    pub fn frame_pair_key(one: &SourceChoice, other: &SourceChoice) -> String {
        let (first, second) = if one.id() < other.id() { (one.id(), other.id()) } else { (other.id(), one.id()) };
        format!("{first}|{second}")
    }

    fn copies(&self) -> impl Iterator<Item = &SourceChoice> { self.all.iter().flat_map(SourceChoice::copies) }

    /// The ordinary 1080p copy for single pictures: a link before a torrent, then the one that lost least, then PPlay's own order.
    /// Its size says little, because only the key frames are loaded.
    pub fn picture_copy(&self, failed: &FrameFailures) -> Option<&SourceChoice> {
        // The first of those that are equal.
        self.copies().filter(|choice| {
            choice.facts.quality == Quality::P1080 && matches!(choice.facts.frame_range, FrameRange::Ordinary | FrameRange::LikelyOrdinary)
                && failed.allow(choice)
        }).min_by_key(|choice| {
            // A full disc has other episodes in it too.
            (choice.facts.is_torrent, match choice.facts.making { Some(Making::Disc) => 99, making => making.unwrap_or(Making::Tv) as i64 })
        })
    }

    /// Picks the best SDR + HDR10 pair while skipping previously failed source IDs, underlying files, or incompatible pairs.
    ///
    /// Use the entire ranked list, even when the sheet shows just one resolution.
    /// Keep PPlay's order within each preference. Only the winning pair gets opened.
    pub fn frame_pair(&self, failed: &FrameFailures) -> Option<FramePair<'_>> {
        // Frames are downsampled to 128x64: a clean 4-24 GB HDR10 encode or 1.5-14 GB SDR encode yields the
        // same brightness/colour as a 75 GB Remux while streaming 3-4x faster over HTTP range requests.
        fn tier(facts: &SourceFacts, [least, good, most, last]: [f64; 4]) -> i64 {
            let Some(bytes) = facts.size.filter(|bytes| *bytes > 0) else { return 0 };
            let size = bytes as f64 / f64::from(1 << 30);
            if (good..=most).contains(&size) { 0 } else if (least..=last).contains(&size) { 1 } else { 2 }
        }
        let hdr_score = |choice: &SourceChoice| {
            let priority = match choice.facts.frame_range { FrameRange::Hdr10 => 0, FrameRange::LikelyHdr10 => 1, _ => return None };
            Some((choice.facts.is_torrent, priority, tier(&choice.facts, [1.5, 3.0, 24.0, 42.0])))
        };
        let ordinary_score = |choice: &SourceChoice| {
            let priority = match choice.facts.frame_range {
                FrameRange::Ordinary => 0,
                // Untagged UHD releases sometimes turn out to be HDR. Prefer a regular Blu-ray.
                FrameRange::LikelyOrdinary => if choice.facts.quality == Quality::P1080 { 1 } else { 2 },
                _ => return None,
            };
            Some((choice.facts.is_torrent, priority, tier(&choice.facts, [0.8, 1.5, 14.0, 22.0])))
        };
        let (mut hdrs, mut ordinaries) = (vec![], vec![]);
        for choice in self.copies().filter(|choice| failed.allow(choice)) {
            if let Some(score) = hdr_score(choice) { hdrs.push((score, choice)) }
            if let Some(score) = ordinary_score(choice) { ordinaries.push((score, choice)) }
        }
        if hdrs.is_empty() || ordinaries.is_empty() { return None }
        // Those that are equal stay in their order.
        hdrs.sort_by_key(|hdr| hdr.0);
        ordinaries.sort_by_key(|ordinary| ordinary.0);
        for (_, hdr) in &hdrs {
            let file = OpenedFile::key_of(&hdr.source);
            for (_, ordinary) in ordinaries.iter().filter(|(_, ordinary)| ordinary.id() != hdr.id()) {
                if OpenedFile::key_of(&ordinary.source) == file { continue }
                if !failed.pairs.is_empty() && failed.pairs.contains(&SourceList::frame_pair_key(ordinary, hdr)) { continue }
                return Some(FramePair { ordinary, hdr });
            }
        }
        None
    }
}

/// What the list says about the add-ons.
pub struct SourceWords;

impl SourceWords {
    /// "7 so far. Still asking Archive Direct."
    pub fn count(count: usize, asking: &[&str], is_done: bool) -> String {
        if is_done { return tr!("%lld sources", count = count as i64) }
        let names = SourceWords::names(asking);
        if count == 0 { tr!("Asking %@.", names) } else { tr!("%@ so far. Still asking %@.", count, names) }
    }

    /// "Archive Direct and Home Cloud", and only how many where there are more.
    pub fn names(asking: &[&str]) -> String {
        if asking.is_empty() { tr!("your add-ons") } else if asking.len() > 2 { tr!("%lld add-ons", count = asking.len() as i64) } else { Words::list(asking) }
    }

    /// The names of the add-ons that failed, each once.
    pub fn silent(sources: &Sources) -> Vec<Cow<'_, str>> {
        let mut names: Vec<Cow<str>> = vec![];
        for group in sources.groups.iter().filter(|group| group.state == LoadState::Failed) {
            let name: Cow<str> = if group.addon.is_empty() { tr!("An add-on").into() } else { group.addon.as_str().into() };
            if !names.contains(&name) { names.push(name) }
        }
        names
    }
}
