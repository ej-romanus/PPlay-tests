//! Plays a tone through a way out of Windows' and measures it: how well the clock runs, how often the thread wakes, and what is heard after pauses, jumps and
//! other speeds. For looking at a real computer's sound, and for Wine.
//!
//!     play.exe [usual|shared|spatial|counted|ac3] [seconds] [channels]
//!
//! `ac3` asks for a receiver first: without one it says NoBits and goes on with plain sound. Nothing but that answer is tried, as there is no film in it.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pplay_reel::{Block, Lane, Place, Stop};
use pplay_sound::bursts::{Bits, Coding};
use pplay_sound::{Counting, News, Output, Speaker, Way};

fn device(way: &str) -> Box<dyn Output> {
    #[cfg(windows)]
    match way {
        "shared" => return Box::new(pplay_sound::windows::Device::forced(Way::Shared)),
        "spatial" => return Box::new(pplay_sound::windows::Device::forced(Way::Spatial)),
        "counted" => {}
        _ => return Box::new(pplay_sound::windows::Device::new()),
    }
    _ = (way, Way::Shared);
    Box::new(Counting::new())
}

fn main() {
    let list: Vec<String> = std::env::args().skip(1).collect();
    let (way, seconds) = (list.first().map_or("usual", |way| way.as_str()), list.get(1).and_then(|s| s.parse().ok()).unwrap_or(10.0));
    let all = [
        Place::Left,
        Place::Right,
        Place::Centre,
        Place::Low,
        Place::SideLeft,
        Place::SideRight,
        Place::BackLeft,
        Place::BackRight,
        Place::TopFrontLeft,
        Place::TopFrontRight,
        Place::TopBackLeft,
        Place::TopBackRight,
    ];
    let places: Arc<[Place]> = all[..list.get(2).and_then(|s| s.parse().ok()).unwrap_or(2usize).clamp(1, 12)].into();
    #[cfg(windows)]
    println!("Windows plays to: {:?}", pplay_sound::windows::current_kind());

    let stop = Stop::new();
    let lane: Lane<Block> = Lane::of(&stop, 24);
    let news = Arc::new(Mutex::new(vec![]));
    let (told, begin) = (news.clone(), Instant::now());
    let speaker = Speaker::new(lane.clone(), &stop, device(way), move |one| {
        println!("{:7.3} {one:?}", begin.elapsed().as_secs_f64());
        told.lock().unwrap().push(one)
    });
    if way == "ac3" {
        speaker.set_bits(Some(Bits { coding: Coding::Ac3, rate: 48000 }))
    }
    speaker.set_volume(0.5);
    // Each speaker has a tone of its own: 200 Hz, 300 Hz and so on.
    let (feed, over, heard, mut is_carrier) = (lane.clone(), stop.clone(), news.clone(), way == "ac3");
    std::thread::spawn(move || {
        let (mut next, mut serial) = (0u64, 0);
        while !over.is_on() {
            if over.serial() != serial { serial = over.serial(); next = 100 * 48000 }
            // What the bits are doesn't matter to a device that says no.
            if is_carrier && heard.lock().unwrap().iter().any(|one| matches!(one, News::NoBits(_))) { (is_carrier, next) = (false, 0) }
            let places: Arc<[Place]> = if is_carrier { [Place::Other; 2].into() } else { places.clone() };
            let samples = (0..1024u64)
                .flat_map(|i| {
                    let t = (next + i) as f64 / 48000.0;
                    (0..places.len()).map(move |k| ((200.0 + 100.0 * k as f64) * t * std::f64::consts::TAU).sin() as f32 * 0.5)
                })
                .collect();
            if feed.give(serial, Block { at: next as f64 / 48000.0, serial, rate: 48000, places: places.clone(), samples }).is_err() {
                return;
            }
            next += 1024;
        }
    });
    let wait = |what: fn(&News) -> bool| {
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(5) && !news.lock().unwrap().iter().any(what) {
            std::thread::sleep(Duration::from_millis(1))
        }
        begin.elapsed()
    };
    println!("ready after {:?}", wait(|one| matches!(one, News::Ready(0))));
    let clock = speaker.clock();
    let pressed = Instant::now();
    speaker.play();
    while !clock.is_moving() && pressed.elapsed() < Duration::from_secs(5) { std::thread::sleep(Duration::from_micros(200)) }
    println!("plays after {:?}", pressed.elapsed());
    let measure = |seconds: f64, speed: f64| {
        let (from, at) = (Instant::now(), clock.now());
        let (mut least, mut most, mut back, mut last) = (f64::MAX, f64::MIN, 0, at);
        while from.elapsed().as_secs_f64() < seconds {
            std::thread::sleep(Duration::from_millis(3));
            let now = Instant::now();
            let film = clock.at(now);
            if film < last { back += 1 }
            last = film;
            let off = film - at - (now - from).as_secs_f64() * speed;
            (least, most) = (least.min(off), most.max(off));
        }
        println!("  clock over {seconds:.0} s at {speed}: off by {:.2} to {:.2} ms, {back} times back", least * 1000.0, most * 1000.0);
    };
    measure(seconds, 1.0);
    speaker.pause();
    std::thread::sleep(Duration::from_millis(200));
    let at = clock.now();
    std::thread::sleep(Duration::from_millis(500));
    println!("paused: {} ms in half a second", (clock.now() - at) * 1000.0);
    let pressed = Instant::now();
    speaker.play();
    while !clock.is_moving() && pressed.elapsed() < Duration::from_secs(5) { std::thread::sleep(Duration::from_micros(200)) }
    println!("goes on after {:?}, at {:.1} ms from where it was", pressed.elapsed(), (clock.now() - at) * 1000.0);
    std::thread::sleep(Duration::from_millis(1000));
    speaker.set_speed(1.5, true);
    std::thread::sleep(Duration::from_millis(400));
    measure(3.0, 1.5);
    speaker.set_speed(1.0, true);
    std::thread::sleep(Duration::from_millis(1800));
    println!("lock: {}", clock.lock_to(1.001));
    std::thread::sleep(Duration::from_millis(500));
    measure(3.0, 1.001);
    let (pressed, serial) = (Instant::now(), stop.jumps());
    speaker.jump(Some(100.0), serial);
    while !clock.is_moving() && pressed.elapsed() < Duration::from_secs(5) { std::thread::sleep(Duration::from_micros(200)) }
    println!("a jump takes {:?}, and the clock says {:.3}", pressed.elapsed(), clock.now());
    measure(3.0, 1.001);
    println!("news: {}", news.lock().unwrap().len());
    drop(speaker);
    std::thread::sleep(Duration::from_millis(200));
    stop.turn_on();
}
