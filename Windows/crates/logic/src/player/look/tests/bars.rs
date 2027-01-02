use super::*;
use pplay_draw::geom::size;

const BLU: BlackBars = BlackBars { top: 139.0 / 1080.0, bottom: 139.0 / 1080.0, left: 0.0, right: 0.0 };

struct Picture { bytes: Vec<u8>, width: usize, height: usize, is_deep: bool }

impl Picture {
    /// - `lit`: how bright each dot is, of 255.
    fn sized(width: usize, height: usize, is_deep: bool, lit: impl Fn(usize, usize) -> usize) -> Picture {
        let mut bytes = Vec::new();
        for y in 0..height {
            for x in 0..width {
                if is_deep { bytes.push(0x40) }
                bytes.push(lit(x, y) as u8);
            }
            bytes.extend([255; 64]);
        }
        Picture { bytes, width, height, is_deep }
    }
    fn new(lit: impl Fn(usize, usize) -> usize) -> Picture { Picture::sized(1920, 1080, false, lit) }
    fn dots(&self) -> Dots<'_> { Dots::new(&self.bytes, self.width, self.height, self.width * if self.is_deep { 2 } else { 1 } + 64, self.is_deep).unwrap() }
    fn bars(&self) -> Option<BlackBars> { BlackBars::of(&self.dots()) }
}

#[test]
fn bars_are_found_to_the_line() {
    for is_deep in [false, true] {
        let wide = Picture::sized(1920, 1080, is_deep, |x, y| if (138..942).contains(&y) { 60 + x % 90 } else { 16 + (x + y) % 3 });
        let bars = wide.bars().unwrap();
        assert_eq!(bars, BLU);
        let film = bars.film(size(1920.0, 1080.0));
        assert!(film.x == 0.0 && film.w == 1920.0 && (film.y - 139.0).abs() < 0.01 && (film.h - 802.0).abs() < 0.01);
        assert!(bars.hold(&wide.dots()));
        let old = Picture::sized(1280, 720, is_deep, |x, _| if (160..1120).contains(&x) { 90 } else { 16 });
        assert_eq!(old.bars(), Some(BlackBars { left: 161.0 / 1280.0, right: 161.0 / 1280.0, ..BlackBars::NOTHING }));
        assert_eq!(Picture::sized(1920, 1080, is_deep, |_, _| 70).bars(), Some(BlackBars::NOTHING));
    }
}

fn with_subtitles(x: usize, y: usize) -> usize {
    if (138..942).contains(&y) { 60 } else if (970..1010).contains(&y) && (800..1100).contains(&x) { 200 } else { 16 }
}

#[test]
fn only_straight_edges_count() {
    assert_eq!(Picture::new(|_, _| 16).bars(), None, "a black picture");
    assert_eq!(Picture::new(|x, y| if (700..1200).contains(&x) && (300..780).contains(&y) { 235 } else { 16 }).bars(), None, "a title on black");
    assert_eq!(Picture::new(|_, y| if y > 300 { 80 } else { 16 }).bars(), None, "a dark sky");
    assert_eq!(Picture::new(with_subtitles).bars(), None, "subtitles in the lower bar");
}

#[test]
fn something_in_the_bars_is_noticed() {
    assert!(!BLU.hold(&Picture::new(|_, _| 70).dots()));
    assert!(!BLU.hold(&Picture::new(with_subtitles).dots()));
    assert!(BLU.hold(&Picture::new(|_, y| if (136..944).contains(&y) { 60 } else { 17 }).dots()));
}

#[test]
fn several_pictures_have_to_agree() {
    let mut judge = BarsJudge::default();
    judge.see(Some(BLU), 0.0);
    for time in 1..=20 { judge.see(Some(BlackBars { top: 0.1 + (time % 2) as f64 / 20.0, bottom: 0.1, ..BlackBars::NOTHING }), time as f64) }
    assert_eq!(judge.bars(), BlackBars::NOTHING);
    for time in 0..6 { judge.see(Some(BLU), 30.0 + time as f64 / 4.0) }
    assert_eq!(judge.bars(), BlackBars::NOTHING, "too soon");
    judge.see(None, 31.5);
    judge.see(Some(BLU), 31.6);
    assert_eq!(judge.bars(), BLU);
    // A card with a frame of its own before the film.
    judge.give_back();
    assert!(judge.bars() == BlackBars::NOTHING && !judge.is_done());
    for time in 0..100 { judge.see(Some(BLU), 40.0 + time as f64) }
    assert_eq!(judge.bars(), BlackBars::NOTHING, "sooner than it should trust them again");
    for time in 100..250 { judge.see(Some(BLU), 40.0 + time as f64) }
    assert_eq!(judge.bars(), BLU);
    judge.give_back();
    assert!(judge.bars() == BlackBars::NOTHING && judge.is_done(), "it changes its shape");
}

#[test]
fn a_film_without_bars_is_soon_left_alone() {
    let (mut judge, mut looks) = (BarsJudge::default(), 0);
    while !judge.is_done() && looks < 5000 {
        judge.see(Some(BlackBars::NOTHING), looks as f64 / 4.0);
        looks += 1;
    }
    assert!(judge.is_done() && looks < 200);
}

/// The film has bars for a while, fills its picture, and has them again.
#[test]
fn bars_go_and_come_back() {
    let (wide, full) = (Picture::new(|_, y| if (138..942).contains(&y) { 60 } else { 16 }), Picture::new(|_, _| 70));
    let (mut watch, mut told) = (BarsWatch::default(), vec![]);
    watch.set(true);
    for step in 0..36 {
        let time = step as f64 * BarsWatch::EVERY;
        let seen = watch.look()(&if (28..32).contains(&step) { &full } else { &wide }.dots());
        if let Some(bars) = watch.saw(seen, time) { told.push((time, bars)) }
    }
    assert_eq!(told, [(1.5, BLU), (7.0, BlackBars::NOTHING)]);
    watch.set(false);
    assert!(!watch.is_on() && watch.saw((Some(BLU), true), 300.0).is_none());
}
