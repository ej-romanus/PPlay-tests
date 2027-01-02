//! How long laying out takes: `cargo run --release -p pplay-text --example speed`.

use std::hint::black_box;
use std::time::Instant;

use pplay_draw::text::{Cut, Font, Setting, Words};
use pplay_text::{add_font, carets, glyph, lay_out, prepare, width};

const SHORT: &str = "The Grand Budapest Hotel";
const LONG: &str = "A retired stage magician and his estranged daughter cross the country in a stolen ambulance to win back the theatre he lost at cards, pursued by everyone he ever fooled. On the way they meet an old friend.";

fn time(name: &str, count: usize, mut work: impl FnMut(usize)) {
    for number in 0..count / 10 { work(number + count) }
    let start = Instant::now();
    for number in 0..count { work(number) }
    println!("{name:50} {:8.2} microseconds", start.elapsed().as_secs_f64() * 1e6 / count as f64);
}

fn main() {
    let start = Instant::now();
    add_font("PPlayCinema-SemiBold", include_bytes!("../../../../App/Look/Fonts/PPlayCinema-SemiBold.ttf"));
    let setting = Setting { font: Font::named("PPlayCinema-SemiBold", 15.0), ..Setting::default() };
    lay_out(&"Hello".into(), &setting, None, None, 2.0);
    println!("{:50} {:8.2} microseconds", "the very first text", start.elapsed().as_secs_f64() * 1e6);
    let start = Instant::now();
    prepare();
    println!("{:50} {:8.2} microseconds", "beginning to look for the system's fonts", start.elapsed().as_secs_f64() * 1e6);
    lay_out(&"神".into(), &setting, None, None, 2.0);
    println!("{:50} {:8.2} microseconds", "until they are there", start.elapsed().as_secs_f64() * 1e6);

    let (short, long) = (Words::plain(SHORT), Words::plain(LONG));
    let two = Setting { lines: Some(2), ..setting.clone() };
    let small = Setting { lines: Some(1), least_scale: 0.6, ..setting.clone() };
    time("short, the same again", 1_000_000, |_| { black_box(lay_out(&short, &setting, Some(200.0), None, 2.0)); });
    time("short, the same again, from a new string", 1_000_000, |_| { black_box(lay_out(&Words::plain(SHORT), &setting, Some(200.0), None, 2.0)); });
    time("short, another width", 100_000, |number| { black_box(lay_out(&short, &setting, Some(200.0 + number as f64 * 0.001), None, 2.0)); });
    time("short, another width, on two lines", 100_000, |number| { black_box(lay_out(&short, &two, Some(110.0 + number as f64 * 0.0001), None, 2.0)); });
    time("short, another width, made smaller", 100_000, |number| { black_box(lay_out(&short, &small, Some(140.0 + number as f64 * 0.0001), None, 2.0)); });
    time("long, another width, all lines", 50_000, |number| { black_box(lay_out(&long, &setting, Some(300.0 + number as f64 * 0.001), None, 2.0)); });
    time("long, another width, cut after two lines", 50_000, |number| { black_box(lay_out(&long, &two, Some(300.0 + number as f64 * 0.001), None, 2.0)); });
    let new: Vec<Words> = (0..11_000).map(|number| Words::plain(format!("{SHORT} {number}"))).collect();
    time("short, new words", 10_000, |number| { black_box(lay_out(&new[number % 11_000], &setting, Some(300.0), None, 2.0)); });
    let new: Vec<Words> = (0..2_200).map(|number| Words::plain(format!("{LONG} {number}"))).collect();
    time("long, new words, cut after two lines", 2_000, |number| { black_box(lay_out(&new[number % 2_200], &two, Some(300.0), None, 2.0)); });
    time("width of new short words", 10_000, |number| { black_box(width(&format!("{number} {SHORT}"), &setting.font)); });
    time("carets of new short words", 10_000, |number| { black_box(carets(&format!("{SHORT} a {number}").into(), &setting, None, None, 2.0)); });
    let new: Vec<Words> = (0..11_000).map(|number| Words::plain(format!("千と千尋の神隠し {number}"))).collect();
    time("Japanese, new words", 10_000, |number| { black_box(lay_out(&new[number % 11_000], &setting, Some(300.0), None, 2.0)); });

    for cut in [Cut::Head, Cut::Middle] { lay_out(&long, &Setting { lines: Some(1), cut, ..setting.clone() }, Some(300.0), None, 2.0); }
    let run = lay_out(&short, &setting, None, None, 2.0).runs[0].clone();
    time("one letter as pixels, 30 high", 50_000, |number| { black_box(glyph::raster(&run.font, run.glyphs[number % run.glyphs.len()].id, 30.0, (number % 4) as u8, 0.0, 0.0)); });
}
