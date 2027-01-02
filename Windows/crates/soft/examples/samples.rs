//! Writes every sample as a PNG into a folder, and says how long each took. `cargo run -p pplay-soft --example samples -- folder [scale]`

use pplay_draw::Renderer;
use pplay_soft::{Soft, samples};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(folder) = args.next() else { eprintln!("samples <folder> [scale]"); std::process::exit(2) };
    let scale = args.next().and_then(|scale| scale.parse().ok()).unwrap_or(2.0);
    std::fs::create_dir_all(&folder)?;
    let mut soft = Soft::with_film(samples::photo(960, 540));
    for (name, scene) in samples::all(scale) {
        let start = std::time::Instant::now();
        soft.draw(&scene);
        let first = start.elapsed();
        let start = std::time::Instant::now();
        soft.draw(&scene);
        println!("{name:15} {:4}x{:<4} {:6.1} ms, again {:6.1} ms", soft.width(), soft.height(), first.as_secs_f64() * 1e3, start.elapsed().as_secs_f64() * 1e3);
        soft.save(format!("{folder}/{name}.png"))?;
    }
    Ok(())
}
