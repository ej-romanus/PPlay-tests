//! Films that come in many pieces, with a list of them: HLS and DASH. FFmpeg reads the lists and puts the pieces together. Where they come from, what is asked
//! ahead and what happens when a server hangs is up to us.

use std::ffi::c_int;
use std::sync::Arc;

use pplay_base::net::Url;
use pplay_reel::ff::{self, Reads};
use pplay_reel::{Fault, Seconds, Stop, held};

use crate::link::Inner;
use crate::store::{Reader, Store, Turn};

/// No list is longer than this.
const LONGEST: usize = 32 << 20;
/// So many pieces are fetched at once beside the one that is read.
const AT_ONCE: usize = 2;

/// Bytes that are here already.
pub(crate) struct Here { bytes: Vec<u8>, at: usize }
impl Here { pub fn new(bytes: Vec<u8>) -> Here { Here { bytes, at: 0 } } }
impl Reads for Here {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, c_int> {
        let left = self.bytes.get(self.at..).unwrap_or_default();
        let count = left.len().min(into.len());
        into[..count].copy_from_slice(&left[..count]);
        self.at += count;
        Ok(count)
    }
    fn jump(&mut self, to: u64) -> Result<(), c_int> { self.at = usize::try_from(to).unwrap_or(usize::MAX); Ok(()) }
    fn length(&mut self) -> Option<u64> { Some(self.bytes.len() as u64) }
}

/// One line of a list: what it names, which part of that, and when it ends.
#[derive(Clone, Debug, PartialEq)]
struct Piece { url: String, from: u64, to: Option<u64>, end: Seconds }

/// A piece that is fetched before anybody reads it. What nobody reads is given up.
struct Ahead { piece: Piece, store: Option<Arc<Store>> }
impl Drop for Ahead { fn drop(&mut self) { if let Some(store) = &self.store { store.close() } } }

pub(crate) struct Pieces { link: Arc<Inner>, stop: Stop, turn: Arc<Turn>, lists: Vec<(String, Vec<Piece>)>, ahead: Vec<Ahead> }

impl Pieces {
    pub fn new(link: Arc<Inner>, stop: &Stop, turn: Arc<Turn>) -> Pieces { Pieces { link, stop: stop.clone(), turn, lists: Vec::new(), ahead: Vec::new() } }

    /// Reads a list, and gives what FFmpeg gets to see of it.
    pub fn list(&mut self, url: &str, bytes: Vec<u8>) -> Vec<u8> {
        let text = String::from_utf8_lossy(&bytes);
        if let Some(best) = best_of(&text) { return best.into_bytes() }
        if let Ok(base) = Url::parse(url) {
            let pieces = pieces(&text, &base);
            match self.lists.iter_mut().find(|(known, _)| known == url) { Some((_, known)) => *known = pieces,
                None => self.lists.push((url.to_owned(), pieces)) }
        }
        bytes
    }

    fn store(&self, piece: &Piece) -> Option<Arc<Store>> {
        let url = Url::parse(&piece.url).ok().filter(|url| matches!(url.scheme(), "http" | "https"))?;
        Some(Store::piece(self.link.piece(url), piece.to, &self.stop))
    }

    /// Fetches what comes after a piece, as far ahead as the film is to load.
    fn look_ahead(&mut self, url: &str, from: u64, store: &Arc<Store>) {
        let Some((place, at)) = self.lists.iter().enumerate().find_map(|(place, (_, all))| all.iter().position(|one| one.url == url && one.from == from)
            .map(|at| (place, at))) else { return };
        let all = &self.lists[place].1;
        let until = all[at].end + self.link.seconds_ahead();
        // The next one always, however long it is.
        let next: Vec<Piece> = all[at + 1..].iter().enumerate().take_while(|(number, one)| *number == 0 || one.end <= until).take(24)
            .map(|(_, one)| one.clone()).collect();
        // What was fetched for another place of the same list isn't wanted now.
        self.ahead.retain(|one| !all.contains(&one.piece) || next.contains(&one.piece));
        let mut busy = self.ahead.iter().filter(|one| one.store.as_ref().is_some_and(|store| store.is_busy())).count();
        let mut known = vec![(all[at].end, Arc::downgrade(store))];
        for piece in next {
            let store = match self.ahead.iter().find(|one| one.piece == piece) {
                Some(one) => one.store.clone(),
                None if busy < AT_ONCE => {
                    let store = self.store(&piece);
                    if let Some(store) = &store { store.fetch(piece.from, 0) }
                    busy += 1;
                    self.ahead.push(Ahead { piece: piece.clone(), store: store.clone() });
                    store
                }
                None => break,
            };
            if let Some(store) = store { known.push((piece.end, Arc::downgrade(&store))) }
        }
        // The first list is the one with the pictures.
        if place == 0 { *held(&self.link.pieces) = known }
    }
}

impl ff::Opens for Pieces {
    fn open(&mut self, url: &str, from: u64, to: Option<u64>) -> Result<Box<dyn Reads>, c_int> {
        let ready = self.ahead.iter().position(|one| one.piece.url == url && one.piece.from == from)
            .and_then(|place| self.ahead.swap_remove(place).store.take());
        let store = match ready {
            Some(store) => store,
            None => self.store(&Piece { url: url.to_owned(), from, to, end: 0.0 }).ok_or(ff::NOT_VALID)?,
        };
        let mut reader = Reader::new(store.clone(), &self.stop, self.turn.clone());
        reader.place(from);
        if from == 0 && is_list(url) {
            let bytes = whole(&mut reader).map_err(|fault| { let is_over = fault == Fault::Stopped; self.link.fails(fault);
                if is_over { ff::STOPPED } else { ff::IO } })?;
            return Ok(Box::new(Here::new(self.list(url, bytes))));
        }
        store.fetch(from, 0);
        self.look_ahead(url, from, &store);
        Ok(Box::new(reader))
    }
}

fn is_list(url: &str) -> bool { Url::parse(url).is_ok_and(|url| { let path = url.path().to_ascii_lowercase();
    path.ends_with(".m3u8") || path.ends_with(".m3u") }) }

/// All that is left of it.
pub(crate) fn whole(reader: &mut Reader) -> Result<Vec<u8>, Fault> {
    let (mut all, mut part) = (Vec::new(), vec![0; 64 << 10]);
    loop {
        match reader.read(&mut part)? { 0 => return Ok(all), count => all.extend_from_slice(&part[..count]) }
        if all.len() > LONGEST { return Err(Fault::Unreadable("this list never ends".into())) }
    }
}

/// What is said after a tag, such as `GROUP-ID="a",URI="b"`.
fn said(line: &str, name: &str) -> Option<String> {
    let mut left = line.split_once(':')?.1;
    while !left.is_empty() {
        let (key, rest) = left.split_once('=')?;
        let (value, rest) = match rest.strip_prefix('"') {
            Some(quoted) => { let (value, rest) = quoted.split_once('"')?; (value, rest.strip_prefix(',').unwrap_or(rest)) }
            None => rest.split_once(',').unwrap_or((rest, "")),
        };
        if key.trim() == name { return Some(value.to_owned()) }
        left = rest;
    }
    None
}

/// Of a list that offers the same film in several sizes, only the best one and what belongs to it. FFmpeg would open all of them before it shows anything.
/// `None`
/// for any other list.
fn best_of(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let mut best: Option<((bool, u64, bool, u64), usize, usize)> = None;
    for (place, line) in lines.iter().enumerate() {
        if !line.starts_with("#EXT-X-STREAM-INF:") { continue }
        let Some(address) = lines[place + 1..].iter().position(|line| !line.starts_with('#')).map(|after| place + 1 + after) else { continue };
        let dots = said(line, "RESOLUTION").and_then(|size| { let (width, height) = size.split_once(['x', 'X'])?;
            Some(width.parse::<u64>().ok()? * height.parse::<u64>().ok()?) }).unwrap_or(0);
        let codecs = said(line, "CODECS").unwrap_or_default().to_ascii_lowercase();
        let has_pictures = dots > 0 || codecs.is_empty() || ["avc", "hvc", "hev", "dvh", "dva", "av01", "vp0", "mp4v"].iter().any(|one| codecs.contains(one));
        let is_hdr = said(line, "VIDEO-RANGE").is_some_and(|range| range != "SDR");
        let worth = (has_pictures, dots, is_hdr, said(line, "BANDWIDTH").and_then(|rate| rate.parse().ok()).unwrap_or(0));
        if best.is_none_or(|(known, ..)| worth > known) { best = Some((worth, place, address)) }
    }
    let (_, place, address) = best?;
    let groups: Vec<(&str, String)> = [("AUDIO", "AUDIO"), ("SUBTITLES", "SUBTITLES"), ("CLOSED-CAPTIONS", "CLOSED-CAPTIONS"), ("VIDEO", "VIDEO")].iter()
        .filter_map(|(kind, name)| Some((*kind, said(lines[place], name)?))).collect();
    let mut all = String::new();
    for (number, line) in lines.iter().enumerate() {
        let is_wanted = if line.starts_with("#EXT-X-MEDIA:") { groups.iter().any(|(kind, group)| said(line, "TYPE").as_deref() == Some(kind)
            && said(line, "GROUP-ID").as_deref() == Some(group)) }
            else if line.starts_with("#EXT-X-STREAM-INF:") || line.starts_with("#EXT-X-I-FRAME-STREAM-INF:") { number == place } else {
                line.starts_with('#') || number == address };
        if is_wanted { all.push_str(line); all.push('\n') }
    }
    Some(all)
}

/// The pieces that a list names, in order.
fn pieces(text: &str, base: &Url) -> Vec<Piece> {
    let (mut all, mut end, mut length, mut part, mut after) = (Vec::new(), 0.0, 0.0, None::<(u64, u64)>, 0);
    for line in text.lines().map(str::trim) {
        if let Some(what) = line.strip_prefix("#EXTINF:") { length = what.split(',').next().and_then(|seconds| seconds.trim().parse().ok()).unwrap_or(0.0) }
        else if let Some(what) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            let (size, from) = what.split_once('@').map_or((what, None), |(size, from)| (size, from.trim().parse().ok()));
            part = size.trim().parse().ok().map(|size| (from.unwrap_or(after), size));
        } else if !line.is_empty() && !line.starts_with('#') {
            end += length;
            let (from, to) = match part.take() { Some((from, size)) => { after = from.saturating_add(size); (from, Some(after)) } None => (0, None) };
            if let Ok(url) = base.join(line) { all.push(Piece { url: url.to_string(), from, to, end }) }
            length = 0.0;
        }
    }
    all
}

#[test]
fn of_many_sizes_only_the_best_is_opened() {
    let text = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"low\",NAME=\"English, low\",URI=\"low.m3u8\"\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"high\",NAME=\"English\",URI=\"high.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=9000000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"high\"\nbest.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=1000,CODECS=\"mp4a.40.2\",AUDIO=\"low\"\n\
        sound.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,AUDIO=\"low\"\nless.m3u8\n";
    let best = best_of(text).unwrap();
    assert_eq!(best, "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"high\",NAME=\"English\",URI=\"high.m3u8\"\n\
        #EXT-X-STREAM-INF:BANDWIDTH=9000000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"high\"\nbest.m3u8\n");
    let base = Url::parse("https://one.example/a/list.m3u8?key=1").unwrap();
    assert!(best_of("#EXTM3U\n#EXTINF:4,\na.ts\n").is_none());
    let found = pieces("#EXTM3U\n#EXTINF:4,\na.ts\n#EXTINF:2.5,x\n#EXT-X-BYTERANGE:100@50\n/b.ts\n#EXTINF:1,\n#EXT-X-BYTERANGE:10\n/b.ts\n", &base);
    let piece = |url: &str, from, to, end| Piece { url: url.into(), from, to, end };
    assert_eq!(found, [piece("https://one.example/a/a.ts", 0, None, 4.0), piece("https://one.example/b.ts", 50, Some(150), 6.5),
        piece("https://one.example/b.ts", 150, Some(160), 7.5)]);
}
