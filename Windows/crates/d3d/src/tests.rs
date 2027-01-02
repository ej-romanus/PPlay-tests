//! The plan of a picture, without a graphics card.

use pplay_draw::text::Font;
use pplay_draw::{Color, Corners, Group, Path, Picture, Rect, Scene, What, Xf, linear, point, rect, unit};
use pplay_soft::samples::{self, Build};

use crate::plan::{Change, Cut, FilmIs, Pictures, Plan, Planner, Snap, Texture, Thing};

struct All;
impl Pictures for All { fn is_ready(&mut self, _: &Picture) -> bool { true } }

struct Eye { planner: Planner, plan: Plan, before: Plan }

impl Eye {
    fn new() -> Eye { samples::fonts(); Eye { planner: Planner::new(), plan: Plan::default(), before: Plan::default() } }
    fn look(&mut self, scene: &Scene) -> &[Thing] {
        std::mem::swap(&mut self.plan, &mut self.before);
        let size = (scene.size.w * scene.scale, scene.size.h * scene.scale);
        self.planner.make(scene, (size.0.ceil() as u32, size.1.ceil() as u32), FilmIs::Behind, &mut All, &mut self.plan);
        &self.plan.depths[0][0].things
    }
    fn change(&self) -> Change { self.plan.change(&self.before) }
}

const WHOLE: Rect = rect(0.0, 0.0, 1.0, 1.0);
fn page() -> Build { Build::new(400.0, 300.0, 1.0, Some(Color::bytes(10, 20, 30))) }
fn corners(thing: &Thing) -> (i16, i16, i16, i16) { (thing.quad[0] as i16, (thing.quad[0] >> 16) as i16, thing.quad[1] as i16, (thing.quad[1] >> 16) as i16) }

/// Changed shaders have to be compiled again, with `shaders/build.sh`.
#[test]
fn shaders_are_made_of_their_source() {
    let source = [include_bytes!("../shaders/scene.hlsl").as_slice(), include_bytes!("../shaders/blur.hlsl")].concat();
    let sum = source.iter().filter(|byte| **byte != b'\r').fold(0xcbf2_9ce4_8422_2325u64, |sum, byte| (sum ^ *byte as u64).wrapping_mul(0x100_0000_01b3));
    assert_eq!(format!("{sum:016x}"), include_str!("../shaders/source.sum").trim());
}

#[test]
fn a_ground_over_everything_is_only_a_colour() {
    let mut eye = Eye::new();
    let mut all = page();
    all.text("Unseen", Font::named("PPlayCinema-Regular", 14.0), point(20.0, 20.0), Color::WHITE, None).shape(
        rect(0.0, 0.0, 400.0, 300.0),
        Corners::NONE,
        Color::rgb(1.0, 0.0, 0.0),
    );
    all.shape(rect(10.0, 10.0, 50.0, 50.0), Corners::all(8.0), Color::WHITE);
    assert_eq!(eye.look(&all.scene).len(), 1);
    assert_eq!(eye.plan.background, [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn letters_that_stay_larger_are_made_for_their_size() {
    let mut eye = Eye::new();
    let mut all = page();
    all.xf = Xf::scaled(1.7, 1.7).around(point(20.0, 220.0));
    all.text("Made larger", Font::named("PPlayCinema-Regular", 14.0), point(20.0, 210.0), Color::WHITE, None);
    assert!(eye.look(&all.scene).iter().all(|thing| thing.corners[2] > 1.0));
    assert!(eye.planner.is_unfinished);
    assert!(eye.look(&all.scene).iter().all(|thing| thing.corners[2] == 1.0 && thing.quad != [0, 0]));
    assert!(!eye.planner.is_unfinished);
}

#[test]
fn edges_lie_on_whole_pixels() {
    let mut eye = Eye::new();
    let mut all = Build::new(100.0, 100.0, 1.25, None);
    // Two beside each other, without a gap. One thinner than a pixel stays as thin, in one pixel.
    all.shape(rect(10.0, 10.0, 11.0, 10.0), Corners::NONE, Color::WHITE).shape(rect(21.0, 10.0, 11.0, 10.0), Corners::NONE, Color::WHITE).shape(
        rect(10.5, 50.3, 40.0, 0.5),
        Corners::NONE,
        Color::WHITE,
    );
    let things = eye.look(&all.scene);
    assert_eq!(things[0].area, [13.0, 13.0, 26.0, 25.0]);
    assert_eq!(things[1].area, [26.0, 13.0, 40.0, 25.0]);
    assert_eq!((corners(&things[2]), things[2].area[3] - things[2].area[1]), ((13, 63, 63, 64), 0.625));
    eye.planner.snap = Snap::Near;
    assert_eq!(eye.look(&all.scene)[0].area, [12.5, 12.5, 26.25, 25.0]);
}

#[test]
fn pale_groups_need_a_texture_only_where_things_lie_over_each_other() {
    let mut eye = Eye::new();
    let group = |gap: f64| {
        let mut all = page();
        all.begin(Group::pale(0.5, rect(10.0, 10.0, 200.0, 50.0)));
        all.shape(rect(10.0, 10.0, 50.0, 50.0), Corners::all(8.0), Color::WHITE)
            .shape(rect(60.0 + gap, 10.0, 50.0, 50.0), Corners::all(8.0), Color::WHITE)
            .end();
        all.scene
    };
    let things = eye.look(&group(5.0));
    assert_eq!((things.len(), things[0].color[1] >> 16), (2, 32768));
    assert!(eye.plan.depths.iter().skip(1).flatten().all(|pass| pass.things.is_empty()));
    assert_eq!(eye.look(&group(-5.0)).len(), 1);
    assert_eq!(eye.plan.depths[1][0].things.len(), 2);
    assert_eq!(eye.plan.depths[0][0].textures, [Texture::Groups(1, 0)]);
}

#[test]
fn many_groups_share_one_texture() {
    let mut eye = Eye::new();
    let mut all = page();
    for number in 0..20 {
        let area = rect((number % 10) as f64 * 40.0, (number / 10) as f64 * 40.0, 30.0, 30.0);
        all.begin(Group::pale(0.5, area)).shape(area, Corners::all(8.0), Color::WHITE).shape(area.inset(4.0, 4.0), Corners::all(4.0), Color::BLACK).end();
    }
    eye.look(&all.scene);
    assert_eq!((eye.plan.thing_count(), eye.plan.draw_count(), eye.plan.depths[1].len()), (60, 2, 1));
}

#[test]
fn what_lies_whole_in_a_clip_is_not_cut() {
    let mut eye = Eye::new();
    let mut all = page();
    all.cut(rect(50.0, 50.0, 200.0, 200.0), Corners::all(20.0), None);
    all.shape(rect(100.0, 100.0, 20.0, 20.0), Corners::NONE, Color::WHITE).shape(rect(40.0, 40.0, 30.0, 30.0), Corners::NONE, Color::WHITE).shape(
        rect(0.0, 0.0, 40.0, 40.0),
        Corners::NONE,
        Color::WHITE,
    );
    let things = eye.look(&all.scene);
    assert_eq!(things.len(), 2);
    assert_eq!((things[0].small >> 16, things[1].small >> 16), (0, 1));
    assert_eq!(corners(&things[1]), (50, 50, 70, 70));
    let mut all = page();
    all.cut(rect(50.0, 50.0, 200.0, 200.0), Corners::NONE, None).shape(rect(40.0, 40.0, 30.0, 30.0), Corners::NONE, Color::WHITE);
    assert_eq!(eye.look(&all.scene)[0].small >> 16, 0);
}

#[test]
fn only_what_is_different_is_drawn_again() {
    let mut eye = Eye::new();
    let scene = |x: f64, word: &str| {
        let mut all = page();
        all.shape(rect(10.0, 10.0, 50.0, 50.0), Corners::all(8.0), linear(&[Color::WHITE, Color::BLACK], unit(0.0, 0.0), unit(1.0, 1.0)));
        all.shape(rect(x, 100.0, 20.0, 20.0), Corners::all(8.0), Color::WHITE).text(
            word,
            Font::named("PPlayCinema-Regular", 14.0),
            point(20.0, 200.0),
            Color::WHITE,
            None,
        );
        all.scene
    };
    eye.look(&scene(100.0, "one"));
    eye.look(&scene(100.0, "one"));
    assert_eq!(eye.change(), Change { part: Some(Cut::NONE), groups: false });
    eye.look(&scene(110.0, "one"));
    assert_eq!(eye.change(), Change { part: Some(Cut::new(100, 100, 130, 120)), groups: false });
    eye.look(&scene(110.0, "eleven"));
    assert!(eye.change().part.is_some_and(|part| part.top > 195 && part.right < 80));
}

#[test]
fn the_same_outline_is_made_once() {
    let mut eye = Eye::new();
    let mut all = page();
    for number in 0..10 {
        let path = Path::new().ellipse(rect(0.0, 0.0, 14.0, 14.0)).clone();
        all.xf = Xf::moved(20.0 * number as f64, 30.0);
        all.path(path, Color::WHITE, None);
    }
    assert_eq!(eye.look(&all.scene).len(), 10);
    assert_eq!(eye.planner.atlases.masks.loads.len(), 1);
    eye.look(&all.scene);
    assert_eq!(eye.planner.atlases.masks.loads.len(), 1);
}

#[test]
fn pictures_share_a_draw_until_there_are_too_many() {
    let mut eye = Eye::new();
    let mut all = page();
    let pictures: Vec<Picture> = (0..20).map(|_| Picture::new(200, 200, vec![255; 160_000])).collect();
    for (number, picture) in pictures.iter().chain(&pictures[..1]).enumerate() {
        all.picture(picture, rect(number as f64 * 10.0, 0.0, 10.0, 10.0), WHOLE, Corners::NONE, None);
    }
    eye.look(&all.scene);
    assert_eq!(eye.plan.draw_count(), 2);
    // One in a plane behind the window is a hole, which needs a draw of its own.
    all.add(What::Film { area: rect(0.0, 100.0, 400.0, 100.0), corners: Corners::NONE });
    eye.look(&all.scene);
    assert_eq!(eye.plan.draw_count(), 3);
    assert!(eye.plan.shows);
    let mut all = Build::new(400.0, 300.0, 1.0, None);
    all.add(What::Film { area: rect(0.0, 0.0, 400.0, 300.0), corners: Corners::NONE });
    eye.look(&all.scene);
    assert!(!eye.plan.shows);
}

/// Broken lists say nothing, but nothing falls over them either.
#[test]
fn odd_scenes() {
    let mut eye = Eye::new();
    let mut all = page();
    all.end()
        .mask()
        .begin(Group::pale(0.5, rect(0.0, 0.0, 50.0, 50.0)))
        .begin(Group { blur: 5.0, ..Group::pale(1.0, rect(0.0, 0.0, 50.0, 50.0)) })
        .mask()
        .mask();
    all.xf = Xf::scaled(0.0, 1.0);
    all.shape(rect(0.0, 0.0, f64::NAN, 5.0), Corners::all(3.0), Color::WHITE).shape(rect(0.0, 0.0, 10.0, 5.0), Corners::all(3.0), Color::WHITE);
    all.xf = Xf::ID;
    all.shape(rect(-1e9, 0.0, 2e9, 5.0), Corners::all(3.0), Color::WHITE).path(Path::new(), Color::WHITE, None).clip = 77;
    all.shape(rect(0.0, 0.0, 10.0, 5.0), Corners::all(f64::INFINITY), Color::WHITE);
    eye.look(&all.scene);
    eye.look(&Scene::default());
}

/// How long it takes: `cargo test --release -p pplay-d3d --lib -- --ignored --nocapture`
#[test]
#[ignore]
fn speed() {
    let mut eye = Eye::new();
    let photos: Vec<Picture> = (0..24).map(|_| Picture::new(200, 200, vec![255; 160_000])).collect();
    let heart = std::rc::Rc::new(Path::new().ellipse(rect(0.0, 0.0, 14.0, 14.0)).clone());
    let scene = |from: f64, kind: usize| {
        let mut all = Build::new(1600.0, 1000.0, 1.0, Some(Color::bytes(12, 12, 20)));
        let shades = linear(&[Color::CLEAR, Color::BLACK], unit(0.5, 0.0), unit(0.5, 1.0));
        if kind == 6 {
            for line in 0..40 {
                all.text(
                    "The quick brown fox jumps over the lazy dog, and then goes home",
                    Font::named("PPlayCinema-Medium", 15.0),
                    point(from, line as f64 * 24.0),
                    Color::WHITE,
                    None,
                );
            }
        }
        for number in 0..if kind == 6 { 0 } else if kind == 0 { 400 } else { 2000 } {
            let (x, y) = (from + (number % 40) as f64 * 40.0, (number / 40 % 10) as f64 * 100.0);
            let (area, corners) = (rect(x, y, 36.0, 54.0), Corners::all(8.0));
            if kind == 0 || kind == 1 { all.shadow(area, corners, Color::BLACK.opacity(0.4), 6.0); }
            if kind == 0 || kind == 2 { all.picture(&photos[number % 24], area, WHOLE, corners, None); }
            if kind == 0 || kind == 3 { all.shape(area, corners, shades.clone()); }
            if kind == 0 || kind == 4 { all.line(area, corners, Color::WHITE.opacity(0.2), 1.0); }
            if kind == 0 || kind == 5 {
                all.xf = Xf::moved(x + 4.0, y + 4.0);
                all.add(What::Path { path: heart.clone(), fill: Color::WHITE.into(), line: None });
                all.xf = Xf::ID;
            }
        }
        all.scene
    };
    for (kind, title) in ["all", "shadows", "pictures", "gradients", "lines", "paths", "letters"].iter().enumerate() {
        let (one, two) = (scene(0.0, kind), scene(0.5, kind));
        let least = (0..400)
            .map(|number| {
                let now = std::time::Instant::now();
                eye.look(if number % 2 == 0 { &one } else { &two });
                now.elapsed()
            })
            .min()
            .unwrap_or_default();
        let change = (0..100).map(|_| { let now = std::time::Instant::now(); std::hint::black_box(eye.change()); now.elapsed() }).min().unwrap_or_default();
        println!("{title:10} {:5} things {:4} draws: {least:?}, {change:?} to compare", eye.plan.thing_count(), eye.plan.draw_count());
    }
}
