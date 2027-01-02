//! Draws the samples of `pplay-soft` with the graphics card, reads them back, and compares them with what `pplay-soft` makes of them. Then it
//! shows a few in a window, and measures.
//!
//!     scripts/wine.sh target/x86_64-pc-windows-gnullvm/debug/examples/compare.exe <folder for the pictures> [part of a name]

#[cfg(windows)]
fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let folder = std::path::PathBuf::from(arguments.get(1).map_or(".", |folder| folder));
    let wish = arguments.get(2).cloned().unwrap_or_default();
    let is_right = on_windows::compare(&folder, &wish);
    if wish.is_empty() { on_windows::parts(); on_windows::window(); on_windows::measure() }
    if !is_right { std::process::exit(1) }
}

#[cfg(not(windows))]
fn main() { println!("This needs Direct3D 11.") }

#[cfg(windows)]
mod on_windows {
    use std::path::Path;
    use std::rc::Rc;
    use std::time::Instant;

    use pplay_d3d::{D3d, Film, Graphics, Offscreen, Snap, Stage, Textures};
    use pplay_draw::text::Font;
    use pplay_draw::{Color, Corners, Picture, Renderer, Scene, What, point, rect, unit};
    use pplay_soft::samples::{self, Build};
    use pplay_soft::{Soft, compare as differ, difference, save};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    /// Draws until nothing wants to be drawn again.
    fn draw(away: &mut Offscreen, scene: &Scene) -> Picture {
        for _ in 0..4 { if !away.show(scene).expect("drawn").wants_again { break } }
        away.read_back().expect("read back")
    }

    pub fn compare(folder: &Path, wish: &str) -> bool {
        samples::fonts();
        let graphics = Graphics::any().expect("graphics");
        println!("{}", graphics.name());
        let mut away = Offscreen::new(&graphics).expect("a renderer");
        away.d3d.set_snap(Snap::Near);
        away.d3d.set_film(Film::Missing);
        let mut soft = Soft::new();
        let mut is_right = true;
        for scale in [1.0, 1.5, 2.0] {
            for (title, scene) in samples::all(scale) {
                let title = format!("{title}-{scale}");
                if !title.contains(wish) { continue }
                let now = Instant::now();
                let ours = draw(&mut away, &scene);
                let time = now.elapsed();
                soft.draw(&scene);
                let right = soft.picture();
                let apart = differ(&ours, &right);
                // The photo has stripes at its foot that are finer than the screen's pixels when it is small. They come out as one grey here, and as
                // wider stripes there.
                let most = if title.starts_with("page") { 120.0 } else if title.starts_with("letters") || title.starts_with("turns") { 30.0 } else { 17.0 };
                let word = if apart.seen <= most && apart.mean <= 1.0 { "" } else { is_right = false; "  <-- look" };
                println!(
                    "{title:28} most {:3} mean {:.3} share {:.4} seen {:5.1} at {:?} {:?} {:?}{word}",
                    apart.most,
                    apart.mean,
                    apart.share,
                    apart.seen,
                    apart.at,
                    away.d3d.counts(),
                    time
                );
                let _ = save(&ours, folder.join(format!("{title}-d3d.png")));
                let _ = save(&right, folder.join(format!("{title}-soft.png")));
                if let Some(picture) = difference(&ours, &right) { let _ = save(&picture, folder.join(format!("{title}-apart.png"))); }
            }
        }
        is_right
    }

    /// What is drawn only in part must look as if all of it had been drawn.
    pub fn parts() {
        let graphics = Graphics::any().expect("graphics");
        let scene = |step: i32| {
            let mut all = Build::new(400.0, 300.0, 1.0, None);
            all.shape(rect(0.0, 0.0, 400.0, 300.0), Corners::NONE, Color::bytes(20, 24, 40));
            for number in 0..20 {
                all.shape(rect(10.0 + 19.0 * number as f64, 20.0, 15.0, 120.0), Corners::all(5.0), Color::rgba(1.0, number as f32 / 20.0, 0.3, 0.8));
            }
            let area = rect(40.0, 160.0, 120.0, 90.0);
            all.begin(pplay_draw::Group { opacity: 0.6, blur: 6.0, area, colorfulness: 0.5, tint: None });
            all.shape(area.inset(10.0, 10.0), Corners::all(12.0), Color::rgb(1.0, 0.2, 0.1))
                .shape(rect(60.0, 180.0, 30.0, if step > 3 { 50.0 } else { 30.0 }), Corners::NONE, Color::WHITE)
                .end();
            all.shape(rect(200.0 + step as f64 * 10.0, 200.0, 40.0, 40.0), Corners::circular(20.0), Color::WHITE);
            all.scene
        };
        let (mut kept, mut fresh) = (Offscreen::new(&graphics).expect("a renderer"), None);
        for step in [0, 1, 2, 2, 3, 4, 5, 0] {
            let drawn = kept.show(&scene(step)).expect("drawn");
            let new = fresh.insert(Offscreen::new(&graphics).expect("a renderer"));
            new.show(&scene(step)).expect("drawn");
            let apart = differ(&kept.read_back().expect("read"), &new.read_back().expect("read"));
            assert_eq!(apart.most, 0, "step {step}: {apart:?}");
            println!("step {step}: changed {:?}", drawn.changed);
        }
        assert_eq!(kept.show(&scene(0)).expect("drawn").changed, None);
        println!("parts are right");
    }

    unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(window, message, w, l) } }

    pub fn window() {
        // SAFETY: a plain window.
        let window = unsafe {
            let module = GetModuleHandleW(None).expect("module");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(answer), hInstance: module.into(), lpszClassName: w!("PPlay test"), ..Default::default() });
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("PPlay test"), w!("PPlay"), WS_POPUP | WS_VISIBLE, 0, 0, 640, 400, None, None, Some(module.into()), None)
                .expect("window")
        };
        let mut stage = Stage::new(window, (640, 400)).expect("a stage");
        println!("planes: {}, {}", stage.has_planes(), pplay_d3d::has_planes());
        let scene = |w: f64, h: f64| {
            let mut all = Build::new(w, h, 1.0, Some(Color::bytes(10, 10, 30)));
            all.shape(rect(20.0, 20.0, w - 40.0, h - 40.0), Corners::all(30.0), Color::rgb(0.9, 0.3, 0.2));
            all.scene
        };
        let first = stage.show(&scene(640.0, 400.0), true).expect("shown");
        let again = stage.show(&scene(640.0, 400.0), true).expect("shown");
        assert!(first.is_new && !again.is_new, "{first:?} {again:?}");
        stage.resize((500, 300));
        assert!(stage.show(&scene(500.0, 300.0), false).expect("shown").is_new);
        let number = stage.graphics().number();
        stage.renew().expect("renewed");
        let renewed = stage.show(&scene(500.0, 300.0), false).expect("shown");
        assert!(renewed.is_new && renewed.is_renewed && stage.graphics().number() != number, "{renewed:?}");
        // The film as a texture, below the interface.
        let film = Offscreen::new(stage.graphics());
        let mut film = film.expect("a renderer");
        film.show(&scene(320.0, 180.0)).expect("drawn");
        stage.set_film_texture(film.texture()).expect("film");
        let mut all = Build::new(500.0, 300.0, 1.0, None);
        all.add(What::Film { area: rect(0.0, 10.0, 500.0, 280.0), corners: Corners::NONE }).shape(
            rect(200.0, 200.0, 100.0, 40.0),
            Corners::all(12.0),
            Color::rgba(1.0, 1.0, 1.0, 0.7),
        );
        assert!(stage.show(&all.scene, false).expect("shown").is_new);
        let picture = stage.picture(&all.scene).expect("a picture");
        let _ = save(&picture, std::env::args().nth(1).map_or_else(|| "film.png".into(), |folder| std::path::PathBuf::from(folder).join("film.png")));
        assert_eq!(&picture.pixels[(150 * 500 + 60) * 4..][..4], &[230, 77, 51, 255]);
        println!("the window is right");
    }

    /// Two thousand things, as on a page that is much fuller than any of PPlay's.
    pub fn measure() {
        let graphics = Graphics::any().expect("graphics");
        let textures = Textures::new(&graphics);
        let mut d3d = D3d::new(&graphics, &textures).expect("a renderer");
        let photos: Vec<Picture> = (0..24).map(|number| samples::photo(300 + number, 450)).collect();
        let now = Instant::now();
        for photo in &photos { textures.prepare(photo) }
        println!("a poster of 300 by 450 to the graphics card: {:?}", now.elapsed() / 24);
        let scene = |from: f64| {
            let mut all = Build::new(1600.0, 1000.0, 1.0, Some(Color::bytes(12, 12, 20)));
            let shades = pplay_draw::linear(&[Color::CLEAR, Color::BLACK], unit(0.5, 0.0), unit(0.5, 1.0));
            let heart = pplay_draw::Path::new().ellipse(rect(0.0, 0.0, 14.0, 14.0)).clone();
            let mut number = 0;
            while all.scene.items.len() < 2000 {
                let (x, y) = (from + (number % 40) as f64 * 40.0, (number / 40) as f64 * 100.0);
                let area = rect(x, y, 36.0, 54.0);
                let corners = Corners::all(8.0);
                all.shadow(area, corners, Color::rgba(0.0, 0.0, 0.0, 0.4), 6.0)
                    .picture(&photos[number % 24], area, rect(0.0, 0.0, 1.0, 1.0), corners, None)
                    .shape(area, corners, shades.clone());
                all.line(area, corners, Color::rgba(1.0, 1.0, 1.0, 0.2), 1.0).path(heart.moved(x + 4.0, y + 4.0), Color::rgba(1.0, 0.3, 0.3, 0.9), None);
                number += 1;
            }
            all.scene
        };
        let (one, two) = (scene(0.0), scene(0.5));
        for _ in 0..3 { d3d.plan(&one, (1600, 1000)); d3d.plan(&two, (1600, 1000)) }
        let now = Instant::now();
        for _ in 0..100 { d3d.plan(&one, (1600, 1000)); d3d.plan(&two, (1600, 1000)) }
        println!("{} items, {:?} things and draws: {:?} to plan", one.items.len(), d3d.counts(), now.elapsed() / 200);
        let mut away = Offscreen::with(d3d);
        for _ in 0..3 { away.show(&one).expect("drawn"); away.show(&two).expect("drawn"); }
        let now = Instant::now();
        for _ in 0..10 { away.show(&one).expect("drawn"); away.show(&two).expect("drawn"); }
        println!("with handing it to the graphics card: {:?}", now.elapsed() / 20);
        let text: Rc<str> = "The quick brown fox jumps over the lazy dog, and then it goes home and watches a film until late at night.".into();
        let mut all = Build::new(1600.0, 1000.0, 1.0, None);
        for line in 0..40 { all.text(&text, Font::named("PPlayCinema-Medium", 15.0), point(10.0, line as f64 * 24.0), Color::WHITE, None); }
        let mut d3d = D3d::new(&graphics, &textures).expect("a renderer");
        let now = Instant::now();
        d3d.plan(&all.scene, (1600, 1000));
        let first = now.elapsed();
        d3d.plan(&all.scene, (1600, 1000));
        let now = Instant::now();
        for _ in 0..100 { d3d.plan(&all.scene, (1600, 1000)) }
        println!("{} letters: {first:?} the first time, then {:?}", d3d.counts().0, now.elapsed() / 100);
    }
}
