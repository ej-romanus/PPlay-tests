//! What the tests about sources share.

use crate::core::{LoadState, Source, SourceGroup, SourceKind, Sources};
use crate::look::{BadgeShape, FormatBadge};
use crate::player::{PlayerPick, Screen, SoundFormat};
use crate::title::*;

pub fn best() -> Screen { Screen::default() }
pub fn plain() -> Screen { Screen { hdr: false, dolby_vision: false, decodes_av1: false, ..best() } }

pub fn bare() -> Source { Source { id: "a".into(), ..Source::default() } }
pub fn source(name: &str) -> Source { Source { name: Some(name.into()), ..bare() } }

/// What else a source says. "" for nothing.
pub trait Saying {
    fn about(self, description: &str) -> Self;
    fn file(self, file: &str) -> Self;
    fn size(self, size: i64) -> Self;
    fn kind(self, kind: SourceKind) -> Self;
    fn id(self, id: &str) -> Self;
}

impl Saying for Source {
    fn about(self, text: &str) -> Source { Source { description: (!text.is_empty()).then(|| text.into()), ..self } }
    fn file(self, file: &str) -> Source { Source { file: (!file.is_empty()).then(|| file.into()), ..self } }
    fn size(self, size: i64) -> Source { Source { size: Some(size), ..self } }
    fn kind(self, kind: SourceKind) -> Source { Source { kind, ..self } }
    fn id(self, id: &str) -> Source { Source { id: id.into(), ..self } }
}

pub fn read(source: Source) -> SourceFacts { read_on(source, &best()) }
pub fn read_on(source: Source, screen: &Screen) -> SourceFacts { SourceFacts::new(&source, screen, PlayerPick::Automatic) }
pub fn listed(source: Source, name: &str) -> SourceFacts {
    SourceFacts::read(&source, Reader { screen: &best(), pick: PlayerPick::Automatic, listed_as: Some(name), opened: None })
}
pub fn opened(source: Source, file: &OpenedFile) -> SourceFacts {
    SourceFacts::read(&source, Reader { screen: &best(), pick: PlayerPick::Automatic, listed_as: None, opened: Some(file) })
}
pub fn opened_file(width: i64, height: i64, range: &str, codec: &str, sound: Option<SoundFormat>) -> OpenedFile {
    OpenedFile { width, height, range: range.into(), codec: codec.into(), sound }
}

/// "" when nothing is said.
pub fn heard(facts: &SourceFacts) -> String { facts.sound.map(|sound| sound.words()).unwrap_or_default() }
pub fn gigabytes(count: f64) -> i64 { (count * f64::from(1 << 30)) as i64 }

pub fn texts(badges: &[FormatBadge]) -> Vec<String> { badges.iter().map(|badge| badge.text.clone()).collect() }
pub fn words_of(badges: &[FormatBadge]) -> Vec<String> { badges.iter().map(|badge| badge.words.clone()).collect() }
pub fn shapes(badges: &[FormatBadge]) -> Vec<BadgeShape> { badges.iter().map(|badge| badge.shape).collect() }

pub fn group(id: &str, addon: &str, state: LoadState, items: &[Source]) -> SourceGroup {
    SourceGroup { id: id.into(), addon: addon.into(), state, problem: None, items: items.to_vec() }
}
pub fn sources_with(items: &[Source], last: Option<&str>, state: LoadState) -> Sources {
    Sources { video: "v".into(), groups: vec![group("one", "Home Cloud", state, items)], last: last.map(str::to_owned), last_waits: false }
}
pub fn sources(items: &[Source]) -> Sources { sources_with(items, None, LoadState::Ready) }

pub fn ids(choices: &[SourceChoice]) -> Vec<&str> { choices.iter().map(SourceChoice::id).collect() }
