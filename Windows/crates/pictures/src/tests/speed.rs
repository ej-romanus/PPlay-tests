//! How long things take. `cargo test -p pplay-pictures --release -- --ignored --nocapture speed`, with the folder of pictures in `PICTURES`.

use std::time::Instant;

use pplay_draw::size;
use pplay_logic::look::{Theme, ThemeName};

use super::{Folder, url};
use crate::{Cut, Haste, Icon, Pictures};

fn middle(times: usize, mut work: impl FnMut()) -> f64 {
    let mut all: Vec<f64> = (0..times).map(|_| { let start = Instant::now(); work(); start.elapsed().as_secs_f64() * 1000.0 }).collect();
    all.sort_by(f64::total_cmp);
    all[times / 2]
}

#[test]
#[ignore = "only measures"]
fn speed() {
    let folder = std::env::var("PICTURES").expect("PICTURES is a folder with poster.jpg and wide.jpg");
    let theme = Theme::new(ThemeName::Cinema, None, None);
    let poster = Cut::poster(size(166.0, 249.0), 2.0, &theme);
    for (name, cut) in [("poster.jpg", poster), ("poster_prog.jpg", poster), ("poster.webp", poster), ("poster.png", poster),
        ("wide.jpg", Cut::new(size(1920.0, 1080.0), 1.0)),
                        ("wide.jpg", Cut { melts: true, corner: 16.0, ..Cut::new(size(1280.0, 720.0), 1.0) }),
                            ("wide.jpg", Cut::new(size(212.0, 119.0), 2.0)), ("uhd.jpg", Cut::new(size(1920.0, 1080.0), 1.0))] {
        let Ok(data) = std::fs::read(format!("{folder}/{name}")) else { continue };
        println!("RESULT {name} to {}x{}: {:.2} ms", cut.size.w * cut.scale, cut.size.h * cut.scale,
            middle(41, || { std::hint::black_box(cut.make(&data).unwrap()); }));
    }
    let kept = Folder::new();
    let (address, file) = (url("https://films.example/1.jpg"), std::fs::read(format!("{folder}/poster.jpg")).unwrap());
    let pictures = Pictures::new(kept.0.clone(), std::sync::Arc::new(move |_| { let file = file.clone(); Box::pin(async move { Some(file.into()) }) }));
    pplay_base::exec::run_until(pictures.picture(&address, poster, Haste::Normal)).unwrap();
    for number in 0..200 { pplay_base::exec::run_until(pictures.picture(&url(&format!("https://films.example/{number}/poster.jpg")), poster, Haste::Normal)); }
    println!("RESULT ready from memory, among 200: {:.0} ns", middle(41, || for _ in 0..1000 { std::hint::black_box(pictures.ready(Some(&address), &poster));
        }) * 1000.0);
    pictures.forget();
    std::thread::sleep(std::time::Duration::from_secs(3));
    println!("RESULT from disk, with the way there and back: {:.2} ms", middle(41,
        || { pictures.forget(); pplay_base::exec::run_until(pictures.picture(&address, poster, Haste::Normal)).unwrap(); }));
    let mut number = 0.0;
    println!("RESULT a new icon: {:.3} ms", middle(41, || { number += 0.5; std::hint::black_box(Icon::Gear.picture(24.0 + number, 2.0)); }));
    println!("RESULT a known icon: {:.0} ns", middle(41, || for _ in 0..1000 { std::hint::black_box(Icon::Gear.picture(24.0, 2.0)); }) * 1000.0);
}
