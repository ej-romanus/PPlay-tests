//! Packets of a film's sound to samples, without holes. Port of `Engine/Apple/SoundConvert.h` and `SoundHeight.h`, without storing it again.

use std::collections::VecDeque;
use std::ffi::c_int;
use std::sync::Arc;

use pplay_reel::ff::{self, CodecContext, Given, Stream, ffi};
use pplay_reel::{Block, Fault, Packet, Place, Seconds, Serial};
use ffi::{AVChannel as Channel, AVChannelOrder as Order, AVCodecID as Id, AVSampleFormat as Format};

use crate::height::{self, Atmos, Fed, Height, Joc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundWish { /// Atmos and DTS:X come out with their speakers overhead. Without it there is their 7.1 or 5.1, for a fraction of the work.
    pub height: bool }
impl Default for SoundWish { fn default() -> SoundWish { SoundWish { height: true } } }

/// Further ahead than this the time is wrong, and that much silence could fill the memory.
const LONGEST_QUIET: i64 = 70;
/// Blocks are at least this part of a second. TrueHD comes in 1200 packets a second, and whoever takes them would wake for each.
const PART: i64 = 50;

/// Whether a track has speakers overhead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Known { NotYet, Yes, No }

enum Made { Sound(Block), /// So much silence, from a sample on.
    Quiet { from: i64, count: i64, rate: u32, places: Arc<[Place]> } }

/// One film's sound stream.
pub struct Sounds {
    stream: Stream,
    wish: SoundWish,
    plain: CodecContext,
    frame: ff::Frame,
    tall: Option<Height>,
    known: Known,
    /// Packets that gave no sound, since the last one that did. The ordinary decoder gets them if there turns out to be no height.
    unheard: Vec<(Seconds, ff::Packet)>,
    /// DTS:X: those decoded since a jump, which are built on sound from before it at first.
    decoded: u32,
    /// Libraries/DTSX's change to FFmpeg is in the one that is there, and not FFmpeg's own.
    has_heights_option: bool,
    todo: VecDeque<Option<Packet>>,
    serial: Serial, is_fresh: bool, next_goal: Option<Seconds>, has_ended: bool,
    rate: u32, places: Arc<[Place]>,
    /// Ready to go, and the samples of the next block. Those begin at `from` and are counted from the film's start.
    ready: VecDeque<Made>, held: Vec<f32>, from: i64,
    /// Where the next packet's sound belongs, if there is no hole.
    next: i64, is_going: bool, begins: Option<Seconds>,
    /// For a frame's or a packet's samples, used again and again.
    scratch: Vec<f32>, wide: Vec<f32>,
    damaged: u32,
}

impl Sounds {
    pub fn open(stream: &Stream, wish: SoundWish) -> Result<Sounds, Fault> {
        ff::is_ready()?;
        let plain = Sounds::decoder(stream, wish)?;
        // SAFETY: a decoder that is open has its own options, or none.
        let has_heights_option = stream.codec() == Id::AV_CODEC_ID_DTS && unsafe { !ffi::av_opt_find((*plain.as_ptr()).priv_data, c"x_heights".as_ptr(), std::ptr::null(), 0, 0).is_null() };
        Ok(Sounds { stream: stream.clone(), wish, plain, frame: ff::Frame::new(), tall: None, known: Known::NotYet, unheard: Vec::new(), decoded: 0, has_heights_option, todo: VecDeque::new(), serial: 0, is_fresh: true,
            next_goal: None, has_ended: false, rate: 0, places: Arc::new([]), ready: VecDeque::new(), held: Vec::new(), from: 0, next: 0, is_going: false, begins: None, scratch: Vec::new(), wide: Vec::new(), damaged: 0 })
    }

    fn decoder(stream: &Stream, wish: SoundWish) -> Result<CodecContext, Fault> {
        let wrong = |error| ff::fault(error, stream.codec_name());
        let mut context = CodecContext::new(stream).map_err(wrong)?;
        let raw = context.raw_mut();
        raw.thread_count = 1;
        // Of three, FFmpeg takes the last for the bass, and the voices would be there. In films it is the middle.
        // SAFETY: the layout is the context's own, and was made by FFmpeg.
        unsafe { if raw.ch_layout.nb_channels == 3 && raw.ch_layout.order == Order::AV_CHANNEL_ORDER_UNSPEC { ffi::av_channel_layout_from_mask(&mut raw.ch_layout, 0b111); } }
        // Whichever of the two changes is in this FFmpeg: without a wish for height nothing of it is decoded.
        if stream.codec() == Id::AV_CODEC_ID_DTS {
            // SAFETY: options of the decoder's own, which answers an error to what it doesn't know.
            unsafe {
                if wish.height { ffi::av_opt_set_int(raw.priv_data, c"x_heights".as_ptr(), 1, 0); }
                else if !ffi::av_opt_find(raw.priv_data, c"downmix".as_ptr(), std::ptr::null(), 0, 0).is_null() { ffi::av_opt_set(raw.priv_data, c"downmix".as_ptr(), c"7.1".as_ptr(), 0); }
            }
        }
        context.open(None).map_err(wrong)?;
        Ok(context)
    }

    /// Packets of this stream, in the file's order. `None` at the end.
    pub fn give(&mut self, packet: Option<Packet>) -> Result<(), Fault> {
        if let Some(packet) = &packet {
            // Somebody jumped and didn't say so.
            if !self.is_fresh && (packet.serial != self.serial || self.has_ended) { let goal = self.next_goal; self.clear(); self.begins = goal }
            (self.serial, self.is_fresh, self.next_goal) = (packet.serial, false, None);
        } else { self.has_ended = true }
        self.todo.push_back(packet);
        Ok(())
    }

    /// The next piece of sound. Each begins where the one before ended, whatever the film's packets do. `None`: it needs more, or the film is over.
    pub fn take(&mut self) -> Result<Option<Block>, Fault> {
        loop {
            if let Some(block) = self.pop() { return Ok(Some(block)) }
            let Some(next) = self.todo.pop_front() else { return Ok(None) };
            match next { Some(packet) => self.decode(packet), None => self.finish() }
        }
    }

    /// For a jump: forgets all that it was given.
    pub fn clear(&mut self) {
        self.plain.clear();
        // It begins again at the next place where it can. Also one that was given up in the last scene.
        self.tall = None;
        for list in [&mut self.held, &mut self.scratch] { list.clear() }
        (self.unheard, self.decoded, self.begins, self.next_goal) = (Vec::new(), 0, None, None);
        self.todo.clear();
        self.ready.clear();
        (self.is_fresh, self.has_ended, self.is_going, self.damaged) = (true, false, false, 0);
    }
    /// Sound begins at this moment to the sample: what is before it is decoded and left out, and where the film's begins later there is silence until then. Called after
    /// [`Sounds::clear`], before the first packet. Without it sound begins with the first packet. Packets from a little before it make its first moments exact.
    pub fn skip_until(&mut self, at: Option<Seconds>) { if self.is_fresh { self.begins = at } else { self.next_goal = at } }

    /// Whether the track has sounds overhead that come out with their places, as far as anybody knows by now.
    pub fn has_height(&self) -> bool { self.known == Known::Yes }
    /// Packets that gave nothing, since the last jump.
    pub fn damaged(&self) -> u32 { self.damaged }

    // Decoding

    fn decode(&mut self, packet: Packet) {
        if self.tall.is_none() && self.wish.height && self.known != Known::No && self.unheard.is_empty() {
            self.tall = match self.stream.codec() {
                Id::AV_CODEC_ID_TRUEHD => Atmos::new().map(Height::Atmos),
                // FFmpeg's own decoder looks at the first packet, and says whether there is more in it than that decoder gives.
                Id::AV_CODEC_ID_EAC3 if self.known == Known::Yes || self.has_joc(&packet.data) => Joc::new().map(Height::Joc),
                _ => None,
            };
        }
        let Some(tall) = &mut self.tall else { return self.decode_plain(packet.at, &packet.data) };
        let mut samples = std::mem::take(&mut self.scratch);
        samples.clear();
        match tall.feed(packet.data.bytes(), &mut samples) {
            Fed::Sound { from } => {
                self.known = Known::Yes;
                self.unheard.clear();
                let at = (packet.at * f64::from(height::RATE)).round() as i64 + from;
                self.be(height::RATE, &height::PLACES);
                self.add(&samples, Some(at));
            }
            fed => {
                self.unheard.push((packet.at, packet.data));
                let most = if self.known == Known::Yes { tall.patience() } else { tall.start() };
                if fed == Fed::Flat || self.unheard.len() as u32 >= most { self.go_flat() }
            }
        }
        self.scratch = samples;
    }
    /// The ordinary decoder goes on, from the last packet that was heard.
    fn go_flat(&mut self) {
        if self.known == Known::NotYet { self.known = Known::No }
        self.tall = None;
        self.plain.clear();
        let packets = std::mem::take(&mut self.unheard);
        for (at, packet) in &packets { self.decode_plain(*at, packet) }
        // Until the next jump. Something has to be in here for that, and it is never used.
        if self.known == Known::Yes { self.unheard.push((0.0, ff::Packet::new())) }
    }

    fn has_joc(&mut self, packet: &ff::Packet) -> bool {
        let is_told = |profile: c_int| profile == ffi::AV_PROFILE_EAC3_DDP_ATMOS as c_int;
        if !is_told(self.stream.setup.raw().profile) {
            if self.plain.give(Some(packet)).is_ok() { while let Ok(Given::Done) = self.plain.take(&mut self.frame) {} }
            let found = is_told(self.plain.raw().profile);
            self.plain.clear();
            if !found { self.known = Known::No; return false }
        }
        true
    }

    fn decode_plain(&mut self, at: Seconds, packet: &ff::Packet) {
        if packet.is_empty() { return }
        if self.plain.give(Some(packet)).is_err() { self.damaged += 1; return }
        self.drain(Some(at));
    }
    /// - `at`: when the packet says that it begins, for a decoder that loses it.
    fn drain(&mut self, at: Option<Seconds>) {
        let mut is_first = true;
        let mut before = None;
        loop {
            match self.plain.take(&mut self.frame) {
                Ok(Given::Done) => {}
                Ok(_) => return,
                // What is broken inside is one packet less, and the next has its own time.
                Err(_) => { self.damaged += 1; return }
            }
            let time = self.frame.time().and_then(|time| self.stream.seconds(time));
            // Several pieces of one packet follow each other, and all can have its time.
            let time = if time == before && !is_first { None } else { before = time; time.or(at.filter(|_| is_first)) };
            is_first = false;
            let frame = std::mem::take(&mut self.frame);
            self.heard(&frame, time);
            self.frame = frame;
        }
    }

    /// A piece that FFmpeg decoded.
    fn heard(&mut self, frame: &ff::Frame, time: Option<Seconds>) {
        let raw = frame.raw();
        let (count, rate) = (raw.nb_samples.max(0) as usize, raw.sample_rate);
        // SAFETY: the layout is the frame's own.
        let mut places = unsafe { places(&raw.ch_layout) };
        if count == 0 || places.is_empty() || !(1000..=768_000).contains(&rate) { return }
        let mut samples = std::mem::take(&mut self.scratch);
        samples.clear();
        // SAFETY: a decoded frame has so many samples of each channel in this format.
        if !unsafe { read(raw, count, places.len(), &mut samples) } { self.damaged += 1; self.scratch = samples; return }
        if self.stream.codec() == Id::AV_CODEC_ID_DTS && places.iter().any(|place| place.is_high()) {
            self.known = Known::Yes;
            if self.has_heights_option && !self.take_out_height(&places, &mut samples) { for (v, place) in samples.iter_mut().zip(places.iter().cycle()) { if place.is_high() { *v = 0.0 } } }
            // These are built on sound from before a jump, which a new decoder doesn't have, and would crackle.
            if self.decoded < 2 { samples.fill(0.0) }
        }
        self.decoded = self.decoded.saturating_add(1);
        // All of such a film has the same places in one order. In a scene without height, or when it had to be given up, there is nothing overhead.
        if self.known == Known::Yes && *places != height::PLACES && places.iter().all(|place| !place.is_high() || height::PLACES.contains(place)) {
            let from = onto_twelve(&places);
            self.wide.clear();
            for moment in samples.chunks_exact(places.len()) { self.wide.extend(from.iter().map(|from| from.map_or(0.0, |from| moment[from]))) }
            std::mem::swap(&mut samples, &mut self.wide);
            places = height::PLACES.into();
        }
        self.be(rate as u32, &places);
        self.add(&samples, time.map(|time| (time * f64::from(rate)).round() as i64));
        self.scratch = samples;
    }

    /// Players without height hear it from the speaker below, where the encoder put it too, so it is taken out there again. How loud goes by the kind of DTS:X, and the
    /// film doesn't say it. False when nobody has measured it. Only for the change to FFmpeg in `Libraries/DTSX`: FFmpeg's own does this itself, for ordinary films.
    fn take_out_height(&self, places: &[Place], samples: &mut [f32]) -> bool {
        let mut kind = 0;
        // SAFETY: a number of the decoder's own.
        if unsafe { ffi::av_opt_get_int((*self.plain.as_ptr()).priv_data, c"x_presentation".as_ptr(), 0, &mut kind) } < 0 { return false }
        let gain = match kind { 1 | 0xD1 | 0xD3 => 23170.0 / 32768.0, 0xD0 => 1.0, _ => return false };
        let at = |place: Place| places.iter().position(|one| *one == place);
        let pairs: Vec<(usize, usize)> = [(Place::TopFrontLeft, Place::Left), (Place::TopFrontRight, Place::Right), (Place::TopBackLeft, Place::BackLeft), (Place::TopBackRight, Place::BackRight)].into_iter()
            .filter_map(|(high, below)| Some((at(high)?, at(below)?))).collect();
        for moment in samples.chunks_exact_mut(places.len()) { for (high, below) in &pairs { moment[*below] = (moment[*below] - moment[*high] * gain).clamp(-1.0, 1.0) } }
        true
    }

    fn finish(&mut self) {
        // Too short a film to know whether it has height.
        if self.known == Known::NotYet && !self.unheard.is_empty() { self.go_flat() }
        if let Some(tall) = &mut self.tall {
            let mut samples = std::mem::take(&mut self.scratch);
            samples.clear();
            tall.finish(&mut samples);
            if self.is_going { self.add(&samples, None) }
            self.scratch = samples;
        } else if self.plain.give(None).is_ok() { self.drain(None) }
        self.flush();
    }

    // Times

    /// From here on sound has this rate and these places.
    fn be(&mut self, rate: u32, places: &[Place]) {
        if self.rate == rate && *self.places == *places { return }
        self.flush();
        if self.rate != rate && self.rate > 0 {
            let other = |sample: i64| (sample as f64 * f64::from(rate) / f64::from(self.rate)).round() as i64;
            (self.from, self.next) = (other(self.from), other(self.next));
        }
        if *self.places != *places { self.places = places.into() }
        self.rate = rate;
    }
    fn end(&self) -> i64 { self.from + (self.held.len() / self.places.len().max(1)) as i64 }

    /// - `at`: where its time says it begins, in samples. `None`: after the one before.
    fn add(&mut self, samples: &[f32], at: Option<i64>) {
        let (rate, wide) = (i64::from(self.rate), self.places.len());
        let got = (samples.len() / wide.max(1)) as i64;
        if got == 0 { return }
        // Whole milliseconds are all the file says, and encoders jitter.
        let slack = rate / 50;
        let begins = self.begins.map(|begins| (begins.max(0.0) * rate as f64).round() as i64);
        let mut said = at.unwrap_or(self.next);
        if !self.is_going {
            let begins = begins.unwrap_or(said.max(0));
            if said - begins > rate * LONGEST_QUIET { return }
            (self.is_going, self.from, self.next) = (true, begins, said);
            self.quiet(said);
        } else {
            // So far off in either direction the time is wrong.
            if (said - self.next).abs() > rate * LONGEST_QUIET { said = self.next }
            // Players lose their place over a hole, so there is silence instead.
            if (said - self.next).abs() > slack { self.next = said; self.quiet(said) }
        }
        // Before the beginning, or already there.
        let skip = (self.end() - self.next).clamp(0, got);
        self.next += got;
        self.held.extend_from_slice(&samples[skip as usize * wide..]);
        if (self.held.len() / wide) as i64 >= rate / PART { self.flush() }
    }
    fn quiet(&mut self, to: i64) {
        let count = to - self.end();
        if count <= 0 { return }
        self.flush();
        self.ready.push_back(Made::Quiet { from: self.from, count, rate: self.rate, places: self.places.clone() });
        self.from += count;
    }
    fn flush(&mut self) {
        if self.held.is_empty() { return }
        let (from, end) = (self.from, self.end());
        // The next block has about as many.
        let about = self.held.len();
        let samples = std::mem::replace(&mut self.held, Vec::with_capacity(about));
        self.ready.push_back(Made::Sound(Block { at: from as f64 / f64::from(self.rate), serial: self.serial, rate: self.rate, places: self.places.clone(), samples }));
        self.from = end;
    }
    fn pop(&mut self) -> Option<Block> {
        let serial = self.serial;
        if let Some(Made::Quiet { from, count, rate, places }) = self.ready.front_mut() {
            // A long silence comes in pieces, or it would take as much memory as it is long.
            let part = (*count).min(i64::from(*rate) / 4).max(1);
            let block = Block { at: *from as f64 / f64::from(*rate), serial, rate: *rate, places: places.clone(), samples: vec![0.0; part as usize * places.len()] };
            (*from, *count) = (*from + part, *count - part);
            if *count <= 0 { self.ready.pop_front(); }
            return Some(block);
        }
        match self.ready.pop_front() { Some(Made::Sound(block)) => Some(block), _ => None }
    }
}

/// Where each of the twelve places gets its sound from, in a film that has some of them.
fn onto_twelve(places: &[Place]) -> [Option<usize>; 12] {
    let at = |place: Place| places.iter().position(|one| *one == place);
    let mut from = height::PLACES.map(at);
    if places.len() == 1 { from = [None; 12]; from[2] = Some(0) }
    // A single pair behind the listener belongs at the sides, whatever the film calls it.
    if from[4].is_none() && from[5].is_none() { from.swap(4, 6); from.swap(5, 7) }
    from
}

/// Which speaker each channel belongs to. The ordinary ones where nobody says it.
///
/// SAFETY: a layout that FFmpeg made.
unsafe fn places(layout: &ffi::AVChannelLayout) -> Arc<[Place]> {
    use Place::*;
    let count = layout.nb_channels.clamp(0, 64) as usize;
    const KNOWN: [Place; 18] = [Left, Right, Centre, Low, BackLeft, BackRight, LeftOfCentre, RightOfCentre, BackCentre, SideLeft, SideRight, TopCentre, TopFrontLeft, TopFrontCentre, TopFrontRight, TopBackLeft, TopBackCentre, TopBackRight];
    let named = |channel: Channel::Type| match channel {
        0..=17 => KNOWN[channel as usize],
        Channel::AV_CHAN_STEREO_LEFT | Channel::AV_CHAN_BINAURAL_LEFT | Channel::AV_CHAN_WIDE_LEFT => Left,
        Channel::AV_CHAN_STEREO_RIGHT | Channel::AV_CHAN_BINAURAL_RIGHT | Channel::AV_CHAN_WIDE_RIGHT => Right,
        Channel::AV_CHAN_SURROUND_DIRECT_LEFT | Channel::AV_CHAN_SIDE_SURROUND_LEFT => SideLeft,
        Channel::AV_CHAN_SURROUND_DIRECT_RIGHT | Channel::AV_CHAN_SIDE_SURROUND_RIGHT => SideRight,
        Channel::AV_CHAN_LOW_FREQUENCY_2 => Low,
        Channel::AV_CHAN_TOP_SIDE_LEFT | Channel::AV_CHAN_TOP_SURROUND_LEFT => TopSideLeft,
        Channel::AV_CHAN_TOP_SIDE_RIGHT | Channel::AV_CHAN_TOP_SURROUND_RIGHT => TopSideRight,
        _ => Other,
    };
    match layout.order {
        Order::AV_CHANNEL_ORDER_NATIVE | Order::AV_CHANNEL_ORDER_CUSTOM => (0..count as u32).map(|place| named(unsafe { ffi::av_channel_layout_channel_from_index(layout, place) })).collect(),
        _ => match count {
            1 => [Centre].into(),
            2 => [Left, Right].into(),
            3 => [Left, Right, Centre].into(),
            4 => [Left, Right, BackLeft, BackRight].into(),
            5 => [Left, Right, Centre, BackLeft, BackRight].into(),
            6 => [Left, Right, Centre, Low, BackLeft, BackRight].into(),
            7 => [Left, Right, Centre, Low, BackCentre, SideLeft, SideRight].into(),
            8 => [Left, Right, Centre, Low, BackLeft, BackRight, SideLeft, SideRight].into(),
            _ => vec![Other; count].into(),
        },
    }
}

/// All places of a moment together, from -1 to 1. False for a format that no sound of a film has.
///
/// SAFETY: a frame with so many samples and channels of its format.
unsafe fn read(raw: &ffi::AVFrame, count: usize, wide: usize, into: &mut Vec<f32>) -> bool {
    unsafe fn take<T: Copy>(raw: &ffi::AVFrame, is_planar: bool, count: usize, wide: usize, into: &mut Vec<f32>, number: impl Fn(T) -> f32) {
        into.resize(count * wide, 0.0);
        unsafe {
            if !is_planar {
                for (to, from) in into.iter_mut().zip(std::slice::from_raw_parts((*raw.extended_data).cast::<T>(), count * wide)) { *to = number(*from) }
                return;
            }
            for channel in 0..wide {
                let from = std::slice::from_raw_parts((*raw.extended_data.add(channel)).cast::<T>(), count);
                for (moment, v) in into.chunks_exact_mut(wide).zip(from) { moment[channel] = number(*v) }
            }
        }
    }
    let format = raw.format as Format::Type;
    let is_planar = unsafe { ffi::av_sample_fmt_is_planar(format) } != 0;
    unsafe {
        if (0..if is_planar { wide } else { 1 }).any(|channel| (*raw.extended_data.add(channel)).is_null()) { return false }
        match format {
            Format::AV_SAMPLE_FMT_U8 | Format::AV_SAMPLE_FMT_U8P => take(raw, is_planar, count, wide, into, |v: u8| (f32::from(v) - 128.0) / 128.0),
            Format::AV_SAMPLE_FMT_S16 | Format::AV_SAMPLE_FMT_S16P => take(raw, is_planar, count, wide, into, |v: i16| f32::from(v) / 32768.0),
            Format::AV_SAMPLE_FMT_S32 | Format::AV_SAMPLE_FMT_S32P => take(raw, is_planar, count, wide, into, |v: i32| v as f32 / 2147483648.0),
            Format::AV_SAMPLE_FMT_S64 | Format::AV_SAMPLE_FMT_S64P => take(raw, is_planar, count, wide, into, |v: i64| v as f32 / 9223372036854775808.0),
            // Nonsense in a broken file would be a bang, or silence in every filter after it.
            Format::AV_SAMPLE_FMT_FLT | Format::AV_SAMPLE_FMT_FLTP => take(raw, is_planar, count, wide, into, |v: f32| if v.is_finite() { v.clamp(-8.0, 8.0) } else { 0.0 }),
            Format::AV_SAMPLE_FMT_DBL | Format::AV_SAMPLE_FMT_DBLP => take(raw, is_planar, count, wide, into, |v: f64| if v.is_finite() { v.clamp(-8.0, 8.0) as f32 } else { 0.0 }),
            _ => return false,
        }
    }
    true
}
