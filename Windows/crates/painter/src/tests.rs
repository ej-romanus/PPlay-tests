//! What is only numbers, on every system.

use std::sync::Arc;

use pplay_reel::dolby::*;
use pplay_reel::*;

use crate::light::{self, apply, nits, pq};
use crate::place::{Grid, Part, Place, Placing, Turn, aside};
use crate::sizing::{Line, Way, curved};
use crate::tone::{self, Curve};
use crate::work::{Ask, Work, codes, way};
use crate::*;

pub fn layout(bits: u8, is_low: bool) -> Layout { Layout { bits, is_low, smaller: (1, 1), is_paired: true, is_grey: false } }
/// A picture without dots, for what depends only on what is said about it.
pub fn bare(colour: Colour) -> Frame {
    Frame { at: 0.0, length: 0.04, serial: 0, pixels: Pixels::Memory(Planes { layout: layout(10, false), planes: Vec::new(), keeps: Box::new(()) }), size: (1920, 1080), from: (0, 0), dot: 1.0, turns: 0,
        is_mirrored: false, colour, light: StaticLight::default(), plus: None, dolby: None, layer: None, fields: Fields::None, is_key: true }
}
pub fn hdr10() -> Colour { Colour { matrix: Matrix::Bt2020, primaries: Primaries::Bt2020, transfer: Transfer::Pq, is_full: false, place: ChromaPlace::TopLeft } }
pub const ORDINARY: Screen = Screen { is_hdr: false, peak: 0.0, full: 0.0, least: 0.0, white: 0.0 };
pub fn bright(peak: f32) -> Screen { Screen { is_hdr: true, peak, full: 400.0, least: 0.0, white: 100.0 } }
fn near(one: [f32; 3], other: [f32; 3]) -> f32 { one.iter().zip(other).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max) }
/// Light and colour for these red, green and blue.
fn mixed(matrix: Matrix, rgb: [f32; 3]) -> [f32; 3] { apply(&light::inverse(&light::unmixed(matrix, false)), rgb.map(f64::from)).map(|v| v as f32) }

#[test]
fn nits_and_back() {
    for (code, light) in [(0.0, 0.0), (0.5081, 100.0), (0.5806, 203.0), (0.7518, 1000.0), (1.0, 10000.0)] { assert!((pq(light) - code).abs() < 1e-4 || light == 0.0, "{light}: {}", pq(light)); assert!((nits(code) - light).abs() <= light * 2e-3 + 1e-6) }
}

#[test]
fn colours_of_one_kind_in_another() {
    // The numbers of BT.2087, and of HDRToSDR.h.
    let to = light::between(Primaries::Bt2020, Primaries::Bt709);
    for (row, known) in to.iter().zip([[1.6605, -0.5876, -0.0728], [-0.1246, 1.1329, -0.0083], [-0.0182, -0.1006, 1.1187]]) { for (a, b) in row.iter().zip(known) { assert!((a - b).abs() < 2e-4, "{a} {b}") } }
    for from in [Primaries::Bt470M, Primaries::Bt601_525, Primaries::Film, Primaries::DciP3] {
        let white = apply(&light::between(from, Primaries::Bt709), [1.0; 3]);
        assert!(white.iter().all(|v| (v - 1.0).abs() < 1e-3), "{white:?}");
    }
    let eye = light::inverse(&light::TO_EYE);
    for (row, known) in eye.iter().zip([[3.4366066, -2.5064522, 0.0698454], [-0.7913296, 1.9836005, -0.1922709], [-0.0259499, -0.0989137, 1.1248636]]) { for (a, b) in row.iter().zip(known) { assert!((a - b).abs() < 1e-5, "{a} {b}") } }
    let shares = light::shares(Primaries::Bt2020);
    assert!((shares[0] - 0.2627).abs() < 1e-3 && (shares[2] - 0.0593).abs() < 1e-3);
}

#[test]
fn numbers_of_every_format() {
    for bits in [8u8, 10, 12, 16] { for is_low in [false, true] { for is_full in [false, true] {
        let colour = Colour { is_full, ..Colour::default() };
        let code = codes(layout(bits, is_low), &colour, false);
        let largest = if bits == 8 { 255.0 } else { 65535.0 };
        let up = (1u32 << (bits - 8)) as f32;
        let held = |v: f32| v * if bits > 8 && !is_low { (1u32 << (16 - bits)) as f32 } else { 1.0 } / largest;
        let whole = (1u32 << bits) as f32 - 1.0;
        let (black, white, grey) = if is_full { (0.0, whole, (1u32 << (bits - 1)) as f32) } else { (16.0 * up, 235.0 * up, 128.0 * up) };
        assert!((held(black) * code[0] + code[1]).abs() < 1e-5 && (held(white) * code[0] + code[1] - 1.0).abs() < 1e-5, "{bits} {is_low} {is_full}");
        assert!((held(grey) * code[2] + code[3]).abs() < 1e-5);
    } } }
}

#[test]
fn ordinary_films_stay_as_they_are() {
    for matrix in [Matrix::Bt709, Matrix::Bt601, Matrix::Smpte240, Matrix::YCgCo, Matrix::Rgb, Matrix::Bt2020Constant] {
        let frame = bare(Colour { matrix, ..Colour::default() });
        let work = Work::new(Ask { frame: &frame, look: &Look::default(), screen: &ORDINARY, is_undone: false }, [1.0, 0.0, 1.0, 0.0]);
        for rgb in [[0.0; 3], [1.0; 3], [0.2, 0.5, 0.7]] {
            let ycc = if matrix == Matrix::Bt2020Constant { if rgb[0] != rgb[1] { continue } else { [rgb[0], 0.0, 0.0] } } else { mixed(matrix, rgb) };
            assert!(near(work.shown(ycc, ycc, 0.0, None), rgb) < 2e-3, "{matrix:?} {rgb:?}");
        }
    }
    // In a dark room shade is deeper, and by daylight brighter.
    let frame = bare(Colour::default());
    let shown = |room| Work::new(Ask { frame: &frame, look: &Look { room, ..Look::default() }, screen: &ORDINARY, is_undone: false }, [1.0, 0.0, 1.0, 0.0]).shown([0.3, 0.0, 0.0], [0.0; 3], 0.0, None)[0];
    assert!(shown(Room::Dark) < 0.28 && shown(Room::Bright) > 0.33 && (shown(Room::Dim) - 0.3).abs() < 1e-5);
}

#[test]
fn hdr_goes_through_untouched_where_the_screen_can_show_it() {
    let mut frame = bare(hdr10());
    frame.light.content_most = 900.0;
    let work = Work::new(Ask { frame: &frame, look: &Look::default(), screen: &bright(1000.0), is_undone: false }, [1.0, 0.0, 1.0, 0.0]);
    assert!(work.has(way::STRAIGHT) && !work.wants_table());
    assert!(near(work.shown(mixed(Matrix::Bt2020, [0.7, 0.5, 0.3]), [0.0; 3], 0.0, None), [0.7, 0.5, 0.3]) < 1e-5);
    // The same by the long way.
    let mut long = work;
    long.flags &= !way::STRAIGHT;
    assert!(near(long.shown(mixed(Matrix::Bt2020, [0.7, 0.5, 0.3]), [0.0; 3], 0.0, None), [0.7, 0.5, 0.3]) < 1e-4);
}

#[test]
fn hdr_on_a_screen_that_shows_less() {
    for most in [400.0f32, 1000.0, 4000.0, 10000.0] { for (screen, room) in [(ORDINARY, 203.0), (bright(300.0), 300.0), (bright(600.0), 600.0)] { for has_softer_highlights in [false, true] {
        if most <= room { continue }
        let mut frame = bare(hdr10());
        frame.light.content_most = most;
        let work = Work::new(Ask { frame: &frame, look: &Look { has_softer_highlights, ..Look::default() }, screen: &screen, is_undone: false }, [1.0, 0.0, 1.0, 0.0]);
        let out = |light: f32| {
            let v = work.shown([pq(f64::from(light)) as f32, 0.0, 0.0], [0.0; 3], 0.0, None);
            assert!((v[0] - v[1]).abs() < 2e-3 && (v[2] - v[1]).abs() < 2e-3, "grey stays grey: {v:?}");
            if screen.is_hdr { nits(f64::from(v[1])) as f32 } else { v[1].powf(2.2) * 203.0 }
        };
        assert!((out(most) / room - 1.0).abs() < 0.03, "{most} on {room}: {}", out(most));
        let mut last = -1.0;
        for step in 0..=200 { let now = out(nits(f64::from(step) / 200.0 * pq(f64::from(most))) as f32); assert!(now >= last - 0.02, "brighter stays brighter: {most} on {room}: {now} after {last}"); last = now }
        assert!(out(0.0) < 0.05);
        // What is dark hardly changes.
        let dark = out(5.0);
        assert!(dark > 1.5 && dark < 7.0, "{most} on {room}: {dark}");
    } } }
    // Faces in the sun keep more room.
    let mut frame = bare(hdr10());
    frame.light.content_most = 1000.0;
    let face = |has_softer_highlights| Work::new(Ask { frame: &frame, look: &Look { has_softer_highlights, ..Look::default() }, screen: &ORDINARY, is_undone: false }, [1.0, 0.0, 1.0, 0.0]).shown([pq(300.0) as f32, 0.0, 0.0], [0.0; 3], 0.0, None)[1];
    assert!(face(true) < face(false) - 0.01, "{} {}", face(true), face(false));
}

#[test]
fn strong_colours_come_back_into_what_an_ordinary_screen_has() {
    let frame = bare(hdr10());
    let work = Work::new(Ask { frame: &frame, look: &Look::default(), screen: &ORDINARY, is_undone: false }, [1.0, 0.0, 1.0, 0.0]);
    let shown = |rgb: [f64; 3]| work.shown(mixed(Matrix::Bt2020, rgb.map(|v| pq(v) as f32)), [0.0; 3], 0.0, None);
    let (red, green, blue) = (shown([200.0, 0.0, 0.0]), shown([0.0, 200.0, 0.0]), shown([0.0, 0.0, 200.0]));
    assert!(red[0] > 0.6 && red[0] > red[1] + 0.3 && green[1] > green[0] + 0.3 && blue[2] > blue[1] + 0.3, "{red:?} {green:?} {blue:?}");
    // Skin keeps its hue, and its order.
    let skin = shown([150.0, 105.0, 80.0]);
    assert!(skin[0] > skin[1] && skin[1] > skin[2] && skin[0] < 0.97, "{skin:?}");
}

#[test]
fn the_curve_keeps_its_slope_where_it_meets() {
    let curve = Curve::new((0.0, pq(1000.0)), (0.0, pq(203.0)), pq(20.0), false);
    let (below, at, above) = (curve.of(curve.from - 1e-3), curve.of(curve.from), curve.of(curve.from + 1e-3));
    assert!(((at - below) - (above - at)).abs() < 1e-5 && (curve.of(pq(1000.0) as f32) - pq(203.0) as f32).abs() < 1e-5 && curve.of(0.0).abs() < 1e-5);
}

#[test]
fn what_the_makers_ask_for() {
    let trim = |target: f64, slope: f32| Trim { target: pq(target) as f32, slope, offset: 0.0, power: 1.0, chroma: 0.0, saturation: 0.0, contrast: 0.0 };
    let light = DolbyLight { source_most: pq(4000.0) as f32, trims: vec![trim(100.0, 1.2), trim(600.0, 1.1), trim(1000.0, 1.05)], ..DolbyLight::default() };
    assert!((tone::wish(&light, 100.0).slope - 1.2).abs() < 1e-4 && (tone::wish(&light, 600.0).slope - 1.1).abs() < 1e-4);
    let between = tone::wish(&light, 800.0).slope;
    assert!(between < 1.1 && between > 1.05);
    assert!((tone::wish(&light, 4000.0).slope - 1.0).abs() < 1e-6 && (tone::wish(&light, 48.0).slope - 1.2).abs() < 1e-4);
    assert_eq!(tone::wish(&DolbyLight::default(), 300.0), tone::Wish::NONE);
}

#[test]
fn how_bright_a_scene_is() {
    let mut frame = bare(hdr10());
    assert_eq!(tone::of_scene(&frame).0, 1000.0);
    frame.light = StaticLight { mastering_most: 4000.0, content_most: 1.0, ..StaticLight::default() };
    assert_eq!(tone::of_scene(&frame).0, 4000.0);
    frame.light.content_most = 812.0;
    assert_eq!(tone::of_scene(&frame).0, 812.0);
    frame.plus = Some(Arc::new(Plus { most: [300.0, 420.0, 100.0], average: 12.0, ..Plus::default() }));
    assert_eq!(tone::of_scene(&frame), (420.0, 12.0));
}

// The cases of LiftTests.swift, with white at 100 nits.

fn lifted(rgb: [f32; 3], bright_part: f32, look: &Look, peak: f32) -> [f32; 3] {
    let frame = bare(Colour::default());
    let work = Work::new(Ask { frame: &frame, look, screen: &bright(peak), is_undone: false }, [1.0, 0.0, 1.0, 0.0]);
    let recipe = match &look.lift { Lift::Release(recipe) => Some(recipe), _ => None };
    let ycc = mixed(Matrix::Bt709, rgb);
    apply(&light::between(Primaries::Bt2020, if recipe.is_some_and(|recipe| recipe.tints.is_some()) { Primaries::DisplayP3 } else { Primaries::Bt709 }), work.shown(ycc, ycc, bright_part, recipe).map(|v| nits(f64::from(v)) / 100.0)).map(|v| v as f32)
}
fn plain(rgb: [f32; 3]) -> [f32; 3] { rgb.map(|v| v.powf(2.2)) }
fn to(peak: f32, is_drawn: bool) -> Look { Look { lift: Lift::Lights { peak }, is_drawn, ..Look::default() } }
fn like(recipe: Recipe, is_drawn: bool) -> Look { Look { lift: Lift::Release(recipe), is_drawn, ..Look::default() } }

#[test]
fn what_is_not_bright_stays() {
    for colour in [[0.0; 3], [0.05; 3], [0.2; 3], [0.5, 0.4, 0.3], [0.1, 0.3, 0.6], [0.43, 0.66, 0.27], [0.6; 3]] { for is_drawn in [true, false] {
        assert!(near(lifted(colour, 0.0, &to(3.2, is_drawn), 1000.0), plain(colour)) < 0.004, "{colour:?}");
    } }
}
#[test]
fn lights_go_above_white() {
    assert!(near(lifted([1.0; 3], 0.0, &to(2.0, true), 1000.0), [2.0; 3]) < 0.05);
    assert!(near(lifted([1.0; 3], 0.0, &to(3.2, true), 1000.0), [3.2; 3]) < 0.08);
    let fire = [1.0, 0.59, 0.12];
    let (more, was) = (lifted(fire, 0.0, &to(2.0, true), 1000.0), plain(fire));
    let times = more[0] / was[0];
    assert!(times > 1.3 && times < 2.0 && near(more, was.map(|v| v * times)) < 0.02);
    // Large bright areas get less.
    let snow = lifted([1.0; 3], 1.0, &to(2.0, true), 1000.0)[0];
    assert!(snow > 1.2 && snow < 1.5, "{snow}");
}
#[test]
fn the_screen_sets_the_limit() {
    assert!(near(lifted([1.0; 3], 0.0, &to(2.0, true), 140.0), [1.4; 3]) < 0.04);
    assert!(lifted([0.95; 3], 0.0, &to(2.0, true), 140.0)[0] < 1.3);
    assert!(near(lifted([1.0; 3], 0.0, &to(2.0, true), 100.0), [1.0; 3]) < 0.01);
}
#[test]
fn looks_like_an_hdr_release() {
    for (recipe, all) in [(Recipe::ANIME, [0.631, 2.9, 7.07, 21.8, 32.5, 45.6, 61.2, 79.3, 100.0]), (Recipe::OTHERS, [0.749, 3.42, 8.51, 30.6, 53.3, 91.9, 158.0, 268.0, 450.0])] {
        for (step, nits) in [0.1, 0.2, 0.3, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0].into_iter().zip(all) { for is_drawn in [true, false] {
            let seen = lifted([step; 3], 0.0, &like(recipe.clone(), is_drawn), 1000.0)[0] * 100.0;
            assert!((seen / nits - 1.0).abs() < 0.05, "{step}: {seen}");
            assert!((recipe.light(step) * 100.0 / nits - 1.0).abs() < 0.01);
        } }
    }
}
#[test]
fn a_title_has_its_own_recipe_and_colours() {
    let own = Recipe { gamma: 2.3, base: 0.85, shade: 0.02, foot: 0.13, white: 4.0, power: 2.7, tints: None };
    for step in [0.2, 0.5, 0.8, 1.0] { assert!((lifted([step; 3], 0.0, &like(own.clone(), true), 1000.0)[0] / own.light(step) - 1.0).abs() < 0.05) }
    let plain = Recipe { gamma: 2.4, base: 1.0, shade: 0.0, foot: 1.0, white: 0.0, power: 1.0, tints: None };
    let table: Vec<i8> = (0..13 * 13 * 13).flat_map(|step| if step % 13 == 12 { [64, 0, -32] } else { [0; 3] }).collect();
    let own = Recipe { tints: Some(table.into()), ..plain.clone() };
    let times = |colour: [f32; 3]| { let none = Recipe { tints: Some(vec![0; 13 * 13 * 13 * 3].into()), ..plain.clone() };
        let (a, b) = (lifted(colour, 0.0, &like(own.clone(), true), 1000.0), lifted(colour, 0.0, &like(none, true), 1000.0)); [a[0] / b[0], a[1] / b[1], a[2] / b[2]] };
    let more = |step: f32| (step / 127.0).exp();
    assert!(near(times([1.0, 0.6, 0.6]), [more(64.0), 1.0, more(-32.0)]) < 0.02);
    assert!(near(times([0.9583, 0.6, 0.6]), [more(32.0), 1.0, more(-16.0)]) < 0.02);
    for other in [[0.6, 1.0, 0.6], [0.6, 0.6, 1.0], [0.9; 3]] { assert!(near(times(other), [1.0; 3]) < 0.01) }
}
#[test]
fn releases_hold_nothing_back_and_keep_colours() {
    let lamp = lifted([1.0; 3], 0.0, &like(Recipe::OTHERS, false), 1000.0)[0];
    assert!((lamp - 4.5).abs() < 0.05);
    assert!((lifted([1.0; 3], 1.0, &like(Recipe::OTHERS, false), 1000.0)[0] / lamp - 1.0).abs() < 0.01);
}
#[test]
fn what_was_filmed_is_treated_with_care() {
    for colour in [[0.88, 0.74, 0.65], [0.85, 0.84, 0.82], [0.85, 0.12, 0.12]] { assert!(lifted(colour, 0.0, &to(1.7, false), 1000.0)[0] / plain(colour)[0] < 1.08, "{colour:?}") }
    assert!(near(lifted([1.0; 3], 0.0, &to(1.7, false), 1000.0), [1.7; 3]) < 0.05);
}
#[test]
fn brighter_stays_brighter() {
    for look in [to(3.2, true), to(3.2, false), like(Recipe::ANIME, true), like(Recipe::OTHERS, true), like(Recipe::OTHERS, false)] {
        let mut last = -1.0;
        for step in 0..=20 { let now = lifted([step as f32 * 0.05; 3], 0.0, &look, 1000.0)[0]; assert!(now > last); last = now }
    }
}

#[test]
fn the_viewers_colours() {
    let frame = bare(Colour::default());
    let shown = |colours| Work::new(Ask { frame: &frame, look: &Look { colours, ..Look::default() }, screen: &ORDINARY, is_undone: false }, [1.0, 0.0, 1.0, 0.0]).shown(mixed(Matrix::Bt709, [0.6, 0.4, 0.3]), [0.0; 3], 0.0, None);
    assert!(near(shown(Colours { brightness: 0.1, ..Colours::default() }), [0.7, 0.5, 0.4]) < 1e-3);
    assert!(near(shown(Colours { contrast: 0.25, ..Colours::default() }), [0.75, 0.5, 0.375]) < 1e-3);
    let grey = shown(Colours { saturation: -1.0, ..Colours::default() });
    assert!((grey[0] - grey[2]).abs() < 1e-3);
    assert!(shown(Colours { gamma: 0.2, ..Colours::default() })[1] > 0.5);
    let warm = shown(Colours { warmth: 0.3, ..Colours::default() });
    assert!(warm[0] > 0.6 && warm[2] < 0.3 && (warm[1] - 0.4).abs() < 0.04, "{warm:?}");
}

// Sizing

#[test]
fn even_areas_stay_even_and_lines_stay_sharp() {
    let mut line = Line::default();
    for (length, count) in [(1080usize, 2160usize), (1080, 1440), (2160, 1080), (2160, 1440), (800, 800), (4, 1000), (4320, 1080), (3, 2), (1, 1), (2160, 200)] {
        for way in [Way::Whole, Way::Lit, Way::Colour, Way::Crisp, Way::Soft] {
            let step = length as f64 / count as f64;
            line.set(length, count, step, 0.5 * step - 0.5, way);
            for at in 0..count {
                assert!((line.of(at, |_| 0.7) - 0.7).abs() < 1e-5, "{length} {count} {way:?}");
                assert!(line.numbers[at * line.row()] as usize + line.taps <= length);
            }
        }
    }
    // A step between black and white gets hardly any halos.
    line.set(540, 1080, 0.5, -0.25, Way::Whole);
    let most = (0..1080).map(|at| line.of(at, |i| if i < 270 { 0.0 } else { 1.0 })).fold(0.0f32, f32::max);
    assert!(most < 1.03, "{most}");
    // The finest detail that the screen can show stays.
    line.set(4096, 2048, 2.0, 0.5, Way::Whole);
    let all: Vec<f32> = (0..2048).map(|at| line.of(at, |i| (i as f32 * std::f32::consts::PI / 4.0 * 1.6).sin())).collect();
    let much = (all[100..1900].iter().map(|v| v * v).sum::<f32>() / 1800.0 * 2.0).sqrt();
    assert!(much > 0.95, "{much}");
}
#[test]
fn colour_lies_where_the_film_says() {
    // A slope in colour comes out as the same slope in light's dots.
    for (place, expected) in [(ChromaPlace::Left, (0.0, 0.25)), (ChromaPlace::Centre, (0.25, 0.25)), (ChromaPlace::TopLeft, (0.0, 0.0)), (ChromaPlace::Bottom, (0.25, 0.5))] {
        assert_eq!(aside(layout(10, false), place), expected);
        let way = crate::place::Way { from: 0, length: 1920, count: 1920, step: 1.0, begin: 0.0 }.on(Grid::of_colour(layout(10, false), place)[0]);
        for x in [10, 11, 500] {
            let at = way.begin + f64::from(x) * way.step;
            let seen = curved(&|i, _| [i as f32 * 2.0 + expected.0 as f32 * 2.0, 0.0], at as f32, 3.0)[0];
            assert!((seen - x as f32).abs() < 1e-3, "{place:?} {x} {seen}");
        }
    }
}
#[test]
fn films_lie_where_they_belong() {
    let whole = Place::new([0, 0, 1920, 1080], Part::new(0.0, 0.0, 3840.0, 2160.0), (3840, 2160), Turn::default()).unwrap();
    assert_eq!((whole.seen, whole.across.count, whole.down.count), ([0, 0, 3840, 2160], 3840, 2160));
    assert_eq!((whole.across.step, whole.across.begin, whole.turn, whole.shift), (0.5, -0.25, [1.0, 0.0, 0.0, 1.0], [0.0, 0.0]));
    // Zoomed in, only what is seen is made.
    let close = Place::new([0, 0, 1920, 1080], Part::new(-1920.0, -1080.0, 7680.0, 4320.0), (3840, 2160), Turn::default()).unwrap();
    assert_eq!((close.seen, close.across.count, close.across.begin), ([0, 0, 3840, 2160], 3840, 1920.5 * 0.25 - 0.5));
    assert!(Place::new([0, 0, 1920, 1080], Part::new(5000.0, 0.0, 100.0, 100.0), (3840, 2160), Turn::default()).is_none());
    // Every dot of a picture that lies on its side or is mirrored comes from the right one.
    for turns in 0..4 { for is_mirrored in [false, true] {
        let turn = Turn { turns, is_mirrored };
        let size = if turn.is_on_side() { (30.0, 40.0) } else { (40.0, 30.0) };
        let place = Place::new([0, 0, 40, 30], Part::new(0.0, 0.0, size.0, size.1), (100, 100), turn).unwrap();
        assert_eq!((place.across.count, place.down.count), (40, 30));
        for (x, y) in [(0.0f32, 0.0f32), (29.0, 7.0), (3.0, 29.0)] {
            let at = ((place.turn[0] * x + place.turn[1] * y + place.shift[0]) as f64, (place.turn[2] * x + place.turn[3] * y + place.shift[1]) as f64);
            let right = turn.back((f64::from(x) + 0.5, f64::from(y) + 0.5), size);
            assert_eq!(at, (right.0 - 0.5, right.1 - 0.5), "{turn:?}");
        }
    } }
    // Turned to the right, what was at the top left is at the top right.
    assert_eq!(Turn { turns: 1, is_mirrored: false }.back((29.5, 0.5), (30.0, 40.0)), (0.5, 0.5));
    assert_eq!(Part::new(0.0, 0.0, 3840.0, 2160.0).fitting(2.0, 1.0), Part::new(0.0, 120.0, 3840.0, 1920.0));
}

#[test]
fn the_viewer_places_the_film() {
    let whole = Placing::whole((3840, 2160));
    let seen = |placing: Placing, size, dot, turns| placing.of(size, dot, Turn { turns, is_mirrored: false }).on_dots();
    assert_eq!(seen(whole, (1920, 800), 1.0, 0), Part::new(0.0, 280.0, 3840.0, 1600.0));
    assert_eq!(seen(Placing { fills: true, ..whole }, (1920, 800), 1.0, 0), Part::new(-672.0, 0.0, 5184.0, 2160.0));
    assert_eq!(seen(whole, (720, 576), 64.0 / 45.0, 0), Part::new(0.0, 0.0, 3840.0, 2160.0));
    assert_eq!(seen(whole, (1080, 1920), 1.0, 1), Part::new(0.0, 0.0, 3840.0, 2160.0));
    assert_eq!(seen(Placing { shape: Some(4.0 / 3.0), ..whole }, (1920, 1080), 1.0, 0), Part::new(480.0, 0.0, 2880.0, 2160.0));
    assert_eq!(seen(Placing { zoom: 2.0, moved: (100.0, 0.0), ..whole }, (1920, 1080), 1.0, 0), Part::new(-1820.0, -1080.0, 7680.0, 4320.0));
    let large = crate::place::Way { from: 10, length: 100, count: 400, step: 0.25, begin: -0.375 }.on(Grid::larger(2.0));
    assert_eq!((large.from, large.length, large.step, large.begin), (20, 200, 0.5, -0.25));
}

/// How far a table of all colours is from the sums themselves, for colours that films have.
#[test]
fn a_table_is_as_good() {
    let mut frame = bare(hdr10());
    frame.light.content_most = 1000.0;
    let mut hlg = bare(Colour { transfer: Transfer::Hlg, ..hdr10() });
    hlg.light = StaticLight::default();
    for (name, frame, screen) in [("sdr", &frame, ORDINARY), ("400", &frame, bright(400.0)), ("hlg", &hlg, bright(1000.0))] { {
        // As table.hlsl has it: colours lie closer to each other near grey.
        let (c, l) = (65usize, 129usize);
        let (warp, back) = (|v: f32| v.signum() * (2.0 * v.abs()).sqrt() * 0.5, |v: f32| v * v.abs() * 2.0);
        let work = Work::new(Ask { frame, look: &Look::default(), screen: &screen, is_undone: false }, [1.0, 0.0, 1.0, 0.0]);
        let mut known = std::collections::HashMap::new();
        for (from, gamut) in [("709", Primaries::Bt709), ("p3", Primaries::DisplayP3), ("2020", Primaries::Bt2020)] {
            let to = light::between(gamut, Primaries::Bt2020);
            let (mut all, mut sum, mut seed) = (Vec::new(), 0.0, 1u32);
            for _ in 0..6000 {
                let mut next = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); f64::from(seed >> 8) / f64::from(1u32 << 24) };
                let (much, rgb) = (nits(next() * pq(1000.0)), [next(), next(), next()]);
                let rgb = apply(&to, rgb.map(|v| v * v * much)).map(|v| if hlg.colour.transfer == frame.colour.transfer { (v.max(0.0) / 1000.0).powf(1.0 / 1.2).sqrt().min(1.0) as f32 } else { pq(v) as f32 });
                let ycc = mixed(Matrix::Bt2020, rgb);
                let right = work.shown(ycc, ycc, 0.0, None);
                let at = [(warp(ycc[1]) + 0.5) * (c - 1) as f32, (warp(ycc[2]) + 0.5) * (c - 1) as f32, ycc[0] * (l - 1) as f32];
                let mut made = [0.0f32; 3];
                for corner in 0..8 {
                    let cell = [0, 1, 2].map(|i| (at[i].max(0.0) as usize + (corner >> i & 1)).min(if i == 2 { l } else { c } - 1));
                    let share: f32 = (0..3).map(|i| if corner >> i & 1 == 1 { at[i].fract() } else { 1.0 - at[i].fract() }).product();
                    let v = known.entry(cell).or_insert_with(|| work.shown([cell[2] as f32 / (l - 1) as f32, back(cell[0] as f32 / (c - 1) as f32 - 0.5), back(cell[1] as f32 / (c - 1) as f32 - 0.5)], [0.0; 3], 0.0, None));
                    for k in 0..3 { made[k] += v[k] * share }
                }
                // Of a strong colour, a part that is nearly black counts less.
                let far = (0..3).map(|k| (made[k] - right[k]).abs() * if right[k] < 0.15 { 0.2 } else { 1.0 }).fold(0.0, f32::max) * 1023.0;
                sum += far; all.push(far);
            }
            all.sort_by(f32::total_cmp);
            assert!(sum / 6000.0 < 0.8 && all[5940] < 8.0, "{name} {from}: mean {:.2}, 99% {:.1}, most {:.1}", sum / 6000.0, all[5940], all[5999]);
        }
    } }
}

/// Lines and rings in ink on paper, with red and blue moved and stored as a film is: light, and for every four dots blue and red.
pub(crate) fn inked(size: (u32, u32), by: crate::aside::Shift) -> (Vec<f32>, Vec<[f32; 2]>) {
    let ink = |x: f32, y: f32| {
        let mut dark = 0f32;
        for slope in [0.3f32, -1.4, 4.0] {
            let long = (1.0 + slope * slope).sqrt();
            dark = dark.max(1.0 / (1.0 + ((((x * slope - y).abs() % (61.0 * long) / long - 30.0).abs() - 1.5) * 3.0).exp()));
        }
        let (a, b) = (x % 97.0 - 48.0, y % 83.0 - 41.0);
        dark.max(1.0 / (1.0 + ((a.hypot(b) - 9.0) * 3.0).exp()))
    };
    let (w, h) = (size.0 as usize, size.1 as usize);
    let all: Vec<[f32; 3]> = (0..w * h).map(|at| {
        let (x, y) = ((at % w) as f32, (at / w) as f32);
        let (red, green, blue) = (0.78 - 0.7 * ink(x - by.red[0], y - by.red[1]), 0.66 - 0.6 * ink(x, y), 0.58 - 0.5 * ink(x - by.blue[0], y - by.blue[1]));
        let light = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        [light, (blue - light) / 1.8556, (red - light) / 1.5748]
    }).collect();
    let tint = (0..w * h / 4).map(|at| {
        let (x, y) = (at % (w / 2) * 2, at / (w / 2) * 2);
        [1, 2].map(|k| (0..2).flat_map(|j| (0..3).map(move |i| (i, j))).map(|(i, j)| if i == 1 { 2.0 } else { 1.0 } * all[(y + j) * w + (x + i).saturating_sub(1).min(w - 1)][k] / 8.0).sum())
    }).collect();
    (all.iter().map(|dot| dot[0]).collect(), tint)
}

/// ColoursAsideTests: how far red and blue lie from green is found, and where they don't nothing is.
#[test]
fn colours_beside_their_place_are_found() {
    use crate::aside::{Middle, Shift, Watch, measure};
    let moved = Shift { red: [0.55, 0.55], blue: [0.45, -0.18] };
    let size = (960, 540);
    let find = |by| { let (light, tint) = inked(size, by); measure(&Middle { w: 960, h: 540, light: &light, tint: &tint }, [1.5748, 0.187_324, 0.468_124, 1.8556]) };
    assert_eq!(find(Shift::default()), Some(Shift::default()));
    let found = find(moved).unwrap();
    assert!(found.apart(&moved) < 0.15, "{found:?}");
    // Nothing but one colour doesn't tell.
    assert_eq!(measure(&Middle { w: 960, h: 540, light: &vec![0.5; 960 * 540], tint: &vec![[0.1; 2]; 960 * 135] }, [1.5748, 0.19, 0.47, 1.86]), None);
    // Each shot by itself, at its start and now and then. Later in a shot two have to say the same.
    let mut watch = Watch::default();
    let (one, other) = (vec![0.2f32; 576], vec![0.8f32; 576]);
    let asked: Vec<usize> = (0..60).filter(|_| watch.wants(&one)).collect();
    assert_eq!(asked, [0, 3, 12, 48]);
    let shot = watch.shot();
    watch.add(moved, shot);
    assert!(!watch.shift().any());
    watch.add(moved, shot);
    assert_eq!(watch.shift(), moved);
    assert!(watch.wants(&other) && watch.shot() != shot);
    watch.add(Shift::default(), shot);
    assert!(watch.shift().any(), "an answer for the shot before says nothing of this one");
    watch.add(Shift::default(), watch.shot());
    assert!(!watch.shift().any());
}

/// KeptTests, as far as they are numbers.
#[test]
fn another_scene_and_the_softness_of_a_film() {
    use crate::kept::*;
    let (w, h) = (384, 216);
    let film: Vec<f32> = (0..w * h).map(|at| if (at / w + at % w / 16) % 24 < 4 { 0.1 } else { 0.9 }).collect();
    let (mut spare, mut soft) = (vec![0.0; w * h], vec![0.0; w * h]);
    blurred(&film, w, h, 0.8, REACH, &mut spare, &mut soft);
    let fit = measure(&Field { w, h, film: soft, ours: film.clone(), noise: 0.001 });
    assert!((fit.blur - 0.8).abs() < 0.1, "{fit:?}");
    assert!(!measure(&Field::default()).any());
    let known = Fit { blur: 0.7, noise: 0.001 };
    assert_eq!(Fit::settled(known, Fit::default()).blur, 0.7);
    assert_eq!(Fit::settled(known, Fit { blur: 1.4, noise: 0.001 }).blur, 1.4);
    assert!((Fit::settled(known, Fit { blur: 0.8, noise: 0.001 }).blur - 0.725).abs() < 0.001);
    assert!((Fit { blur: 1.25, noise: 0.0 }.widest() - 2.0).abs() < 0.001);
    assert_eq!(known.widest(), 0.7);
    let spots = vec![0.4f32; 576];
    assert!(!is_cut(&spots, &spots.iter().map(|v| v - 0.02).collect::<Vec<_>>()) && is_cut(&spots, &spots.iter().map(|v| v - 0.3).collect::<Vec<_>>()));
    assert_eq!([named("ArtCNN_C4F16_Anime_B2.glsl"), named("ArtCNN_C4F16_Anime"), named("PPlay_Film.glsl")], [("ArtCNN_C4F16_Anime", Some(2)), ("ArtCNN_C4F16_Anime", Some(0)), ("PPlay_Film", None)]);
}

#[test]
fn how_much_finer_colour_gets() {
    use crate::fine::{Soft, Waves};
    for soft in [Soft::of_hdr([1.0, 1.0], false, 1.0, true), Soft::of_ordinary([0.5, 0.5], true, 2.0, true)] {
        // Nothing gets brighter by being made soft.
        assert!((soft.near_across[0] + 2.0 * (soft.near_across[1] + soft.near_across[2]) - 1.0).abs() < 1e-5 && (soft.wide_across[0] + 2.0 * (soft.wide_across[1] + soft.wide_across[2]) - 1.0).abs() < 1e-5);
        assert!((soft.near_down[0] + 2.0 * (soft.near_down[1] + soft.near_down[2]) - 1.0).abs() < 1e-5 && (soft.wide_down[0] + 2.0 * (soft.wide_down[1] + soft.wide_down[2]) - 1.0).abs() < 1e-5);
    }
    assert_eq!(Soft::of_hdr([1.0, 1.0], false, 1.0, true).near_across[1], 0.3270);
    assert_eq!(Soft::of_hdr([1.0, 1.0], false, 1.0, false).go, 0.2);
    assert_eq!(Soft::of_hdr([1.0, 1.0], false, 1.0, false).damp, 2.0);
    assert!((Waves::strength(1.0, true, true) - 0.35).abs() < 1e-9 && (Waves::strength(3.0, false, false) - 0.6).abs() < 1e-9);
    assert!((Waves::new(1.0, false).weak[0][0] - 5.6 * 5.6 / 4096.0).abs() < 1e-7);
    assert!(std::mem::size_of::<Soft>().is_multiple_of(16) && std::mem::size_of::<Waves>().is_multiple_of(16));
}

/// Whoever changes a shader has to compile it: shaders/build.sh.
#[test]
fn shaders_are_made_of_their_source() {
    #[path = "../shaders/list.rs"]
    mod list;
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
    // On another computer, where only the program is.
    if !folder.exists() { return }
    assert_eq!(list::sum(|file| std::fs::read(folder.join(file)).unwrap()), std::fs::read_to_string(folder.join("source.sum")).unwrap().trim());
    for shader in list::ALL { assert!(std::fs::metadata(folder.join(format!("{}.cso", shader.name))).is_ok_and(|file| file.len() > 100), "{}", shader.name) }
}
