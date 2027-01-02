//! What a film's subtitles said so far, also of those that nobody chose: then a choice shows at once.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pplay_reel::ff::{Packet, ffi::AVCodecID};

use crate::page::{mixed, print_of};

/// A film of today can bring forty of them, and those that are pictures take some megabytes each.
const MOST: usize = 48 << 20;

pub(crate) struct Kept { /// Milliseconds. A length below 0 isn't known.
    pub start: i64, pub length: i64, pub packet: Packet }
#[derive(Default)]
struct Lines { all: Vec<Arc<Kept>>, known: HashSet<u64>, size: usize, is_pictures: bool, codec: u32 }
#[derive(Default)]
pub(crate) struct Store { streams: HashMap<usize, Lines>, size: usize }

impl Store {
    pub fn set(&mut self, streams: impl Iterator<Item = (usize, bool, u32)>) {
        *self = Store { streams: streams.map(|(stream, is_pictures, codec)| (stream, Lines { is_pictures, codec, ..Lines::default() })).collect(), size: 0 };
    }
    /// `None` if it is no stream with words, or if this was there already, as after a jump back.
    pub fn add(&mut self, stream: usize, start: i64, length: i64, packet: &Packet) -> Option<Arc<Kept>> {
        let bytes = packet.bytes();
        let lines = self.streams.get_mut(&stream)?;
        if bytes.is_empty() || !lines.known.insert(print_of(mixed(start as u64, 0), bytes)) { return None }
        let kept = Arc::new(Kept { start, length, packet: packet.clone() });
        lines.all.insert(lines.all.partition_point(|one| one.start <= start), kept.clone());
        lines.size += bytes.len();
        self.size += bytes.len();
        while self.size > MOST && self.drop_farthest(start) {}
        Some(kept)
    }
    /// Words are small. Of the pictures those go first that are farthest from here.
    fn drop_farthest(&mut self, now: i64) -> bool {
        let far = |lines: &Lines| lines.all.first().into_iter().chain(lines.all.last()).map(|one| one.start.abs_diff(now)).max().unwrap_or(0);
        let Some(lines) = self.streams.values_mut().filter(|lines| lines.all.len() > 1)
            .max_by_key(|lines| (lines.is_pictures, far(lines))) else { return false };
        let is_first = lines.all.first().zip(lines.all.last()).is_some_and(|(first, last)| first.start.abs_diff(now) >= last.start.abs_diff(now));
        let Some(gone) = (if is_first { Some(lines.all.remove(0)) } else { lines.all.pop() }) else { return false };
        lines.known.remove(&print_of(mixed(gone.start as u64, 0), gone.packet.bytes()));
        lines.size -= gone.packet.bytes().len();
        self.size -= gone.packet.bytes().len();
        true
    }
    pub fn of(&self, stream: usize) -> Vec<Arc<Kept>> { self.streams.get(&stream).map_or(Vec::new(), |lines| lines.all.clone()) }
    pub fn starts(&self, stream: usize) -> Vec<f64> {
        let Some(lines) = self.streams.get(&stream) else { return Vec::new() };
        // Picture subtitles say with a packet of their own that the last line is over. It places no pictures.
        let is_over = |bytes: &[u8]| lines.codec == AVCodecID::AV_CODEC_ID_HDMV_PGS_SUBTITLE && bytes.len() > 13 && bytes[0] == 0x16 && bytes[13] == 0;
        lines.all.iter().filter(|one| !is_over(one.packet.bytes())).map(|one| one.start as f64 / 1000.0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_is_near_and_each_once() {
        let mut store = Store::default();
        store.set([(2, false, AVCodecID::AV_CODEC_ID_SUBRIP), (3, true, AVCodecID::AV_CODEC_ID_HDMV_PGS_SUBTITLE)].into_iter());
        assert!(store.add(1, 0, 0, &Packet::from_bytes(b"x")).is_none());
        for start in [2000, 1000, 2000] { store.add(2, start, 900, &Packet::from_bytes(b"Hello")); }
        assert_eq!(store.starts(2), [1.0, 2.0]);
        for at in 0..60i64 { let mut picture = vec![at as u8; 1 << 20]; (picture[0], picture[13]) = (0x16, (at % 2) as u8);
            store.add(3, at * 1000, -1, &Packet::from_bytes(&picture)); }
        assert!(store.size <= MOST && store.of(2).len() == 2);
        assert_eq!(store.of(3).first().unwrap().start, 13_000);
        assert!(store.starts(3).iter().all(|start| *start as i64 % 2 == 1));
    }
}
