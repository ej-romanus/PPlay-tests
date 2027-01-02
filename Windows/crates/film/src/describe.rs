//! What is in a film, from what its file says and from what the setup of its decoders says.

use pplay_reel::ff::ffi::{self, AVCodecID, AVFieldOrder, AVMediaType, AVPacketSideDataType};
use pplay_reel::ff::{Flags, FormatContext, Kind, NO_TIME, Stream, number};

use crate::policy::{Film, Light};
use crate::{About, Chapter, Font, setup};

/// Faster than this nobody films. It is how fine the file's own times are.
const FASTEST: f64 = 240.0;

pub(crate) fn is_font(name: &str, kind: &str) -> bool {
    let (name, kind) = (name.to_ascii_lowercase(), kind.to_ascii_lowercase());
    kind.contains("font") || kind.contains("opentype") || kind.contains("truetype")
        || [".ttf", ".otf", ".ttc", ".otc", ".woff", ".woff2", ".pfb"].iter().any(|end| name.ends_with(end))
}

fn kind_of(kind: AVMediaType::Type, tag: u32) -> Kind {
    match kind {
        AVMediaType::AVMEDIA_TYPE_VIDEO => Kind::Picture,
        AVMediaType::AVMEDIA_TYPE_AUDIO => Kind::Sound,
        AVMediaType::AVMEDIA_TYPE_SUBTITLE => Kind::Words,
        AVMediaType::AVMEDIA_TYPE_ATTACHMENT => Kind::File,
        // Subtitles in MP4 that FFmpeg has no decoder for
        AVMediaType::AVMEDIA_TYPE_DATA if tag.to_le_bytes() == *b"wvtt" => Kind::Words,
        _ => Kind::Other,
    }
}

/// How fast it runs.
fn rate(stream: &ffi::AVStream) -> f64 {
    let (average, usual) = (number(stream.avg_frame_rate), number(stream.r_frame_rate));
    let rate = if average > 0.0 { average } else { usual };
    if rate > 0.0 && rate <= FASTEST { rate } else { 0.0 }
}

pub(crate) fn streams(file: &FormatContext) -> Vec<Stream> {
    let mut all: Vec<Stream> = Vec::new();
    for (index, stream) in file.streams().iter().enumerate() {
        let Some(setup) = file.setup(index) else { continue };
        let has = |flag: u32| stream.disposition as u32 & flag != 0;
        let says = |name: &str| file.said(stream.metadata, name).unwrap_or_default();
        let raw = setup.raw();
        let kind = kind_of(raw.codec_type, raw.codec_tag);
        let is_cover = kind == Kind::Picture && has(ffi::AV_DISPOSITION_ATTACHED_PIC | ffi::AV_DISPOSITION_TIMED_THUMBNAILS | ffi::AV_DISPOSITION_STILL_IMAGE);
        let dot = [stream.sample_aspect_ratio, raw.sample_aspect_ratio].into_iter().map(number).find(|dot| *dot > 0.0 && dot.is_finite()).unwrap_or(1.0);
        let bit_rate = if raw.bit_rate > 0 { raw.bit_rate } else { ["BPS", "BPS-eng", "variant_bitrate"].iter().find_map(|name| says(name).parse().ok())
            .unwrap_or(0) };
        all.push(Stream {
            index, id: stream.id as i64, kind, time_base: stream.time_base, language: says("language"), name: says("title"),
            flags: Flags {
                is_default: has(ffi::AV_DISPOSITION_DEFAULT), is_forced: has(ffi::AV_DISPOSITION_FORCED), is_original: has(ffi::AV_DISPOSITION_ORIGINAL),
                    is_dub: has(ffi::AV_DISPOSITION_DUB),
                is_comment: has(ffi::AV_DISPOSITION_COMMENT), for_deaf: has(ffi::AV_DISPOSITION_HEARING_IMPAIRED | ffi::AV_DISPOSITION_CAPTIONS),
                for_blind: has(ffi::AV_DISPOSITION_VISUAL_IMPAIRED | ffi::AV_DISPOSITION_DESCRIPTIONS), is_lyrics: has(ffi::AV_DISPOSITION_LYRICS),
                    is_karaoke: has(ffi::AV_DISPOSITION_KARAOKE), is_cover,
            },
            fps: if kind == Kind::Picture { rate(stream) } else { 0.0 }, dot, bit_rate, second_layer_of: None, setup,
        });
    }
    all
}

/// Which stream the film is.
pub(crate) fn picture(streams: &[Stream]) -> Option<usize> {
    // The film's poster can come first.
    let is_still = |one: &Stream| matches!(one.codec(), AVCodecID::AV_CODEC_ID_MJPEG | AVCodecID::AV_CODEC_ID_PNG);
    let could = || streams.iter().filter(|one| one.kind == Kind::Picture && !one.flags.is_cover && one.setup.raw().width > 0 && one.setup.raw().height > 0);
    could().find(|one| !is_still(one)).or_else(|| could().next()).map(|one| one.index)
}

/// Whether it says everything that matters about its streams by itself, so that nobody has to look into them first.
pub(crate) fn is_complete(file: &FormatContext) -> bool {
    let all = streams(file);
    let Some(picture) = picture(&all) else { return false };
    all.iter().all(|one| {
        let raw = one.setup.raw();
        match one.kind {
            Kind::Picture if one.index == picture => one.fps > 0.0 && (!one.extra().is_empty()
                || !matches!(one.codec(), AVCodecID::AV_CODEC_ID_H264 | AVCodecID::AV_CODEC_ID_HEVC | AVCodecID::AV_CODEC_ID_AV1)),
            Kind::Sound => raw.codec_id != AVCodecID::AV_CODEC_ID_NONE && raw.sample_rate > 0 && raw.ch_layout.nb_channels > 0,
            _ => true,
        }
    })
}

/// What the pictures are like.
fn film(stream: &mut Stream) -> Film {
    let (raw, extra) = (stream.setup.raw(), stream.setup.extra());
    let mut film = Film { codec: setup::codec(raw.codec_id), width: raw.width.max(0) as u32, height: raw.height.max(0) as u32, ..Film::default() };
    if (9..=16).contains(&raw.bits_per_raw_sample) { film.bits = raw.bits_per_raw_sample as u8 }
    film.is_interlaced = !matches!(raw.field_order, AVFieldOrder::AV_FIELD_UNKNOWN | AVFieldOrder::AV_FIELD_PROGRESSIVE);
    let said = setup::read(&mut film, extra);
    // The setup is what the pictures were made with, and the label is what somebody wrote on it later. Only for HLG the label counts more, as the setup then
    // names what older televisions are to take it for.
    let (label, says) = (raw.color_trc as u32, said.transfer);
    let transfer = if says == 2 || says == 0 || label == 18 && says != 16 { label } else { says };
    film.light = Light::of(transfer);
    // At 24 pictures a second and fewer nothing is stored in halves of two moments.
    if raw.field_order != AVFieldOrder::AV_FIELD_UNKNOWN || stream.fps > 0.0 && stream.fps < 1.0 / 0.0405 { film.halves = false }
    if let Some(dolby) = stream.setup.side_data(AVPacketSideDataType::AV_PKT_DATA_DOVI_CONF) && dolby.len() >= 8 { film.dolby = dolby[2] }
    film.is_turned = stream.setup.side_data(AVPacketSideDataType::AV_PKT_DATA_DISPLAYMATRIX).is_some_and(|matrix| {
        // Nine numbers, of which the first two lines say how it is turned. A whole is 65536.
        let number = |place: usize| matrix.get(place * 4..place * 4 + 4).and_then(|bytes| bytes.try_into().ok()).map_or(0, i32::from_ne_bytes);
        number(1) != 0 || number(3) != 0 || number(0) < 0 || number(4) < 0
    });
    if (says, said.primaries, said.matrix) != (2, 2, 2) {
        let take = |label: u32, says: u32| if says == 2 || says == 0 { label } else { says };
        let (primaries, matrix) = (take(raw.color_primaries as u32, said.primaries), take(raw.color_space as u32, said.matrix));
        if (transfer, primaries, matrix) != (label, raw.color_primaries as u32, raw.color_space as u32) {
            stream.setup = stream.setup.changed(|raw| (raw.color_trc, raw.color_primaries, raw.color_space) = (transfer as _, primaries as _, matrix as _));
        }
    }
    film
}

/// - `zero`: when the film starts by the file's own clock, in seconds.
pub(crate) fn about(file: &FormatContext, zero: f64) -> About {
    let mut about = About { streams: streams(file), container: file.format(), ..About::default() };
    about.picture = picture(&about.streams);
    if let Some(picture) = about.picture {
        about.film = film(&mut about.streams[picture]);
        about.fps = about.streams[picture].fps;
        let (codec, width, height) = { let own = &about.streams[picture]; (own.codec(), own.setup.raw().width, own.setup.raw().height) };
        // The only other one that means anything is Dolby Vision's second layer. It has as many dots as the film, or half as many each way.
        for other in &mut about.streams {
            let raw = other.setup.raw();
            if other.kind != Kind::Picture || other.index == picture || other.flags.is_cover || codec != AVCodecID::AV_CODEC_ID_HEVC
                || raw.codec_id != codec { continue }
            if (raw.width, raw.height) == (width, height) || (raw.width * 2, raw.height * 2) == (width, height) { other.second_layer_of = Some(picture) }
        }
        if about.film.dolby == 0 && about.streams.iter().any(|one| one.second_layer_of.is_some()
            && one.setup.side_data(AVPacketSideDataType::AV_PKT_DATA_DOVI_CONF).is_some_and(|dolby| dolby.get(2) == Some(&7))) { about.film.dolby = 7 }
    }
    for one in file.chapters() {
        if one.start == NO_TIME { continue }
        about.chapters.push(Chapter { at: (one.start as f64 * number(one.time_base) - zero).max(0.0),
            title: file.said(one.metadata, "title").unwrap_or_default() });
    }
    about.chapters.sort_by(|one, other| one.at.total_cmp(&other.at));
    for stream in &about.streams {
        if stream.kind != Kind::File || stream.extra().is_empty() { continue }
        let Some(raw) = file.streams().get(stream.index) else { continue };
        let says = |name: &str| file.said(raw.metadata, name).unwrap_or_default();
        let name = says("filename");
        if is_font(&name, &says("mimetype")) { about.fonts.push(Font { name, data: stream.extra().into() }) }
    }
    about
}
