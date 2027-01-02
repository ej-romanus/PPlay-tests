//! Whole films through the app's player, on a screen and a device that only count.

use std::cell::RefCell;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pplay_base::{Settings, clock, exec};
use url::Url;
use pplay_draw::geom::Size;
use pplay_engine::Player;
use pplay_logic::player::look::{PictureLook, PictureShape, SoundLook};
use pplay_logic::player::tracks::{SubtitleTiming, TrackWishes};
use pplay_logic::player::{PlayerBackend, PlayerChoices, PlayerEvent, PlayerItem, PlayerSubtitle, PlayerTrack};
use pplay_reel::held;
use pplay_show::screen::Counting as Screen;
use pplay_sound::{Counting as Device, Played};

use crate::FilmPlayer;

// Made films

struct Clip { folder: PathBuf, file: PathBuf }
impl Drop for Clip { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.folder); } }

/// Two tones beside the picture, 440 in English and 1100 in German, and English subtitles.
fn film(seconds: u32, more: &str) -> Option<Clip> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    if cfg!(windows) || !Path::new("/usr/bin/ffmpeg").exists() { return None }
    let folder = std::env::temp_dir().join(format!("pplay-player-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("words.srt"), "1\n00:00:01,000 --> 00:00:03,000\nHello there\n\n2\n00:00:05,000 --> 00:00:06,000\nAgain\n").unwrap();
    std::fs::write(folder.join("marks.txt"), ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1\nSTART=0\nEND=2\ntitle=Begins\n[CHAPTER]\nTIMEBASE=1/1\nSTART=2\nEND=4\ntitle=Goes on\n").unwrap();
    let (file, words, marks) = (folder.join("film.mkv"), folder.join("words.srt"), folder.join("marks.txt"));
    let arguments = format!("-f lavfi -i testsrc2=s=320x180:r=24:d={seconds} -f lavfi -i sine=f=440:r=48000:d={seconds} -f lavfi -i sine=f=1100:r=48000:d={seconds} -i {} -i {} -map 0:v -map 1:a -map 2:a \
        -map 3:s -map_metadata 4 -map_chapters 4 -metadata:s:a:0 language=eng -metadata:s:a:1 language=ger -metadata:s:s:0 language=eng {more} -c:v libx264 -preset ultrafast -bf 2 -g 24 -keyint_min 24 \
        -sc_threshold 0 -pix_fmt yuv420p -c:a aac -ac 2 -c:s srt", words.display(), marks.display());
    let done = Command::new("/usr/bin/ffmpeg").args(["-hide_banner", "-loglevel", "error", "-y"]).args(arguments.split_whitespace()).arg(&file).env_remove("LD_LIBRARY_PATH").output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    // What was written just now may still grow, and its end waits for that.
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(60)).unwrap();
    Some(Clip { folder, file })
}

// Somebody who watches

#[derive(Default)]
struct Seen { frames: Vec<(f64, bool)> }
struct Seat { player: Rc<FilmPlayer<Screen>>, seen: Arc<Mutex<Seen>>, played: Arc<Mutex<Played>>, events: Rc<RefCell<Vec<PlayerEvent>>> }

fn seat() -> Seat {
    Settings::alone();
    let (seen, played, events) = (Arc::new(Mutex::new(Seen::default())), Arc::new(Mutex::new(Played::default())), Rc::new(RefCell::new(vec![])));
    held(&played).keeps = true;
    let (sees, device, hears) = (seen.clone(), played.clone(), events.clone());
    let player = FilmPlayer::new(move |tell| Player::new(
        move |tell| Screen::show(60.0, move |frame, words| held(&sees).frames.push((frame.at, words.is_some_and(|sheet| !sheet.patches.is_empty()))), tell),
        move || Box::new(Device::with(device.clone())), vec!["/usr/share/fonts".into()], tell));
    player.set_delegate(Some(Rc::new(move |event| hears.borrow_mut().push(event))));
    player.set_wishes(&TrackWishes::new(None, false));
    player.set_seat(Size { w: 1280.0, h: 720.0 }, 1.0, 0.0);
    Seat { player, seen, played, events }
}
fn item(file: &Path) -> PlayerItem { PlayerItem::new(Url::from_file_path(file).unwrap(), "A film") }
impl Seat {
    fn until(&self, what: &str, is_so: impl Fn(&Seat) -> bool) {
        let begins = Instant::now();
        while !is_so(self) {
            assert!(begins.elapsed() < Duration::from_secs(20), "never: {what}. At {}, {:?}", self.last(), self.events.borrow());
            exec::run_due();
            exec::wait(Duration::from_millis(4));
        }
    }
    fn pass(&self, time: Duration) { let begins = Instant::now(); while begins.elapsed() < time { exec::run_due(); exec::wait(Duration::from_millis(4)); } }
    fn open(&self, file: &Path, choices: PlayerChoices) {
        self.player.open(&item(file), 0.0, &choices);
        self.until("its first picture", |seat| seat.has(|event| *event == PlayerEvent::Picture));
    }
    fn has(&self, is: impl Fn(&PlayerEvent) -> bool) -> bool { self.events.borrow().iter().any(is) }
    fn at(&self, is: impl Fn(&PlayerEvent) -> bool) -> usize { self.events.borrow().iter().position(is).unwrap_or(usize::MAX) }
    fn forget(&self) { self.events.borrow_mut().clear(); held(&self.seen).frames.clear(); held(&self.played).heard.clear() }
    fn last(&self) -> f64 { held(&self.seen).frames.last().map_or(-1.0, |one| one.0) }
    fn time(&self) -> f64 { self.events.borrow().iter().rev().find_map(|event| if let PlayerEvent::Time { at, .. } = event { Some(*at) } else { None }).unwrap_or(-1.0) }
    fn tracks(&self) -> (Vec<PlayerTrack>, Vec<PlayerTrack>) {
        self.events.borrow().iter().rev().find_map(|event| if let PlayerEvent::Tracks { audio, subtitles } = event { Some((audio.clone(), subtitles.clone())) } else { None }).unwrap_or_default()
    }
    fn info(&self, name: &str) -> String {
        self.player.request_info();
        self.events.borrow().iter().rev().find_map(|event| if let PlayerEvent::Info(rows) = event { rows.iter().find(|row| row.name == name).map(|row| row.value.clone()) } else { None }).unwrap_or_default()
    }
    /// How high the last quarter of a second is.
    fn tone(&self) -> f64 {
        let played = held(&self.played);
        let left: Vec<f32> = played.heard.iter().step_by(2).copied().collect();
        let last = &left[left.len().saturating_sub(12000)..];
        last.windows(2).filter(|two| two[0] <= 0.0 && two[1] > 0.0).count() as f64 * 48000.0 / last.len().max(1) as f64
    }
    /// Pictures with and without words between two places.
    fn words(&self, from: f64, to: f64) -> (usize, usize) {
        let seen = held(&self.seen);
        let inside: Vec<bool> = seen.frames.iter().filter(|one| one.0 > from && one.0 < to).map(|one| one.1).collect();
        (inside.iter().filter(|has| **has).count(), inside.iter().filter(|has| !**has).count())
    }
}
fn is_time(event: &PlayerEvent) -> bool { matches!(event, PlayerEvent::Time { .. }) }

#[test]
fn a_film_tells_all_about_itself_and_ends() {
    let Some(clip) = film(4, "") else { return };
    let seat = seat();
    seat.open(&clip.file, PlayerChoices { subtitles: Some(1), ..PlayerChoices::default() });
    let order = [seat.at(|event| *event == PlayerEvent::Waiting(true)), seat.at(|event| *event == PlayerEvent::Ready), seat.at(|event| matches!(event, PlayerEvent::Tracks { .. })),
        seat.at(|event| matches!(event, PlayerEvent::Shape(_))), seat.at(|event| *event == PlayerEvent::Paused(false)), seat.at(is_time), seat.at(|event| matches!(event, PlayerEvent::Chapters(_))),
        seat.at(|event| *event == PlayerEvent::Waiting(false)), seat.at(|event| *event == PlayerEvent::Picture)];
    assert!(order.is_sorted() && order[8] < usize::MAX, "{order:?} {:?}", seat.events.borrow());
    let (sounds, words) = seat.tracks();
    assert_eq!((sounds.len(), words.len(), sounds[0].selected, sounds[1].selected, words[0].selected), (2, 1, true, false, true));
    assert!(seat.has(|event| matches!(event, PlayerEvent::Chapters(all) if all.len() == 2 && all[1].title == "Goes on" && all[1].start == 2.0)));
    assert!(seat.has(|event| matches!(event, PlayerEvent::Shape(shape) if (shape - 16.0 / 9.0).abs() < 0.001)));
    seat.until("two seconds", |seat| seat.time() > 2.0);
    assert!((seat.time() - seat.last()).abs() < 0.35);
    assert_eq!((seat.info("Dropped frames"), seat.info("Player")), ("0".into(), "PPlay’s own".into()));
    assert!(seat.info("Video").contains("320") && seat.info("Sound").contains("AAC"), "{} {}", seat.info("Video"), seat.info("Sound"));
    seat.until("its end", |seat| seat.has(|event| *event == PlayerEvent::Ended));
    let (with, without) = (seat.words(1.2, 2.8), seat.words(3.1, 4.0));
    assert!(with.0 > 30 && with.1 < 2 && without.0 == 0 && without.1 > 10, "{with:?} {without:?}");
    assert!(seat.at(|event| *event == PlayerEvent::Paused(true)) < seat.at(|event| *event == PlayerEvent::Ended));
    assert!(!seat.has(|event| matches!(event, PlayerEvent::Failed { .. } | PlayerEvent::LostTouch | PlayerEvent::Notice(_) | PlayerEvent::WantsLink)));
    // Once more from the beginning.
    seat.forget();
    seat.player.seek(0.0, true);
    seat.player.play();
    seat.until("it plays again", |seat| seat.time() > 0.4);
}

#[test]
fn a_seek_waits_for_its_picture() {
    let Some(clip) = film(20, "") else { return };
    let seat = seat();
    seat.open(&clip.file, PlayerChoices { playing: false, ..PlayerChoices::default() });
    for to in [12.0, 3.0, 19.9, 0.0] {
        seat.forget();
        seat.player.seek(to, true);
        assert!(seat.has(|event| *event == PlayerEvent::Waiting(true)));
        seat.until("the picture", |seat| seat.has(|event| *event == PlayerEvent::Picture));
        let to = f64::min(to, 19.5);
        assert!((seat.last() - to).abs() < 0.05 && (seat.time() - to).abs() < 0.05, "{to}: {} {}", seat.last(), seat.time());
        assert!(seat.at(|event| *event == PlayerEvent::Waiting(false)) < seat.at(|event| *event == PlayerEvent::Picture));
    }
    // A picture on, and it says where that is.
    seat.forget();
    seat.player.step(1);
    seat.until("a step", |seat| (seat.time() - 1.0 / 24.0).abs() < 0.01);
    seat.player.step(1);
    seat.until("another", |seat| (seat.time() - 2.0 / 24.0).abs() < 0.01);
    seat.player.step(-1);
    seat.until("and back", |seat| (seat.time() - 1.0 / 24.0).abs() < 0.01 && (seat.last() - 1.0 / 24.0).abs() < 0.01);
}

#[test]
fn a_seek_before_it_is_open_counts() {
    let Some(clip) = film(12, "") else { return };
    let seat = seat();
    seat.player.open(&item(&clip.file), 2.0, &PlayerChoices { playing: false, ..PlayerChoices::default() });
    seat.player.seek(8.0, true);
    seat.until("its picture", |seat| seat.has(|event| *event == PlayerEvent::Picture) && (seat.last() - 8.0).abs() < 0.05);
    assert!((seat.time() - 8.0).abs() < 0.05);
}

#[test]
fn another_sound_and_other_subtitles() {
    let Some(clip) = film(14, "") else { return };
    let other = clip.folder.join("other.srt");
    std::fs::write(&other, "1\n00:00:00,500 --> 00:00:12,000\nAll along\n").unwrap();
    let seat = seat();
    seat.open(&clip.file, PlayerChoices { subtitles: Some(0), ..PlayerChoices::default() });
    seat.until("a second", |seat| seat.last() > 1.0);
    assert!((seat.tone() - 440.0).abs() < 15.0, "{}", seat.tone());
    seat.forget();
    seat.player.select_audio(2);
    assert!(seat.tracks().0[1].selected);
    seat.player.add_subtitles(&[PlayerSubtitle { url: Url::from_file_path(&other).unwrap(), title: "Other".into(), language: "ger".into(), addon: None }]);
    assert_eq!(seat.tracks().1.len(), 2);
    seat.player.select_subtitles(2);
    assert!(seat.tracks().1[1].selected && !seat.tracks().1[1].is_loading);
    seat.until("a second more", |seat| seat.last() > 3.0);
    assert!((seat.tone() - 1100.0).abs() < 20.0, "{}", seat.tone());
    assert!(seat.words(2.2, 3.0).1 == 0, "{:?}", seat.words(2.2, 3.0));
    // Hidden for a while, as when somebody writes.
    seat.player.hide_subtitles(true);
    let at = seat.last();
    seat.until("some without", |seat| seat.last() > at + 0.6);
    assert_eq!(seat.words(at + 0.2, at + 0.6).0, 0);
    seat.player.hide_subtitles(false);
    // Eight seconds later it is after their end.
    seat.player.set_subtitle_timing(SubtitleTiming { delay: -11.0, rate: 1.0 });
    let at = seat.last();
    seat.until("their end", |seat| seat.last() > at + 0.6);
    assert_eq!(seat.words(at + 0.2, at + 0.6).0, 0);
    // The film's own stay as they are.
    seat.player.select_subtitles(1);
    seat.player.set_subtitle_timing(SubtitleTiming::default());
    seat.player.select_second_subtitles(2);
    assert!(seat.tracks().1[1].is_second);
    seat.player.select_subtitles(0);
    assert!(!seat.tracks().1[1].is_second);
}

#[test]
fn what_cannot_be_played_says_so() {
    let Some(clip) = film(2, "") else { return };
    let seat = seat();
    for file in [clip.folder.join("none.mkv"), clip.folder.join("words.srt")] {
        seat.forget();
        seat.player.open(&item(&file), 0.0, &PlayerChoices::default());
        seat.until("it says so", |seat| seat.has(|event| matches!(event, PlayerEvent::Failed { .. })));
        println!("{:?}", seat.events.borrow());
        assert!(seat.has(|event| matches!(event, PlayerEvent::Failed { unknown_server: false, reason } if !reason.is_empty())));
    }
    seat.forget();
    seat.open(&clip.file, PlayerChoices::default());
    seat.player.close();
    seat.forget();
    seat.pass(Duration::from_millis(400));
    assert!(seat.events.borrow().is_empty(), "{:?}", seat.events.borrow());
}

#[test]
fn a_film_waits_until_somebody_comes_to_it() {
    let Some(clip) = film(5, "") else { return };
    let seat = seat();
    seat.player.set_waits(true);
    seat.player.open(&item(&clip.file), 0.0, &PlayerChoices::default());
    seat.until("it is open", |seat| seat.has(|event| *event == PlayerEvent::Ready));
    // However long that takes, it isn't the film's fault.
    for _ in 0..30 { clock::turn(Duration::from_secs(3)); seat.pass(Duration::from_millis(10)) }
    assert!(held(&seat.seen).frames.is_empty() && !seat.has(|event| matches!(event, PlayerEvent::Failed { .. } | PlayerEvent::LostTouch | PlayerEvent::WantsLink)), "{:?}", seat.events.borrow());
    seat.player.set_waits(false);
    seat.until("it plays", |seat| seat.time() > 0.5);
}

#[test]
fn look_and_sound_reach_the_engine() {
    let Some(clip) = film(8, "") else { return };
    let seat = seat();
    seat.open(&clip.file, PlayerChoices::default());
    seat.forget();
    seat.player.set_picture(&PictureLook { shape: PictureShape::Classic, ..PictureLook::default() });
    assert!(seat.has(|event| matches!(event, PlayerEvent::Shape(shape) if (shape - 4.0 / 3.0).abs() < 0.001)), "{:?}", seat.events.borrow());
    seat.player.set_volume(0.5);
    seat.forget();
    seat.until("a second", |seat| held(&seat.played).heard.len() > 120_000);
    let loud = |seat: &Seat| held(&seat.played).heard.iter().rev().take(20_000).fold(0f32, |most, one| most.max(one.abs()));
    let half = loud(&seat);
    seat.player.set_volume(1.0);
    seat.forget();
    seat.until("a second", |seat| held(&seat.played).heard.len() > 120_000);
    let whole = loud(&seat);
    assert!((half / whole - 0.125).abs() < 0.02, "{half} {whole}");
    seat.player.set_sound(&SoundLook { night: true, ..SoundLook::default() });
    seat.player.set_speed(2.0);
    let (at, begins) = (seat.last(), Instant::now());
    seat.until("two seconds", |seat| seat.last() > at + 2.0);
    assert!((0.7..1.5).contains(&begins.elapsed().as_secs_f64()), "{:?}", begins.elapsed());
}

#[test]
fn a_picture_goes_to_a_file_and_lines_are_learned() {
    let Some(clip) = film(8, "") else { return };
    let seat = seat();
    seat.open(&clip.file, PlayerChoices { playing: false, subtitles: Some(1), ..PlayerChoices::default() });
    assert!(seat.player.can_learn_lines(1) && !seat.player.can_learn_lines(2) && seat.player.can_hear());
    let found = Rc::new(RefCell::new(None));
    let tell = found.clone();
    seat.player.learn_lines(1, Box::new(move |lines| { tell.replace(Some(lines)); }));
    seat.until("the lines", |_| found.borrow().is_some());
    println!("{:?}", found.borrow());
    let sound = Rc::new(RefCell::new(None));
    let tell = sound.clone();
    seat.player.learn_sound(Box::new(move |heard| { tell.replace(Some(heard)); }));
    seat.until("the sound", |_| sound.borrow().is_some());
    seat.player.stop_learning_sound();
}

// The net

/// A server that can be as slow as the real ones, go quiet, or refuse. It goes by its name, as what comes from 127.0.0.1 is taken for a torrent.
#[derive(Clone)]
struct Server { address: String, rate: Arc<AtomicU64>, hangs: Arc<AtomicBool>, refuses: Arc<AtomicBool>, asked: Arc<AtomicU32> }
fn serve(file: &Path) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = Server { address: format!("http://localhost:{}/film.mkv", listener.local_addr().unwrap().port()), rate: Arc::new(AtomicU64::new(u64::MAX)), hangs: Arc::default(), refuses: Arc::default(), asked: Arc::default() };
    let (file, theirs) = (file.to_owned(), server.clone());
    std::thread::spawn(move || for stream in listener.incoming().flatten() {
        let (file, server) = (file.clone(), theirs.clone());
        std::thread::spawn(move || { let _ = answer(stream, &file, &server); });
    });
    server
}
fn answer(mut stream: TcpStream, file: &Path, server: &Server) -> std::io::Result<()> {
    let is = |one: &AtomicBool| one.load(Ordering::Relaxed);
    let hang = || while is(&server.hangs) { std::thread::sleep(Duration::from_millis(5)) };
    loop {
        let mut asked = Vec::new();
        while !asked.ends_with(b"\r\n\r\n") { let mut one = [0; 1]; if stream.read(&mut one)? == 0 { return Ok(()) } asked.push(one[0]) }
        server.asked.fetch_add(1, Ordering::Relaxed);
        let asked = String::from_utf8_lossy(&asked).to_lowercase();
        if is(&server.refuses) { write!(stream, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")?; continue }
        hang();
        let mut film = std::fs::File::open(file)?;
        let size = film.metadata()?.len();
        let range = asked.lines().find_map(|line| line.strip_prefix("range: bytes=")).unwrap_or("0-");
        let (from, to) = range.split_once('-').unwrap();
        let (from, to) = (from.parse::<u64>().unwrap_or(0), to.trim().parse::<u64>().unwrap_or(size - 1).min(size - 1));
        write!(stream, "HTTP/1.1 206 Partial Content\r\nContent-Type: video/x-matroska\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{to}/{size}\r\n\r\n", to + 1 - from)?;
        film.seek(SeekFrom::Start(from))?;
        let mut left = to + 1 - from;
        let mut piece = vec![0; 4096];
        while left > 0 {
            hang();
            if is(&server.refuses) { return Ok(()) }
            let some = film.read(&mut piece[..left.min(4096) as usize])?;
            stream.write_all(&piece[..some])?;
            left -= some as u64;
            let rate = server.rate.load(Ordering::Relaxed);
            if rate < u64::MAX { std::thread::sleep(Duration::from_secs_f64(some as f64 / rate as f64)) }
        }
    }
}
impl Seat { fn open_from(&self, server: &Server, choices: &PlayerChoices) { self.player.open(&PlayerItem::new(Url::parse(&server.address).unwrap(), "A film"), 0.0, choices) } }

#[test]
fn a_link_that_ran_out_is_asked_for_again() {
    let Some(clip) = film(40, "") else { return };
    let size = std::fs::metadata(&clip.file).unwrap().len();
    let (old, new) = (serve(&clip.file), serve(&clip.file));
    old.rate.store(size / 25, Ordering::Relaxed);
    let seat = seat();
    seat.open_from(&old, &PlayerChoices::default());
    seat.until("it plays", |seat| seat.time() > 0.5);
    assert!(seat.player.has_answered());
    old.refuses.store(true, Ordering::Relaxed);
    seat.until("it wants a new link", |seat| seat.has(|event| *event == PlayerEvent::WantsLink));
    seat.player.renew(&PlayerItem::new(Url::parse(&new.address).unwrap(), "A film"));
    let at = seat.last();
    seat.until("it goes on", |seat| seat.last() > at + 3.0);
    assert!(new.asked.load(Ordering::Relaxed) > 0);
    assert!(!seat.has(|event| matches!(event, PlayerEvent::Failed { .. } | PlayerEvent::LostTouch)), "{:?}", seat.events.borrow());
}

#[test]
fn a_server_that_never_answers_is_given_up() {
    let Some(clip) = film(3, "") else { return };
    let server = serve(&clip.file);
    server.hangs.store(true, Ordering::Relaxed);
    let seat = seat();
    seat.open_from(&server, &PlayerChoices::default());
    seat.pass(Duration::from_millis(200));
    assert!(!seat.player.has_answered() && seat.has(|event| *event == PlayerEvent::Waiting(true)));
    let mut waited = 0;
    while !seat.has(|event| matches!(event, PlayerEvent::Failed { .. } | PlayerEvent::LostTouch)) && waited < 200 { clock::turn(Duration::from_secs(1)); waited += 1; seat.pass(Duration::from_millis(5)) }
    println!("after {waited} s: {:?}", seat.events.borrow().last());
    assert!((10..70).contains(&waited), "{waited}");
    server.hangs.store(false, Ordering::Relaxed);
}

#[test]
fn a_film_that_stays_away_says_that_it_lost_touch() {
    let Some(clip) = film(60, "") else { return };
    let server = serve(&clip.file);
    server.rate.store(std::fs::metadata(&clip.file).unwrap().len() / 50, Ordering::Relaxed);
    let seat = seat();
    seat.open_from(&server, &PlayerChoices::default());
    seat.until("it plays", |seat| seat.time() > 0.5);
    server.hangs.store(true, Ordering::Relaxed);
    seat.until("it ran dry", |seat| seat.events.borrow().iter().rev().find(|event| matches!(event, PlayerEvent::Waiting(_))) == Some(&PlayerEvent::Waiting(true)));
    let mut waited = 0;
    while !seat.has(|event| matches!(event, PlayerEvent::Failed { .. } | PlayerEvent::LostTouch)) && waited < 400 { clock::turn(Duration::from_secs(1)); waited += 1; seat.pass(Duration::from_millis(5)) }
    println!("after {waited} s: {:?}", seat.events.borrow().iter().filter(|event| !is_time(event)).collect::<Vec<_>>());
    assert!(seat.has(|event| *event == PlayerEvent::WantsLink) && waited < 200, "{waited}");
    server.hangs.store(false, Ordering::Relaxed);
}
