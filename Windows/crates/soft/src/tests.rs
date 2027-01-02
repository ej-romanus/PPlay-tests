use pplay_draw::{Color, Corners, Group, Picture, Scene, Unit, What, linear, rect};

use super::*;
use samples::Build;

const WHITE: [u8; 4] = [255; 4];
const BLACK: [u8; 4] = [0, 0, 0, 255];

fn drawn(scene: &Scene) -> Soft { let mut soft = Soft::new(); soft.draw(scene); soft }
fn at(soft: &Soft, x: usize, y: usize) -> [u8; 4] { let from = (y * soft.width as usize + x) * 4; soft.pixels[from..from + 4].try_into().unwrap() }
fn black(w: f64, h: f64) -> Build { Build::new(w, h, 1.0, Some(Color::BLACK)) }

/// Where one band ends and the next begins, nothing may be seen of it.
#[test]
fn bands_leave_no_trace() {
    for (name, scene) in samples::all(1.5) {
        let (mut one, mut many) = (Soft::with_film(samples::photo(64, 40)), Soft::with_film(samples::photo(64, 40)));
        (one.threads, many.threads) = (1, 7);
        one.draw(&scene);
        many.draw(&scene);
        let apart = compare(&one.picture(), &many.picture());
        assert!(apart.most <= 1, "{name}: {apart:?}");
    }
}

#[test]
fn a_line_lies_within_its_area() {
    let mut b = black(20.0, 20.0);
    b.line(rect(4.0, 4.0, 12.0, 12.0), Corners::NONE, Color::WHITE, 2.0);
    let soft = drawn(&b.scene);
    assert_eq!([3, 4, 5, 6, 13, 14, 15, 16].map(|x| at(&soft, x, 10) == WHITE), [false, true, true, false, false, true, true, false]);
}

#[test]
fn colours_blend_as_their_values_are() {
    let mut b = black(8.0, 4.0);
    b.shape(rect(0.0, 0.0, 4.0, 4.0), Corners::NONE, Color::WHITE.opacity(0.5));
    b.shape(rect(4.0, 0.0, 4.0, 4.0), Corners::NONE, linear(&[Color::BLACK, Color::WHITE], Unit::LEADING, Unit::TRAILING));
    let soft = drawn(&b.scene);
    assert_eq!(at(&soft, 1, 1), [128, 128, 128, 255]);
    assert_eq!([4, 5, 6, 7].map(|x| at(&soft, x, 2)[0]), [32, 96, 159, 223]);
}

#[test]
fn a_picture_of_the_same_size_is_copied() {
    let photo = samples::photo(40, 30);
    for angle in [0.0, 180.0] {
        let mut b = Build::new(40.0, 30.0, 1.0, None);
        b.xf = pplay_draw::Xf::turned(angle).around(pplay_draw::point(20.0, 15.0));
        b.picture(&photo, rect(0.0, 0.0, 40.0, 30.0), rect(0.0, 0.0, 1.0, 1.0), Corners::NONE, None);
        let soft = drawn(&b.scene);
        let right: Vec<u8> = if angle == 0.0 { photo.pixels.clone() } else { photo.pixels.chunks(4).rev().flatten().copied().collect() };
        assert!(compare(&soft.picture(), &Picture::new(40, 30, right)).most <= 1, "{angle}");
    }
}

/// An edge that both a group and what is in it have is cut once.
#[test]
fn a_clip_cuts_once() {
    let mut direct = black(20.0, 20.0);
    direct.cut(rect(2.0, 2.0, 16.0, 16.0), Corners::circular(8.0), None).shape(rect(0.0, 0.0, 20.0, 20.0), Corners::NONE, Color::WHITE);
    let mut group = black(20.0, 20.0);
    group.cut(rect(2.0, 2.0, 16.0, 16.0), Corners::circular(8.0), None).begin(Group::pale(1.0, rect(0.0, 0.0, 20.0, 20.0))).shape(rect(0.0, 0.0, 20.0, 20.0), Corners::NONE, Color::WHITE).end();
    assert!(compare(&drawn(&direct.scene).picture(), &drawn(&group.scene).picture()).most <= 1);
}

#[test]
fn a_mask_leaves_only_what_it_covers() {
    let area = rect(0.0, 0.0, 12.0, 4.0);
    let mut b = black(12.0, 4.0);
    b.begin(Group::pale(1.0, area)).shape(area, Corners::NONE, Color::WHITE).mask();
    b.shape(rect(0.0, 0.0, 4.0, 4.0), Corners::NONE, Color::BLACK).shape(rect(4.0, 0.0, 4.0, 4.0), Corners::NONE, Color::BLACK.opacity(0.5)).end();
    let soft = drawn(&b.scene);
    assert_eq!([1, 5, 9].map(|x| at(&soft, x, 1)[0]), [255, 128, 0]);
}

#[test]
fn the_film() {
    let mut b = Build::new(8.0, 4.0, 1.0, Some(Color::WHITE));
    b.add(What::Film { area: rect(4.0, 0.0, 4.0, 4.0), corners: Corners::NONE });
    let mut soft = Soft::new();
    for (film, right) in [(Film::Black, BLACK), (Film::Hole, [0; 4]), (Film::Picture(Picture::new(1, 1, vec![9, 8, 7, 255])), [9, 8, 7, 255])] {
        soft.film = film;
        soft.draw(&b.scene);
        assert_eq!((at(&soft, 3, 1), at(&soft, 4, 1)), (WHITE, right));
    }
}

/// Nothing that a scene may say by mistake stops the app.
#[test]
fn broken_scenes_are_drawn() {
    let whole = rect(0.0, 0.0, 10.0, 10.0);
    let mut b = black(10.0, 10.0);
    b.end().mask();
    b.shape(whole, Corners::NONE, Color::WHITE);
    b.shape(rect(0.0, 0.0, -5.0, 4.0), Corners::all(3.0), Color::BLACK).shape(rect(f64::NAN, 0.0, 5.0, 4.0), Corners::all(3.0), Color::BLACK);
    b.shadow(rect(-1e9, -1e9, 1.0, 1.0), Corners::all(3.0), Color::BLACK, 1e3).path(pplay_draw::Path::new(), Color::BLACK, None);
    b.line(rect(-1e12, -1e12, 3e12, 3e12), Corners::all(3e3), Color::BLACK, 1.0);
    let mut large = pplay_draw::Path::new();
    large.rect(rect(-3e10, 50.0, 6e10, 3e10));
    b.path(large, Color::BLACK, None);
    b.xf = pplay_draw::Xf::scaled(0.0, 1.0);
    b.shape(whole, Corners::NONE, Color::BLACK);
    b.xf = pplay_draw::Xf::ID;
    b.begin(Group { blur: 1e3, ..Group::pale(0.0, whole) }).shape(whole, Corners::NONE, Color::BLACK).end();
    b.clip = 77;
    b.begin(Group::pale(1.0, whole));
    let soft = drawn(&b.scene);
    assert_eq!(at(&soft, 5, 5), WHITE);
    assert_eq!(drawn(&Scene::default()).png(), Vec::<u8>::new());
}

#[test]
fn what_differs_is_found() {
    let one = Picture::new(8, 8, vec![100; 256]);
    assert_eq!(compare(&one, &one), Difference { most: 0, mean: 0.0, share: 0.0, seen: 0.0, at: (0, 0) });
    let mut pixels = vec![100; 256];
    for y in 4..8 { for x in 4..8 { pixels[(y * 8 + x) * 4] = 140 } }
    let other = Picture::new(8, 8, pixels);
    let apart = compare(&one, &other);
    assert_eq!((apart.most, apart.share, apart.seen, apart.at), (40, 0.25, 40.0, (4, 4)));
    assert!(!apart.is_small());
    assert_eq!(difference(&one, &other).unwrap().pixels[(4 * 8 + 4) * 4], 255);
}

#[test]
fn a_png_keeps_every_pixel() {
    let soft = drawn(&samples::all(1.0).remove(0).1);
    let path = std::env::temp_dir().join(format!("pplay-soft-{}.png", std::process::id()));
    soft.save(&path).unwrap();
    let back = load(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(compare(&back, &soft.picture()).most, 0);
}
