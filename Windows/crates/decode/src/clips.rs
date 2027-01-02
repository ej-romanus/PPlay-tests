//! Films for the tests, made by this machine's own ffmpeg when they are needed and gone with the test. Without it (on Windows) such tests have nothing to do.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use pplay_reel::ff::{self, Dictionary, Flags, FormatContext, Kind, Reads, Stream};
use pplay_reel::{Packet, Seconds};

pub struct Clip { folder: PathBuf, pub file: PathBuf }
impl Drop for Clip { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.folder); } }

/// - `arguments`: of ffmpeg, without the name of what it writes, which ends like `name`.
pub fn clip(name: &str, arguments: &str) -> Option<Clip> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    if cfg!(windows) || !Path::new("/usr/bin/ffmpeg").exists() { return None }
    let folder = std::env::temp_dir().join(format!("pplay-decode-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(name);
    let done = Command::new("/usr/bin/ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(arguments.split_whitespace()).arg(&file).env_remove("LD_LIBRARY_PATH").output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    Some(Clip { folder, file })
}

struct File(std::fs::File);
impl Reads for File {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, i32> { std::io::Read::read(&mut self.0, into).map_err(|_| ff::IO) }
    fn jump(&mut self, to: u64) -> Result<(), i32> { std::io::Seek::seek(&mut self.0, std::io::SeekFrom::Start(to)).map(drop).map_err(|_| ff::IO) }
    fn length(&mut self) -> Option<u64> { self.0.metadata().ok().map(|about| about.len()) }
}

/// A film that is read whole into memory.
pub struct Whole { pub streams: Vec<Stream>, pub packets: Vec<(usize, Seconds, Seconds, bool, ff::Packet)> }
impl Whole {
    pub fn open(file: &Path) -> Whole {
        ff::is_ready().unwrap();
        let mut film = FormatContext::open("", Some(Box::new(File(std::fs::File::open(file).unwrap()))), None, Box::new(|| false), None, Dictionary::new(), |_| {}).unwrap();
        film.look_inside().unwrap();
        let start = film.raw().start_time.max(0) as f64 / 1e6;
        let streams: Vec<Stream> = film.streams().iter().enumerate().map(|(index, stream)| Stream {
            index, id: i64::from(stream.id), kind: Kind::Other, setup: unsafe { ff::Parameters::copied(stream.codecpar) }, time_base: stream.time_base, language: String::new(), name: String::new(), flags: Flags::default(),
            fps: ff::number(stream.avg_frame_rate), dot: 1.0, bit_rate: 0, second_layer_of: None }).collect();
        let (mut packets, mut packet) = (Vec::new(), ff::Packet::new());
        while film.next(&mut packet).is_ok() {
            let mut own = packet.take();
            let index = own.raw().stream_index as usize;
            let step = ff::number(streams[index].time_base);
            // As the reader does it: the film begins at 0.
            let back = (start / step).round() as i64;
            for time in [&raw mut own.raw_mut().pts, &raw mut own.raw_mut().dts] { unsafe { if *time != ff::NO_TIME { *time -= back } } }
            let at = own.pts().or(own.dts()).unwrap_or(0) as f64 * step;
            packets.push((index, at, own.raw().duration as f64 * step, own.is_key(), own));
        }
        Whole { streams, packets }
    }
    pub fn packet(&self, place: usize, serial: u32) -> Packet {
        let (stream, at, length, is_key, data) = &self.packets[place];
        Packet { stream: *stream, at: *at, decoded_at: data.dts().map_or(*at, |time| time as f64 * ff::number(self.streams[*stream].time_base)), length: *length, is_key: *is_key, serial, data: data.clone() }
    }
    pub fn of(&self, stream: usize) -> impl Iterator<Item = usize> + '_ { (0..self.packets.len()).filter(move |place| self.packets[*place].0 == stream) }
    /// Where a jump to this moment begins to read.
    pub fn key_before(&self, stream: usize, at: Seconds) -> usize { self.of(stream).filter(|place| self.packets[*place].3 && self.packets[*place].1 <= at + 1e-3).last().unwrap_or(0) }
}

/// Seconds that all cores together have worked for this program, whatever else the machine does. 0 where nobody can say it.
pub fn worked() -> f64 {
    let all = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    all.rsplit(')').next().unwrap_or("").split_whitespace().skip(11).take(2).filter_map(|ticks| ticks.parse::<f64>().ok()).sum::<f64>() / 100.0
}
