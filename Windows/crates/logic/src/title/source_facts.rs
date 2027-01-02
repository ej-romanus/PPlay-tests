//! What an add-on's words say about a source.

use super::OpenedFile;
use super::source_text::{Field, SourceText, first_letters};
use crate::anime::{ReleaseAdvice, ending_of, lines_of};
use crate::core::{Source, SourceKind};
use crate::look::{BadgeShape, FormatBadge};
use crate::player::look::FilmWish;
use crate::player::{Codec, Film, FilmCodec, Height, Light, PlayerChooser, PlayerPick, Screen, SoundFormat};
use pplay_base::{tr, tr_str};
use std::borrow::Cow;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Quality { #[default] Unknown, Sd, P720, P1080, P1440, P4K, P8K }

impl Quality {
    pub const fn name(self) -> &'static str {
        match self {
            Quality::Unknown => "Other",
            Quality::Sd => "480p",
            Quality::P720 => "720p",
            Quality::P1080 => "1080p",
            Quality::P1440 => "1440p",
            Quality::P4K => "4K",
            Quality::P8K => "8K",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Picture { #[default] Plain, Hdr, Hdr10, Hdr10Plus, DolbyVision }

impl Picture {
    pub fn name(self) -> Option<&'static str> {
        match self {
            Picture::Plain => None,
            Picture::Hdr => Some("HDR"),
            Picture::Hdr10 => Some("HDR10"),
            Picture::Hdr10Plus => Some("HDR10+"),
            Picture::DolbyVision => Some("Dolby Vision"),
        }
    }
}

/// How the copy was made, from untouched to squeezed twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Making { Disc, Remux, Encode, Dvd, Web, WebRip, Tv, CopyOfCopy }

impl Making {
    pub fn name(self) -> &'static str {
        match self {
            Making::Disc => "Full disc",
            Making::Remux => "Remux",
            Making::Encode => "Blu-ray",
            Making::Dvd => "DVD",
            Making::Web => "WEB-DL",
            Making::WebRip => "WEBRip",
            Making::Tv => "TV",
            Making::CopyOfCopy => "Re-encode",
        }
    }

    /// What was done to the picture, as in "1080p H.264 Blu-ray encode".
    pub fn compression(self) -> String {
        match self {
            Making::Disc | Making::Remux => tr!("lossless"),
            Making::Encode | Making::Dvd => tr!("%@ encode", self.name()),
            Making::Tv => tr!("TV recording"),
            Making::CopyOfCopy => tr!("re-encode"),
            Making::Web | Making::WebRip => self.name().to_owned(),
        }
    }

    /// The picture is the one on the disc, bit for bit.
    pub fn is_untouched(self) -> bool { self == Making::Disc || self == Making::Remux }
}

/// Which cut of the film.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edition { Extended, Directors, Final, Theatrical, Uncut, Special, Imax, OpenMatte }

impl Edition {
    pub fn name(self) -> &'static str {
        match self {
            Edition::Extended => tr_str!("Extended"),
            Edition::Directors => tr_str!("Director’s Cut"),
            Edition::Final => tr_str!("Final Cut"),
            Edition::Theatrical => tr_str!("Theatrical"),
            Edition::Uncut => tr_str!("Uncut"),
            Edition::Special => tr_str!("Special Edition"),
            Edition::Imax => "IMAX",
            Edition::OpenMatte => tr_str!("Open Matte"),
        }
    }
}

/// The display badge merges HLG with HDR and hides a second HDR tag behind Dolby Vision.
/// The frame collector needs to distinguish these before it opens a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRange { Ordinary, LikelyOrdinary, Hdr10, LikelyHdr10, Unsupported }

/// What an add-on's words say about a source. Add-ons only have free text for this, so everything here is a reading of it.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFacts {
    pub quality: Quality,
    /// For the screen. Unlike `quality.name()` it knows which kind of SD it is, such as "576p".
    pub quality_name: &'static str,
    pub picture: Picture,
    pub frame_range: FrameRange,
    /// Made larger by software, so it has no more detail than what it was made from.
    pub is_upscaled: bool,
    /// `None` when it isn't said.
    pub making: Option<Making>,
    /// Nothing says so, but whoever made it hardly does anything else.
    pub is_likely_making: bool,
    /// What sets its picture apart, the most telling first. None only when all that is known is its sound.
    pub tags: Vec<Cow<'static, str>>,
    /// "4K Dolby Vision" or "1080p HEVC".
    pub summary: String,
    /// The same with how it was compressed, "4K Dolby Vision WEB-DL".
    pub described: String,
    pub codec: Option<FilmCodec>,
    pub bits: Option<i64>,
    pub size: Option<i64>,
    pub seeders: Option<i64>,
    pub is_torrent: bool,
    /// The best there is in it. `None` when nothing is said.
    pub sound: Option<SoundFormat>,
    pub edition: Option<Edition>,
    /// What its name says is heard in it, as short codes.
    pub languages: BTreeSet<&'static str>,
    /// It has more than those.
    pub has_several: bool,
    /// The film's own language can be among what is heard, as far as anything says.
    may_have_original: bool,
    mentioned: BTreeSet<&'static str>,
    /// Filmed in a cinema, or a copy for reviewers.
    pub is_recording: bool,
    pub is_3d: bool,
    pub has_burned_in_subtitles: bool,
    /// A whole disc in one file, with its menus. The players want a film.
    pub is_image: bool,
    /// An image, an archive or a program. New films are often there as one before they are there at all.
    pub is_no_film: bool,
    /// The rest of the film is in another file.
    pub is_half: bool,
    /// "sample" or "trailer", when its file is called so. It can also be a word of the film's title.
    pub extra_word: Option<&'static str>,
    /// The service behind the link still has to fetch the film. Until then the link plays a notice.
    pub is_not_ready: bool,
    /// Nearly all HDR and 4K is HEVC, and nearly everything else H.264.
    pub likely_codec: FilmCodec,
    /// This device has no hardware decoder for it. False when the text doesn't say.
    pub is_heavy: bool,
    /// Heavy, but no more than the processor keeps up with.
    pub is_manageable: bool,
    pub uses_apple_player: bool,
}

/// How the facts are read: for which screen and player, and what is known beside the source's own words.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub screen: &'a Screen,
    pub pick: PlayerPick,
    /// What a list of releases calls the same file. It says what the source itself leaves out.
    pub listed_as: Option<&'a str>,
    /// What was in the file when it played before.
    pub opened: Option<&'a OpenedFile>,
}

impl SourceFacts {
    /// Hardly any 4K disc is without HDR, though many names leave it out.
    pub fn is_likely_hdr(&self) -> bool {
        self.picture == Picture::Plain && self.frame_range == FrameRange::LikelyOrdinary && self.quality == Quality::P4K && !self.is_upscaled
            && self.making.is_some_and(Making::is_untouched) && !self.is_likely_making && self.codec != Some(FilmCodec::H264)
    }

    /// Nobody who only understands these languages can follow it. False when it isn't certain.
    pub fn is_foreign(&self, tongues: &[impl AsRef<str>]) -> bool {
        !tongues.is_empty() && !self.languages.is_empty() && !self.may_have_original
            && !tongues.iter().any(|tongue| self.languages.contains(tongue.as_ref()) || self.mentioned.contains(tongue.as_ref()))
    }

    /// The tags and the sound, as the list shows them.
    pub fn badges(&self) -> Vec<FormatBadge> {
        let edition = self.edition.map(|edition| FormatBadge { words: edition.name().to_owned(), shape: BadgeShape::Plain, text: edition.name().to_owned() });
        self.tags.iter().map(|tag| FormatBadge::new(tag)).chain(self.sound.as_ref().map(FormatBadge::of_sound)).chain(edition).collect()
    }

    pub fn new(source: &Source, screen: &Screen,
        pick: PlayerPick) -> SourceFacts { SourceFacts::read(source, Reader { screen, pick, listed_as: None, opened: None }) }

    pub fn read(source: &Source, Reader { screen, pick, listed_as, opened }: Reader) -> SourceFacts {
        let texts = [SourceText::new(source.file.as_deref(), Field::File), SourceText::new(source.name.as_deref(), Field::Name),
                     SourceText::new(source.description.as_deref(), Field::Description), SourceText::new(listed_as, Field::File)];
        let [file, name, description, listed] = &texts;
        let any = |is: fn(&SourceText) -> bool| texts.iter().any(is);

        // The number in an add-on's own label often stops at 4K, so what the file says of itself counts first.
        let is_8k = file.is_8k() || file.size.is_none() && (name.is_8k() || description.is_8k());
        let found = if is_8k { Some((Quality::P8K, "8K")) }
            else { file.size.or(name.size).or(name.loose_size).or(description.size).or(file.loose_size).or(description.loose_size) };
        let guess = || listed.size.or(listed.loose_size).or_else(|| texts.iter().find_map(|text| text.guessed_size));
        let real = opened.and_then(|opened| SourceText::frame(opened.width, opened.height)).or(found).or_else(guess);
        let (quality, quality_name) = real.unwrap_or((Quality::Unknown, Quality::Unknown.name()));

        let is_upscaled = any(|text| text.is_upscaled);
        let is_flat = any(|text| text.is_flat);
        let promised = if is_flat { Picture::Plain } else { texts.iter().map(|text| text.picture).max().unwrap_or_default() };
        let seen = opened.and_then(OpenedFile::picture);
        let picture = seen.map_or(promised, |seen| if seen == Picture::Plain { seen } else { seen.max(promised) });
        let frame_range = if opened.is_some_and(|opened| opened.range.starts_with("HLG") || opened.range.starts_with("Dolby Vision 5")) {
            FrameRange::Unsupported
        } else if picture == Picture::Plain {
            if is_flat || seen == Some(Picture::Plain) { FrameRange::Ordinary } else { FrameRange::LikelyOrdinary }
        } else if matches!(seen, Some(Picture::Hdr10 | Picture::Hdr10Plus)) {
            FrameRange::Hdr10
        } else if any(|text| text.is_hlg) {
            FrameRange::Unsupported
        } else if any(|text| text.has_hdr10) {
            FrameRange::Hdr10
        } else if picture == Picture::Hdr || any(|text| text.has_hdr) {
            FrameRange::LikelyHdr10
        } else {
            FrameRange::Unsupported
        };
        let in_order = [file, description, name, listed];
        let video = in_order.iter().find_map(|text| text.video).or_else(|| opened.and_then(OpenedFile::video));
        let video_name = video.map(|video| video.1);
        let bits = in_order.iter().find_map(|text| text.bits);
        let is_recording = any(|text| text.is_recording);
        let is_3d = any(|text| text.is_3d);
        let has_burned_in_subtitles = any(|text| text.has_burned_in_subtitles);
        let has_several = any(|text| text.has_several);

        let makings = || in_order.iter().filter_map(|text| text.making);
        // "BluRay" is also said of a remux, so any text that knows better wins from it.
        let said = match makings().next() { Some(Making::Encode) => makings().find(|making| making.is_untouched()).or(Some(Making::Encode)), first => first };
        let likely = if said.is_none() { likely_making(source) } else { None };
        let making = said.or(likely);

        let height = if any(|text| text.has_atmos) { Some(Height::Atmos) } else if any(|text| text.has_dtsx) { Some(Height::DtsX) } else { None };
        let mut codec = texts.iter().filter_map(|text| text.sound).min();
        // Discs keep Atmos in TrueHD, and streaming services in Dolby Digital Plus.
        if codec.is_none() && height == Some(Height::Atmos) {
            codec = match making {
                Some(Making::Disc | Making::Remux) => Some(Codec::TrueHD),
                Some(Making::Web | Making::WebRip) => Some(Codec::DolbyDigitalPlus),
                _ => None,
            };
        }
        // Players don't always notice Atmos and DTS:X.
        let heard = match opened.and_then(|opened| opened.sound) {
            Some(real) => SoundFormat { codec: real.codec.or(codec), height: real.height.or(height), speakers: real.speakers },
            None => SoundFormat { codec, height, speakers: texts.iter().map(|text| text.speakers).max().unwrap_or(0) },
        };
        let sound = (heard != SoundFormat::default()).then_some(heard);
        let (is_likely, is_small) = (likely.is_some(), quality == Quality::Sd);
        // How a copy was made says nothing good of one that was filmed, whatever its name claims.
        let warnings = [is_recording.then(|| if any(|text| text.is_filmed) { tr_str!("Filmed in a cinema") } else { tr_str!("Early copy") }),
            is_3d.then_some("3D")];
        let warnings = || warnings.into_iter().flatten();
        let made = making.filter(|_| !is_recording).map(|making| -> Cow<'static, str> {
            if is_likely { tr!("Likely %@", making.compression()).into() } else if making == Making::Remux && is_small { "DVD remux".into() }
                else { making.name().into() }
        });
        let telling = picture.name().or(video_name);
        let mut tags: Vec<Cow<'static, str>> = warnings().map(Cow::Borrowed).chain(made)
            .chain([is_upscaled.then(|| tr_str!("Upscaled")), telling, has_burned_in_subtitles.then(|| tr_str!("Burned-in subtitles"))].into_iter().flatten()
                .map(Cow::Borrowed))
            .collect();
        if tags.is_empty() && sound.is_none() { tags.push(plain_name(source).into()) }
        let upscale = is_upscaled.then(|| tr_str!("upscale"));
        let summary = if quality == Quality::Unknown { telling.map(str::to_owned).or_else(|| tags.first().map(|tag| tag.to_string()))
            .unwrap_or_else(|| plain_name(source)) }
            else { joined([Some(quality_name), upscale, telling], " ") };
        let compression = making.filter(|_| !is_recording).map(|making| if is_likely { tr!("likely %@", making.compression()) } else { making.compression() });
        // With nothing else to say, the first tag is it already.
        let says_little = quality == Quality::Unknown && telling.is_none() && (making.is_some() || warnings().next().is_some());
        let words = with_large_letter(joined([if says_little { upscale } else { Some(&summary) }, compression.as_deref(), None], " "));
        let mut described: Vec<&str> = warnings().collect();
        if !words.is_empty() { described.push(&words) }
        let described = described.join(", ");

        let plays = matches!(source.kind, SourceKind::Link | SourceKind::Torrent);
        let is_heavy = plays && is_heavy(video, bits, screen);
        let first = || source.description.as_deref().and_then(|text| lines_of(text).next()).map(str::trim);
        let ending = ending_of(source.file.as_deref().or_else(first).unwrap_or("")).to_lowercase();
        let is_image = ending == "iso" || ending == "img";
        let likely_codec = video.map_or(if picture != Picture::Plain || quality >= Quality::P4K { FilmCodec::Hevc } else { FilmCodec::H264 }, |video| video.0);
        let is_stored_again = likely_codec == FilmCodec::H264 && bits.unwrap_or(8) > 8 && !screen.decodes_deep_h264;
        let film = Film {
            bits: bits.unwrap_or(if picture == Picture::Plain { 8 } else { 10 }),
            dolby_profile: if picture == Picture::DolbyVision { 8 } else { 0 }, light: if picture == Picture::Plain { Light::Sdr } else { Light::Pq },
            atmos: height.is_some(),
            is_redrawn: source.file.is_some() && REDRAWN.contains(&ending.as_str()) || likely_codec == FilmCodec::Other || is_stored_again,
            ..Film::new(likely_codec)
        };
        SourceFacts {
            quality, quality_name, picture, frame_range, is_upscaled, making, is_likely_making: is_likely, tags, summary, described,
            codec: video.map(|video| video.0), bits,
            size: source.size.filter(|size| *size > 0).or_else(|| [description, name, file].iter().find_map(|text| text.bytes)),
            seeders: description.seeders.or(name.seeders), is_torrent: source.kind == SourceKind::Torrent, sound,
            edition: texts.iter().find_map(|text| text.edition),
            languages: texts.iter().flat_map(|text| &text.languages).copied().collect(), has_several,
            may_have_original: has_several || any(|text| text.has_original), mentioned: texts.iter().flat_map(|text| &text.mentioned).copied().collect(),
            is_recording, is_3d, has_burned_in_subtitles, is_image,
            // "Dust.Choir.2024.SCR" is a copy for reviewers. Only a file can be a screen saver.
            is_no_film: is_image || OTHERS.contains(&ending.as_str()) || source.file.is_some() && ending == "scr",
            is_half: file.is_half || source.file.is_none() && description.is_half, extra_word: file.extra_word,
            is_not_ready: source.kind == SourceKind::Link && (name.is_not_ready || description.is_not_ready),
            likely_codec, is_heavy, is_manageable: is_heavy && quality <= Quality::P1080 && quality != Quality::Unknown && video_name != Some("VVC"),
            uses_apple_player: plays && PlayerChooser::uses_apple(&film, screen, pick, &FilmWish::default()),
        }
    }
}

impl OpenedFile {
    /// `None` when the player didn't say.
    pub fn picture(&self) -> Option<Picture> {
        let range = &self.range;
        if range.starts_with("Dolby Vision") { return Some(Picture::DolbyVision) }
        if range.starts_with("HDR10+") { return Some(Picture::Hdr10Plus) }
        if range.starts_with("HDR10") { return Some(Picture::Hdr10) }
        if range.starts_with('H') { return Some(Picture::Hdr) }
        (range == "SDR").then_some(Picture::Plain)
    }

    pub fn video(&self) -> Option<(FilmCodec, &'static str)> {
        match self.codec.to_uppercase().replace(|letter: char| !letter.is_alphanumeric(), "").as_str() {
            "H264" | "AVC" => Some((FilmCodec::H264, "H.264")),
            "HEVC" | "H265" => Some((FilmCodec::Hevc, "HEVC")),
            "AV1" => Some((FilmCodec::Av1, "AV1")),
            "VP9" => Some((FilmCodec::Other, "VP9")),
            "VVC" | "H266" => Some((FilmCodec::Other, "VVC")),
            "VC1" => Some((FilmCodec::Other, "VC-1")),
            "MPEG2VIDEO" | "MPEG2" => Some((FilmCodec::Other, "MPEG-2")),
            _ => None,
        }
    }
}

fn joined(parts: [Option<&str>; 3], with: &str) -> String { parts.into_iter().flatten().collect::<Vec<_>>().join(with) }

fn with_large_letter(text: String) -> String {
    match text.chars().next() {
        Some(first) if first.is_lowercase() => first.to_uppercase().chain(text[first.len_utf8()..].chars()).collect(),
        _ => text,
    }
}

/// Coalgirls works from discs, and SubsPlease passes on what Crunchyroll streams. Only groups that never do anything else.
fn likely_making(source: &Source) -> Option<Making> {
    [&source.file, &source.description, &source.name].into_iter().flatten().find_map(|text| {
        let text = first_letters(text, 2000).to_lowercase();
        lines_of(&text).find_map(|line| GROUPS.iter().find(|(name, _)| {
            ReleaseAdvice::is_by(name, line) || name.len() > 6 && line.strip_prefix(name).is_some_and(|rest| rest.starts_with(' '))
        })).map(|group| group.1)
    })
}

const GROUPS: [(&str, Making); 8] = [
    ("coalgirls", Making::Encode), ("thora", Making::Encode), ("vcb-studio", Making::Encode), ("beatrice-raws", Making::Encode), ("moozzi2", Making::Encode),
    ("subsplease", Making::Web), ("horriblesubs", Making::Web), ("erai-raws", Making::Web),
];

const OTHERS: [&str; 8] = ["rar", "zip", "7z", "r00", "exe", "msi", "nzb", "torrent"];

/// The video in these is nearly always one that Apple has no decoder for. It is stored again for who asked for Apple's player.
const REDRAWN: [&str; 5] = ["avi", "wmv", "mpg", "mpeg", "webm"];

fn is_heavy(video: Option<(FilmCodec, &str)>, bits: Option<i64>, screen: &Screen) -> bool {
    let bits = bits.unwrap_or(8);
    match video {
        Some((FilmCodec::Av1, _)) => !screen.decodes_av1 || bits > 10,
        Some((FilmCodec::H264, _)) => bits > 8 && !screen.decodes_deep_h264,
        Some((FilmCodec::Hevc, _)) => bits > 10,
        Some((FilmCodec::Other, name)) => name == "VP9" || name == "VVC",
        None => false,
    }
}

/// The file's name in plain words, or else what the add-on calls the source.
fn plain_name(source: &Source) -> String {
    let file = source.file.as_deref().map(|file| {
        let ending = ending_of(file);
        let name = if SourceText::ENDINGS.contains(&ending.to_lowercase().as_str()) { &file[..file.len() - ending.len() - 1] } else { file };
        name.split(|letter: char| letter == '.' || letter == '_' || letter.is_whitespace()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
    });
    [file.as_deref(), source.name.as_deref(), source.description.as_deref()].into_iter().flatten()
        .find_map(|text| lines_of(text).map(str::trim).find(|line| !line.is_empty()))
        .map_or_else(|| tr!("No details"), |line| shortened(line, 48))
}

fn shortened(text: &str, most: usize) -> String {
    let start = first_letters(text, most);
    if start.len() == text.len() { return text.to_owned() }
    format!("{}…", start.rfind(' ').map_or(start, |end| &start[..end]).trim())
}
