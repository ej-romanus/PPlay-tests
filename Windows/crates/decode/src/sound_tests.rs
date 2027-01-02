//! Sound: what every kind of it becomes, that there are never holes, and what has height.

use pplay_reel::ff::{self, ffi, Flags, Kind, Parameters, Stream};
use pplay_reel::{Block, Packet, Place, Seconds};
use ffi::AVCodecID as Id;

use crate::clips::{Whole, clip, worked};
use crate::height::PLACES;
use crate::{SoundWish, Sounds};

#[path = "../../../../Libraries/Atmos/src/film.rs"]
#[allow(dead_code, clippy::all)]
mod atmos_film;

fn stream(codec: Id::Type, rate: i32, channels: i32) -> Stream {
    ff::is_ready().unwrap();
    let setup = Parameters::made(|raw| {
        (raw.codec_type, raw.codec_id, raw.sample_rate) = (ffi::AVMediaType::AVMEDIA_TYPE_AUDIO, codec, rate);
        unsafe { ffi::av_channel_layout_default(&mut raw.ch_layout, channels) }
    });
    Stream { index: 0, id: 0, kind: Kind::Other, setup, time_base: ffi::AVRational { num: 1, den: 1_000_000 }, language: String::new(), name: String::new(), flags: Flags::default(), fps: 0.0, dot: 1.0, bit_rate: 0, second_layer_of: None }
}
fn packet(at: Seconds, bytes: &[u8]) -> Packet {
    let mut data = ff::Packet::from_bytes(bytes);
    let time = (at * 1e6).round() as i64;
    (data.raw_mut().pts, data.raw_mut().dts) = (time, time);
    Packet { stream: 0, at, decoded_at: at, length: 0.0, is_key: true, serial: 1, data }
}

/// All that comes out. Each block has to begin where the one before ended, to the sample.
fn play(sounds: &mut Sounds, packets: impl Iterator<Item = Packet>) -> Vec<Block> {
    let mut all: Vec<Block> = Vec::new();
    let mut hear = |sounds: &mut Sounds| while let Some(block) = sounds.take().unwrap() {
        assert!(!block.samples.is_empty() && block.samples.len() % block.places.len() == 0 && block.samples.len() / block.places.len() <= block.rate as usize / 2);
        assert!(block.samples.iter().all(|v| v.is_finite()));
        if let Some(last) = all.last() {
            let end = last.at + (last.samples.len() / last.places.len()) as f64 / f64::from(last.rate);
            assert!((block.at - end).abs() < 0.6 / f64::from(block.rate), "{} begins after {end}", block.at);
        }
        all.push(block);
    };
    for packet in packets { sounds.give(Some(packet)).unwrap(); hear(sounds) }
    sounds.give(None).unwrap();
    hear(sounds);
    all
}
fn whole(blocks: &[Block]) -> Vec<f32> { blocks.iter().flat_map(|block| block.samples.iter().copied()).collect() }
fn power(samples: &[f32], wide: usize, place: usize) -> f64 { samples.iter().skip(place).step_by(wide).map(|v| f64::from(*v).powi(2)).sum() }

// Times, with sound whose every sample says where it belongs

const PIECE: i64 = 1024;
fn value(n: i64) -> i16 { (1 + n * 7 % 30000) as i16 }
/// 1024 samples of one channel that belong at this place.
fn plain(from: i64, said: Seconds) -> Packet { packet(said, &(from..from + PIECE).flat_map(|n| value(n).to_le_bytes()).collect::<Vec<_>>()) }
fn time(n: i64) -> Seconds { n as f64 / 48000.0 }
fn mono() -> Sounds { Sounds::open(&stream(Id::AV_CODEC_ID_PCM_S16LE, 48000, 1), SoundWish::default()).unwrap() }
fn is(samples: &[f32], from: i64) -> bool { samples.iter().zip(from..).all(|(v, n)| *v == f32::from(value(n)) / 32768.0) }

#[test]
fn whole_milliseconds_make_no_holes() {
    let blocks = play(&mut mono(), (0..200).map(|n| plain(n * PIECE, (time(n * PIECE) * 1000.0).round() / 1000.0 + if n % 2 == 0 { 0.0 } else { 0.011 })));
    let all = whole(&blocks);
    assert!(all.len() as i64 == 200 * PIECE && is(&all, 0) && blocks[0].at == 0.0);
    assert!(blocks.len() <= 201 && *blocks[0].places == [Place::Centre]);
}

#[test]
fn holes_are_silent_and_what_is_there_twice_is_heard_once() {
    // Packets 10 to 19 are missing, 30 comes a second time, and two have times that can't be.
    let order = (0..10).chain(20..31).chain(30..60);
    let said = |n: i64| match n { 40 => 1e6, 41 => -5000.0, _ => time(n * PIECE) };
    let all = whole(&play(&mut mono(), order.map(|n| plain(n * PIECE, said(n)))));
    assert_eq!(all.len() as i64, 60 * PIECE);
    let (hole, end) = ((10 * PIECE) as usize, (20 * PIECE) as usize);
    assert!(is(&all[..hole], 0) && all[hole..end].iter().all(|v| *v == 0.0) && is(&all[end..], 20 * PIECE));
}

#[test]
fn a_jump_begins_to_the_sample() {
    let mut sounds = mono();
    let goal = 60_123;
    for serial in 1..4 {
        sounds.clear();
        sounds.skip_until(Some(time(goal)));
        let blocks = play(&mut sounds, (50..80).map(|n| Packet { serial, ..plain(n * PIECE, time(n * PIECE)) }));
        assert!((blocks[0].at - time(goal)).abs() < 1e-9 && blocks[0].serial == serial);
        let all = whole(&blocks);
        assert!(all.len() as i64 == 80 * PIECE - goal && is(&all, goal));
    }
    // The film's sound begins two seconds later than the jump goes: silence until then, in pieces.
    sounds.clear();
    sounds.skip_until(Some(1.0));
    let all = whole(&play(&mut sounds, (0..10).map(|n| plain(n * PIECE, 3.0 + time(n * PIECE)))));
    assert!(all.len() as i64 == 96000 + 10 * PIECE && all[..96000].iter().all(|v| *v == 0.0) && is(&all[96000..], 0));
    // The same without a word about the jump, but with its goal.
    let mut sounds = mono();
    for n in 0..5 { sounds.give(Some(plain(n * PIECE, time(n * PIECE)))).unwrap() }
    while sounds.take().unwrap().is_some() {}
    sounds.skip_until(Some(time(goal)));
    let blocks = play(&mut sounds, (58..70).map(|n| Packet { serial: 9, ..plain(n * PIECE, time(n * PIECE)) }));
    assert!((blocks[0].at - time(goal)).abs() < 1e-9 && is(&whole(&blocks), goal) && blocks[0].serial == 9);
}

// Kinds

#[test]
fn every_kind_of_sound_has_its_places() {
    // The middle is loudest, then what is at the left behind it, then the right front.
    let six = "-f lavfi -i aevalsrc=0|0.1*sin(2200*t)|0.5*sin(3000*t)|0|0.25*sin(2600*t)|0:c=5.1:s=48000:d=2";
    for (codec, name) in [("aac -b:a 384k", "a.mkv"), ("ac3 -b:a 640k", "a.mkv"), ("eac3 -b:a 640k", "a.mkv"), ("dca -strict -2 -b:a 1509k", "a.mkv"), ("flac", "a.mkv"), ("truehd -strict -2", "a.mkv"), ("libopus -b:a 510k", "a.mkv"),
        ("libvorbis", "a.mkv"), ("pcm_s24le", "a.mkv"), ("pcm_f32le", "a.mkv"), ("pcm_f64le", "a.mkv"), ("alac", "a.m4a"), ("pcm_bluray", "a.m2ts"), ("wavpack", "a.mkv")] {
        let Some(film) = clip(name, &format!("{six} -c:a {codec}")) else { return };
        let film = Whole::open(&film.file);
        let mut sounds = Sounds::open(&film.streams[0], SoundWish::default()).unwrap();
        let blocks = play(&mut sounds, film.of(0).map(|place| film.packet(place, 1)));
        let all = whole(&blocks);
        let length = all.len() as f64 / 6.0 / f64::from(blocks[0].rate);
        assert!((1.95..2.1).contains(&length) && blocks[0].at < 0.03 && !sounds.has_height(), "{codec}: {length} s from {}", blocks[0].at);
        assert_eq!(sounds.damaged(), 0, "{codec}");
        let mut loud: Vec<(f64, Place)> = blocks[0].places.iter().enumerate().map(|(at, place)| (power(&all, 6, at), *place)).collect();
        loud.sort_by(|a, b| b.0.total_cmp(&a.0));
        assert!(loud[0].1 == Place::Centre && matches!(loud[1].1, Place::BackLeft | Place::SideLeft) && loud[2].1 == Place::Right && loud[3].0 < loud[2].0 / 10.0, "{codec}: {loud:?}");
        // As loud as it was made.
        let made = 0.125 * length * f64::from(blocks[0].rate);
        assert!((loud[0].0 / made - 1.0).abs() < 0.1, "{codec}: {} instead of {made}", loud[0].0);
    }
}

#[test]
fn few_channels_and_odd_rates() {
    for (arguments, rate, places) in [("-f lavfi -i sine=r=44100:d=1 -ac 2 -c:a libmp3lame", 44100, vec![Place::Left, Place::Right]), ("-f lavfi -i sine=r=22050:d=1 -c:a mp2", 22050, vec![Place::Centre]),
        ("-f lavfi -i sine=r=192000:d=1 -ac 8 -c:a pcm_s16le", 192000, vec![Place::Left, Place::Right, Place::Centre, Place::Low, Place::BackLeft, Place::BackRight, Place::SideLeft, Place::SideRight])] {
        let Some(film) = clip("a.mkv", arguments) else { return };
        let film = Whole::open(&film.file);
        let blocks = play(&mut Sounds::open(&film.streams[0], SoundWish::default()).unwrap(), film.of(0).map(|place| film.packet(place, 1)));
        assert!(blocks.iter().all(|block| block.rate == rate && *block.places == *places), "{arguments}: {} {:?}", blocks[0].rate, blocks[0].places);
    }
}

// Height

const UNIT: f64 = 40.0 / 48000.0;
#[test]
fn atmos_in_truehd() {
    let units: Vec<Vec<u8>> = atmos_film::Film::new(1).take(2400).collect();
    let film = |from: usize, serial: u32| { let units = &units; (from..units.len()).map(move |n| Packet { serial, ..packet(n as f64 * UNIT, &units[n]) }) };
    let mut sounds = Sounds::open(&stream(Id::AV_CODEC_ID_TRUEHD, 48000, 8), SoundWish::default()).unwrap();
    let blocks = play(&mut sounds, film(0, 1));
    let all = whole(&blocks);
    assert!(sounds.has_height() && blocks.iter().all(|block| *block.places == PLACES) && blocks[0].at == 0.0);
    assert_eq!(all.len(), 2400 * 40 * 12);
    assert!((8..12).all(|place| power(&all, 12, place) > 0.0));
    // After a jump it is the same sound at the same time, once it has found a place to begin.
    sounds.clear();
    sounds.skip_until(Some(1.0));
    let blocks = play(&mut sounds, film(1000, 2));
    let again = whole(&blocks);
    assert!(blocks[0].at == 1.0 && again.len() == (2400 * 40 - 48000) * 12);
    let (from, same) = (24000 * 12, |a: &f32, b: &f32| (a - b).abs() < 1e-4);
    assert!(again[from..].iter().zip(&all[48000 * 12 + from..]).all(|(a, b)| same(a, b)));
}

#[test]
fn truehd_without_height_loses_nothing() {
    let Some(film) = clip("a.mkv", "-f lavfi -i aevalsrc=0.5*sin(3000*t)|0.2*sin(2000*t):s=48000:d=3 -c:a truehd -strict -2") else { return };
    let film = Whole::open(&film.file);
    let hear = |height| whole(&play(&mut Sounds::open(&film.streams[0], SoundWish { height }).unwrap(), film.of(0).map(|place| film.packet(place, 1))));
    let (with, without) = (hear(true), hear(false));
    assert!(with.len() >= 2 * 143_000 && with == without);
}

/// Six packets that OpenJOC's authors made (`tests/fixtures/timestamps.ec3` in openjoc-api 0.23.0, under the Apache License 2.0), with their many zeros counted: how many, then how many other bytes follow.
fn joc() -> Vec<Vec<u8>> {
    let (mut runs, mut all) = (&include_bytes!("fixtures/height.ec3.runs")[..], Vec::new());
    while let [a, b, c, d, rest @ ..] = runs {
        let (zeros, others) = (u16::from_be_bytes([*a, *b]) as usize, u16::from_be_bytes([*c, *d]) as usize);
        all.resize(all.len() + zeros, 0);
        all.extend_from_slice(&rest[..others]);
        runs = &rest[others..];
    }
    assert_eq!(all.len(), 24576);
    all.chunks(4096).map(<[u8]>::to_vec).collect()
}

#[test]
fn atmos_in_dolby_digital_plus() {
    let units = joc();
    let film = || (0..30).map(|n| packet(n as f64 * 0.032, &units[n % 6]));
    let mut sounds = Sounds::open(&stream(Id::AV_CODEC_ID_EAC3, 48000, 6), SoundWish::default()).unwrap();
    let blocks = play(&mut sounds, film());
    assert!(sounds.has_height() && blocks.iter().all(|block| *block.places == PLACES), "{:?}", blocks[0].places);
    let all = whole(&blocks);
    let length = all.len() / 12;
    assert!((30 * 1536 - 700..=30 * 1536 + 700).contains(&length) && blocks[0].at < 0.02, "{length} from {}", blocks[0].at);
    assert!((8..12).all(|place| power(&all, 12, place) > 0.0));
    // Without it, the same film is its 5.1.
    let mut flat = Sounds::open(&stream(Id::AV_CODEC_ID_EAC3, 48000, 6), SoundWish { height: false }).unwrap();
    let blocks = play(&mut flat, film());
    assert!(!flat.has_height() && blocks[0].places.len() == 6);
}

// DTS:X. What `Libraries/DTSX/tests` checks there, here with whichever change FFmpeg has.

mod dtsx {
    pub const COUNT: usize = 512;
    const SEGMENT: usize = 256;
    /// C L R Ls Rs LFE Lsr Rsr, from the lowest bit: the first pair is at the sides, the second behind.
    pub const SIDES: u32 = 0x1BF;
    struct Bits { to: Vec<u8>, bits: usize }
    impl Bits {
        fn put(&mut self, count: u32, v: u32) { for k in (0..count).rev() { self.place(self.bits, v >> k & 1); self.bits += 1 } }
        fn place(&mut self, at: usize, bit: u32) {
            if self.to.len() <= at / 8 { self.to.resize(at / 8 + 1, 0) }
            let mask = 0x80 >> (at % 8);
            if bit != 0 { self.to[at / 8] |= mask } else { self.to[at / 8] &= !mask }
        }
        fn over(&mut self, at: usize, count: u32, v: u32) { for k in 0..count { self.place(at + k as usize, v >> (count - 1 - k) & 1) } }
        fn even(&mut self, to: usize) { while self.bits % to != 0 { self.put(1, 0) } }
        /// Where the checksum is, which decoders only look at when they are told to.
        fn checked(&mut self) { self.put(16, 0) }
        fn head(&mut self, channels: u32, mask: u32) {
            let start = self.bits;
            self.put(10, 0); self.put(4, channels - 1); self.put(channels, (1 << channels) - 1);
            self.put(5, 23); self.put(5, 23); self.put(4, 12); self.put(4, 0);
            if mask != 0 { self.put(2, 2); self.put(1, 0); self.put(1, 1); self.put(11, mask) } else { self.put(1, 0) }
            self.put(1, 0); self.put(4 * channels, 0); self.put(2 * channels, 0);
            self.even(8); self.checked();
            self.over(start, 10, ((self.bits - start) / 8 - 1) as u32);
        }
        fn sizes(&mut self, channels: u32) {
            for s in 0..COUNT / SEGMENT { self.put(16, if s > 0 { 1 } else { 2 } + channels * SEGMENT as u32 * 3 - 1) }
            self.even(8); self.checked();
        }
        fn samples(&mut self, at: std::ops::Range<usize>, samples: &[i32], stride: usize) {
            for s in 0..COUNT / SEGMENT {
                if s > 0 { self.put(1, 0) }
                self.put(2, 2);
                if s == 0 { self.put(5, 23) }
                self.put(5, 23);
                for c in at.clone() { for i in 0..SEGMENT { let v = samples[(s * SEGMENT + i) * stride + c]; self.put(24, ((v << 1) ^ (v >> 31)) as u32) } }
                self.even(8);
            }
        }
    }
    /// One packet with 512 samples of each channel in 24 bits, those of `mask` first and then the four overhead.
    pub fn packet(mask: u32, is_tall: bool, samples: &[i32]) -> Vec<u8> {
        let channels = mask.count_ones();
        let stride = channels as usize + if is_tall { 4 } else { 0 };
        let mut b = Bits { to: Vec::new(), bits: 0 };
        for (count, v) in [(32, 0x41A29547), (4, 0), (8, 15), (5, 23)] { b.put(count, v) }
        let size = b.bits;
        for (count, v) in [(24, 0), (4, 0), (4, 1), (4, 8), (5, 15), (2, 0), (1, 0), (5, 10)] { b.put(count, v) }
        while b.bits < 128 { b.put(1, 0) }
        b.head(channels, mask);
        b.sizes(channels);
        b.samples(0..channels as usize, samples, stride);
        b.even(32);
        if is_tall {
            b.put(32, 0x0200_0850);
            for _ in 0..18 { b.put(8, 0) }
            b.head(4, 0);
            b.sizes(4);
            b.samples(channels as usize..stride, samples, stride);
            b.put(16, 0);
            b.even(32);
        }
        let bytes = (b.bits / 8) as u32;
        b.over(size, 24, bytes - 1);
        const HEAD: u32 = 40;
        let mut h = Bits { to: Vec::new(), bits: 0 };
        for (count, v) in [(32, 0x6458_2025), (8, 0), (2, 0), (1, 1), (12, HEAD - 1), (20, HEAD + bytes - 1), (1, 1), (2, 2), (3, 0), (1, 0), (3, 0), (3, 0), (1, 1), (8, 1), (1, 0), (20, bytes - 1), (9, 19), (3, 0), (3, 0), (5, 23),
            (4, 12), (8, channels - 1), (1, 1), (1, 0)] { h.put(count, v) }
        if channels > 6 { h.put(1, 0) }
        for (count, v) in [(1, 1), (2, 2), (12, mask), (3, 0), (2, 0), (2, 1), (20, bytes - 1), (1, 1), (4, 0), (5, 0), (1, 0), (20, 0), (3, 0)] { h.put(count, v) }
        h.to.resize(HEAD as usize, 0);
        h.to.extend_from_slice(&b.to[..bytes as usize]);
        h.to
    }
    /// Something else in every channel and packet, quiet enough that nothing overflows.
    pub fn noise(packet: usize, channel: usize, i: usize) -> i32 {
        let mut v = ((packet * COUNT + i) as u32).wrapping_mul(2_654_435_761).wrapping_add(channel as u32 * 40503);
        v ^= v >> 15; v = v.wrapping_mul(2_246_822_519); v ^= v >> 13;
        (v % 4_000_001) as i32 - 2_000_000
    }
    fn folded(v: i32) -> i32 { ((i64::from(v) * 23170 + 16384) >> 15) as i32 }
    /// With the four overhead also in the speakers below, as films have them.
    pub fn make(n: usize, mask: u32, is_tall: bool) -> Vec<u8> {
        let channels = mask.count_ones() as usize;
        let mut samples = Vec::new();
        for i in 0..COUNT {
            let mut v: Vec<i32> = (0..channels + if is_tall { 4 } else { 0 }).map(|c| noise(n, c, i)).collect();
            if is_tall { for (to, from) in [(1, 8), (2, 9), (6, 10), (7, 11)] { v[to] += folded(v[from]) } }
            samples.extend(v);
        }
        packet(mask, is_tall, &samples)
    }
}

/// Whether each of the twelve places has the noise of the channel that belongs there, or nothing.
fn same(samples: &[f32], n: usize, channel: [Option<usize>; 12]) -> bool {
    samples.chunks(12).enumerate().all(|(i, moment)| moment.iter().zip(channel).all(|(v, channel)| (v * 8388608.0 - channel.map_or(0.0, |channel| dtsx::noise(n, channel, i) as f32)).abs() <= 1.5))
}
const TALL: [Option<usize>; 12] = [Some(1), Some(2), Some(0), Some(5), Some(3), Some(4), Some(6), Some(7), Some(8), Some(9), Some(10), Some(11)];
const FLAT: [Option<usize>; 12] = [Some(1), Some(2), Some(0), Some(5), Some(3), Some(4), Some(6), Some(7), None, None, None, None];

#[test]
fn dts_with_height() {
    let step = dtsx::COUNT as f64 / 48000.0;
    let mut sounds = Sounds::open(&stream(Id::AV_CODEC_ID_DTS, 48000, 8), SoundWish::default()).unwrap();
    // The 20th has no height, and the 21st doesn't arrive whole.
    let film = (0..30).map(|n| { let mut bytes = dtsx::make(n, dtsx::SIDES, n != 20); if n == 21 { bytes.truncate(bytes.len() / 2) } packet(n as f64 * step, &bytes) });
    let blocks = play(&mut sounds, film);
    assert!(sounds.has_height() && blocks.iter().all(|block| *block.places == PLACES), "{:?}", blocks[0].places);
    let all = whole(&blocks);
    // A single packet is too short for a hole.
    assert_eq!(all.len(), 29 * dtsx::COUNT * 12);
    let part = |n: usize| { let n = if n > 21 { n - 1 } else { n }; &all[n * dtsx::COUNT * 12..(n + 1) * dtsx::COUNT * 12] };
    for n in (0..30).filter(|n| !(21..23).contains(n)) {
        assert!(if n < 2 { part(n).iter().all(|v| *v == 0.0) } else { same(part(n), n, if n == 20 { FLAT } else { TALL }) }, "packet {n}");
    }
}

#[test]
fn dts_without_height_stays_as_it_is() {
    let step = dtsx::COUNT as f64 / 48000.0;
    for (is_tall, height) in [(false, true), (true, false)] {
        let mut sounds = Sounds::open(&stream(Id::AV_CODEC_ID_DTS, 48000, 8), SoundWish { height }).unwrap();
        let blocks = play(&mut sounds, (0..20).map(|n| packet(n as f64 * step, &dtsx::make(n, dtsx::SIDES, is_tall))));
        assert!(!sounds.has_height() && blocks.iter().all(|block| block.places.len() == 8 && !block.places.iter().any(|place| place.is_high())));
        let all = whole(&blocks);
        assert!(all.len() == 20 * dtsx::COUNT * 8 && power(&all[..dtsx::COUNT * 8], 8, 0) > 0.0);
    }
}

// Damage

#[test]
fn broken_packets_are_survived() {
    let mut random = atmos_film::Random(7);
    let step = dtsx::COUNT as f64 / 48000.0;
    let truehd: Vec<_> = atmos_film::Film::new(3).take(6000).enumerate().map(|(n, unit)| (n as f64 * UNIT, unit)).collect();
    let (joc, dts): (Vec<_>, Vec<_>) = (joc(), (0..7).map(|n| dtsx::make(n, dtsx::SIDES, true)).collect());
    let kinds = [(Id::AV_CODEC_ID_TRUEHD, 8, truehd), (Id::AV_CODEC_ID_EAC3, 6, (0..300).map(|n| (n as f64 * 0.032, joc[n % 6].clone())).collect()), (Id::AV_CODEC_ID_DTS, 8, (0..1500).map(|n| (n as f64 * step, dts[n % 7].clone())).collect())];
    for (codec, channels, packets) in kinds {
        let mut sounds = Sounds::open(&stream(codec, 48000, channels), SoundWish::default()).unwrap();
        let end = packets.last().unwrap().0;
        let count = packets.len();
        let damaged = packets.into_iter().enumerate().filter_map(|(n, (at, mut bytes))| {
            // The last ones are whole, and have to be heard again.
            if n < count * 3 / 4 && random.below(3) == 0 {
                for _ in 0..random.below(20) { let at = random.below(bytes.len() as u64) as usize; bytes[at] = random.next() as u8 }
                if random.below(4) == 0 { bytes.truncate(random.below(bytes.len() as u64) as usize) }
                if random.below(8) == 0 { return None }
            }
            Some(packet(at, &bytes))
        });
        let blocks = play(&mut sounds, damaged);
        let last = blocks.last().unwrap();
        assert!(last.at > end - 0.5 && last.samples.iter().any(|v| *v != 0.0), "{codec}: until {} of {end}", last.at);
    }
}

/// `cargo test --release speed -- --ignored --nocapture`
#[test]
#[ignore]
fn speed_of_sound() {
    let joc = joc();
    let truehd: Vec<(Seconds, Vec<u8>)> = atmos_film::Film::new(1).take(24000).enumerate().map(|(n, unit)| (n as f64 * UNIT, unit)).collect();
    let dts: Vec<Vec<u8>> = (0..7).map(|n| dtsx::make(n, dtsx::SIDES, true)).collect();
    for (name, codec, channels, packets) in [("Atmos in TrueHD", Id::AV_CODEC_ID_TRUEHD, 8, truehd), ("Atmos in Dolby Digital Plus", Id::AV_CODEC_ID_EAC3, 6, (0..625).map(|n| (n as f64 * 0.032, joc[n % 6].clone())).collect()),
        ("DTS:X", Id::AV_CODEC_ID_DTS, 8, (0..1875).map(|n| (n as f64 * 512.0 / 48000.0, dts[n % 7].clone())).collect())] {
        for height in [true, false] {
            let mut sounds = Sounds::open(&stream(codec, 48000, channels), SoundWish { height }).unwrap();
            let packets: Vec<Packet> = packets.iter().map(|(at, bytes)| packet(*at, bytes)).collect();
            let began = worked();
            let blocks = play(&mut sounds, packets.into_iter());
            // The film in TrueHD has nothing but its height.
            if let Some(last) = blocks.last() { println!("{name}{}: {:.2} % of a core", if height { "" } else { " without height" }, (worked() - began) / last.at * 100.0) }
        }
    }
}
