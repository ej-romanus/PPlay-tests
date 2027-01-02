//! Where in its file each part of a film starts, kept from the last time. Whoever goes on with a film then gets the picture one answer of the server sooner:
//! the part is asked for along with the start and the index, not after them. It is only a hint. What is fetched is still found by the index, and a wrong hint
//! is a request for nothing.

use std::path::PathBuf;
use std::time::SystemTime;

use pplay_reel::Seconds;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot { pub start: Seconds, pub from: u64, pub to: u64 }

const MARK: &[u8; 8] = b"PPlaces1";

pub(crate) fn write(spots: &[Spot]) -> Vec<u8> {
    let mut all = MARK.to_vec();
    for spot in spots {
        all.extend_from_slice(&spot.start.to_le_bytes());
        all.extend_from_slice(&spot.from.to_le_bytes());
        all.extend_from_slice(&spot.to.to_le_bytes());
    }
    all
}

/// The part that a time is in: where it begins, and how large it is.
pub(crate) fn find(kept: &[u8], time: Seconds) -> Option<(u64, u64)> {
    let spots = kept.strip_prefix(MARK)?;
    if spots.is_empty() || !spots.len().is_multiple_of(24) { return None }
    let number = |at: usize| spots.get(at..at + 8).and_then(|bytes| bytes.try_into().ok()).map(u64::from_le_bytes);
    let spot = |place: usize| Some(Spot { start: f64::from_bits(number(place * 24)?), from: number(place * 24 + 8)?, to: number(place * 24 + 16)? });
    let mut place = 0;
    while let Some(next) = spot(place + 1) && next.start <= time { place += 1 }
    let found = spot(place)?;
    (found.to > found.from).then(|| (found.from, found.to - found.from))
}

/// What of a film's file was read before its first picture the last time: its start and its index. It counts only for a file that is exactly as long.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Start { pub length: u64, pub parts: Vec<(u64, Vec<u8>)> }

const START_MARK: &[u8; 8] = b"PPstart2";
const LARGEST_START: usize = 4 << 20;

impl Start {
    /// Nothing for one that is too large to keep.
    pub fn write(&self) -> Option<Vec<u8>> {
        let size: usize = self.parts.iter().map(|(_, bytes)| bytes.len()).sum();
        if self.length == 0 || size == 0 || size > LARGEST_START { return None }
        let mut all = START_MARK.to_vec();
        for number in [self.length, self.parts.len() as u64] { all.extend_from_slice(&number.to_le_bytes()) }
        for (at, bytes) in &self.parts {
            for number in [*at, bytes.len() as u64] { all.extend_from_slice(&number.to_le_bytes()) }
            all.extend_from_slice(bytes);
        }
        Some(all)
    }
    pub fn read(kept: &[u8]) -> Option<Start> {
        fn number(left: &mut &[u8]) -> Option<u64> {
            let (number, rest) = left.split_first_chunk::<8>()?;
            *left = rest;
            Some(u64::from_le_bytes(*number))
        }
        let mut left = kept.strip_prefix(START_MARK)?;
        let (length, count) = (number(&mut left)?, number(&mut left)?);
        let mut parts = Vec::new();
        for _ in 0..count {
            let (at, size) = (number(&mut left)?, number(&mut left)?);
            let (bytes, rest) = left.split_at_checked(usize::try_from(size).ok()?)?;
            if at.checked_add(size)? > length { return None }
            parts.push((at, bytes.to_vec()));
            left = rest;
        }
        (left.is_empty() && length > 0 && !parts.is_empty()).then_some(Start { length, parts })
    }
}

/// What a film is kept under. The link of an add-on changes from day to day, but often ends with the name of the file.
pub(crate) fn name(link: &str) -> &str {
    let path = &link[..link.find(['?', '#']).unwrap_or(link.len())];
    let Some(last) = path.rfind('/') else { return link };
    // Our own torrents, at another address each time
    if link.starts_with("http://127.0.0.1:") { return path[..last].rfind('/').map_or(link, |before| &path[before + 1..]) }
    let file = &path[last + 1..];
    if file.len() >= 16 && file.contains('.') { file } else { link }
}

/// Where that is kept for a link. Without a word of the link in it.
#[derive(Clone)]
pub(crate) struct Keeper(PathBuf);

impl Keeper {
    pub fn new(link: &str) -> Keeper {
        let hash = ring::digest::digest(&ring::digest::SHA256, name(link).as_bytes());
        Keeper(folder().join(hash.as_ref()[..16].iter().map(|byte| format!("{byte:02x}")).collect::<String>()))
    }
    fn places(&self) -> PathBuf { self.0.with_extension("places") }
    fn start(&self) -> PathBuf { self.0.with_extension("start") }
    pub fn find(&self, time: Seconds) -> Option<(u64, u64)> { find(&std::fs::read(self.places()).ok()?, time) }
    pub fn recall(&self) -> Option<Start> { Start::read(&std::fs::read(self.start()).ok()?) }
    pub fn forget_start(&self) { let _ = std::fs::remove_file(self.start()); }
    #[cfg(test)]
    pub fn forget(&self) { self.forget_start(); let _ = std::fs::remove_file(self.places()); }
    /// In the background, as nobody waits for it. The date says when it was last of use.
    pub fn keep(&self, spots: Vec<Spot>, start: Option<Start>) {
        let keeper = self.clone();
        let _ = std::thread::Builder::new().name("film places".into()).spawn(move || {
            let _ = std::fs::create_dir_all(folder());
            if let Some(start) = start.and_then(|start| start.write()) { let _ = pplay_base::places::write_lightly(&keeper.start(), &start); }
            let _ = pplay_base::places::write_lightly(&keeper.places(), &write(&spots));
            tidy();
        });
    }
}

fn folder() -> PathBuf { pplay_base::places::cache().join("Places") }

/// For the last hundred films, usually well below a hundred kilobytes each
fn tidy() {
    let Ok(files) = std::fs::read_dir(folder()) else { return };
    let mut all: Vec<(SystemTime, PathBuf)> =
        files.flatten().map(|file| (file.metadata().and_then(|about| about.modified()).unwrap_or(SystemTime::UNIX_EPOCH), file.path())).collect();
    if all.len() <= 200 { return }
    all.sort_unstable();
    for (_, old) in &all[..all.len() - 160] { let _ = std::fs::remove_file(old); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places() {
        let film = [(0.0, 1000, 60000), (10.0, 51000, 95000), (19.5, 90000, 410000), (140.0, 400000, 710000),
            (150.0, 700000, 900000)].map(|(start, from, to)| Spot { start, from, to });
        let kept = write(&film);
        // The piece that a place is in. It reaches into the next one, up to the picture that one starts with.
        assert_eq!(find(&kept, 12.0), Some((51000, 44000)));
        assert_eq!(find(&kept, 19.5), Some((90000, 320000)));
        assert_eq!(find(&kept, 5000.0), Some((700000, 200000)));
        // Whatever is on the disk, it is only ever a hint.
        for nothing in [&b""[..], &kept[..kept.len() - 1], b"something else that is long enough to be read", &write(&[]),
            &write(&[Spot { start: 0.0, from: 500, to: 400 }])] { assert_eq!(find(nothing, 12.0), None) }
    }

    #[test]
    fn a_link_changes_and_the_name_of_the_file_does_not() {
        assert_eq!(name("https://one.example/resolve/key1/The.Film.2020.2160p.mkv?a=1"), name("https://two.example/dl/x/The.Film.2020.2160p.mkv"));
        assert_ne!(name("https://one.example/play/1"), name("https://two.example/play/1"));
        assert_ne!(name("https://one.example/a/film.mkv"), name("https://two.example/b/film.mkv")); // could be any
        assert_eq!(name("http://127.0.0.1:4000/token1/0123456789012345678901234567890123456789/3"),
            name("http://127.0.0.1:5000/token2/0123456789012345678901234567890123456789/3"));
    }

    #[test]
    fn the_start_of_a_film_and_its_index() {
        let mut start = Start { length: 5_000_000_000, parts: vec![(0, b"head\0with zeros".to_vec()), (4_999_000_000, vec![b'c'; 70000]),
            (300_000, b"tracks".to_vec())] };
        let whole = start.write().unwrap();
        assert_eq!(Start::read(&whole), Some(start.clone()));
        // Cut off anywhere, or with a length that isn't true, it is nothing.
        let mut count = 0;
        while count < whole.len() { assert_eq!(Start::read(&whole[..count]), None); count += if count < 200 { 1 } else { 997 } }
        let mut wrong = whole.clone();
        wrong[32..40].fill(0xFF);
        assert_eq!(Start::read(&wrong), None);
        assert_eq!(Start::read(&[&whole[..], b"x"].concat()), None);
        assert_eq!(Start::read(&write(&[])), None);
        start.parts[0].1 = vec![b'h'; LARGEST_START + 1];
        assert_eq!(start.write(), None);
        assert_eq!(Start::default().write(), None);
    }
}
