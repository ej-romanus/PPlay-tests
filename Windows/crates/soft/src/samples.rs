//! Small scenes that together use everything a [`Scene`] can hold, for the tests of every renderer.

use std::rc::Rc;
use std::sync::Once;

use pplay_draw::text::{Font, Setting, Words};
use pplay_draw::{
    Cap, Clip, Color, Corners, Fill, Group, H, Item, Join, Line, Path, Picture, Point, Rect, Scene, Stop, Unit, What, Xf, linear, point, rect, size, unit,
};

const RED: Color = Color::rgb(0.93, 0.26, 0.21);
const GOLD: Color = Color::rgb(0.98, 0.76, 0.18);
const GREEN: Color = Color::rgb(0.2, 0.78, 0.45);
const BLUE: Color = Color::rgb(0.18, 0.5, 0.96);
const NIGHT: Color = Color::rgb(0.07, 0.08, 0.11);
const PAPER: Color = Color::rgb(0.95, 0.94, 0.91);

/// All of them with their names, 480 by 320 points large, but for the last, which is a whole page.
pub fn all(scale: f64) -> Vec<(&'static str, Scene)> {
    vec![
        ("shapes", shapes(scale)), ("lines", lines(scale)), ("linear", linear_fills(scale)), ("round_fills", round_fills(scale)), ("paths", paths(scale)),
        ("shadows", shadows(scale)), ("pictures", pictures(scale)), ("icons", icons(scale)), ("letters", letters(scale)), ("letters_turned", letters_turned(scale)),
        ("clips", clips(scale)), ("groups", groups(scale)), ("blurs", blurs(scale)), ("masks", masks(scale)), ("film", film(scale)), ("turns", turns(scale)),
        ("page", page(scale)),
    ]
}

/// Puts a scene together.
pub struct Build { pub scene: Scene, pub xf: Xf, pub clip: u32, pub opacity: f32 }

impl Build {
    pub fn new(w: f64, h: f64, scale: f64, ground: Option<Color>) -> Build {
        let mut scene = Scene::default();
        scene.clear(size(w, h), scale);
        let mut build = Build { scene, xf: Xf::ID, clip: 0, opacity: 1.0 };
        if let Some(ground) = ground { build.shape(rect(0.0, 0.0, w, h), Corners::NONE, ground); }
        build
    }
    pub fn add(&mut self, what: What) -> &mut Build { self.scene.items.push(Item { what, xf: self.xf, clip: self.clip, opacity: self.opacity }); self }
    pub fn shape(&mut self, area: Rect, corners: Corners, fill: impl Into<Fill>) -> &mut Build { self.add(What::Shape { area, corners, fill: fill.into(), line: None }) }
    pub fn line(&mut self, area: Rect, corners: Corners, fill: impl Into<Fill>, line: f64) -> &mut Build { self.add(What::Shape { area, corners, fill: fill.into(), line: Some(line) }) }
    pub fn path(&mut self, path: Path, fill: impl Into<Fill>, line: Option<Line>) -> &mut Build { self.add(What::Path { path: Rc::new(path), fill: fill.into(), line }) }
    pub fn shadow(&mut self, area: Rect, corners: Corners, color: Color, radius: f64) -> &mut Build { self.add(What::Shadow { area, corners, color, radius }) }
    pub fn picture(&mut self, picture: &Picture, area: Rect, part: Rect, corners: Corners, tint: Option<Color>) -> &mut Build {
        self.add(What::Picture { picture: picture.clone(), area, part, corners, tint })
    }
    pub fn begin(&mut self, group: Group) -> &mut Build { self.add(What::Begin(group)) }
    pub fn mask(&mut self) -> &mut Build { self.add(What::Mask) }
    pub fn end(&mut self) -> &mut Build { self.add(What::End) }
    /// What comes now lies in this, and in what the things before lay in.
    pub fn cut(&mut self, area: Rect, corners: Corners, path: Option<Path>) -> &mut Build {
        self.scene.clips.push(Clip { area, corners, xf: self.xf, parent: self.clip, path: path.map(Rc::new) });
        self.clip = self.scene.clips.len() as u32 - 1;
        self
    }
    pub fn text(&mut self, text: &str, font: Font, at: Point, color: Color, width: Option<f64>) -> &mut Build {
        fonts();
        let setting = Setting { font, align: H::Leading, ..Setting::default() };
        let laid = pplay_text::lay_out(&Words::plain(text), &setting, width, None, self.scene.scale);
        for run in &laid.runs { self.add(What::Glyphs { run: run.clone(), at, color }); }
        self
    }
}

/// The app's own, so that letters look the same wherever the samples are drawn.
pub fn fonts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        macro_rules! add { ($($name:literal),*) => { $( pplay_text::add_font($name, include_bytes!(concat!("../../../../App/Look/Fonts/", $name, ".ttf"))); )* } }
        add!("PPlayCinema-Regular", "PPlayCinema-SemiBold", "PPlayCinema-Bold", "PPlayCinema-Title", "PPlayBlackout-Title");
    });
}

/// A picture with soft colours, fine lines and sharp edges, the same every time.
pub fn photo(width: u32, height: u32) -> Picture {
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    let (w, h) = (width as f32, height as f32);
    for y in 0..height {
        for x in 0..width {
            let (u, v) = ((x as f32 + 0.5) / w, (y as f32 + 0.5) / h);
            let sky = Color::rgb(0.10, 0.16, 0.38).mix(Color::rgb(0.98, 0.55, 0.32), (v * 1.35).min(1.0));
            let sun = ((u - 0.66) * w / h).hypot(v - 0.42);
            let mut color = if sun < 0.13 { Color::rgb(1.0, 0.9, 0.66) } else { sky };
            for (number, shade) in [(0, 0.30f32), (1, 0.19), (2, 0.09)] {
                let n = number as f32;
                let hill = 0.60 + n * 0.12 + 0.07 * (u * (7.0 + 3.0 * n) + n * 2.1).sin() + 0.02 * (u * 31.0 + n).sin();
                if v > hill { color = Color::rgb(shade * 0.9, shade, shade * 1.5) }
            }
            // Fine lines that flicker when a picture is made smaller badly.
            if v > 0.94 && x % 4 < 2 { color = Color::WHITE }
            if x < 3 || y < 3 || x + 3 >= width || y + 3 >= height { color = GOLD }
            pixels.extend([color.r, color.g, color.b, 1.0].map(|part| (part * 255.0 + 0.5) as u8));
        }
    }
    Picture::new(width, height, pixels)
}

/// Squares of four colours, each with its own opacity, the same every time.
pub fn tiles(side: u32, tile: u32) -> Picture {
    let colors = [(RED, 1.0), (GOLD, 0.75), (GREEN, 0.5), (BLUE, 1.0)];
    let pixels = (0..side * side).flat_map(|at| {
        let (x, y) = (at % side / tile, at / side / tile);
        let (color, opacity) = colors[((x + y * 3) % 4) as usize];
        [color.r * opacity, color.g * opacity, color.b * opacity, opacity].map(|part| (part * 255.0 + 0.5) as u8)
    }).collect();
    Picture::new(side, side, pixels)
}

/// A star, of which only the opacity counts.
pub fn icon(side: u32) -> Picture {
    let middle = side as f64 / 2.0;
    let mut path = Path::new();
    star(&mut path, point(middle, middle), middle * 0.95, middle * 0.42);
    let mut pixels = tiny_skia::Pixmap::new(side.max(1), side.max(1)).expect("an icon has a size");
    if let Some(path) = path.skia(Xf::ID) {
        let paint = tiny_skia::Paint { anti_alias: true, ..tiny_skia::Paint::default() };
        pixels.fill_path(&path, &paint, tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
    }
    Picture::shape(side, side, pixels.take())
}

fn star(path: &mut Path, middle: Point, far: f64, near: f64) {
    for number in 0..10 {
        let away = if number % 2 == 0 { far } else { near };
        let (sin, cos) = (number as f64 * 36.0 - 90.0).to_radians().sin_cos();
        let (x, y) = (middle.x + away * cos, middle.y + away * sin);
        if number == 0 { path.move_to(x, y); } else { path.line_to(x, y); }
    }
    path.close();
}

const WHOLE: Rect = rect(0.0, 0.0, 1.0, 1.0);

fn stops(all: &[(Color, f32)]) -> Rc<[Stop]> { all.iter().map(|(color, at)| Stop { color: *color, at: *at }).collect() }

fn shapes(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    b.shape(rect(20.0, 20.0, 80.0, 60.0), Corners::NONE, RED);
    b.shape(rect(120.0, 20.0, 80.0, 60.0), Corners::all(14.0), GOLD);
    b.shape(rect(220.0, 20.0, 80.0, 60.0), Corners::circular(14.0), GREEN);
    b.shape(rect(320.0, 20.0, 60.0, 60.0), Corners::circular(30.0), BLUE);
    b.shape(rect(400.0, 20.0, 60.0, 60.0), Corners::all(99.0), PAPER);
    b.shape(rect(20.0, 100.0, 160.0, 36.0), Corners::all(18.0), PAPER);
    b.shape(rect(200.0, 100.0, 120.0, 60.0), Corners { top_leading: 28.0, top_trailing: 6.0, bottom_trailing: 0.0, bottom_leading: 16.0, ..Corners::NONE }, RED);
    // The last places have parts of a pixel, as in the middle of a movement.
    b.shape(rect(340.3, 100.4, 50.0, 40.0), Corners::NONE, GOLD);
    b.shape(rect(410.3, 100.4, 50.0, 40.0), Corners::all(10.0), GOLD);
    for number in 0..6 {
        b.shape(rect(20.0 + 36.0 * number as f64, 200.0, 80.0, 80.0), Corners::all(20.0), Color::WHITE.opacity(0.16));
    }
    b.opacity = 0.5;
    b.shape(rect(320.0, 190.0, 90.0, 90.0), Corners::all(24.0), RED).shape(rect(360.0, 210.0, 90.0, 90.0), Corners::all(24.0), BLUE);
    for number in 0..10 { b.shape(rect(20.0 + 10.0 * number as f64, 296.0, 5.0, 1.0), Corners::NONE, PAPER); }
    b.scene
}

fn lines(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    for (number, width) in [0.5, 1.0, 2.0, 5.0, 12.0].into_iter().enumerate() {
        let x = 20.0 + 90.0 * number as f64;
        b.line(rect(x, 20.0, 76.0, 50.0), Corners::NONE, PAPER, width);
        b.line(rect(x, 84.0, 76.0, 50.0), Corners::all(14.0), GOLD, width);
        b.line(rect(x, 148.0, 76.0, 36.0), Corners::all(18.0), GREEN, width);
        b.line(rect(x, 198.0, 50.0, 50.0), Corners::circular(25.0), linear(&[RED, BLUE], Unit::TOP, Unit::BOTTOM), width);
    }
    // A line lies within its area: nothing of the green may be seen around it.
    b.shape(rect(20.0, 264.0, 120.0, 40.0), Corners::all(12.0), GREEN).line(rect(20.0, 264.0, 120.0, 40.0), Corners::all(12.0), RED, 4.0);
    b.line(rect(160.0, 264.0, 60.0, 40.0), Corners::all(8.0), BLUE, 30.0);
    b.shape(rect(240.0, 264.0, 120.0, 40.0), Corners::all(20.0), Color::WHITE.opacity(0.1)).line(rect(240.0, 264.0, 120.0, 40.0), Corners::all(20.0), Color::WHITE.opacity(0.25), 1.0);
    b.scene
}

fn linear_fills(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(PAPER));
    b.shape(rect(20.0, 20.0, 130.0, 80.0), Corners::NONE, linear(&[RED, GOLD], Unit::LEADING, Unit::TRAILING));
    b.shape(rect(170.0, 20.0, 130.0, 80.0), Corners::all(16.0), linear(&[RED, GOLD, GREEN, BLUE], Unit::TOP, Unit::BOTTOM));
    b.shape(rect(320.0, 20.0, 140.0, 80.0), Corners::all(16.0), linear(&[Color::WHITE, NIGHT], Unit::TOP_LEADING, Unit::BOTTOM_TRAILING));
    // To nothing, both ways, and with the same place twice, which is a sharp edge.
    b.shape(rect(20.0, 120.0, 130.0, 80.0), Corners::NONE, linear(&[Color::BLACK, Color::CLEAR], Unit::BOTTOM, Unit::TOP));
    b.shape(rect(170.0, 120.0, 130.0, 80.0), Corners::NONE, linear(&[BLUE.opacity(0.0), BLUE], Unit::LEADING, Unit::TRAILING));
    let hard = stops(&[(RED, 0.2), (GOLD, 0.35), (GOLD, 0.5), (BLUE, 0.5), (GREEN, 0.9)]);
    b.shape(rect(320.0, 120.0, 140.0, 80.0), Corners::NONE, Fill::Linear { stops: hard, from: Unit::LEADING, to: Unit::TRAILING });
    // Beginning and ending within the area, and beyond it.
    let some = stops(&[(NIGHT, 0.0), (RED, 1.0)]);
    b.shape(rect(20.0, 220.0, 130.0, 80.0), Corners::all(40.0), Fill::Linear { stops: some.clone(), from: unit(0.3, 0.3), to: unit(0.6, 0.8) });
    b.shape(rect(170.0, 220.0, 130.0, 80.0), Corners::NONE, Fill::Linear { stops: some, from: unit(-1.0, 0.5), to: unit(2.0, 0.5) });
    b.opacity = 0.5;
    b.shape(rect(320.0, 220.0, 140.0, 80.0), Corners::all(20.0), linear(&[RED, BLUE], Unit::LEADING, Unit::TRAILING));
    b.scene
}

fn round_fills(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    let warm = stops(&[(GOLD, 0.0), (RED, 0.6), (RED.opacity(0.0), 1.0)]);
    b.shape(rect(20.0, 20.0, 130.0, 130.0), Corners::NONE, Fill::Radial { stops: warm.clone(), center: Unit::CENTER, from: 0.0, to: 65.0 });
    b.shape(rect(170.0, 20.0, 130.0, 130.0), Corners::all(24.0), Fill::Radial { stops: warm.clone(), center: Unit::TOP_LEADING, from: 20.0, to: 150.0 });
    b.shape(rect(320.0, 20.0, 140.0, 130.0), Corners::NONE, Fill::Radial { stops: stops(&[(PAPER, 0.0), (BLUE, 1.0)]), center: unit(0.7, 0.4), from: 30.0, to: 31.0 });
    let wheel = stops(&[(RED, 0.0), (GOLD, 0.25), (GREEN, 0.5), (BLUE, 0.75), (RED, 1.0)]);
    b.shape(rect(20.0, 170.0, 130.0, 130.0), Corners::circular(65.0), Fill::Angular { stops: wheel.clone(), center: Unit::CENTER });
    b.line(rect(170.0, 170.0, 130.0, 130.0), Corners::circular(65.0), Fill::Angular { stops: wheel, center: Unit::CENTER }, 14.0);
    b.shape(rect(320.0, 170.0, 140.0, 130.0), Corners::all(20.0), Fill::Angular { stops: stops(&[(PAPER, 0.1), (NIGHT, 0.6), (GOLD, 0.6), (GOLD, 0.8)]), center: unit(0.3, 0.6) });
    b.scene
}

fn paths(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(PAPER));
    let mut one = Path::new();
    star(&mut one, point(70.0, 70.0), 50.0, 20.0);
    b.path(one.clone(), RED, None).path(one.moved(110.0, 0.0), linear(&[GOLD, RED], Unit::TOP, Unit::BOTTOM), None);
    b.path(one.moved(220.0, 0.0), BLUE, Some(Line::new(3.0))).path(one.moved(330.0, 0.0), BLUE, Some(Line { join: Join::Round, ..Line::new(8.0) }));
    // Holes by both rules.
    let mut ring = Path { even_odd: true, ..Path::new() };
    ring.ellipse(rect(20.0, 130.0, 80.0, 80.0)).ellipse(rect(40.0, 150.0, 40.0, 40.0));
    b.path(ring.clone(), GREEN, None).path(Path { even_odd: false, ..ring.moved(90.0, 0.0) }, GREEN, None);
    // Ends and bends.
    for (number, (cap, join)) in [(Cap::Butt, Join::Miter), (Cap::Round, Join::Round), (Cap::Square, Join::Bevel)].into_iter().enumerate() {
        let mut bend = Path::new();
        let x = 215.0 + 85.0 * number as f64;
        bend.move_to(x, 200.0).line_to(x + 28.0, 145.0).line_to(x + 56.0, 200.0);
        b.path(bend.clone(), NIGHT, Some(Line { cap, join, ..Line::new(14.0) })).path(bend, GOLD, Some(Line::new(1.0)));
    }
    let mut wave = Path::new();
    wave.move_to(20.0, 250.0).cubic_to(point(80.0, 200.0), point(140.0, 300.0), point(200.0, 250.0)).quad_to(point(240.0, 210.0), point(280.0, 250.0));
    b.path(wave.clone(), BLUE, Some(Line::round(4.0)));
    b.path(wave.moved(0.0, 24.0), RED, Some(Line { dash: Some((Rc::from([12.0, 6.0]), 0.0)), ..Line::new(3.0) }));
    b.path(wave.moved(0.0, 48.0), RED, Some(Line { dash: Some((Rc::from([0.0, 9.0]), 4.0)), ..Line::round(5.0) }));
    // A ring that shows how far something has come.
    let mut part = Path::new();
    part.arc(point(350.0, 265.0), 32.0, 32.0, -90.0, 150.0, true);
    b.path(part.clone(), NIGHT.opacity(0.15), Some(Line::round(10.0))).path(part.moved(85.0, 0.0), linear(&[GOLD, RED], Unit::LEADING, Unit::TRAILING), Some(Line::round(10.0)));
    b.scene
}

fn shadows(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(PAPER));
    let dark = Color::BLACK.opacity(0.6);
    for (number, radius) in [0.0, 2.0, 8.0, 20.0].into_iter().enumerate() {
        let x = 40.0 + 110.0 * number as f64;
        b.shadow(rect(x, 34.0, 70.0, 50.0), Corners::NONE, dark, radius).shape(rect(x, 30.0, 70.0, 50.0), Corners::NONE, Color::WHITE);
        b.shadow(rect(x, 130.0, 70.0, 60.0), Corners::all(16.0), dark, radius).shape(rect(x, 124.0, 70.0, 60.0), Corners::all(16.0), Color::WHITE);
    }
    b.shadow(rect(40.0, 230.0, 60.0, 60.0), Corners::circular(30.0), RED, 24.0);
    b.shadow(rect(140.0, 240.0, 120.0, 36.0), Corners::all(18.0), BLUE, 12.0);
    b.shadow(rect(300.0, 220.0, 150.0, 80.0), Corners::all(20.0), dark, 60.0).shape(rect(300.0, 220.0, 150.0, 80.0), Corners::all(20.0), GOLD);
    b.scene
}

fn pictures(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    let large = photo(1000, 1500);
    // Much smaller, a little smaller, one to one, and larger than it is.
    b.picture(&large, rect(20.0, 20.0, 80.0, 120.0), WHOLE, Corners::all(10.0), None);
    b.picture(&photo((90.0 * scale * 1.5) as u32, (120.0 * scale * 1.5) as u32), rect(116.0, 20.0, 90.0, 120.0), WHOLE, Corners::NONE, None);
    b.picture(&photo((90.0 * scale) as u32, (120.0 * scale) as u32), rect(222.0, 20.0, 90.0, 120.0), WHOLE, Corners::NONE, None);
    b.picture(&photo(24, 24), rect(328.0, 20.0, 132.0, 120.0), WHOLE, Corners::all(20.0), None);
    // A part of it.
    b.picture(&large, rect(20.0, 160.0, 140.0, 140.0), rect(0.4, 0.3, 0.5, 1.0 / 3.0), Corners::circular(70.0), None);
    // One that can be seen through.
    b.shape(rect(180.0, 160.0, 120.0, 140.0), Corners::NONE, linear(&[Color::WHITE, NIGHT], Unit::LEADING, Unit::TRAILING));
    b.picture(&tiles(64, 8), rect(190.0, 170.0, 100.0, 100.0), WHOLE, Corners::all(12.0), None);
    b.picture(&tiles(512, 64), rect(190.0, 276.0, 16.0, 16.0), WHOLE, Corners::NONE, None);
    b.opacity = 0.4;
    b.picture(&large, rect(320.0, 160.0, 140.0, 140.0), rect(0.0, 0.2, 1.0, 2.0 / 3.0), Corners::all(28.0), None);
    b.scene
}

fn icons(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(PAPER));
    for (number, color) in [NIGHT, RED, GOLD, GREEN, BLUE].into_iter().enumerate() {
        let x = 20.0 + 90.0 * number as f64;
        b.picture(&icon((64.0 * scale) as u32), rect(x, 20.0, 64.0, 64.0), WHOLE, Corners::NONE, Some(color));
        b.picture(&icon((64.0 * scale) as u32), rect(x, 110.0, 16.0, 16.0), WHOLE, Corners::NONE, Some(color));
        b.picture(&icon(32), rect(x + 24.0, 100.0, 50.0, 50.0), WHOLE, Corners::NONE, Some(color.opacity(0.5)));
    }
    // The picture's own colours don't count when it has a tint.
    b.picture(&tiles(64, 16), rect(20.0, 180.0, 100.0, 100.0), WHOLE, Corners::all(20.0), Some(NIGHT));
    b.xf = Xf::turned(20.0).around(point(220.0, 230.0));
    b.picture(&icon(200), rect(170.0, 180.0, 100.0, 100.0), WHOLE, Corners::NONE, Some(RED));
    b.scene
}

fn letters(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    b.shape(rect(240.0, 0.0, 240.0, 320.0), Corners::NONE, PAPER);
    for (x, color) in [(16.0, PAPER), (256.0, NIGHT)] {
        b.text("Continue watching", Font::named("PPlayCinema-Title", 20.0), point(x, 18.0), color, None);
        b.text("Tonight at nine, and again tomorrow", Font::named("PPlayCinema-SemiBold", 13.0), point(x, 54.0), color, None);
        b.text("A long way home through the snow, told by the one who stayed behind and by the one who didn’t. 2 h 14 min, 1987.",
            Font::named("PPlayCinema-Regular", 12.0), point(x, 78.0), color.opacity(0.7), Some(208.0));
        b.text("illill 0123456789 AVAWATo", Font::named("PPlayCinema-Regular", 9.0), point(x, 150.0), color, None);
        b.text("Äpfel, Œuvre, ñandú, Łódź", Font::named("PPlayCinema-Bold", 15.0), point(x, 168.0), color, None);
        b.text("Blackout", Font::named("PPlayBlackout-Title", 44.0), point(x, 192.0), RED, None);
        b.text("Every quarter", Font::named("PPlayCinema-Regular", 12.0), point(x + 0.125, 262.0), color, None);
        b.text("Every quarter", Font::named("PPlayCinema-Regular", 12.0), point(x + 0.25, 280.0), color, None);
        b.text("Every quarter", Font::named("PPlayCinema-Regular", 12.0), point(x + 0.375, 298.0), color, None);
    }
    b.scene
}

fn letters_turned(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    b.text("Big", Font::named("PPlayCinema-Title", 190.0), point(16.0, -20.0), BLUE, None);
    b.xf = Xf::turned(-12.0).around(point(350.0, 90.0));
    b.text("Turned a little", Font::named("PPlayCinema-SemiBold", 20.0), point(290.0, 80.0), GOLD, None);
    b.xf = Xf::scaled(1.7, 1.7).around(point(20.0, 220.0));
    b.text("Made larger", Font::named("PPlayCinema-Regular", 14.0), point(20.0, 210.0), PAPER, None);
    b.xf = Xf::scaled(2.0, 1.0).around(point(20.0, 270.0));
    b.text("Made wider", Font::named("PPlayCinema-Regular", 18.0), point(20.0, 260.0), PAPER, None);
    b.xf = Xf::turned(90.0).around(point(440.0, 160.0));
    b.text("Straight down", Font::named("PPlayCinema-Bold", 18.0), point(440.0, 150.0), GREEN, None);
    b.xf = Xf::ID;
    // Cut off in the middle of its letters.
    b.cut(rect(260.0, 226.0, 150.0, 16.0), Corners::NONE, None).text("Cut off", Font::named("PPlayCinema-Title", 30.0), point(260.0, 214.0), RED, None);
    b.clip = 0;
    b.cut(rect(260.0, 260.0, 150.0, 40.0), Corners::all(20.0), None).text("Round ends", Font::named("PPlayCinema-Title", 34.0), point(252.0, 256.0), RED, None);
    b.scene
}

fn clips(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    let all = rect(0.0, 0.0, 480.0, 320.0);
    let stripes = |b: &mut Build| {
        b.shape(all, Corners::NONE, linear(&[GOLD, RED], Unit::LEADING, Unit::TRAILING));
        for number in 0..16 { b.shape(rect(0.0, 20.0 * number as f64, 480.0, 8.0), Corners::NONE, NIGHT.opacity(0.35)); }
    };
    b.cut(rect(20.0, 20.0, 130.0, 120.0), Corners::NONE, None);
    stripes(&mut b);
    b.clip = 0;
    b.cut(rect(170.0, 20.0, 130.0, 120.0), Corners::all(30.0), None);
    stripes(&mut b);
    // One in another, and both in a third.
    b.clip = 0;
    b.cut(rect(320.0, 20.0, 140.0, 120.0), Corners::all(20.0), None).cut(rect(350.0, 0.0, 140.0, 100.0), Corners::circular(50.0), None).cut(rect(340.0, 40.0, 100.0, 90.0), Corners::NONE, None);
    stripes(&mut b);
    b.clip = 0;
    b.xf = Xf::turned(15.0).around(point(85.0, 230.0));
    b.cut(rect(35.0, 180.0, 100.0, 100.0), Corners::all(16.0), None);
    b.xf = Xf::ID;
    stripes(&mut b);
    b.clip = 0;
    let mut one = Path::new();
    star(&mut one, point(235.0, 235.0), 70.0, 32.0);
    b.cut(one.bounds(), Corners::NONE, Some(one));
    stripes(&mut b);
    b.picture(&photo(300, 300), rect(215.0, 160.0, 90.0, 150.0), WHOLE, Corners::NONE, None);
    // Round corners in a turned box.
    b.clip = 0;
    b.xf = Xf::turned(-10.0).around(point(390.0, 235.0));
    b.cut(rect(320.0, 180.0, 140.0, 110.0), Corners::all(30.0), None);
    b.shape(rect(320.0, 180.0, 140.0, 110.0), Corners::NONE, BLUE).shape(rect(330.0, 190.0, 60.0, 120.0), Corners::all(12.0), PAPER);
    b.scene
}

fn groups(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(PAPER));
    let pair = |b: &mut Build, x: f64, y: f64| { b.shape(rect(x, y, 80.0, 70.0), Corners::all(16.0), RED).shape(rect(x + 40.0, y + 30.0, 80.0, 70.0), Corners::all(16.0), BLUE); };
    pair(&mut b, 20.0, 20.0);
    // As one picture the blue hides the red, by themselves it doesn't.
    b.begin(Group::pale(0.5, rect(170.0, 20.0, 120.0, 100.0)));
    pair(&mut b, 170.0, 20.0);
    b.end();
    b.opacity = 0.5;
    pair(&mut b, 320.0, 20.0);
    b.opacity = 1.0;
    let photo = photo(300, 300);
    for (number, colorfulness) in [0.0, 0.4, 1.0, 1.8].into_iter().enumerate() {
        let area = rect(20.0 + 112.0 * number as f64, 150.0, 100.0, 70.0);
        b.begin(Group { colorfulness, ..Group::pale(1.0, area) }).picture(&photo, area, rect(0.0, 0.1, 1.0, 0.7), Corners::all(12.0), None).end();
    }
    // One in another, cut with round corners, with something behind them.
    b.shape(rect(20.0, 256.0, 440.0, 20.0), Corners::NONE, GOLD);
    b.cut(rect(20.0, 240.0, 200.0, 60.0), Corners::all(30.0), None);
    b.begin(Group::pale(0.7, rect(20.0, 240.0, 200.0, 60.0))).shape(rect(20.0, 240.0, 200.0, 60.0), Corners::NONE, NIGHT);
    b.begin(Group::pale(0.5, rect(30.0, 230.0, 150.0, 60.0))).shape(rect(30.0, 230.0, 90.0, 60.0), Corners::NONE, GREEN).shape(rect(90.0, 250.0, 90.0, 40.0), Corners::NONE, RED).end();
    b.end();
    b.clip = 0;
    b.begin(Group { colorfulness: 0.0, ..Group::pale(0.6, rect(260.0, 220.0, 120.0, 100.0)) });
    pair(&mut b, 260.0, 220.0);
    b.end();
    b.scene
}

fn blurs(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(NIGHT));
    let photo = photo(400, 400);
    for (number, blur) in [1.0, 4.0, 12.0, 40.0].into_iter().enumerate() {
        let area = rect(20.0 + 112.0 * number as f64, 24.0, 96.0, 96.0);
        b.begin(Group { blur, ..Group::pale(1.0, area) }).picture(&photo, area, WHOLE, Corners::all(14.0), None).end();
    }
    // Soft within sharp edges, as a picture behind a page.
    let area = rect(20.0, 160.0, 200.0, 140.0);
    b.cut(area, Corners::all(20.0), None);
    b.begin(Group { blur: 30.0, colorfulness: 1.5, ..Group::pale(0.8, area.inset(-40.0, -40.0)) }).picture(&photo, area.inset(-40.0, -40.0), WHOLE, Corners::NONE, None).end();
    b.clip = 0;
    // Letters that go, and one blur in another.
    b.begin(Group { blur: 5.0, ..Group::pale(0.9, rect(240.0, 160.0, 230.0, 60.0)) }).text("Going soft", Font::named("PPlayCinema-Title", 30.0), point(250.0, 164.0), GOLD, None).end();
    b.begin(Group { blur: 6.0, ..Group::pale(1.0, rect(250.0, 210.0, 230.0, 110.0)) }).shape(rect(250.0, 230.0, 90.0, 70.0), Corners::all(12.0), RED);
    b.begin(Group { blur: 20.0, ..Group::pale(1.0, rect(350.0, 240.0, 100.0, 50.0)) }).shape(rect(350.0, 240.0, 100.0, 50.0), Corners::NONE, BLUE).end();
    b.end();
    b.scene
}

fn masks(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(PAPER));
    let photo = photo(600, 400);
    // Ends that go over into nothing, as at the edge of a list.
    let area = rect(20.0, 20.0, 210.0, 130.0);
    b.begin(Group::pale(1.0, area)).picture(&photo, area, WHOLE, Corners::NONE, None).mask();
    b.shape(area, Corners::NONE, Fill::Linear { stops: stops(&[(Color::CLEAR, 0.0), (Color::BLACK, 0.3), (Color::BLACK, 0.7), (Color::CLEAR, 1.0)]), from: Unit::LEADING, to: Unit::TRAILING });
    b.end();
    // Letters as a window to what lies behind.
    let area = rect(250.0, 20.0, 220.0, 130.0);
    b.begin(Group::pale(1.0, area)).picture(&photo, area, WHOLE, Corners::NONE, None).mask().text("Film", Font::named("PPlayCinema-Title", 80.0), point(256.0, 30.0), Color::BLACK, None).end();
    // Two things in a mask, one half as strong, and the group pale.
    let area = rect(20.0, 170.0, 210.0, 130.0);
    b.begin(Group::pale(0.8, area)).shape(area, Corners::NONE, linear(&[BLUE, RED], Unit::TOP_LEADING, Unit::BOTTOM_TRAILING)).mask();
    b.shape(rect(30.0, 180.0, 110.0, 110.0), Corners::circular(55.0), Color::WHITE).shape(rect(120.0, 190.0, 100.0, 90.0), Corners::all(20.0), Color::WHITE.opacity(0.5)).end();
    // A group with a mask within a group with a mask, in which nothing of the second is left at its right half.
    let area = rect(250.0, 170.0, 210.0, 130.0);
    b.begin(Group::pale(1.0, area)).begin(Group::pale(1.0, area)).shape(area, Corners::NONE, GREEN).mask().shape(area, Corners::all(40.0), Color::BLACK).end();
    b.mask().shape(rect(250.0, 170.0, 130.0, 130.0), Corners::NONE, linear(&[Color::BLACK, Color::CLEAR], Unit::CENTER, Unit::TRAILING)).end();
    b.scene
}

/// The film lies behind, and everything else over it.
fn film(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, None);
    b.add(What::Film { area: rect(0.0, 0.0, 480.0, 320.0), corners: Corners::NONE });
    b.shape(rect(0.0, 200.0, 480.0, 120.0), Corners::NONE, linear(&[Color::CLEAR, Color::BLACK.opacity(0.8)], Unit::TOP, Unit::BOTTOM));
    b.shape(rect(24.0, 280.0, 432.0, 4.0), Corners::all(2.0), Color::WHITE.opacity(0.3)).shape(rect(24.0, 280.0, 180.0, 4.0), Corners::all(2.0), Color::WHITE);
    b.text("0:42:10", Font::named("PPlayCinema-SemiBold", 12.0), point(24.0, 290.0), Color::WHITE, None);
    // A small one over a page that covers the large one.
    b.shape(rect(260.0, 20.0, 200.0, 160.0), Corners::all(20.0), NIGHT).shadow(rect(280.0, 44.0, 160.0, 90.0), Corners::all(12.0), Color::BLACK, 10.0);
    b.add(What::Film { area: rect(280.0, 40.0, 160.0, 90.0), corners: Corners::all(12.0) });
    b.scene
}

fn turns(scale: f64) -> Scene {
    let mut b = Build::new(480.0, 320.0, scale, Some(PAPER));
    let photo = photo(300, 450);
    for (number, angle) in [-14.0, -5.0, 5.0, 14.0].into_iter().enumerate() {
        let area = rect(40.0 + 60.0 * number as f64, 50.0, 90.0, 135.0);
        b.xf = Xf::turned(angle).around(point(area.mid_x(), area.max_y()));
        b.shadow(area.offset(0.0, 4.0), Corners::all(12.0), Color::BLACK.opacity(0.5), 12.0).picture(&photo, area, WHOLE, Corners::all(12.0), None).line(area, Corners::all(12.0), Color::WHITE.opacity(0.6), 2.0);
    }
    b.xf = Xf::scaled(1.06, 1.06).around(point(385.0, 110.0));
    b.picture(&photo, rect(340.0, 42.5, 90.0, 135.0), WHOLE, Corners::all(12.0), None);
    b.xf = Xf::turned(30.0).around(point(80.0, 255.0));
    b.shape(rect(40.0, 225.0, 80.0, 60.0), Corners::NONE, linear(&[RED, GOLD], Unit::LEADING, Unit::TRAILING));
    b.xf = Xf::scaled(-1.0, 1.0).around(point(190.0, 255.0));
    b.picture(&photo, rect(150.0, 225.0, 80.0, 60.0), rect(0.0, 0.3, 1.0, 0.5), Corners { top_leading: 24.0, ..Corners::NONE }, None);
    // Wider than high: round corners become ovals.
    b.xf = Xf::scaled(1.8, 0.8).around(point(320.0, 255.0));
    b.shape(rect(290.0, 225.0, 60.0, 60.0), Corners::circular(20.0), BLUE).line(rect(290.0, 225.0, 60.0, 60.0), Corners::circular(20.0), NIGHT, 5.0);
    b.xf = Xf { c: 0.4, ..Xf::ID }.around(point(430.0, 255.0));
    b.shape(rect(405.0, 225.0, 50.0, 60.0), Corners::all(10.0), GREEN);
    b.scene
}

/// As much as there is on a full page of the app, 1440 by 900 points, for measuring how long one takes.
pub fn page(scale: f64) -> Scene {
    let (w, h) = (1440.0, 900.0);
    let mut b = Build::new(w, h, scale, Some(NIGHT));
    let behind = photo(1280, 720);
    b.picture(&behind, rect(0.0, 0.0, w, 560.0), rect(0.0, 0.1, 1.0, 560.0 / 810.0), Corners::NONE, None);
    b.shape(rect(0.0, 0.0, w, 560.0), Corners::NONE, linear(&[NIGHT.opacity(0.0), NIGHT], Unit::CENTER, Unit::BOTTOM));
    b.shape(rect(0.0, 0.0, 900.0, 560.0), Corners::NONE, linear(&[NIGHT.opacity(0.85), NIGHT.opacity(0.0)], Unit::LEADING, Unit::TRAILING));
    b.text("The Long Way", Font::named("PPlayCinema-Title", 64.0), point(60.0, 190.0), PAPER, None);
    b.text("A long way home through the snow, told by the one who stayed behind and by the one who didn’t. Nobody in the village talks about that winter, until the road opens again.",
        Font::named("PPlayCinema-Regular", 16.0), point(60.0, 290.0), PAPER.opacity(0.8), Some(460.0));
    b.shape(rect(60.0, 384.0, 130.0, 44.0), Corners::all(22.0), PAPER).text("Play", Font::named("PPlayCinema-SemiBold", 17.0), point(120.0, 394.0), NIGHT, None);
    b.picture(&icon(44), rect(88.0, 395.0, 22.0, 22.0), WHOLE, Corners::NONE, Some(NIGHT));
    b.shape(rect(204.0, 384.0, 130.0, 44.0), Corners::all(22.0), Color::WHITE.opacity(0.14)).line(rect(204.0, 384.0, 130.0, 44.0), Corners::all(22.0), Color::WHITE.opacity(0.2), 1.0);
    let poster = photo(500, 750);
    for row in 0..2 {
        let top = 480.0 + 270.0 * row as f64;
        b.text(if row == 0 { "Continue watching" } else { "New this week" }, Font::named("PPlayCinema-Bold", 20.0), point(60.0, top), PAPER, None);
        for number in 0..10 {
            let area = rect(60.0 + 142.0 * number as f64, top + 36.0, 126.0, 189.0);
            b.shadow(area.offset(0.0, 6.0), Corners::all(12.0), Color::BLACK.opacity(0.5), 14.0).picture(&poster, area, WHOLE, Corners::all(12.0), None);
            b.line(area, Corners::all(12.0), Color::WHITE.opacity(0.1), 1.0);
            b.text("A name of a film", Font::named("PPlayCinema-SemiBold", 12.0), point(area.x, area.max_y() + 8.0), PAPER, None);
        }
    }
    // The bar at the top: what lies behind it is soft, and all of it is seen as one.
    let bar = rect(460.0, 18.0, 520.0, 48.0);
    b.shadow(bar.offset(0.0, 8.0), Corners::all(24.0), Color::BLACK.opacity(0.4), 24.0);
    b.cut(bar, Corners::all(24.0), None).begin(Group { blur: 40.0, colorfulness: 1.4, ..Group::pale(1.0, bar) }).picture(&behind, rect(0.0, 0.0, w, 560.0), rect(0.0, 0.1, 1.0, 560.0 / 810.0), Corners::NONE, None).end();
    b.shape(bar, Corners::NONE, NIGHT.opacity(0.5)).clip = 0;
    for (number, name) in ["Home", "Films", "Series", "Library", "Search"].into_iter().enumerate() {
        b.text(name, Font::named("PPlayCinema-SemiBold", 14.0), point(490.0 + 98.0 * number as f64, 32.0), PAPER.opacity(if number == 0 { 1.0 } else { 0.7 }), None);
    }
    b.scene
}
