//! What the setup of a decoder says about the pictures, before any of them is decoded. The file's own label is often missing and sometimes wrong.

use pplay_reel::ff::{CodecId, ffi::AVCodecID};

use crate::policy::{Codec, Film};

/// The numbers of ITU-T H.273, where 2 says nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Colours { pub primaries: u32, pub transfer: u32, pub matrix: u32, pub is_full: bool }
impl Default for Colours { fn default() -> Colours { Colours { primaries: 2, transfer: 2, matrix: 2, is_full: false } } }

/// One bit after the other. Beyond the end there are only zeros, and it isn't good any more.
struct Bits<'a> { bytes: &'a [u8], at: usize, is_good: bool }
impl Bits<'_> {
    fn take(&mut self, count: usize) -> u64 { let mut value = 0; for _ in 0..count { value = value << 1 | self.bit() as u64 } value }
    fn bit(&mut self) -> bool {
        let Some(byte) = self.bytes.get(self.at / 8) else { self.is_good = false; return false };
        let bit = byte >> (7 - self.at % 8) & 1;
        self.at += 1;
        bit != 0
    }
    /// A number that is as long as it needs to be.
    fn number(&mut self) -> u32 {
        let mut zeros = 0;
        while self.is_good && zeros < 31 && !self.bit() { zeros += 1 }
        ((1u64 << zeros | self.take(zeros)) - 1) as u32
    }
    fn signed(&mut self) -> i32 { let value = self.number(); if value & 1 != 0 { value.div_ceil(2) as i32 } else { -((value / 2) as i32) } }
    /// The first part of what H.264 and HEVC say beside the pictures themselves.
    fn colours(&mut self) -> Colours {
        let mut said = Colours::default();
        if !self.bit() { return said }
        if self.bit() && self.take(8) == 255 { self.take(32); }
        if self.bit() { self.bit(); }
        if self.bit() {
            self.take(3);
            said.is_full = self.bit();
            if self.bit() { (said.primaries, said.transfer, said.matrix) = (self.take(8) as u32, self.take(8) as u32, self.take(8) as u32) }
        }
        if self.is_good { said } else { Colours::default() }
    }
}

/// Without the bytes that keep it from looking like the start of something else.
fn bare(set: &[u8]) -> Vec<u8> {
    let mut all = Vec::with_capacity(set.len().min(4096));
    for (place, byte) in set.iter().enumerate().take(4096) { if *byte != 3 || place < 2 || set[place - 1] != 0 || set[place - 2] != 0 { all.push(*byte) } }
    all
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Set { pub halves: bool, pub bits: Option<u8>, pub colours: Colours }

/// Whether H.264 allows pictures in two halves of their own, which is how old television is stored. Whole ones can be stored that way too, but only this gives
/// away a film whose file says nothing. `set` is the set of parameters for all pictures.
pub(crate) fn h264(set: &[u8]) -> Set {
    let raw = bare(set);
    let mut said = Set::default();
    if raw.len() < 5 || raw[0] & 31 != 7 { return said }
    let mut bits = Bits { bytes: &raw, at: 32, is_good: true };
    bits.number();
    if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&raw[1]) {
        let chroma = bits.number();
        if chroma == 3 { bits.bit(); }
        let more = bits.number();
        if bits.is_good && more < 7 { said.bits = Some(8 + more as u8) }
        bits.number();
        bits.bit();
        if bits.bit() {
            for list in 0..if chroma == 3 { 12 } else { 8 } {
                if !bits.is_good { break }
                if !bits.bit() { continue }
                let (mut last, mut next) = (8, 8);
                for _ in 0..if list < 6 { 16 } else { 64 } {
                    if next != 0 && bits.is_good { next = (last + bits.signed() + 256) & 255 }
                    if next != 0 { last = next }
                }
            }
        }
    }
    bits.number();
    match bits.number() {
        0 => { bits.number(); }
        1 => {
            bits.bit();
            bits.number();
            bits.number();
            for _ in 0..bits.number().min(256) { bits.number(); }
        }
        _ => {}
    }
    bits.number();
    bits.bit();
    bits.number();
    bits.number();
    let is_whole = bits.bit();
    said.halves = !is_whole && bits.is_good;
    if !is_whole { bits.bit(); }
    bits.bit();
    if bits.bit() { for _ in 0..4 { bits.number(); } }
    said.colours = bits.colours();
    said
}

/// The same of HEVC's.
pub(crate) fn hevc(set: &[u8]) -> Set {
    let raw = bare(set);
    let mut said = Set::default();
    if raw.len() < 15 || raw[0] >> 1 & 63 != 33 { return said }
    let mut bits = Bits { bytes: &raw, at: 16, is_good: true };
    bits.take(4);
    let layers = bits.take(3) as usize;
    bits.bit();
    bits.take(96);
    let there: Vec<(bool, bool)> = (0..layers).map(|_| (bits.bit(), bits.bit())).collect();
    if layers > 0 { bits.take(2 * (8 - layers)); }
    for (profile, level) in there { bits.take(if profile { 88 } else { 0 } + if level { 8 } else { 0 }); }
    bits.number();
    if bits.number() == 3 { bits.bit(); }
    bits.number();
    bits.number();
    if bits.bit() { for _ in 0..4 { bits.number(); } }
    let more = bits.number();
    if bits.is_good && more < 9 { said.bits = Some(8 + more as u8) }
    bits.number();
    let order = bits.number() as usize + 4;
    for _ in if bits.bit() { 0 } else { layers }..=layers { for _ in 0..3 { bits.number(); } }
    for _ in 0..6 { bits.number(); }
    if bits.bit() && bits.bit() {
        for size in 0..4 {
            for _ in 0..if size == 3 { 2 } else { 6 } {
                if !bits.bit() { bits.number(); continue }
                if size > 1 { bits.signed(); }
                for _ in 0..64.min(1 << (4 + (size << 1))) { bits.signed(); }
            }
        }
    }
    bits.take(2);
    if bits.bit() { bits.take(8); bits.number(); bits.number(); bits.bit(); }
    let (sets, mut before) = (bits.number(), 0);
    for place in 0..sets.min(64) {
        if !bits.is_good { return said }
        if place > 0 && bits.bit() {
            bits.bit();
            bits.number();
            before = (0..=before).filter(|_| bits.bit() || bits.bit()).count();
        } else {
            before = (bits.number().min(16) + bits.number().min(16)) as usize;
            for _ in 0..before { bits.number(); bits.bit(); }
        }
    }
    if bits.bit() { for _ in 0..bits.number().min(32) { bits.take(order.min(32) + 1); } }
    bits.take(2);
    said.colours = bits.colours();
    said
}

/// What an AV1 film says about its own colours, in the header that its decoder gets: four bytes and then the header. Everything stays unknown where it doesn't
/// say.
pub(crate) fn av1(setup: &[u8]) -> Colours {
    let none = Colours::default();
    let mut left = setup.get(4..).unwrap_or_default();
    while let Some((&head, rest)) = left.split_first() {
        left = if head & 4 != 0 { rest.get(1..).unwrap_or_default() } else { rest };
        let mut size = left.len() as u64;
        if head & 2 != 0 {
            size = 0;
            for place in 0..8 {
                let Some((&byte, rest)) = left.split_first() else { break };
                left = rest;
                size |= ((byte & 127) as u64) << (7 * place);
                if byte & 128 == 0 { break }
            }
        }
        if size > left.len() as u64 { return none }
        if head >> 3 & 15 != 1 { left = &left[size as usize..]; continue }
        let mut bits = Bits { bytes: &left[..size as usize], at: 0, is_good: true };
        let profile = bits.take(3);
        bits.bit();
        if bits.bit() { return none } // a single picture
        let mut delay = 0; // bits of a delay, if there are any
        if bits.bit() {
            bits.take(64);
            if bits.bit() {
                let mut zeros = 0;
                while bits.is_good && !bits.bit() { zeros += 1 }
                if zeros < 32 { bits.take(zeros); }
            }
            if bits.bit() { delay = bits.take(5) as usize + 1; bits.take(42); }
        }
        let waits = bits.bit();
        for _ in 0..=bits.take(5) {
            bits.take(12);
            if bits.take(5) > 7 { bits.bit(); }
            if delay > 0 && bits.bit() { bits.take(delay * 2 + 1); }
            if waits && bits.bit() { bits.take(4); }
        }
        let (wide, high) = (bits.take(4) + 1, bits.take(4) + 1);
        bits.take((wide + high) as usize);
        if bits.bit() { bits.take(7); }
        bits.take(7);
        let is_ordered = bits.bit();
        if is_ordered { bits.take(2); }
        let is_screen = bits.bit() || bits.bit();
        if is_screen && !bits.bit() { bits.bit(); }
        if is_ordered { bits.take(3); }
        bits.take(3);
        if bits.bit() && profile == 2 { bits.bit(); }
        let is_grey = profile != 1 && bits.bit();
        let mut said = none;
        if bits.bit() { (said.primaries, said.transfer, said.matrix) = (bits.take(8) as u32, bits.take(8) as u32, bits.take(8) as u32) }
        said.is_full = if is_grey || said.primaries != 1 || said.transfer != 13 || said.matrix != 0 { bits.bit() } else { true };
        return if bits.is_good { said } else { none };
    }
    none
}

/// The first set for all pictures in a decoder's setup, as MP4 and MKV store it, or as broadcasts do.
fn first_set(codec: Codec, setup: &[u8]) -> Option<&[u8]> {
    let is_set = |set: &[u8]| set.first().is_some_and(|first| if codec == Codec::Hevc { first >> 1 & 63 == 33 } else { first & 31 == 7 });
    if setup.starts_with(&[0, 0, 1]) || setup.starts_with(&[0, 0, 0, 1]) {
        let starts: Vec<usize> = (0..setup.len().saturating_sub(3)).filter(|at| setup[*at..].starts_with(&[0, 0, 1])).map(|at| at + 3).collect();
        return starts.iter().enumerate().map(|(place, start)| &setup[*start..starts.get(place + 1).map_or(setup.len(), |next| next - 3)])
            .find(|set| is_set(set));
    }
    if codec == Codec::H264 {
        let size = (*setup.get(6)? as usize) << 8 | *setup.get(7)? as usize;
        return if setup[5] & 31 != 0 { setup.get(8..8 + size) } else { None };
    }
    let mut at = 23;
    for _ in 0..*setup.get(22)? {
        let count = (*setup.get(at + 1)? as usize) << 8 | *setup.get(at + 2)? as usize;
        at += 3;
        for _ in 0..count {
            let size = (*setup.get(at)? as usize) << 8 | *setup.get(at + 1)? as usize;
            let set = setup.get(at + 2..at + 2 + size)?;
            if is_set(set) { return Some(set) }
            at += 2 + size;
        }
    }
    None
}

pub(crate) fn codec(id: CodecId) -> Codec {
    match id { AVCodecID::AV_CODEC_ID_H264 => Codec::H264, AVCodecID::AV_CODEC_ID_HEVC => Codec::Hevc, AVCodecID::AV_CODEC_ID_AV1 => Codec::Av1,
        _ => Codec::Other }
}

/// The decoder's setup, as both MP4 and MKV store it. Gives what it says about the colours.
pub(crate) fn read(film: &mut Film, setup: &[u8]) -> Colours {
    let set = if matches!(film.codec, Codec::H264 | Codec::Hevc) { first_set(film.codec, setup) } else { None };
    match film.codec {
        Codec::H264 => {
            let said = set.map(h264).unwrap_or_default();
            let profile = if setup.first() == Some(&1) { setup.get(1) } else { set.and_then(|set| set.get(1)) }.copied().unwrap_or(0);
            if setup.len() < 4 { return Colours::default() }
            film.is_subsampled = profile != 122 && profile != 244;
            film.halves = said.halves;
            // Not every decoder for ten bits takes nine. One for eight doesn't take what may have more, even if it hasn't.
            film.bits = if matches!(profile, 110 | 122 | 244) { if said.bits == Some(9) { 9 } else { 10 } } else { 8 };
            said.colours
        }
        Codec::Hevc => {
            let said = set.map(hevc).unwrap_or_default();
            if setup.first() == Some(&1) && setup.len() >= 19 {
                film.is_subsampled = setup[16] & 3 == 1;
                film.bits = (setup[17] & 7) + 8;
            } else if let Some(bits) = said.bits { film.bits = bits }
            said.colours
        }
        Codec::Av1 if setup.len() >= 4 => {
            film.bits = if setup[2] & 0x40 != 0 { if setup[2] & 0x20 != 0 { 12 } else { 10 } } else { 8 };
            film.is_subsampled = setup[2] & 0x0C == 0x0C;
            av1(setup)
        }
        _ => Colours::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex: &str) -> Vec<u8> { hex.as_bytes().chunks(2).filter_map(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok()).collect() }

    #[test]
    fn finds_films_that_may_be_interlaced() {
        // The first bytes of films that x264 made: as whole pictures and in halves.
        let halved = |setup: &[u8]| { let mut film = Film { codec: Codec::H264, ..Film::default() }; read(&mut film, setup); film.halves };
        let (whole, half) = (bytes("01640028ffe1001b67640028acd940780227e5c044000003000400000300c83c60c658"),
            bytes("01640028ffe1001a67640028acd94078044fde0220000003002000000643e2c5b2c0"));
        assert!(!halved(&whole));
        assert!(halved(&half));
        // What is cut short says nothing.
        for length in 0..20 { assert!(!halved(&half[..length])) }
    }

    #[test]
    fn nine_bits_and_ten() {
        let ten = [1, 110, 0, 51, 0xFF, 0xE1, 0, 25, 0x67, 0x6e, 0, 0x33, 0xa6, 0xcd, 0x94, 0x14, 0x19, 0xb0, 0x11, 0, 0, 3, 0, 1, 0, 0, 3, 0, 0x30, 0x0f,
            0x18, 0x31, 0x96];
        let mut film = Film { codec: Codec::H264, ..Film::default() };
        read(&mut film, &ten);
        assert!(film.bits == 10 && !film.halves);
        assert_eq!(h264(&ten[8..]).bits, Some(10));
        for length in 0..ten.len() - 8 { h264(&ten[8..8 + length]); }
    }

    #[test]
    fn what_av1_says() {
        // From films that SVT-AV1 and libaom made.
        for (setup, primaries, transfer, matrix, is_full) in [("81014c000a0e0000000cc4ff6700be1424402410", 9, 16, 9, false),
            ("81014c000a0e0000000cc4ff6736be5424482410", 9, 18, 9, false),
            ("81010c000a0e0000000cc4ff6736be4404040610", 1, 1, 1, true), ("812100000a0e2000000cc4ff6736be4808080880", 1, 1, 1, false)] {
            let all = bytes(setup);
            assert_eq!(av1(&all), Colours { primaries, transfer, matrix, is_full });
            for length in 0..all.len() { assert_eq!(av1(&all[..length]).transfer, 2) }
            // Nothing that is damaged may lead out of it.
            for place in 4..all.len() { for bit in 0..8 { let mut bad = all.clone(); bad[place] ^= 1 << bit; av1(&bad); } }
        }
        assert_eq!(av1(&bytes("81014c00")).transfer, 2);
    }
}
