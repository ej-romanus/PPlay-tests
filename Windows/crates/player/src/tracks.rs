//! What is in a film, in the words of the app's lists and rules.

use pplay_base::tr;
use pplay_film::{About, policy};
use pplay_logic::player::tracks::{TrackKind, TrackLabel, TrackMarks, TrackName};
use pplay_logic::player::{Film, FilmCodec, Light, PlayerSubtitle, PlayerTrack, SubtitleKind, TrackSound};
use pplay_reel::ff::{Kind, Stream};

/// One of a film's own sound tracks or subtitles.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FilmTrack {
    /// Its place among all of the file's streams.
    pub stream: usize,
    pub name: String, pub language: String,
    pub codec: &'static str, pub profile: String,
    pub channels: i64,
    /// It has places overhead. Only known once it is decoded, or if the file says so.
    pub has_height: bool,
    pub label: TrackLabel,
}
impl FilmTrack {
    pub fn of(stream: &Stream) -> FilmTrack {
        let flags = stream.flags;
        let marked = if flags.is_comment { TrackKind::Commentary } else if flags.for_blind { TrackKind::Described } else if flags.for_deaf { TrackKind::Deaf } else { TrackKind::Dialogue };
        let channels = i64::from(stream.channels());
        let marks = TrackMarks { is_forced: flags.is_forced, is_usual: flags.is_default, channels, marked, is_original: flags.is_original, ..TrackMarks::default() };
        FilmTrack {
            stream: stream.index, name: stream.name.clone(), language: stream.language.clone(), codec: stream.codec_name(), profile: stream.profile_name().to_owned(), channels, has_height: false,
            label: TrackLabel::marked(&stream.language, &stream.name, marks),
        }
    }
    pub fn all(about: &About, kind: Kind) -> Vec<FilmTrack> { about.streams.iter().filter(|one| one.kind == kind).map(FilmTrack::of).collect() }
    pub fn sound(&self) -> TrackSound { TrackSound { codec: self.codec.to_owned(), profile: self.profile.clone(), channels: self.channels, has_height: self.has_height, is_separate: false } }
}

/// What lists call a codec that FFmpeg has a long name for.
pub(crate) fn short(codec: &str) -> &str {
    match codec {
        "subrip" => "SRT", "hdmv_pgs_subtitle" => "PGS", "dvd_subtitle" => "VobSub", "dvb_subtitle" => "DVB", "mov_text" => "TX3G", "webvtt" => "VTT", "hdmv_text_subtitle" => "HDMV",
        other => other,
    }
}

pub(crate) fn sounds(all: &[FilmTrack], heard: usize) -> Vec<PlayerTrack> {
    // Its codec stands below its name.
    all.iter().enumerate().map(|(place, track)| PlayerTrack {
        id: place as i64 + 1, name: TrackName::text(&track.name, &track.language, "", place as i64 + 1), selected: place == heard, label: track.label.clone(), sound: track.sound(),
        ..PlayerTrack::default()
    }).collect()
}

/// The film's own, and then the files.
pub(crate) fn subtitles(own: &[FilmTrack], files: &[PlayerSubtitle], first: i64, second: i64, loading: Option<i64>) -> Vec<PlayerTrack> {
    let own = own.iter().map(|track| (track.name.as_str(), track.language.as_str(), short(track.codec), track.label.clone(), SubtitleKind::of(track.codec)));
    let files = files.iter().map(|file| (file.title.as_str(), file.language.as_str(), "", file.label(), file_kind(file)));
    own.chain(files).zip(1..).map(|((title, language, codec, label, kind), id)| PlayerTrack {
        id, name: TrackName::text(title, language, codec, id), selected: id == first, label, is_second: second > 0 && id == second, kind, is_loading: loading == Some(id), ..PlayerTrack::default()
    }).collect()
}
pub(crate) fn file_kind(file: &PlayerSubtitle) -> SubtitleKind { SubtitleKind::of(file.url.path().rsplit_once('.').map_or("", |(_, ending)| ending)) }

/// What its pictures are like, as the rules for its look take it.
pub(crate) fn film(about: &About) -> Film {
    let of = about.film;
    Film {
        codec: match of.codec { policy::Codec::H264 => FilmCodec::H264, policy::Codec::Hevc => FilmCodec::Hevc, policy::Codec::Av1 => FilmCodec::Av1, policy::Codec::Other => FilmCodec::Other },
        width: i64::from(of.width), height: i64::from(of.height), bits: i64::from(of.bits.max(8)),
        subsampled: of.is_subsampled, interlaced: of.is_interlaced, is_halved: of.halves, dolby_profile: i64::from(of.dolby),
        light: match of.light { policy::Light::Sdr => Light::Sdr, policy::Light::Pq => Light::Pq, policy::Light::Hlg => Light::Hlg },
        // The painter turns it by itself, so it counts as any other.
        atmos: false, is_redrawn: false, is_playlist: about.container.starts_with("hls") || about.container.starts_with("dash"), is_turned: false,
    }
}

/// How wide its picture is for its height, as it is seen, before the first one is there.
pub(crate) fn shape(about: &About) -> Option<f64> {
    let (wide, high) = (f64::from(about.film.width), f64::from(about.film.height));
    if wide <= 0.0 || high <= 0.0 { return None }
    let dot = about.picture.and_then(|place| about.streams.get(place)).map_or(1.0, |stream| stream.dot);
    let shape = wide * if dot.is_finite() && dot > 0.0 { dot } else { 1.0 } / high;
    Some(if about.film.is_turned { 1.0 / shape } else { shape })
}

pub(crate) fn codec_words(about: &About) -> String {
    match about.film.codec {
        policy::Codec::H264 => "H.264".into(), policy::Codec::Hevc => "HEVC".into(), policy::Codec::Av1 => "AV1".into(),
        policy::Codec::Other => about.picture.and_then(|place| about.streams.get(place)).map_or_else(String::new, |stream| stream.codec_name().to_uppercase()),
    }
}
pub(crate) fn range_words(film: &Film) -> String {
    if film.dolby_profile > 0 { return format!("Dolby Vision {}", film.dolby_profile) }
    match film.light { Light::Pq => "HDR10", Light::Hlg => "HLG", Light::Sdr => "SDR" }.into()
}
/// - `is_changed`: what is overhead is lost when something is done to the sound.
pub(crate) fn sound_words(track: Option<&FilmTrack>, is_changed: bool) -> String {
    let Some(track) = track else { return tr!("None") };
    let mut sound = track.sound();
    sound.has_height &= !is_changed;
    if sound.has_height { sound.height().into() } else { sound.words() }
}
