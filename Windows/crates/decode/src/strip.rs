//! Small pictures for the timeline and for chapters, apart from the film that plays. Port of `Engine/PreviewDecoder.mm`, with a decoder of its own on the processor: one
//! picture that stands by itself for each place, and nothing else. When which picture is wanted is up to the caller, and so is the thread, which should be one of little
//! importance.

use std::time::{Duration, Instant};

use pplay_reel::ff::{self, CodecContext, Given, Stream, ffi};
use pplay_reel::{Fault, Matrix, Packet, Seconds, Stop, Transfer};
use ffi::{AVCodecID as Id, AVColorRange as Range, AVColorSpace as Space, AVPixelFormat as Format};

use crate::{dolby, pixels, sdr};

/// A second way into the film, which the one that plays knows nothing of. The film's own reader fits it with a few lines.
pub trait Tape {
    /// The film's pictures. All else isn't read.
    fn stream(&self) -> &Stream;
    /// To the last picture before this moment that stands by itself.
    fn jump(&mut self, to: Seconds) -> Result<(), Fault>;
    /// The next packet of the pictures. `None` at the end.
    /// - `until`: nobody waits longer than this. Then it is `Fault::Silent`.
    fn next(&mut self, until: Instant) -> Result<Option<Packet>, Fault>;
}

/// A picture as it is shown: upright, in sRGB, and every dot as wide as it is high.
#[derive(Clone, Debug, PartialEq)]
pub struct Small { /// Where it is in the film, which is a little before what was asked for.
    pub at: Seconds, pub width: u32, pub height: u32, /// Four bytes for each dot, without gaps between rows. The fourth is 255.
    pub bgra: Vec<u8> }

/// As wide as the Swift app has them, which is enough for the largest in the strip.
pub const WIDTH: u32 = 480;
/// For one picture, with all its waiting.
const LONGEST: Duration = Duration::from_secs(8);
/// Packets after the first, if that one alone gives nothing.
const MOST: usize = 32;

/// What makes them. It opens the film with the first picture, and keeps it open for the next ones.
pub struct Strip<T, Open> { open: Open, width: u32, stop: Stop, reel: Option<Reel<T>>, is_hopeless: bool }
struct Reel<T> { tape: T, decoder: CodecContext, turner: pixels::Turner, /// For its brightest light, which hardly ever changes in a film.
    mapper: Option<(bool, f64, sdr::Mapper)> }

impl<T: Tape, Open: FnMut(Seconds) -> Result<T, Fault>> Strip<T, Open> {
    /// - `open`: gives the film, to be read from about this moment on.
    /// - `width`: of a picture that isn't turned, at most.
    pub fn new(open: Open, width: u32, stop: Stop) -> Strip<T, Open> { Strip { open, width: width.clamp(16, 4096), stop, reel: None, is_hopeless: false } }

    /// The film's pictures can't be shown here, and asking for more is useless.
    pub fn is_hopeless(&self) -> bool { self.is_hopeless }

    /// The picture for this moment. `None` when there is none to be had: the next one starts with a new connection then.
    pub fn picture(&mut self, at: Seconds) -> Option<Small> {
        if self.stop.is_on() || self.is_hopeless || !at.is_finite() { return None }
        let until = Instant::now() + LONGEST;
        let made = self.make(at.max(0.0), until);
        match made {
            Ok(small) => small,
            Err(fault) => {
                if fault != Fault::Stopped { log::debug!("no small picture at {at:.0} s: {fault}") }
                self.reel = None;
                None
            }
        }
    }

    fn make(&mut self, at: Seconds, until: Instant) -> Result<Option<Small>, Fault> {
        let mut reel = match self.reel.take() { Some(reel) => reel, None => Reel::new((self.open)(at)?)? };
        // Its colours only make sense with what is left out here.
        if dolby::setup(reel.tape.stream()).is_some_and(|about| about.dv_profile == 5 || (about.dv_profile == 10 && about.dv_bl_signal_compatibility_id == 0)) { self.is_hopeless = true; return Ok(None) }
        reel.tape.jump(at)?;
        let Some(frame) = reel.first(&self.stop, until)? else { return Err(Fault::Unreadable("nothing to see".into())) };
        let small = reel.small(frame, self.width)?;
        self.reel = Some(reel);
        Ok(Some(small))
    }
}

impl<T: Tape> Reel<T> {
    fn new(tape: T) -> Result<Reel<T>, Fault> {
        ff::is_ready()?;
        let stream = tape.stream();
        let wrong = |error| ff::fault(error, stream.codec_name());
        // FFmpeg's own for AV1 needs a card.
        let mut decoder = match stream.codec() { Id::AV_CODEC_ID_AV1 => CodecContext::named(stream, "libdav1d").or_else(|_| CodecContext::new(stream)), _ => CodecContext::new(stream) }.map_err(wrong)?;
        let raw = decoder.raw_mut();
        // Several pictures at once are no use when only one is wanted.
        (raw.thread_count, raw.thread_type) = (2, ffi::FF_THREAD_SLICE as _);
        raw.skip_loop_filter = ffi::AVDiscard::AVDISCARD_ALL;
        decoder.open(None).map_err(wrong)?;
        Ok(Reel { tape, decoder, turner: pixels::Turner::default(), mapper: None })
    }

    fn next(&mut self, stop: &Stop, until: Instant) -> Result<Option<Packet>, Fault> {
        stop.check()?;
        if Instant::now() >= until { return Err(Fault::Silent) }
        self.tape.next(until)
    }

    /// The first picture from here on.
    fn first(&mut self, stop: &Stop, until: Instant) -> Result<Option<ff::Frame>, Fault> {
        let mut first = None;
        for _ in 0..MOST { match self.next(stop, until)? { Some(packet) if packet.is_key => { first = Some(packet); break } Some(_) => {} None => break } }
        let Some(first) = first else { return Ok(None) };
        // By itself, so that nothing after it is read.
        self.decoder.clear();
        let mut frame = ff::Frame::new();
        if self.decoder.give(Some(&first.data)).is_ok() && self.decoder.give(None).is_ok() && matches!(self.decoder.take(&mut frame), Ok(Given::Done)) { return Ok(Some(frame)) }
        self.decoder.clear();
        let mut packet = Some(first);
        for _ in 0..MOST {
            // A broken one may be followed by a whole one.
            let _ = self.decoder.give(packet.as_ref().map(|packet| &packet.data));
            if matches!(self.decoder.take(&mut frame), Ok(Given::Done)) { return Ok(Some(frame)) }
            if packet.is_none() { break }
            packet = self.next(stop, until)?;
        }
        Ok(None)
    }

    fn small(&mut self, mut frame: ff::Frame, most: u32) -> Result<Small, Fault> {
        let stream = self.tape.stream();
        let at = frame.time().and_then(|time| stream.seconds(time)).unwrap_or(0.0);
        let (turns, is_mirrored) = pixels::turns_of(&frame, &stream.setup);
        let is_rgb = pixels::is_rgb(frame.raw().format);
        let colour = pixels::colour(frame.raw(), stream.setup.raw(), is_rgb);
        let light = pixels::light(&frame, &stream.setup);
        let (wide, high) = (f64::from(frame.raw().width) * pixels::dot(frame.raw(), stream.dot), f64::from(frame.raw().height));
        if !(wide >= 1.0 && high >= 1.0) { return Err(Fault::Unreadable("a picture without a size".into())) }
        let width = (wide.min(f64::from(most)) / 2.0).round().max(1.0) * 2.0;
        let height = (width * high / wide / 2.0).round().clamp(1.0, 2048.0) * 2.0;
        // FFmpeg has to know what the numbers are, also where the film doesn't say it. Light and primaries it leaves alone, as both pictures say the same.
        let raw = frame.raw_mut();
        if !is_rgb {
            raw.colorspace = match colour.matrix {
                Matrix::Bt601 => Space::AVCOL_SPC_SMPTE170M, Matrix::Smpte240 => Space::AVCOL_SPC_SMPTE240M, Matrix::Fcc => Space::AVCOL_SPC_FCC, Matrix::Bt2020 | Matrix::Bt2020Constant => Space::AVCOL_SPC_BT2020_NCL,
                Matrix::Bt709 => Space::AVCOL_SPC_BT709, _ => raw.colorspace,
            };
            raw.color_range = if colour.is_full { Range::AVCOL_RANGE_JPEG } else { Range::AVCOL_RANGE_MPEG };
        }
        let (width, height) = (width as usize, height as usize);
        let mut bgra = Vec::with_capacity(width * height * 4);
        if colour.transfer.is_hdr() {
            let (is_hlg, peak) = (colour.transfer == Transfer::Hlg, sdr::peak(f64::from(light.mastering_most), f64::from(light.content_most)));
            if !self.mapper.as_ref().is_some_and(|(own, light, _)| *own == is_hlg && *light == peak) { self.mapper = Some((is_hlg, peak, sdr::Mapper::new(is_hlg, peak))) }
            let Some((_, _, mapper)) = &self.mapper else { return Err(Fault::Lost) };
            // With 8 bits a step of such light is large enough to give grey a colour.
            let made = self.turner.to(&frame, Format::AV_PIX_FMT_RGB48LE, (width as i32, height as i32))?;
            for row in rows(&made, width * 6, height)? { for dot in row.as_chunks::<6>().0 { let [a, b, c, d, e, f] = *dot; bgra.extend_from_slice(&mapper.pixel(u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]), u16::from_le_bytes([e, f]))) } }
        } else {
            let made = self.turner.to(&frame, Format::AV_PIX_FMT_BGRA, (width as i32, height as i32))?;
            for row in rows(&made, width * 4, height)? { bgra.extend_from_slice(row) }
            for dot in bgra.as_chunks_mut::<4>().0 { dot[3] = 255 }
        }
        let (width, height, bgra) = turned(bgra, width, height, turns, is_mirrored);
        Ok(Small { at, width: width as u32, height: height as u32, bgra })
    }
}

fn rows(made: &ff::Frame, length: usize, count: usize) -> Result<impl Iterator<Item = &[u8]>, Fault> {
    let raw = made.raw();
    if raw.data[0].is_null() || raw.linesize[0] < length as i32 || raw.height < count as i32 { return Err(Fault::Other("a small picture without dots".into())) }
    // SAFETY: FFmpeg made it with so many rows, each at least of this length, and they live as long as the frame.
    Ok((0..count).map(move |row| unsafe { std::slice::from_raw_parts(raw.data[0].add(row * raw.linesize[0] as usize), length) }))
}

/// - `turns`: quarters to the right, after it was mirrored.
fn turned(bgra: Vec<u8>, width: usize, height: usize, turns: u8, is_mirrored: bool) -> (usize, usize, Vec<u8>) {
    let turns = turns % 4;
    if turns == 0 && !is_mirrored { return (width, height, bgra) }
    let (wide, high) = if turns % 2 == 1 { (height, width) } else { (width, height) };
    let from = bgra.as_chunks::<4>().0;
    let mut made = Vec::with_capacity(bgra.len());
    for y in 0..high { for x in 0..wide {
        let (a, b) = match turns { 0 => (x, y), 1 => (y, height - 1 - x), 2 => (width - 1 - x, height - 1 - y), _ => (width - 1 - y, x) };
        made.extend_from_slice(&from[b * width + if is_mirrored { width - 1 - a } else { a }]);
    } }
    (wide, high, made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::{Clip, Whole, clip};

    /// A film in memory, which counts what is read.
    struct Shelf { film: Whole, next: usize, read: std::rc::Rc<std::cell::Cell<usize>>, is_silent: bool }
    impl Tape for Shelf {
        fn stream(&self) -> &Stream { &self.film.streams[0] }
        fn jump(&mut self, to: Seconds) -> Result<(), Fault> { self.next = self.film.key_before(0, to); Ok(()) }
        fn next(&mut self, _: Instant) -> Result<Option<Packet>, Fault> {
            if self.is_silent { return Err(Fault::Silent) }
            let Some(place) = self.film.of(0).find(|place| *place >= self.next) else { return Ok(None) };
            self.next = place + 1;
            self.read.set(self.read.get() + 1);
            Ok(Some(self.film.packet(place, 1)))
        }
    }
    fn shelf(clip: &Clip) -> (Shelf, std::rc::Rc<std::cell::Cell<usize>>) { let read = std::rc::Rc::default(); (Shelf { film: Whole::open(&clip.file), next: 0, read: std::rc::Rc::clone(&read), is_silent: false }, read) }
    fn middle(small: &Small) -> [u8; 4] { let at = ((small.height / 2 * small.width + small.width / 2) * 4) as usize; small.bgra[at..at + 4].try_into().unwrap() }

    #[test]
    fn a_picture_costs_one_packet() {
        // It gets brighter with time.
        for codec in ["libx264 -g 48 -bf 3", "libx265 -x265-params log-level=error:keyint=48 -pix_fmt yuv420p10le", "mpeg2video -g 12 -bf 2", "libvpx-vp9 -g 48 -deadline realtime", "libaom-av1 -g 48 -cpu-used 8 -usage realtime"] {
            let Some(film) = clip("a.mkv", &format!("-f lavfi -i color=black:s=640x360:r=24:d=8,format=yuv420p,geq=lum='16+T*25':cb=128:cr=128 -c:v {codec}")) else { return };
            let (shelf, read) = shelf(&film);
            let mut shelf = Some(shelf);
            let mut strip = Strip::new(|_| shelf.take().ok_or(Fault::Offline), 480, Stop::new());
            for (count, at) in [(1, 5.0), (2, 1.0), (3, 7.9), (4, 0.0)] {
                let small = strip.picture(at).unwrap_or_else(|| panic!("{codec} at {at}"));
                assert!((small.width, small.height) == (480, 270) && small.bgra.len() == 480 * 270 * 4 && small.at <= at + 0.05 && at - small.at < 8.0, "{codec}: {at} {}", small.at);
                let bright = small.at * 25.0 * 255.0 / 219.0;
                assert!(middle(&small)[..3].iter().all(|v| (f64::from(*v) - bright).abs() < 8.0) && middle(&small)[3] == 255, "{codec}: {:?} at {}", middle(&small), small.at);
                assert!(read.get() == count, "{codec}: {} packets for {count} pictures", read.get());
            }
        }
    }

    #[test]
    fn colours_and_shapes_are_right() {
        for (arguments, size, wanted) in [
            ("-f lavfi -i color=red:s=720x576:r=25:d=1,format=yuv420p,setsar=64/45 -c:v mpeg2video -q:v 2", (480, 270), [0, 0, 255]),
            ("-f lavfi -i color=0x2060A0:s=1920x800:r=25:d=1,scale=out_color_matrix=bt709,format=yuv420p -colorspace bt709 -c:v libx264", (480, 200), [0xA0, 0x60, 0x20]),
            ("-f lavfi -i color=0x2060A0:s=320x240:r=25:d=1 -c:v ffv1 -pix_fmt gbrp", (320, 240), [0xA0, 0x60, 0x20]),
            // White at 203 nits, which is what an ordinary picture's white is.
            ("-f lavfi -i color=gray:s=1280x720:r=25:d=1,format=yuv420p10le,geq=lum=573:cb=512:cr=512 -c:v libx265 -x265-params log-level=error:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc", (480, 270), [0, 0, 0])] {
            let Some(film) = clip("a.mkv", arguments) else { return };
            let mut shelf = Some(shelf(&film).0);
            let small = Strip::new(|_| shelf.take().ok_or(Fault::Offline), 480, Stop::new()).picture(0.5).unwrap();
            assert_eq!((small.width, small.height), size, "{arguments}");
            let got = middle(&small);
            if wanted == [0, 0, 0] { assert!(got[..3].iter().all(|v| (200..250).contains(v) && v.abs_diff(got[0]) < 4), "{got:?}") }
            else { assert!(got.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) < 6), "{arguments}: {got:?}") }
        }
    }

    #[test]
    fn a_turned_picture_stands_upright() {
        let dots = |list: &[u8]| list.iter().flat_map(|v| [*v; 4]).collect::<Vec<u8>>();
        let of = |turns, is_mirrored| { let (wide, high, made) = turned(dots(&[1, 2, 3, 4, 5, 6]), 3, 2, turns, is_mirrored); (wide, high, made.chunks(4).map(|dot| dot[0]).collect::<Vec<u8>>()) };
        assert_eq!(of(0, false), (3, 2, vec![1, 2, 3, 4, 5, 6]));
        assert_eq!(of(1, false), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(of(2, false), (3, 2, vec![6, 5, 4, 3, 2, 1]));
        assert_eq!(of(3, false), (2, 3, vec![3, 6, 2, 5, 1, 4]));
        assert_eq!(of(0, true), (3, 2, vec![3, 2, 1, 6, 5, 4]));
    }

    #[test]
    fn it_opens_the_film_again_after_a_fault() {
        let Some(film) = clip("a.mkv", "-f lavfi -i testsrc=s=320x180:r=25:d=2 -c:v libx264 -g 25") else { return };
        let mut count = 0;
        let stop = Stop::new();
        let mut strip = Strip::new(|_| { count += 1; if count == 1 { return Err(Fault::Offline) } Ok(Shelf { is_silent: count == 2, ..shelf(&film).0 }) }, 480, stop.clone());
        assert!(strip.picture(1.0).is_none() && strip.picture(1.0).is_none() && strip.picture(1.0).is_some() && strip.picture(f64::NAN).is_none() && !strip.is_hopeless());
        stop.turn_on();
        assert!(strip.picture(1.0).is_none());
        drop(strip);
        assert_eq!(count, 3);
    }
}
