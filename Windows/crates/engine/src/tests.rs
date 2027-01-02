//! Whole films, from the file to the eye and the ear, on a screen and a device that only count.

use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pplay_film::Source;
use pplay_reel::{Fault, held};
use pplay_show::screen::Counting as Screen;
use pplay_sound::{Counting as Device, Played};

use crate::{Event, Jump, Opening, Player};

// Made films

struct Clip { folder: PathBuf, file: PathBuf }
impl Drop for Clip { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.folder); } }

fn clip(name: &str, arguments: &str) -> Option<Clip> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    if cfg!(windows) || !Path::new("/usr/bin/ffmpeg").exists() { return None }
    let folder = std::env::temp_dir().join(format!("pplay-engine-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("words.srt"), "1\n00:00:01,000 --> 00:00:03,000\nHello there\n").unwrap();
    let file = folder.join(name);
    let words = folder.join("words.srt");
    let done = Command::new("/usr/bin/ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(arguments.replace("WORDS", words.to_str().unwrap()).split_whitespace()).arg(&file)
        .env_remove("LD_LIBRARY_PATH").output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    // What was written just now may still grow, and its end waits for that.
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(60)).unwrap();
    Some(Clip { folder, file })
}
/// Two tones beside the picture: 440 and 1100 in a second.
fn film(name: &str, seconds: u32, gop: u32, more: &str) -> Option<Clip> {
    clip(name, &format!("-f lavfi -i testsrc2=s=320x180:r=24:d={seconds} -f lavfi -i sine=f=440:r=48000:d={seconds} -f lavfi -i sine=f=1100:r=48000:d={seconds} -i WORDS \
        -map 0:v -map 1:a -map 2:a {more} -c:v libx264 -preset ultrafast -bf 2 -g {gop} -keyint_min {gop} -sc_threshold 0 -pix_fmt yuv420p -c:a aac -ac 2"))
}
const MKV: &str = "-map 3:s -c:s srt";

// Somebody who watches

#[derive(Default)]
struct Seen { frames: Vec<(f64, Instant, bool)>, events: Vec<(u32, String)> }
struct Seat { player: Player<Screen>, seen: Arc<Mutex<Seen>>, played: Arc<Mutex<Played>> }

fn seat() -> Seat {
    let (seen, played) = (Arc::new(Mutex::new(Seen::default())), Arc::new(Mutex::new(Played::default())));
    held(&played).keeps = true;
    let (sees, hears, device) = (seen.clone(), seen.clone(), played.clone());
    let player = Player::new(move |tell| Screen::show(60.0, move |frame, words| held(&sees).frames.push((frame.at, Instant::now(), words.is_some_and(|sheet| !sheet.patches.is_empty()))), tell), move || Box::new(Device::with(device.clone())),
        vec!["/usr/share/fonts".into()], move |number, event| held(&hears).events.push((number, match event {
            Event::Opened(about) => format!("opened {}", about.streams.len()),
            Event::Words(_) | Event::Decodes(_) | Event::Height { .. } => return,
            Event::Sound(_) => "sound".into(),
            other => format!("{other:?}"),
        }))).unwrap();
    Seat { player, seen, played }
}
fn source(file: &Path) -> Source { Source { url: file.to_str().unwrap().into(), ..Source::default() } }
impl Seat {
    fn until(&self, what: &str, is_so: impl Fn(&Seat) -> bool) {
        let begins = Instant::now();
        while !is_so(self) {
            assert!(begins.elapsed() < Duration::from_secs(15), "never: {what}. {:?} at {}, {:?}", self.player.state(), self.player.place(), held(&self.seen).events);
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    fn heard_of(&self, event: &str) -> bool { held(&self.seen).events.iter().any(|(_, one)| one.starts_with(event)) }
    fn count(&self, event: &str) -> usize { held(&self.seen).events.iter().filter(|(_, one)| one.starts_with(event)).count() }
    fn last(&self) -> f64 { held(&self.seen).frames.last().map_or(-1.0, |one| one.0) }
    fn forget(&self) { let mut seen = held(&self.seen); (seen.frames, seen.events) = (vec![], vec![]); drop(seen); held(&self.played).heard.clear() }
    fn open(&self, opening: Opening) {
        self.player.open(opening);
        self.until("opened", |seat| seat.heard_of("opened"));
        let sound = self.player.about().unwrap().streams.iter().find(|one| one.kind == pplay_reel::ff::Kind::Sound).map(|one| one.index);
        self.player.hear(sound);
    }
    /// How high the last quarter of a second is.
    fn tone(&self) -> f64 {
        let played = held(&self.played);
        let left: Vec<f32> = played.heard.iter().step_by(2).copied().collect();
        let last = &left[left.len().saturating_sub(12000)..];
        last.windows(2).filter(|two| two[0] <= 0.0 && two[1] > 0.0).count() as f64 * 48000.0 / last.len().max(1) as f64
    }
}

#[test]
fn a_film_plays_from_its_first_picture_to_its_end() {
    let Some(clip) = film("film.mkv", 4, 24, MKV) else { return };
    let seat = seat();
    seat.open(Opening::of(source(&clip.file)));
    seat.player.words().set_screen(&pplay_words::WordsScreen { size: (1280, 720), picture: [0.0, 0.0, 1280.0, 720.0], film: (320, 180), ..Default::default() });
    seat.player.words().show(pplay_words::Place::First, Some(pplay_words::Choice::of(pplay_words::What::Stream(3))));
    seat.until("ended", |seat| seat.heard_of("Ended"));
    let seen = held(&seat.seen);
    let pictures: Vec<f64> = { let mut all: Vec<f64> = seen.frames.iter().map(|one| one.0).collect(); all.dedup(); all };
    assert!((90..=96).contains(&pictures.len()), "{} pictures", pictures.len());
    assert!(pictures.windows(2).all(|two| two[1] > two[0]) && pictures[0] < 0.01, "{pictures:?}");
    // Two seconds of film take two seconds.
    let when = |at: f64| seen.frames.iter().find(|one| one.0 >= at).unwrap().1;
    let took = (when(3.0) - when(1.0)).as_secs_f64();
    assert!((took - 2.0).abs() < 0.08, "{took}");
    assert!(seen.frames.iter().any(|one| one.2 && one.0 > 1.2 && one.0 < 2.8), "no words");
    assert!(!seen.frames.iter().any(|one| one.2 && (one.0 < 0.95 || one.0 > 3.05)));
    assert_eq!(seen.events.iter().filter(|one| one.1 == "Ended").count(), 1);
    assert!(!seen.events.iter().any(|one| one.1.contains("No")), "{:?}", seen.events);
    drop(seen);
    assert_eq!((seat.player.state().plays, seat.player.place()), (false, seat.player.length()));
    let heard = held(&seat.played).heard.len() as f64 / 96000.0;
    assert!((heard - 4.0).abs() < 0.15, "heard {heard}");
}

#[test]
fn a_jump_lands_on_the_picture_and_the_sound_with_it() {
    for name in ["film.mkv", "film.mp4"] {
        let Some(clip) = film(name, 20, 120, if name.ends_with("mkv") { MKV } else { "" }) else { return };
        let seat = seat();
        seat.open(Opening { plays: false, ..Opening::of(source(&clip.file)) });
        seat.until("its first picture", |seat| seat.heard_of("Picture") && seat.last() == 0.0);
        for to in [13.0, 4.0, 19.0, 0.0] {
            seat.forget();
            let begins = Instant::now();
            seat.player.jump(to, Jump::Exact);
            assert_eq!(seat.player.place(), to);
            seat.until("the picture", |seat| seat.heard_of("Picture"));
            assert!((seat.last() - to).abs() < 0.03, "{name} {to}: {}", seat.last());
            assert!((seat.player.place() - to).abs() < 0.03, "{}", seat.player.place());
            println!("{name} to {to}: {:?}", begins.elapsed());
        }
        // Many at once: only the last counts.
        seat.forget();
        for to in 0..40 { seat.player.jump(f64::from(to % 17), Jump::Exact); std::thread::sleep(Duration::from_millis(3)) }
        seat.player.jump(7.0, Jump::Exact);
        seat.until("the last one", |seat| (seat.last() - 7.0).abs() < 0.03 && seat.player.state().has_picture);
        seat.forget();
        seat.player.play();
        seat.until("a second more", |seat| seat.last() > 8.0);
        assert!((seat.tone() - 440.0).abs() < 15.0, "{}", seat.tone());
        assert!((seat.player.place() - seat.last()).abs() < 0.1);
    }
}

#[test]
fn pictures_go_by_one_by_one() {
    let Some(clip) = film("film.mkv", 6, 48, MKV) else { return };
    let seat = seat();
    seat.open(Opening { plays: false, ..Opening::of(source(&clip.file)) });
    seat.player.jump(2.5, Jump::Picture);
    seat.until("the picture", |seat| seat.player.state().has_picture && (seat.last() - 2.5).abs() < 0.03);
    let close = |a: f64, b: f64| (a - b).abs() < 0.005;
    for (steps, to) in [(1, 2.5 + 1.0 / 24.0), (3, 2.5 + 4.0 / 24.0), (-1, 2.5 + 3.0 / 24.0), (-4, 2.5 - 1.0 / 24.0), (1, 2.5)] {
        seat.player.step(steps);
        seat.until("a step", |seat| close(seat.last(), to) && seat.player.state().has_picture && (seat.player.place() - to).abs() < 0.03);
    }
    // Five on, and the sound comes along.
    for _ in 0..5 { seat.player.step(1) }
    seat.until("five steps", |seat| close(seat.last(), 2.5 + 5.0 / 24.0));
    seat.forget();
    seat.player.play();
    seat.until("more", |seat| seat.last() > 3.5);
    assert!((seat.player.place() - seat.last()).abs() < 0.1, "{} {}", seat.player.place(), seat.last());
    assert!((seat.tone() - 440.0).abs() < 15.0);
}

#[test]
fn another_sound_comes_without_the_pictures_standing_still() {
    for name in ["film.mkv", "film.mp4"] {
        let Some(clip) = film(name, 10, 24, if name.ends_with("mkv") { MKV } else { "" }) else { return };
        let seat = seat();
        seat.open(Opening::of(source(&clip.file)));
        seat.until("a second", |seat| seat.last() > 1.0);
        seat.forget();
        seat.player.hear(Some(2));
        seat.until("another second", |seat| seat.last() > 2.2);
        assert!((seat.tone() - 1100.0).abs() < 20.0, "{name}: {}", seat.tone());
        if name.ends_with("mkv") {
            assert_eq!(seat.count("Waits(true)"), 0);
            let seen = held(&seat.seen);
            let most = seen.frames.windows(2).map(|two| (two[1].1 - two[0].1).as_secs_f64()).fold(0.0, f64::max);
            assert!(most < 0.2, "stood still for {most}");
        }
        seat.player.hear(None);
        let at = seat.last();
        seat.until("silence goes on", |seat| seat.last() > at + 0.8);
        seat.player.hear(Some(1));
        let at = seat.last();
        seat.until("and sound again", |seat| seat.last() > at + 0.8);
        assert!((seat.tone() - 440.0).abs() < 15.0, "{name}: {}", seat.tone());
    }
}

#[test]
fn a_film_without_sound_plays_as_fast_as_it_should() {
    let Some(clip) = clip("mute.mkv", "-f lavfi -i testsrc2=s=320x180:r=25:d=3 -c:v libx264 -preset ultrafast -pix_fmt yuv420p") else { return };
    let seat = seat();
    let begins = Instant::now();
    seat.player.open(Opening { speed: 2.0, ..Opening::of(source(&clip.file)) });
    seat.until("its end", |seat| seat.heard_of("Ended"));
    let took = begins.elapsed().as_secs_f64();
    assert!((1.4..1.75).contains(&took), "{took}");
    // Once more from the beginning.
    seat.forget();
    seat.player.jump(0.0, Jump::Exact);
    seat.player.play();
    seat.until("its end again", |seat| seat.heard_of("Ended"));
}

#[test]
fn a_computer_that_is_too_slow_stays_with_the_sound() {
    let Some(clip) = clip("heavy.mkv", "-f lavfi -i testsrc2=s=3840x2160:r=30:d=12 -c:v libx264 -preset superfast -x264-params b-adapt=0:bframes=2:keyint=30:scenecut=0 -pix_fmt yuv420p") else { return };
    // One thread of the processor does about 40 pictures a second, and these are 60 and 120.
    for (speed, most, least) in [(2.0, 0.8, 90), (4.0, 2.5, 20)] {
        let seat = seat();
        let pictures = pplay_decode::PictureWish { threads: Some(1), ..Default::default() };
        seat.player.open(Opening { speed, pictures, ..Opening::of(source(&clip.file)) });
        let mut off = Vec::new();
        seat.until("its first picture", |seat| seat.player.state().has_picture);
        while !seat.heard_of("Ended") && off.len() < 200 { std::thread::sleep(Duration::from_millis(50)); off.push(seat.player.place() - seat.last()) }
        let shown = held(&seat.seen).frames.len();
        println!("{shown} pictures, behind by {off:.2?}");
        assert!(off.iter().all(|off| *off < most) && shown > least && seat.heard_of("Ended"));
    }
}

#[test]
fn a_held_film_shows_nothing_until_it_is_wanted() {
    let Some(clip) = film("film.mkv", 6, 24, MKV) else { return };
    let seat = seat();
    seat.open(Opening { is_held: true, source: Source { near: 2.0, ..source(&clip.file) }, ..Opening::of(source(&clip.file)) });
    std::thread::sleep(Duration::from_millis(300));
    assert!(held(&seat.seen).frames.is_empty());
    let begins = Instant::now();
    seat.player.release();
    seat.until("a picture", |seat| !held(&seat.seen).frames.is_empty());
    println!("the first picture after {:?}", begins.elapsed());
    assert!(begins.elapsed() < Duration::from_millis(60));
    assert!((held(&seat.seen).frames[0].0 - 2.0).abs() < 0.03);
    seat.until("more", |seat| seat.last() > 3.0);
}

#[test]
fn what_is_no_film_says_so() {
    let Some(clip) = film("film.mkv", 1, 24, MKV) else { return };
    let seat = seat();
    for (file, fault) in [(clip.folder.join("none.mkv"), "Failed"), (clip.folder.join("words.srt"), "Failed")] {
        seat.forget();
        seat.player.open(Opening::of(source(&file)));
        seat.until("a fault", |seat| seat.heard_of(fault));
    }
    // And the next one plays all the same.
    seat.forget();
    seat.open(Opening::of(source(&clip.file)));
    seat.until("its end", |seat| seat.heard_of("Ended"));
}

#[test]
fn films_follow_each_other_without_leaving_anything() {
    let Some(clip) = film("film.mkv", 3, 24, MKV) else { return };
    let threads = || std::fs::read_dir("/proc/self/task").unwrap().filter_map(|task| std::fs::read_to_string(task.ok()?.path().join("comm")).ok()).filter(|name| ["film", "pictures", "sounds"].contains(&name.trim())).count();
    let seat = seat();
    for turn in 0..12 {
        seat.forget();
        let number = seat.player.open(Opening::of(source(&clip.file)));
        std::thread::sleep(Duration::from_millis(turn * 12));
        assert!(held(&seat.seen).events.iter().all(|one| one.0 == number || one.1 == "sound"), "{:?}", held(&seat.seen).events);
    }
    seat.player.close();
    // Other tests have films of their own at the same time, so this is only what they can't have.
    std::thread::sleep(Duration::from_millis(200));
    assert!(threads() < 40, "{}", threads());
    assert_eq!(seat.player.place(), 0.0);
}

// The net

/// A server that can be as slow as the real ones.
struct Server { address: String, rate: Arc<AtomicU64>, is_cut: Arc<AtomicBool> }
fn serve(file: &Path) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/film.mkv", listener.local_addr().unwrap());
    let (rate, is_cut) = (Arc::new(AtomicU64::new(u64::MAX)), Arc::new(AtomicBool::new(false)));
    let (file, theirs, cut) = (file.to_owned(), rate.clone(), is_cut.clone());
    std::thread::spawn(move || for stream in listener.incoming().flatten() {
        let (file, rate, cut) = (file.clone(), theirs.clone(), cut.clone());
        std::thread::spawn(move || { let _ = answer(stream, &file, &rate, &cut); });
    });
    Server { address, rate, is_cut }
}
fn answer(mut stream: TcpStream, file: &Path, rate: &AtomicU64, cut: &AtomicBool) -> std::io::Result<()> {
    loop {
        let mut asked = Vec::new();
        while !asked.ends_with(b"\r\n\r\n") { let mut one = [0; 1]; if stream.read(&mut one)? == 0 { return Ok(()) } asked.push(one[0]) }
        let asked = String::from_utf8_lossy(&asked).to_lowercase();
        let mut film = std::fs::File::open(file)?;
        let size = film.metadata()?.len();
        let range = asked.lines().find_map(|line| line.strip_prefix("range: bytes=")).unwrap_or("0-");
        let (from, to) = range.split_once('-').unwrap();
        let (from, to) = (from.parse::<u64>().unwrap_or(0), to.trim().parse::<u64>().unwrap_or(size - 1).min(size - 1));
        if cut.load(Ordering::Relaxed) { return Ok(()) }
        write!(stream, "HTTP/1.1 206 Partial Content\r\nContent-Type: video/x-matroska\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{to}/{size}\r\n\r\n", to + 1 - from)?;
        film.seek(SeekFrom::Start(from))?;
        let mut left = to + 1 - from;
        let mut piece = vec![0; 4096];
        while left > 0 {
            let some = film.read(&mut piece[..left.min(4096) as usize])?;
            if cut.load(Ordering::Relaxed) { return Ok(()) }
            stream.write_all(&piece[..some])?;
            left -= some as u64;
            let rate = rate.load(Ordering::Relaxed);
            if rate < u64::MAX { std::thread::sleep(Duration::from_secs_f64(some as f64 / rate as f64)) }
        }
    }
}

#[test]
fn a_slow_net_makes_the_film_wait_and_go_on() {
    let Some(clip) = film("film.mkv", 30, 24, MKV) else { return };
    let size = std::fs::metadata(&clip.file).unwrap().len();
    let server = serve(&clip.file);
    // Half as fast as the film.
    server.rate.store(size / 60, Ordering::Relaxed);
    let seat = seat();
    seat.open(Opening::of(Source { url: server.address.clone(), ..Source::default() }));
    seat.until("it ran dry", |seat| seat.player.state().is_dry);
    let at = seat.player.place();
    std::thread::sleep(Duration::from_millis(300));
    // Sound and picture wait together.
    assert!(seat.player.state().is_dry && (seat.player.place() - at).abs() < 0.05 && (seat.last() - at).abs() < 0.15, "{} {at} {}", seat.player.place(), seat.last());
    server.rate.store(u64::MAX, Ordering::Relaxed);
    seat.until("it goes on", |seat| !seat.player.state().is_dry && seat.last() > at + 1.0);
    let waits: Vec<String> = held(&seat.seen).events.iter().filter(|one| one.1.starts_with("Waits")).map(|one| one.1.clone()).collect();
    assert!(waits.len() >= 3 && waits.windows(2).all(|two| two[0] != two[1]), "{waits:?}");
    assert!((seat.tone() - 440.0).abs() < 15.0);
}

#[test]
fn a_broken_net_mends() {
    let Some(clip) = film("film.mkv", 30, 24, MKV) else { return };
    let size = std::fs::metadata(&clip.file).unwrap().len();
    let server = serve(&clip.file);
    server.rate.store(size / 20, Ordering::Relaxed);
    let seat = seat();
    seat.open(Opening::of(Source { url: server.address.clone(), ..Source::default() }));
    seat.until("it plays", |seat| seat.last() > 0.5);
    server.is_cut.store(true, Ordering::Relaxed);
    seat.until("it ran dry", |seat| seat.player.state().is_dry);
    let at = seat.player.place();
    std::thread::sleep(Duration::from_millis(500));
    server.rate.store(u64::MAX, Ordering::Relaxed);
    server.is_cut.store(false, Ordering::Relaxed);
    seat.player.renew(&Source { url: server.address.clone(), ..Source::default() });
    seat.until("it goes on", |seat| seat.last() > at + 1.0);
    assert!(!seat.heard_of("Failed"));
    assert!(!seat.player.loaded().is_nan() && seat.player.loaded() > at);
}

#[test]
fn small_pictures_come_beside_the_film() {
    let Some(clip) = film("film.mkv", 20, 48, MKV) else { return };
    let mut beside = crate::beside::Previews::new(source(&clip.file), 160);
    let (first, later) = (beside.picture(1.0).unwrap(), beside.picture(15.0).unwrap());
    assert!(first.width <= 160 && first.height == later.height);
    let stop = beside.stop();
    stop.turn_on();
    assert!(beside.picture(9.0).is_none());
    assert_eq!(Fault::Stopped, stop.check().unwrap_err());
}
