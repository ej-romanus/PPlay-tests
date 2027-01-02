//! The film's own bits for a receiver, packed as IEC 61937 wants them: to the cable they look like ordinary sound of two or eight channels, and the receiver
//! finds Dolby Digital, TrueHD or DTS in there, with every height and object that the film has. Our FFmpeg has no muxers, so it is packed here.
//!
//! A burst travels in a [`Block`] like any other sound, each of its 16 bits as a sample, which an `f32` holds exactly. All its places are [`Place::Other`],
//! and nothing on the way may change a single one of them.

use std::sync::Arc;

use pplay_reel::ff::{Parameters, ffi};
use pplay_reel::{Block, Packet, Place, Seconds, Serial};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Coding { /// Dolby Digital.
    Ac3, /// Dolby Digital Plus, with Atmos or not.
    Eac3, /// Dolby TrueHD, with Atmos or not.
    TrueHd, /// The part of DTS that every receiver knows.
    Dts, /// DTS-HD High Resolution, which fits into two channels.
    DtsHigh, /// DTS-HD Master Audio and DTS:X.
    DtsMaster }

/// What a receiver has to be able to take.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bits { pub coding: Coding, /// The film's own rate.
    pub rate: u32 }

/// 16 bits as a sample, and back.
pub(crate) const FULL: f32 = 32768.0;

impl Bits {
    /// `None` for sound that no receiver knows, such as AAC or FLAC.
    pub fn of(setup: &Parameters) -> Option<Bits> {
        use ffi::AVCodecID;
        let raw = setup.raw();
        let coding = match raw.codec_id {
            AVCodecID::AV_CODEC_ID_AC3 => Coding::Ac3,
            AVCodecID::AV_CODEC_ID_EAC3 => Coding::Eac3,
            AVCodecID::AV_CODEC_ID_TRUEHD => Coding::TrueHd,
            AVCodecID::AV_CODEC_ID_DTS => match raw.profile as u32 {
                ffi::AV_PROFILE_DTS_HD_MA | ffi::AV_PROFILE_DTS_HD_MA_X | ffi::AV_PROFILE_DTS_HD_MA_X_IMAX => Coding::DtsMaster,
                ffi::AV_PROFILE_DTS_HD_HRA => Coding::DtsHigh,
                // It has no part that others could play.
                ffi::AV_PROFILE_DTS_EXPRESS => return None,
                _ => Coding::Dts,
            },
            _ => return None,
        };
        // TrueHD at 96 kHz goes in the same frames as at 48. Other rates don't go over the cable.
        let rate = match raw.sample_rate {
            44100 | 88200 | 176400 => 44100,
            48000 | 96000 | 192000 => 48000,
            32000 if matches!(coding, Coding::Ac3 | Coding::Dts) => 32000,
            _ => return None,
        };
        Some(Bits { coding, rate })
    }
    /// What to try when the receiver doesn't take it: the part of DTS that is in all the others.
    pub fn simpler(self) -> Option<Bits> { matches!(self.coding, Coding::DtsHigh | Coding::DtsMaster).then_some(Bits { coding: Coding::Dts, ..self }) }
    /// What the cable has to do: how many samples a second, and how many at a time.
    pub fn link(self) -> (u32, usize) {
        match self.coding {
            Coding::Ac3 | Coding::Dts => (self.rate, 2),
            Coding::Eac3 | Coding::DtsHigh => (self.rate * 4, 2),
            Coding::TrueHd | Coding::DtsMaster => (self.rate * 4, 8),
        }
    }
    /// Of its blocks.
    pub fn places(self) -> Arc<[Place]> { vec![Place::Other; self.link().1].into() }
}
/// Whether that is a burst and not sound.
pub fn is_carrier(places: &[Place]) -> bool { !places.is_empty() && places.iter().all(|place| *place == Place::Other) }

/// Takes the place of a decoder: packets in, blocks out.
pub struct Packer { bits: Bits, places: Arc<[Place]>, begins: Option<Seconds>, serial: Serial, kind: Kind }
enum Kind { One, /// Dolby Digital Plus: what there is so far, and how many blocks of 256 samples that is.
    Plus(Vec<u8>, usize), Mat(Box<Mat>) }
impl Packer {
    pub fn new(bits: Bits) -> Packer {
        let kind = match bits.coding {
            Coding::Eac3 => Kind::Plus(Vec::with_capacity(24576), 0),
            Coding::TrueHd => Kind::Mat(Box::new(Mat::new())),
            _ => Kind::One,
        };
        Packer { bits, places: bits.places(), begins: None, serial: 0, kind }
    }
    pub fn bits(&self) -> Bits { self.bits }
    /// After a jump, which [`Packer::give`] sees by itself as well.
    pub fn clear(&mut self) { (self.kind, self.begins) = (Packer::new(self.bits).kind, None) }
    /// Most give a block for each packet. TrueHD gathers 24 of them, and Dolby Digital Plus as many as are 1536 samples. What is damaged is left out.
    pub fn give(&mut self, packet: &Packet) -> Option<Block> { self.take(packet.data.bytes(), packet.at, packet.serial) }
    fn take(&mut self, bytes: &[u8], at: Seconds, serial: Serial) -> Option<Block> {
        if serial != self.serial { self.clear(); self.serial = serial }
        let begins = self.begins.unwrap_or(at);
        let samples = match &mut self.kind {
            Kind::One if self.bits.coding == Coding::Ac3 => ac3(bytes),
            Kind::One => dts(bytes, self.bits.coding),
            Kind::Plus(held, blocks) => {
                let more = plus_blocks(bytes)?;
                held.extend_from_slice(bytes);
                *blocks += more;
                self.begins = Some(begins);
                if *blocks < 6 { return None }
                // A receiver wants six blocks at a time. Seven would be a file that is cut wrong, and go on with the next.
                let made = burst(0x15, held.len(), &[], held, 24576);
                (held.clear(), *blocks = 0);
                made
            }
            Kind::Mat(mat) => {
                let has_room = mat.give(bytes)?;
                self.begins = Some(begins);
                if !has_room { return None }
                let made = mat.taken();
                // The packet that fills it goes on in the next.
                self.begins = Some(at);
                return Some(self.block(begins, serial, made));
            }
        };
        self.begins = None;
        Some(self.block(begins, serial, samples?))
    }
    fn block(&self, at: Seconds, serial: Serial, samples: Vec<f32>) -> Block {
        Block { at, serial, rate: self.bits.link().0, places: self.places.clone(), samples }
    }
}

fn word(two: &[u8]) -> f32 { i16::from_be_bytes([two[0], two.get(1).copied().unwrap_or(0)]) as f32 / FULL }
/// Four words that say what comes, the two parts one after the other, and zeros until the next one is due. `None` if it doesn't fit.
/// - `says`: what the fourth word is: how long it is, in bits or in bytes, as each kind wants it.
fn burst(kind: u16, says: usize, first: &[u8], rest: &[u8], size: usize) -> Option<Vec<f32>> {
    let fits = 8 + first.len() + rest.len() <= size && says <= 0xFFFF;
    if !fits || rest.is_empty() { return None }
    let mut samples = Vec::with_capacity(size / 2);
    samples.extend([0xF872, 0x4E1F, kind, says as u16].map(|word| word as i16 as f32 / FULL));
    // The first part is always even.
    samples.extend(first.chunks(2).map(word));
    samples.extend(rest.chunks(2).map(word));
    samples.resize(size / 2, 0.0);
    Some(samples)
}
fn ac3(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.len() < 8 || bytes[..2] != [0x0B, 0x77] { return None }
    // What kind of programme it is goes along.
    burst(1 | (bytes[5] as u16 & 7) << 8, bytes.len() * 8, &[], bytes, 6144)
}
/// How many blocks of 256 samples the first programme has in there. The frames that add speakers and objects to it last no longer.
fn plus_blocks(mut bytes: &[u8]) -> Option<usize> {
    let mut blocks = 0;
    while bytes.len() >= 6 {
        if bytes[..2] != [0x0B, 0x77] { return None }
        // Ordinary Dolby Digital may be in there as well, with six.
        if bytes[5] >> 3 <= 10 { blocks += 6; break }
        let (kind, programme, size) = (bytes[2] >> 6, bytes[2] >> 3 & 7, ((bytes[2] as usize & 7) << 8 | bytes[3] as usize) * 2 + 2);
        if kind != 1 && programme == 0 { blocks += if bytes[4] >> 6 == 3 { 6 } else { [1, 2, 3, 6][(bytes[4] >> 4 & 3) as usize] } }
        bytes = bytes.get(size..)?;
    }
    (blocks > 0).then_some(blocks)
}
fn dts(bytes: &[u8], coding: Coding) -> Option<Vec<f32>> {
    if bytes.len() < 12 || bytes[..4] != [0x7F, 0xFE, 0x80, 0x01] { return None }
    let samples = (((bytes[4] as usize & 1) << 6 | bytes[5] as usize >> 2) + 1) * 32;
    let core = (((bytes[5] as usize & 3) << 12 | (bytes[6] as usize) << 4 | bytes[7] as usize >> 4) + 1).min(bytes.len());
    let plain = || {
        let kind = match samples { 512 => 0x0B, 1024 => 0x0C, 2048 => 0x0D, _ => return None };
        burst(kind, core * 8, &[], &bytes[..core], samples * 4)
    };
    // How much faster the cable is than the film's sound, and so how much room there is.
    let times = match coding { Coding::DtsMaster => 16, Coding::DtsHigh => 4, _ => return plain() };
    let period = samples * times;
    if !period.is_power_of_two() || !(512..=16384).contains(&period) { return None }
    let size = bytes.len();
    let begins = [1, 0, 0, 0, 0, 0, 0, 0, 0xFE, 0xFE, (size >> 8) as u8, size as u8];
    let says = (begins.len() + size + 8).next_multiple_of(16) - 8;
    let kind = 0x11 | (period.trailing_zeros() as u16 - 9) << 8;
    // Now and then one is larger than what goes over the cable. Then only its first part is sent, as the next one is fine again.
    (size <= 0xFFFF).then(|| burst(kind, says, &begins, bytes, period * 4)).flatten().or_else(|| {
        burst(kind, (begins.len() + core + 8).next_multiple_of(16) - 8, &[&begins[..10], &[(core >> 8) as u8, core as u8]].concat(), &bytes[..core], period * 4)
    })
}

/// How TrueHD goes over the cable: as in a pipe that always runs at the same speed. Each packet says when it has to come, and between them there is nothing.
/// Every 61440 bytes (a fiftieth of a second) the pipe has marks at its start, its middle and its end, and what flows goes around those.
struct Mat { pipe: Vec<u8>, /// How much of the pipe has gone by before this piece of it.
    gone: u64, last: Option<Last>, done: Option<Vec<u8>> }
/// The last packet: where it began in the pipe, when it had to come, when it will be heard, and how many samples it was.
#[derive(Clone, Copy)]
struct Last { start: u64, comes: u16, heard: Option<u16>, samples: u16 }
/// Without the four words before it and the gap behind it.
const MAT: usize = 61424;
const MAT_WITH_ALL: usize = 61440;
const MARKS: [(usize, &[u8]); 3] = [
    (0, &[0x07, 0x9E, 0x00, 0x03, 0x84, 0x01, 0x01, 0x01, 0x80, 0x00, 0x56, 0xA5, 0x3B, 0xF4, 0x81, 0x83, 0x49, 0x80, 0x77, 0xE0]),
    (30708, &[0xC3, 0xC1, 0x42, 0x49, 0x3B, 0xFA, 0x82, 0x83, 0x49, 0x80, 0x77, 0xE0]),
    (MAT - 16, &[0xC3, 0xC2, 0xC0, 0xC4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x97, 0x11]),
];
impl Mat {
    fn new() -> Mat { Mat { pipe: Vec::with_capacity(MAT), gone: 0, last: None, done: None } }
    fn taken(&mut self) -> Vec<f32> { let done = self.done.take().unwrap_or_default(); burst(0x16, MAT, &[], &done, MAT_WITH_ALL).unwrap_or_default() }
    fn place(&self) -> u64 { self.gone + self.pipe.len() as u64 }
    /// Lets so much flow, zeros or a packet, and sets the marks where they belong.
    fn flow(&mut self, mut bytes: Option<&[u8]>, until: u64) {
        loop {
            if let Some((_, mark)) = MARKS.iter().find(|(at, _)| *at == self.pipe.len()) {
                self.pipe.extend_from_slice(mark);
                if self.pipe.len() >= MAT { self.done = Some(std::mem::replace(&mut self.pipe, Vec::with_capacity(MAT))); self.gone += MAT_WITH_ALL as u64 }
                continue;
            }
            let left = match bytes { Some(bytes) => bytes.len(), None => until.saturating_sub(self.place()) as usize };
            if left == 0 { return }
            let next = MARKS.iter().map(|(at, _)| *at).find(|at| *at > self.pipe.len()).unwrap_or(MAT);
            let count = left.min(next - self.pipe.len());
            match &mut bytes {
                Some(bytes) => {
                    self.pipe.extend_from_slice(&bytes[..count]);
                    *bytes = &bytes[count..]
                }
                None => self.pipe.resize(self.pipe.len() + count, 0),
            }
        }
    }
    /// `Some(true)` once a piece of the pipe is full. `None` for what can't be used.
    fn give(&mut self, bytes: &[u8]) -> Option<bool> {
        if bytes.len() < 8 { return None }
        let is_whole = bytes[4..8] == [0xF8, 0x72, 0x6F, 0xBA];
        // It can only be joined where everything is said anew.
        if self.last.is_none() && !is_whole { return None }
        let samples = if is_whole { match bytes[8] >> 4 { 0 | 8 => 40, 1 | 9 => 80, 2 | 10 => 160, _ => return None } } else { self.last?.samples };
        let (comes, per) = (u16::from_be_bytes([bytes[2], bytes[3]]), 2560 / samples as u64);
        let heard = if is_whole { heard_at(bytes) } else { None };
        let mut start = self.place();
        if let Some(last) = self.last {
            let size = start.saturating_sub(last.start);
            let fits = |bytes: u64| bytes >= size && bytes - size < MAT as u64 / 2;
            let by_time = comes.wrapping_sub(last.comes) as u64 * per;
            // Where a disc goes on with another part of the film the times leap. Then it goes by when it is heard, which has to go on evenly.
            let by_ear = last.heard.zip(heard).map(|(before, now)| {
                let waits = |comes: u16, heard: u16| heard.wrapping_sub(comes) as i16 as i64;
                (last.samples as i64 + waits(last.comes, before) - waits(comes, now)).max(0) as u64 * per
            });
            let leaps = last.heard.zip(heard).is_some_and(|(before, now)| now != before.wrapping_add(last.samples));
            let wanted = if fits(by_time) && !leaps { by_time } else { by_ear.filter(|bytes| fits(*bytes)).unwrap_or(2560) };
            start = (last.start + wanted).max(start);
        }
        self.flow(None, start);
        self.flow(Some(bytes), 0);
        self.last =
            Some(Last { start, comes, heard: heard.or_else(|| self.last.and_then(|last| last.heard.map(|at| at.wrapping_add(last.samples)))), samples });
        Some(self.done.is_some())
    }
}
/// When the first sample of a packet is heard, which the first of its streams says if everything is said anew in it.
fn heard_at(bytes: &[u8]) -> Option<u16> {
    let sync = &bytes[4..];
    let more = if sync.get(25)? & 1 == 1 { 2 + (sync.get(26)? >> 4) as usize * 2 } else { 0 };
    let mut at = 4 + 28 + more;
    for _ in 0..sync.get(16)? >> 4 { at += if bytes.get(at)? >> 7 == 1 { 4 } else { 2 } }
    // Two bits that say that it is there, and a word that proves it.
    let begins = u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]);
    (begins & 0xFFF0 == 0xF1E0).then_some(u16::from_be_bytes([*bytes.get(at + 2)?, *bytes.get(at + 3)?]))
}

/// What a receiver gets while there is nothing: it keeps listening for the same kind of bits, instead of switching with a click and a second of silence.
/// Fills all of `to`, which is for as many channels.
#[cfg(any(windows, test))]
pub(crate) fn pause_into(to: &mut [i16], channels: usize, phase: &mut usize) {
    // A burst of its own kind, which says nothing but that, and zeros up to the next one.
    const WORDS: [u16; 6] = [0xF872, 0x4E1F, 3, 32, 0, 0];
    let period = if channels == 8 { 128 } else { 64 };
    for v in to { *v = WORDS.get(*phase).copied().unwrap_or(0) as i16; *phase += 1; if *phase == period { *phase = 0 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffi::AVCodecID;
    use pplay_reel::ff;
    use std::ffi::c_int;

    fn setup(id: ff::CodecId, profile: u32) -> Parameters {
        Parameters::made(|raw| {
            (raw.codec_type, raw.codec_id, raw.sample_rate, raw.profile) = (ffi::AVMediaType::AVMEDIA_TYPE_AUDIO, id, 48000, profile as c_int);
            raw.ch_layout.nb_channels = 6;
        })
    }
    /// Makes a second of a tone with the system's FFmpeg, as it is and as that packs it. `None` where there is none.
    fn made(name: &str, encoder: &str, format: &str, options: &[&str]) -> Option<(Vec<u8>, Vec<u8>)> {
        let folder = std::env::temp_dir().join(format!("pplay-bursts-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).ok()?;
        let (plain, packed) = (folder.join("plain"), folder.join("packed"));
        let run = |arguments: &[&str], to: &std::path::Path| {
            std::process::Command::new("/usr/bin/ffmpeg")
                .args(["-v", "error", "-y"])
                .args(arguments)
                .arg(to)
                .env_remove("LD_LIBRARY_PATH")
                .status()
                .is_ok_and(|s| s.success())
        };
        let fine = run(&["-f", "lavfi", "-i", "sine=440:r=48000:d=1", "-ac", "6", "-strict", "-2", "-c:a", encoder, "-f", format], &plain)
            && run(&[&["-i", plain.to_str()?, "-c", "copy"][..], options, &["-f", "spdif"]].concat(), &packed);
        let both = fine.then(|| Some((std::fs::read(&plain).ok()?, std::fs::read(&packed).ok()?))).flatten();
        _ = std::fs::remove_dir_all(folder);
        both
    }
    /// Cuts it into packets by what each says about its length.
    fn cut(bytes: &[u8], coding: Coding) -> Vec<&[u8]> {
        let (mut all, mut at) = (vec![], 0);
        while at + 8 < bytes.len() {
            let b = &bytes[at..];
            let size = match coding {
                Coding::TrueHd => ((b[0] as usize & 15) << 8 | b[1] as usize) * 2,
                Coding::Eac3 => ((b[2] as usize & 7) << 8 | b[3] as usize) * 2 + 2,
                Coding::Ac3 => bytes[at + 2..].windows(2).position(|two| two == [0x0B, 0x77]).map_or(b.len(), |next| next + 2),
                _ => ((b[5] as usize & 3) << 12 | (b[6] as usize) << 4 | b[7] as usize >> 4) + 1,
            };
            if size == 0 || at + size > bytes.len() { break }
            all.push(&bytes[at..at + size]);
            at += size;
        }
        all
    }
    fn packed(bytes: &[u8], bits: Bits) -> (Vec<u8>, Vec<Block>) {
        let (mut packer, mut out, mut blocks) = (Packer::new(bits), vec![], vec![]);
        for (i, bytes) in cut(bytes, bits.coding).into_iter().enumerate() {
            let length = if bits.coding == Coding::TrueHd {
                40.0 / 48000.0
            } else if bits.coding == Coding::Ac3 || bits.coding == Coding::Eac3 {
                0.032
            } else {
                512.0 / 48000.0
            };
            let packet = Packet { stream: 1, at: i as f64 * length, decoded_at: 0.0, length, is_key: true, serial: 0, data: ff::Packet::from_bytes(bytes) };
            if let Some(block) = packer.give(&packet) { out.extend(block.samples.iter().flat_map(|v| ((v * FULL) as i16).to_le_bytes())); blocks.push(block) }
        }
        (out, blocks)
    }

    #[test]
    fn it_packs_as_ffmpegs_own_program_does() {
        for (name, encoder, format, id, profile, options) in [
            ("ac3", "ac3", "ac3", AVCodecID::AV_CODEC_ID_AC3, 0, &[][..]),
            ("eac3", "eac3", "eac3", AVCodecID::AV_CODEC_ID_EAC3, 0, &[]),
            ("dts", "dca", "dts", AVCodecID::AV_CODEC_ID_DTS, 20, &[]),
            ("high", "dca", "dts", AVCodecID::AV_CODEC_ID_DTS, 50, &["-dtshd_rate", "192000"]),
            ("master", "dca", "dts", AVCodecID::AV_CODEC_ID_DTS, 60, &["-dtshd_rate", "768000"]),
            ("truehd", "truehd", "truehd", AVCodecID::AV_CODEC_ID_TRUEHD, 0, &[]),
        ] {
            let Some((plain, theirs)) = made(name, encoder, format, options) else { println!("no ffmpeg that makes {name}"); continue };
            let setup = setup(id, profile);
            let bits = Bits::of(&setup).unwrap();
            let (ours, blocks) = packed(&plain, bits);
            assert!(ours.len() > 90_000 && theirs.len().abs_diff(ours.len()) <= 61440, "{name}: {} {}", ours.len(), theirs.len());
            let same = ours.iter().zip(&theirs).filter(|(a, b)| a == b).count();
            assert_eq!(same, ours.len().min(theirs.len()), "{name}");
            assert_eq!(&ours[..4], [0x72, 0xF8, 0x1F, 0x4E]);
            // Each burst lasts as long as what is in there.
            for two in blocks.windows(2) {
                assert!((two[0].at + two[0].length() - two[1].at).abs() < 0.0015, "{name}: {} {} {}", two[0].at, two[0].length(), two[1].at)
            }
            assert!(is_carrier(&blocks[0].places));
        }
    }
    #[test]
    fn truehd_waits_for_a_place_to_begin() {
        let Some((plain, _)) = made("late", "truehd", "truehd", &[]) else { return };
        let setup = setup(AVCodecID::AV_CODEC_ID_TRUEHD, 0);
        let (mut packer, list) = (Packer::new(Bits::of(&setup).unwrap()), cut(&plain, Coding::TrueHd));
        let sync = list.iter().skip(1).position(|bytes| bytes[4..8] == [0xF8, 0x72, 0x6F, 0xBA]).unwrap() + 1;
        let first = list.iter().enumerate().skip(1).find_map(|(i, bytes)| {
            packer.give(&Packet { stream: 0, at: i as f64, decoded_at: 0.0, length: 0.0, is_key: false, serial: 3, data: ff::Packet::from_bytes(bytes) })
        }).unwrap();
        assert_eq!((first.at, first.serial), (sync as f64, 3));
    }
    #[test]
    fn a_disc_may_go_on_with_another_part_of_the_film() {
        let Some((plain, _)) = made("parts", "truehd", "truehd", &[]) else { return };
        let list = cut(&plain, Coding::TrueHd);
        let whole: Vec<usize> = (0..list.len()).filter(|i| list[*i][4..8] == [0xF8, 0x72, 0x6F, 0xBA]).collect();
        assert!(whole.iter().all(|i| heard_at(list[*i]).is_some()) && whole.len() > 3);
        for i in whole.windows(2) { assert_eq!(heard_at(list[i[1]]).unwrap().wrapping_sub(heard_at(list[i[0]]).unwrap()) as usize, (i[1] - i[0]) * 40) }
        // From the middle to a place far behind, again and again. Each part begins where everything is said anew.
        let bits = Bits { coding: Coding::TrueHd, rate: 48000 };
        let (mut packer, mut count, mut blocks) = (Packer::new(bits), 0, vec![]);
        for part in [0..whole[2], whole[5]..whole[7], whole[1]..whole[4], whole[3]..whole[8]] {
            for i in part { if let Some(block) = packer.take(list[i], count as f64 / 1200.0, 0) { blocks.push(block) } count += 1 }
        }
        // The pipe always runs at the same speed, so there is as much of it as there is sound, and the marks are where they belong.
        assert!((blocks.len() as i64 - count as i64 / 24).abs() <= 1, "{} {count}", blocks.len());
        for block in &blocks {
            assert_eq!(
                (block.samples.len(), (block.samples[4] * FULL) as i16 as u16, (block.samples[4 + 30708 / 2] * FULL) as i16 as u16),
                (30720, 0x079E, 0xC3C1)
            )
        }
        for two in blocks.windows(2) {
            assert!((two[1].at - two[0].at - 0.02).abs() < 0.0015, "{} {}", two[0].at, two[1].at)
        }
    }
    #[test]
    fn nonsense_is_left_out_and_only_some_sound_is_bits() {
        let ac3 = setup(AVCodecID::AV_CODEC_ID_AC3, 0);
        let mut packer = Packer::new(Bits::of(&ac3).unwrap());
        for bytes in [&[][..], &[1, 2, 3], &[0; 4000]] { assert!(packer.take(bytes, 0.0, 0).is_none()) }
        assert_eq!(Bits::of(&setup(AVCodecID::AV_CODEC_ID_AAC, 0)), None);
        let master = Bits::of(&setup(AVCodecID::AV_CODEC_ID_DTS, 61)).unwrap();
        assert_eq!((master.link(), master.simpler().unwrap().link()), ((192000, 8), (48000, 2)));
    }
    #[test]
    fn a_pause_is_said_again_and_again() {
        let (mut to, mut phase) = ([7i16; 300], 0);
        pause_into(&mut to, 2, &mut phase);
        assert_eq!((to[0] as u16, to[1] as u16, to[2], to[64] as u16, to[63], phase), (0xF872, 0x4E1F, 3, 0xF872, 0, 300 % 64));
    }
}
