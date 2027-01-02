//! Draws the words of a file, to look at them, or takes the time.
//!   draw <file> <seconds> <picture.png> [x y]      x and y from 0 to 1: anywhere on the screen
//!   draw <file> <seconds> time                     from there on, for ten seconds of a film with 24 pictures a second

use std::io::BufWriter;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use pplay_words::{Choice, Free, News, Place, Sheet, Style, What, Words, WordsScreen};

const SIZE: (u32, u32) = (1920, 1080);

fn next(words: &Words, at: f64) -> Option<Arc<Sheet>> {
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until { if let Some(sheet) = words.at(at) { return Some(sheet) } std::thread::yield_now() }
    None
}

/// As the painter does it, over gray, and without its smooth sizes.
fn mixed(sheet: &Sheet) -> Vec<u8> {
    let mut all = vec![96u8; (SIZE.0 * SIZE.1 * 3) as usize];
    for patch in &sheet.patches {
        let [x, y, w, h] = patch.to;
        for down in (y.max(0.0) as u32)..((y + h).min(SIZE.1 as f32) as u32) { for across in (x.max(0.0) as u32)..((x + w).min(SIZE.0 as f32) as u32) {
            let place = |at: u32, to: f32, size: f32, from: u32, whole: u32| from + (((at as f32 + 0.5 - to) / size * whole as f32) as u32).min(whole - 1);
            let (px, py) = (place(across, x, w, patch.from[0], patch.from[2]), place(down, y, h, patch.from[1], patch.from[3]));
            let at = ((py * sheet.page.width + px) * 4) as usize;
            let (Some(&[blue, green, red, covers]), Some(to)) = (sheet.page.bytes[at..].first_chunk::<4>(),
                all[((down * SIZE.0 + across) * 3) as usize..].first_chunk_mut::<3>()) else { continue };
            for (to, from) in to.iter_mut().zip([red, green, blue]) { *to = (from as u32 + *to as u32 * (255 - covers as u32) / 255).min(255) as u8 }
        } }
    }
    all
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let [file, at, to, place @ ..] = &given[..] else { return Err("draw <file> <seconds> <picture.png or time> [x y]".into()) };
    let at: f64 = at.parse()?;
    let (tell, news) = mpsc::channel();
    let words = Words::new(Vec::new(), move |one| { let _ = tell.send(one); });
    words.set_screen(&WordsScreen { size: SIZE, picture: [0.0, 0.0, SIZE.0 as f64, SIZE.1 as f64], film: SIZE, is_ordinary_hd: false });
    if let [x, y] = place { words.set_style(&Style { free: Some(Free { x: x.parse()?, y: y.parse()?, roof: 0.0, floor: 0.0, wide: 0.0 }),
        ..Style::default() }) }
    words.show(Place::First, Some(Choice::of(What::File(file.clone()))));
    if news.recv()? != News::Ready(Place::First) { return Err("nothing to read in that file".into()) }
    let began = Instant::now();
    let Some(first) = next(&words, at) else { return Err("nothing came".into()) };
    println!("first after {:.2} ms, {} patches on {} x {}", began.elapsed().as_secs_f64() * 1000.0, first.patches.len(), first.page.width, first.page.height);
    if to != "time" {
        let mut picture = png::Encoder::new(BufWriter::new(std::fs::File::create(to)?), SIZE.0, SIZE.1);
        picture.set_color(png::ColorType::Rgb);
        picture.write_header()?.write_image_data(&mixed(&first))?;
        return Ok(())
    }
    // One after the other, a second apart: each has to be drawn from nothing.
    let (mut slowest, mut whole) = (Duration::ZERO, Duration::ZERO);
    for jump in 1..=18 {
        std::thread::sleep(Duration::from_millis(60));
        let asked = Instant::now();
        if next(&words, at + jump as f64 * 1.0).is_none() { break }
        (slowest, whole) = (slowest.max(asked.elapsed()), whole + asked.elapsed());
    }
    println!("after a jump: {:.2} ms, at most {:.2} ms", whole.as_secs_f64() * 1e3 / 18.0, slowest.as_secs_f64() * 1e3);
    next(&words, at);
    // As a film asks: what moves is there or not, and how long the one who asks is held up.
    let (mut came, mut pages, mut longest, mut all, mut last) = (0, 0, Duration::ZERO, Duration::ZERO, first.page.id);
    let start = Instant::now();
    for picture in 1..=240u32 {
        std::thread::sleep((start + Duration::from_secs_f64(picture as f64 / 24.0)).saturating_duration_since(Instant::now()));
        let asked = Instant::now();
        let sheet = words.at(at + picture as f64 / 24.0);
        let took = asked.elapsed();
        (longest, all) = (longest.max(took), all + took);
        if let Some(sheet) = sheet { came += 1; if sheet.page.id != last { pages += 1; last = sheet.page.id } }
    }
    println!("240 pictures: {came} sheets, {pages} pages; asking took {:.1} us, at most {:.1} us", all.as_secs_f64() * 1e6 / 240.0,
        longest.as_secs_f64() * 1e6);
    Ok(())
}
