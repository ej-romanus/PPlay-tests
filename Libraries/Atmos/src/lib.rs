//! The height in Dolby TrueHD. FFmpeg gives the 7.1 version of an Atmos track and leaves the objects out. Here the
//! `truehd` crate decodes them, and they are placed on twelve speakers: 7.1 and four overhead.
//! The README has the rules for calling this from C.
#[cfg(test)]
mod film;
mod place;
mod stream;

use place::{Gains, OUT, Spot};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use stream::{Stream, Trouble};
use truehd::process::decode::DecodedAccessUnit;

#[cfg(not(panic = "unwind"))]
compile_error!("A panic has to be caught here, or it would end the app.");

const OBJECTS: usize = 16;
/// Where the objects are is said about thirty times a second. Sound from before the first time waits this long for it.
const PATIENCE: usize = 9600;
/// Far more places than a film says ahead of time. A damaged one could go on saying them without end.
const MOVES: usize = 64;
/// A packet has one unit of at most 8 KB. Much more than that is not a packet, and would take a lot of memory.
const LARGEST: i32 = 1 << 18;
/// Samples are placed this many at a time. A unit has as many.
const RUN: usize = 40;
/// The loudest sample of 24 bits, and from where on it is bent.
const FULL: f32 = 8388608.;
const KNEE: f32 = 0.9;

struct Move {
    at: u64,
    ramp: u32,
    to: [Gains; OBJECTS],
}

/// One object on its way to where it was last said to be.
#[derive(Clone, Copy, Default)]
struct Moving {
    now: Gains,
    to: Gains,
    step: Gains,
    left: u32,
}

impl Moving {
    fn add(&mut self, sound: impl Iterator<Item = i32>, mix: &mut [Gains; RUN]) {
        for (v, sum) in sound.zip(mix) {
            if self.left > 0 {
                self.left -= 1;
                if self.left == 0 {
                    self.now = self.to;
                } else {
                    for c in 0..OUT {
                        self.now[c] += self.step[c];
                    }
                }
            }
            if v != 0 {
                for c in 0..OUT {
                    sum[c] += self.now[c] * v as f32;
                }
            }
        }
    }
}

#[derive(Default)]
struct Room {
    objects: [Moving; OBJECTS],
    moves: VecDeque<Move>,
    placed: bool,
    waiting: Vec<[i32; OBJECTS]>,
    clock: u64,
    out: Vec<i32>,
    /// See `smpv_atmos_late`.
    late: usize,
}

pub struct Atmos {
    stream: Stream,
    room: Room,
    rate: u32,
    /// Stays set when a call panics, and then nothing in here can be trusted.
    busy: bool,
}

/// A little above what the film allows itself is bent instead of cut off.
fn bend(v: f32) -> f32 {
    let a = v.abs() / FULL;
    if a <= KNEE { v } else { v.signum() * (KNEE + (1. - KNEE) * ((a - KNEE) / (1. - KNEE)).tanh()) * FULL }
}

impl Room {
    fn learn(&mut self, unit: &DecodedAccessUnit, start: u64) {
        for said in &unit.oamd {
            let Some(element) = &said.object_element else { continue };
            let beds: Vec<usize> = said.program_assignment.bed_assignment.iter().flat_map(|b| b.to_index_vec()).collect();
            let fixed = said.program_assignment.beds_or_isf_count();
            let spots = said.get_damf_pos();
            for (k, update) in element.md_update_info.block_update_info.iter().enumerate() {
                let to = std::array::from_fn(|i| {
                    let Some(block) = element.object_data.get(i).and_then(|blocks| blocks.get(k)) else { return [0.; OUT] };
                    let loud = block.object_basic_info.object_gain;
                    if block.b_object_not_active || loud == i8::MIN {
                        return [0.; OUT];
                    }
                    let info = &block.object_render_info;
                    let gains = if i < fixed {
                        beds.get(i).map_or([0.; OUT], |&label| place::bed(label))
                    } else {
                        place::object(&Spot {
                            at: spots[i][k].map(|v| v as f32),
                            size: info.object_size.map(|v| v as f32),
                            distance: info.distance_factor.map(|v| v as f32),
                            zones: info.zone_constraints_idx,
                            high: info.b_enable_elevation,
                            snap: info.b_object_snap,
                        })
                    };
                    let gain = 10f32.powf(loud as f32 / 20.);
                    gains.map(|g| g * gain)
                });
                if self.moves.len() == MOVES {
                    self.moves.pop_front();
                }
                let at = start + said.evo_sample_offset + element.md_update_info.sample_offset as u64 + 32 * update.block_offset_factor_bits as u64;
                self.moves.push_back(Move { at, ramp: update.ramp_duration as u32, to });
            }
        }
    }

    fn turn(&mut self, m: &Move) {
        for (o, &to) in self.objects.iter_mut().zip(&m.to) {
            o.to = to;
            // The first place is where it has been all along.
            if !self.placed || m.ramp == 0 {
                o.now = to;
                o.left = 0;
            } else {
                o.left = m.ramp;
                o.step = std::array::from_fn(|c| (to[c] - o.now[c]) / m.ramp as f32);
            }
        }
        self.placed = true;
    }

    fn render(&mut self, mut sound: &[[i32; OBJECTS]], mut now: u64) {
        while !sound.is_empty() {
            while self.moves.front().is_some_and(|m| m.at <= now) {
                let m = self.moves.pop_front().unwrap();
                self.turn(&m);
            }
            let next = self.moves.front().map_or(RUN, |m| (m.at - now).min(RUN as u64) as usize);
            let (run, rest) = sound.split_at(next.min(sound.len()));
            let mut mix = [[0.; OUT]; RUN];
            for (i, o) in self.objects.iter_mut().enumerate() {
                o.add(run.iter().map(|s| s[i]), &mut mix);
            }
            let mix = mix[..run.len()].as_flattened_mut();
            // It is hardly ever that loud, and without asking for each sample they are done several at once.
            if mix.iter().fold(false, |loud, v| loud | (v.abs() > KNEE * FULL)) {
                mix.iter_mut().for_each(|v| *v = bend(*v));
            }
            // 24 bits, in the upper part of 32
            self.out.extend(mix.iter().map(|v| (v.round() as i32).clamp(-8388608, 8388607) * 256));
            sound = rest;
            now += run.len() as u64;
        }
    }

    /// Whether it is, or may still become, known where the objects are.
    fn play(&mut self, unit: &DecodedAccessUnit) -> bool {
        let sound = &unit.pcm_data[..unit.sample_length];
        let start = self.clock;
        self.learn(unit, start);
        self.clock += sound.len() as u64;
        if self.placed {
            self.render(sound, start);
            return true;
        }
        self.waiting.extend_from_slice(sound);
        let Some(first) = self.moves.pop_front() else {
            if self.waiting.len() < PATIENCE {
                return true;
            }
            self.waiting.clear();
            return false;
        };
        self.turn(&first);
        let held = std::mem::take(&mut self.waiting);
        self.late = held.len() - sound.len();
        self.render(&held, self.clock - held.len() as u64);
        true
    }
}

impl Atmos {
    fn new() -> Self {
        Self { stream: Stream::new(), room: Room::default(), rate: 0, busy: false }
    }

    fn feed(&mut self, data: &[u8]) -> Result<i32, Trouble> {
        self.room.out.clear();
        self.room.late = 0;
        self.stream.push(data);
        while let Some(unit) = self.stream.next()? {
            if unit.is_duplicate {
                continue;
            }
            self.rate = unit.sampling_frequency;
            // The times of the places count in this rate, and no film with objects uses another.
            if self.rate != 48000 || !self.room.play(unit) {
                return Err(Trouble::NoObjects);
            }
        }
        Ok((self.room.out.len() / OUT) as i32)
    }

    /// Samples for each channel, or -1 for a damaged packet and -2 when there are no objects in it.
    fn give(&mut self, data: &[u8]) -> i32 {
        if self.busy {
            *self = Self::new();
        }
        self.busy = true;
        let got = match self.feed(data) {
            Ok(samples) => samples,
            Err(Trouble::NoObjects) => -2,
            Err(Trouble::Damaged) => {
                // It goes on at the next place where a decoder can start.
                self.stream = Stream::new();
                self.room.moves.clear();
                self.room.waiting.clear();
                -1
            }
        };
        self.busy = false;
        got
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn smpv_atmos_open() -> *mut Atmos {
    catch_unwind(|| Box::into_raw(Box::new(Atmos::new()))).unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `a` comes from `smpv_atmos_open`, and `data` holds `size` bytes. `samples` is good until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn smpv_atmos_feed(a: *mut Atmos, data: *const u8, size: i32, samples: *mut *const i32) -> i32 {
    if a.is_null() || data.is_null() || size <= 0 || size > LARGEST {
        return -1;
    }
    let (a, data) = unsafe { (&mut *a, std::slice::from_raw_parts(data, size as usize)) };
    let got = catch_unwind(AssertUnwindSafe(|| a.give(data))).unwrap_or(-1);
    unsafe { *samples = a.room.out.as_ptr() };
    got
}

/// How many of the samples just given belong before the packet they came with.
/// # Safety
/// `a` comes from `smpv_atmos_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn smpv_atmos_late(a: *const Atmos) -> i32 {
    unsafe { a.as_ref() }.map_or(0, |a| a.room.late as i32)
}

/// # Safety
/// `a` comes from `smpv_atmos_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn smpv_atmos_rate(a: *const Atmos) -> i32 {
    unsafe { a.as_ref() }.map_or(0, |a| a.rate as i32)
}

/// # Safety
/// `a` comes from `smpv_atmos_open` and isn't used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn smpv_atmos_close(a: *mut Atmos) {
    if !a.is_null() {
        let a = AssertUnwindSafe(unsafe { Box::from_raw(a) });
        let _ = catch_unwind(move || drop(a));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use film::{Film, PLACES, RESTART, Random, UNIT};
    use stream::WITH_OBJECTS;
    use truehd::process::stream::StreamDecoder;

    /// FFmpeg's sample, if it is there.
    fn sample() -> Option<Vec<Vec<u8>>> {
        let data = std::fs::read(std::env::var("ATMOS_SAMPLE").ok()?).unwrap();
        let (mut at, mut units) = (0, vec![]);
        while at < data.len() {
            // The size of each unit is in its first bytes.
            let size = 2 * ((data[at] as usize & 15) << 8 | data[at + 1] as usize);
            units.push(data[at..at + size].to_vec());
            at += size;
        }
        Some(units)
    }

    fn loudness(samples: impl Iterator<Item = f64>) -> f64 {
        10. * samples.map(|v| v * v).sum::<f64>().log10()
    }

    fn keeps_time_and_loudness(units: &[Vec<u8>]) {
        let (mut a, mut out) = (Atmos::new(), vec![]);
        for (n, unit) in units.iter().enumerate() {
            let got = a.give(unit) as usize;
            // What comes out ends where the unit ends.
            assert!(got == 0 || got == a.room.late + UNIT, "unit {n} gave {got} with {} late", a.room.late);
            out.extend_from_slice(&a.room.out);
            assert!(got == 0 || out.len() / OUT == (n + 1) * UNIT);
        }
        assert_eq!(out.len() / OUT, units.len() * UNIT);
        // The loudness of all speakers together is that of all objects together, as the crate's own decoder gives them.
        let frames = StreamDecoder::for_presentation(WITH_OBJECTS).unwrap().push_bytes(&units.concat()).unwrap();
        let objects = frames.iter().flat_map(|f| f.presentations.get(WITH_OBJECTS).unwrap().decoded.pcm_data.iter().flatten());
        let db = loudness(out.iter().map(|&v| v as f64 / 256.)) - loudness(objects.map(|&v| v as f64));
        assert!(db.abs() < 0.5, "{db} dB");
    }

    #[test]
    fn a_film_keeps_time_and_loudness() {
        keeps_time_and_loudness(&Film::new(1).take(1200).collect::<Vec<_>>());
    }

    #[test]
    fn the_sample_keeps_time_and_loudness() {
        let Some(units) = sample() else { return };
        keeps_time_and_loudness(&units);
        // It has a bass channel, seven objects around and four above.
        let mut a = Atmos::new();
        units.iter().for_each(|u| assert!(a.give(u) >= 0));
        for (i, o) in a.room.objects.iter().enumerate().take(12) {
            let above: f32 = o.to[8..].iter().map(|v| v * v).sum();
            assert!(if i < 8 { above < 1e-6 } else { above > 0.9 }, "object {i}: {:?}", o.to);
        }
        assert!((a.room.objects[0].to[3] - 1.).abs() < 1e-6);
    }

    #[test]
    fn it_starts_anywhere() {
        let units: Vec<_> = Film::new(2).take(600).collect();
        let (mut whole, mut part) = (Atmos::new(), Atmos::new());
        for (n, unit) in units.iter().enumerate() {
            whole.give(unit);
            if n < 30 {
                continue;
            }
            let got = part.give(unit);
            // It waits for the next restart, and then for the next time the places are said.
            assert_eq!(got > 0, n as u64 >= RESTART.next_multiple_of(PLACES) + 3, "unit {n}");
            // By then nothing is on its way from an earlier place.
            if n > 300 {
                let far = whole.room.out.iter().zip(&part.room.out).map(|(a, b)| (a - b).abs() / 256).max();
                assert!(far <= Some(1), "unit {n}: {far:?}");
            }
        }
    }

    #[test]
    fn it_says_when_there_are_no_objects() {
        assert_eq!(Atmos::new().give(truehd::process::EXAMPLE_DATA), -2);
        let mut a = Atmos::new();
        let first = Film::without_places(3).take(1200).position(|unit| a.give(&unit) == -2);
        assert_eq!(first, Some(PATIENCE / UNIT - 1));
        assert!(a.room.waiting.len() < PATIENCE);
    }

    #[test]
    fn it_goes_on_after_a_panic() {
        let (mut a, mut fresh) = (Atmos::new(), Atmos::new());
        Film::new(4).take(200).for_each(|unit| assert!(a.give(&unit) >= 0));
        a.busy = true;
        for unit in Film::new(5).take(200) {
            assert_eq!(a.give(&unit), fresh.give(&unit));
            assert_eq!(a.room.out, fresh.room.out);
        }
    }

    #[test]
    fn damage_is_survived() {
        let sound: Vec<_> = Film::new(6).take(2 * RESTART as usize).collect();
        let mut random = Random(7);
        for round in 0..150 {
            // Nonsense under correct checksums, and then wrong bytes in pieces of any size.
            let mut units: Vec<_> = Film::damaged(round, 30 << (round % 10)).take(200).collect();
            let mut data = sound.concat();
            for _ in 0..round {
                let at = random.below(data.len() as u64) as usize;
                data[at] = random.next() as u8;
            }
            units.extend(data.chunks(1 + 20 * round as usize).map(Vec::from));

            let a = smpv_atmos_open();
            let mut samples = std::ptr::null();
            let mut feed = |unit: &Vec<u8>| unsafe { smpv_atmos_feed(a, unit.as_ptr(), unit.len() as i32, &mut samples) };
            for unit in &units {
                feed(unit);
                let room = unsafe { &(*a).room };
                assert!(room.moves.len() <= MOVES && room.waiting.len() < PATIENCE);
            }
            let good: i32 = sound.iter().map(|unit| feed(unit).max(0)).sum();
            assert!(good >= RESTART as i32 * UNIT as i32, "only {good} samples after round {round}");
            unsafe { smpv_atmos_close(a) };
        }
    }

    /// How long each second of sound takes, and a number that changes with any sample of it:
    /// `cargo test --release -- cost --ignored --nocapture`
    #[test]
    #[ignore]
    fn cost() {
        let units: Vec<_> = Film::new(1).take(20 * 1200).collect();
        let (mut best, mut sum) = (f64::MAX, 0);
        for _ in 0..5 {
            let mut a = Atmos::new();
            sum = 0u64;
            let start = std::time::Instant::now();
            for unit in &units {
                assert!(a.give(unit) >= 0);
                sum = a.room.out.iter().fold(sum, |sum, &v| sum.wrapping_mul(31).wrapping_add(v as u64));
            }
            best = best.min(start.elapsed().as_secs_f64());
        }
        println!("{:.2} ms for each second, {sum:x}", best * 50.);
    }
}
