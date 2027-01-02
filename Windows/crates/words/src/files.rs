//! Subtitle files, whole and of any kind that somebody has found on the net or on a disk.

use std::ffi::c_int;
use std::sync::Arc;

use pplay_reel::ff::{CodecId, Dictionary, FormatContext, Packet, Parameters, Reads, ffi, ffi::AVCodecID, number};

use crate::letters::{as_srt, as_utf8, place_of, read_aloud};
use crate::look::{Look, Said, Style, What};
use crate::mp4::{is_ttml, read_ttml};

pub(crate) struct Line { pub start: i64, pub length: i64, pub packet: Packet, pub key: u8 }
/// What is in a file, before it gets a decoder. It stays, because the viewer may want to see it in another way.
pub(crate) struct File { pub codec: CodecId, pub setup: Option<Parameters>, pub lines: Vec<Line> }

pub(crate) struct Source { pub bytes: Arc<[u8]>, pub at: usize }
impl Reads for Source {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, c_int> {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let size = rest.len().min(into.len());
        into[..size].copy_from_slice(&rest[..size]);
        self.at += size;
        Ok(size)
    }
    fn jump(&mut self, to: u64) -> Result<(), c_int> { self.at = usize::try_from(to).unwrap_or(usize::MAX); Ok(()) }
    fn length(&mut self) -> Option<u64> { Some(self.bytes.len() as u64) }
}

fn plain(lines: Vec<crate::mp4::Line>) -> File {
    File { codec: AVCodecID::AV_CODEC_ID_SUBRIP, setup: None, lines: lines.into_iter()
        .map(|line| Line { start: line.start, length: line.length, packet: Packet::from_bytes(&line.text), key: 2 }).collect() }
}

/// - `name`: tells FFmpeg what it could be, if the bytes don't.
/// - `about`: what came along with a VobSub: its size and its colours.
pub(crate) fn read(bytes: &[u8], name: &str, about: Option<&[u8]>) -> Option<File> {
    let found = read_once(bytes, name, about);
    if bytes.len() < 4 || bytes.len() > 1 << 24 || found.as_ref().is_some_and(|file| !file.lines.is_empty()) { return found }
    // Some files that nobody can read open as another kind, without any lines.
    let text = as_utf8(bytes, bytes);
    let Some(made) = as_srt(text.as_deref().unwrap_or(bytes)) else { return found };
    read_once(&made, "a.srt", None).or(found)
}
fn read_once(bytes: &[u8], name: &str, about: Option<&[u8]>) -> Option<File> {
    if bytes.len() < 4 { return None }
    if bytes.starts_with(b"PG") { return Some(disc_file(bytes)) }
    // A VobSub, a Matroska and an MP4 have no letters to be read anew.
    let is_film = bytes.starts_with(&[0, 0, 1, 0xBA]) || bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) || bytes.get(4..8) == Some(b"ftyp");
    let text = if is_film { None } else { as_utf8(bytes, bytes) };
    let bytes = text.as_deref().unwrap_or(bytes);
    let sorted = in_usual_order(bytes);
    let bytes = sorted.as_deref().unwrap_or(bytes);
    if is_ttml(bytes) { return Some(plain(read_ttml(bytes))) }
    let source = Source { bytes: bytes.into(), at: 0 };
    // Only the last part: an address has the viewer's keys in it, and FFmpeg needs no more than how it ends.
    let mut file = FormatContext::open(name, Some(Box::new(source)), None, Box::new(|| false), None, Dictionary::new(), |_| {}).ok()?;
    let stream = file.streams().iter()
        .position(|stream| unsafe { stream.codecpar.as_ref() }.is_some_and(|p| p.codec_type == ffi::AVMediaType::AVMEDIA_TYPE_SUBTITLE));
    // A VobSub only says what it has once its first packet is there.
    let mut read = File { codec: AVCodecID::AV_CODEC_ID_NONE, setup: None, lines: Vec::new() };
    let mut known = stream;
    let mut packet = Packet::new();
    loop {
        if known.is_some() && read.setup.is_none() && let Some(stream) = known.and_then(|at| file.streams().get(at).copied()) {
            // SAFETY: the file is open, and with it its streams.
            let setup = unsafe { Parameters::copied(stream.codecpar) };
            read.codec = setup.raw().codec_id;
            read.setup = Some(match about { Some(about) if read.codec == AVCodecID::AV_CODEC_ID_DVD_SUBTITLE => setup.with_extra(about), _ => setup });
        }
        if file.next(&mut packet).is_err() { break }
        let index = packet.raw().stream_index.max(0) as usize;
        if known.is_none() { known = file.streams().get(index)
            .filter(|stream| unsafe { stream.codecpar.as_ref() }.is_some_and(|p| p.codec_type == ffi::AVMediaType::AVMEDIA_TYPE_SUBTITLE)).map(|_| index) }
        if known != Some(index) { continue }
        let Some(stream) = file.streams().get(index).copied() else { continue };
        let step = number(stream.time_base) * 1000.0;
        let Some(pts) = packet.pts() else { continue };
        let length = if packet.raw().duration > 0 { (packet.raw().duration as f64 * step).round() as i64 } else { -1 };
        let key = packet.side_data(ffi::AVPacketSideDataType::AV_PKT_DATA_WEBVTT_SETTINGS).map_or(2, place_of);
        read.lines.push(Line { start: (pts as f64 * step).round() as i64, length, packet: packet.take(), key });
    }
    if read.setup.is_none() { known.and_then(|at| file.streams().get(at).copied())
        .map(|stream| { let setup = unsafe { Parameters::copied(stream.codecpar) }; read.codec = setup.raw().codec_id; read.setup = Some(setup) })? }
    Some(read)
}

/// A styled file says itself which parts its lines have, and in which order. Neither FFmpeg nor libass look at that once the lines are packets, so lines that
/// have others get the usual ones. Nothing if that isn't needed.
fn in_usual_order(text: &[u8]) -> Option<Vec<u8>> {
    const USUAL: [&str; 10] = ["layer", "start", "end", "style", "name", "marginl", "marginr", "marginv", "effect", "text"];
    let after = |line: &[u8], name: &[u8]| line.get(..name.len()).is_some_and(|start| start.eq_ignore_ascii_case(name)).then_some(name.len());
    let (mut is_inside, mut order, mut made) = (false, None::<Vec<Option<usize>>>, None::<Vec<u8>>);
    let (mut columns, mut at) = (0, 0);
    for line in text.split_inclusive(|byte| *byte == b'\n') {
        let (bare, start) = (line.trim_ascii(), at);
        at += line.len();
        if bare.starts_with(b"[") { is_inside = bare.eq_ignore_ascii_case(b"[events]") }
        if is_inside && let Some(size) = after(bare, b"Format:") {
            let names: Vec<String> = bare[size..].split(|byte| *byte == b',').map(|name| String::from_utf8_lossy(name.trim_ascii()).to_ascii_lowercase())
                .collect();
            let place = |name: &str| names.iter().position(|one| one == name || (name == "layer" && one == "marked") || (name == "name" && one == "actor"));
            let places = USUAL.map(place);
            columns = names.len();
            // Without these there is nothing to show, and words with commas can only be the last.
            let can = places[1].is_some() && places[2].is_some() && places[9] == Some(columns - 1);
            order = (can && places.iter().enumerate().any(|(at, place)| *place != Some(at))).then(|| places.to_vec());
            if order.is_some() {
                let made = made.get_or_insert_with(|| text[..start].to_vec());
                made.extend_from_slice(b"Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");
                continue
            }
        }
        if is_inside && let Some(order) = &order && let Some(size) = after(bare, b"Dialogue:") {
            let parts: Vec<&[u8]> = bare[size..].splitn(columns, |byte| *byte == b',').collect();
            let (true, Some(made)) = (parts.len() == columns, &mut made) else { continue };
            made.extend_from_slice(b"Dialogue: ");
            for (at, place) in order.iter().enumerate() {
                if at > 0 { made.push(b',') }
                let usual: &[u8] = match at { 0 | 5..=7 => b"0", 3 => b"Default", _ => b"" };
                made.extend_from_slice(place.map_or(usual, |place| if at == 9 { parts[place] } else { parts[place].trim_ascii() }));
            }
            made.push(b'\n');
            continue
        }
        if let Some(made) = &mut made { made.extend_from_slice(line) }
    }
    made
}

/// A Blu-ray subtitle file: parts of pictures, each after "PG", two times in ticks of 90 kHz, its kind and its size. Our FFmpeg has the decoder for it, and not
/// always the reader.
fn disc_file(bytes: &[u8]) -> File {
    let (mut lines, mut at, mut whole, mut start) = (Vec::new(), 0, None::<Vec<u8>>, 0);
    while let Some([b'P', b'G', a, b, c, d, _, _, _, _, kind, high, low, ..]) = bytes.get(at..) {
        let part = 3 + u16::from_be_bytes([*high, *low]) as usize;
        let Some(inside) = bytes.get(at + 10..at + 10 + part) else { break };
        // The later parts can have earlier times than the first.
        if *kind == 0x16 { whole = Some(Vec::new()); start = u32::from_be_bytes([*a, *b, *c, *d]) as i64 / 90 }
        if let Some(whole) = &mut whole { whole.extend_from_slice(inside) }
        if *kind == 0x80 && let Some(whole) = whole.take() { lines.push(Line { start, length: -1, packet: Packet::from_bytes(&whole), key: 2 }) }
        at += 10 + part;
    }
    File { codec: AVCodecID::AV_CODEC_ID_HDMV_PGS_SUBTITLE, setup: None, lines }
}

/// What is said in a file, in its own times and in order. For fitting it to a film, and for showing it without one. Empty for pictures.
/// - `is_quiet`: without sounds and names.
pub fn read_lines(bytes: &[u8], name: &str, is_quiet: bool) -> Vec<Said> {
    let Some(file) = read(bytes, name, None) else { return Vec::new() };
    let Some(library) = crate::ass::Library::new() else { return Vec::new() };
    let look = Look::of(&Style::default(), crate::Place::First, &crate::Choice::of(What::Stream(0)), false);
    let plain = crate::track::Plain { is_plain: is_quiet, is_quiet };
    if crate::decode::is_pictures(file.codec) { return Vec::new() }
    let Some(mut track) = crate::track::Track::open(file.codec, 0, file.setup.as_ref(), plain, &look, &library) else { return Vec::new() };
    for line in &file.lines { track.add(line.packet.bytes(), line.start, line.length, line.key); }
    let mut all: Vec<Said> = track.lines().iter().map(|line| Said { from: line.start as f64 / 1000.0, to: line.end as f64 / 1000.0,
        text: read_aloud(&line.text) }).filter(|line| !line.text.is_empty()).collect();
    all.sort_by(|a, b| a.from.total_cmp(&b.from));
    all
}
