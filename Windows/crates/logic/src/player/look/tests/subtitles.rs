//! SubtitleLookTests of Tests/LookTests.swift.

use super::*;
use crate::player::SubtitleKind;
use crate::player::controls::{Covers, LayoutCard, PlayerLayout, PlayerPanel, SubtitleArea};
use pplay_draw::geom::{Insets, Size, point, size};

const PHONE: Size = Size { w: 390.0, h: 844.0 };
const WIDE: Size = Size { w: 844.0, h: 390.0 };
const ANYWHERE: Option<(f64, f64)> = Some((0.0, 1.0));

fn near(one: f64, other: f64, by: f64) -> bool { (one - other).abs() < by }
fn up(up: i64) -> SubtitlePlace { SubtitlePlace { up, ..SubtitlePlace::default() } }
fn sizes(widths: &[f64], times: f64) -> Vec<Size> { widths.iter().map(|width| size(width * times, 28.0 * times)).collect() }
fn breaking(breaks: &[usize], wide: Option<f64>) -> Breaking<'_> { Breaking { breaks, space: 7.0, wide } }
fn read(text: &[u8]) -> SubtitleLook { SubtitleSettings::read(Some(text)).unwrap() }
fn kept(look: &SubtitleLook) -> SubtitleLook { read(&serde_json::to_vec(look).unwrap()) }

#[test]
fn both_ways_to_hold_it_have_their_own_place() {
    let mut look = SubtitleLook::default();
    look.change(true, |place| place.scale = 90.0);
    look.change(false, |place| place.up = 400);
    assert!(look.upright.scale == 12.0 && look.sideways.scale == 1.0 && look.sideways.up == 100 && look.upright.up == 0);
}

#[test]
fn height() {
    assert_eq!(up(0).position(false, false, 0), 96);
    assert_eq!(up(100).position(false, false, 0), 16);
    assert_eq!(up(-100).position(false, false, 0), 100);
    assert_eq!(up(0).position(false, true, 0), 84);
    assert_eq!(up(100).position(true, false, 0), 96);
    for one in [-100, -25, 0, 25, 60, 100] { assert_eq!(SubtitlePlace::up_for(up(one).rest(false, 0) as f64), one) }
}

#[test]
fn they_go_to_the_side_only_sideways() {
    let mut look = SubtitleLook::default();
    look.change(false, |place| place.side = 400);
    look.change(true, |place| place.side = 40);
    assert!(look.sideways.side == 100 && look.sideways.aside(false) == 0.25);
    assert!(look.engine(false, false, 0, None).side == 0.25 && look.engine(true, false, 0, None).side == 0.0);
    look.change(false, |place| place.side = -20);
    assert!(look.sideways.side_words() == "20 left" && up(0).side_words() == "Middle");
}

#[test]
fn they_go_anywhere_in_apples_player() {
    let mut place = SubtitlePlace { scale: 1.234, ..SubtitlePlace::default() };
    place.put(0.912, 0.337, false);
    assert!(place.x == Some(0.912) && place.y == Some(0.337) && place.side == 100 && place.up > 50);      // mpv comes as near as it can
    let mut look = SubtitleLook::default();
    look.change(false, |one| *one = place);
    let (free, mpv) = (look.engine(false, true, 20, ANYWHERE), look.engine(false, true, 20, None));
    assert!(free.anywhere && free.x == 0.912 && free.y == 0.337 && free.roof == 0.0 && free.floor == 0.0 && free.has_second && free.covered == 20);
    assert!(!mpv.anywhere && mpv.side == 0.25);
    // It is kept to the last digit, also for another way to hold the device.
    let again = kept(&look);
    assert!(again == look && again.sideways == place && !again.upright.is_free());
    place.put(7.0, -3.0, true);
    assert!(place.x == Some(1.0) && place.y == Some(0.0) && place.up == 0 && place.side == 0);
    place.wide = Some(0.4);
    place.leave();
    assert!(!place.is_free() && place.wide.is_none() && up(3).height_words() == "+3");
}

#[test]
fn any_size() {
    let mut look = SubtitleLook::default();
    look.change(false, |place| place.scale = 8.0);
    assert!(look.engine(false, false, 0, ANYWHERE).scale == 8.0 && look.engine(false, false, 0, None).scale == 3.0);
    look.change(false, |place| place.scale = 0.0);
    assert_eq!(look.sideways.scale, 0.1);
    for _ in 0..60 { look.change(false, |place| place.grow(1.0)) }
    assert!(look.sideways.scale > 8.0);
    for _ in 0..200 { look.change(false, |place| place.grow(-1.0)) }
    assert_eq!(look.sideways.scale, 0.1);
}

/// Upright they stay in the black below the picture until someone puts them somewhere else, and get smaller where that is too little.
#[test]
fn between_which_heights() {
    let between = |place: SubtitlePlace, size| SubtitleArea::new(Some(16.0 / 9.0), size, 34.0, false).between(&place, false);
    let free = SubtitlePlace { x: Some(0.5), y: Some(0.2), ..SubtitlePlace::default() };
    assert!(between(up(0), WIDE).is_none() && between(free, WIDE) == ANYWHERE && between(free, PHONE) == ANYWHERE);
    let (black, large) = (between(up(0), PHONE).unwrap(), between(SubtitlePlace { scale: 5.0, ..up(0) }, WIDE).unwrap());
    assert!(near(black.0, (844.0 + 390.0 * 9.0 / 16.0) / 2.0 / 844.0, 0.001) && black.1 > black.0 + 0.05 && black.1 < 1.0);
    assert!(large.0 == 0.0 && large.1 > 0.85 && large.1 < 1.0);
}

/// Like a ball that is pressed against a wall.
#[test]
fn near_a_side_they_get_narrower_and_higher() {
    let words = sizes(&[70.0, 40.0, 25.0, 60.0, 50.0, 75.0, 45.0, 25.0, 45.0], 1.0);
    let mut last: Option<(SubtitleSpread, pplay_draw::geom::Point)> = None;
    for step in 0..=422 {
        let wanted = point(422.0 + step as f64, 200.0);
        let fit = SubtitleSpread::of(&words, breaking(&[4], None), wanted.x, WIDE);
        let middle = fit.middle_near(wanted, WIDE);
        let inside = fit.box_at(middle, WIDE);
        assert!(middle.x + inside.w / 2.0 <= 844.0 && inside.w >= fit.size.w && fit.small == 1.0);
        assert!(fit.lines.iter().flatten().copied().eq(0..words.len()));
        if let Some((before, at)) = &last {
            // The middle never jumps, and nothing gets wider again on the way.
            assert!((middle.x - at.x).abs() <= 1.001 && middle.y == at.y);
            assert!(fit.size.w <= before.size.w && fit.size.h >= before.size.h);
        } else {
            assert!(fit.lines == [vec![0, 1, 2, 3], vec![4, 5, 6, 7, 8]] && !fit.is_pressed);
        }
        // What is kept leads back to the same place.
        let again = fit.middle(wanted.x / 844.0, fit.share(middle, WIDE).1, WIDE);
        assert!(near(again.x, middle.x, 0.01) && near(again.y, middle.y, 0.01));
        last = Some((fit, middle));
    }
    let (fit, _) = last.unwrap();
    assert!(fit.lines.len() >= 4 && fit.is_pressed);
}

/// Pulled at a side they fit on one line, although the film breaks them and a corner had pressed them together.
#[test]
fn a_pull_at_a_side_puts_them_on_one_line() {
    let words = sizes(&[70.0, 40.0, 25.0, 60.0, 50.0, 75.0], 1.0);
    let start = SubtitleSpread::of(&words, breaking(&[3], None), 60.0, WIDE);
    let at = start.middle_near(point(60.0, 350.0), WIDE);
    assert!(start.lines.len() > 2 && start.is_pressed);
    let half = start.box_at(at, WIDE).w / 2.0;
    let (sides, edge) = ((at.x - half, at.x + half), 844.0 - SubtitleSpread::gap(WIDE));
    let mut lines = start.lines.len();
    for by in (0..=1000).step_by(5) {
        let (middle, wide) = start.stretched(sides, by as f64, true, WIDE);
        let fit = SubtitleSpread::of(&words, breaking(&[3], Some(wide)), middle, WIDE);
        assert!(fit.lines.len() <= lines && fit.small == 1.0);
        lines = fit.lines.len();
        // The other side stays, and the box follows the finger to the edge of the screen.
        let inside = fit.box_at(point(middle, 200.0), WIDE).w;
        assert!(near(middle - wide / 2.0, sides.0, 0.01));
        assert!(middle + wide / 2.0 <= edge + 0.01);
        assert!(near(inside, wide.max(fit.size.w), 1.0));
    }
    assert_eq!(lines, 1);
    // The left side goes the other way, and no further than words need.
    let (middle, wide) = start.stretched((300.0, 600.0), 900.0, false, WIDE);
    assert!(near(middle + wide / 2.0, 600.0, 0.01) && near(wide, 4.5 * 28.0, 0.01));
    assert!(SubtitleSpread::of(&words, breaking(&[3], Some(wide)), 422.0, WIDE).lines.len() > 2);
}

#[test]
fn a_width_of_the_viewers_own() {
    let mut look = SubtitleLook::default();
    look.change(false, |place| place.widen(1.0, false));
    assert_eq!(look.sideways.wide, None);       // only where they have been put somewhere
    look.change(false, |place| place.put(0.1, 1.0, false));
    assert_eq!(look.engine(false, false, 0, ANYWHERE).wide, 0.0);
    for _ in 0..6 { look.change(false, |place| place.widen(1.0, false)) }
    let (wide, x) = (look.sideways.wide.unwrap(), look.sideways.x.unwrap());
    assert!(near(wide, 0.5, 0.001) && near(x, 0.26, 0.001));
    assert_eq!(look.engine(false, false, 0, ANYWHERE).wide, wide);
    assert_eq!(kept(&look), look);
    // Larger letters take their width along, so they stay on one line.
    let start = look.sideways;
    look.change(false, |place| place.resize(1.5, &start));
    assert!(near(look.sideways.wide.unwrap(), 0.75, 0.001) && look.sideways.scale == 1.5);
    look.change(false, |place| place.resize(1.0, &start));
    assert_eq!(look.sideways, start);
    for _ in 0..60 { look.change(false, |place| place.widen(1.0, false)) }
    assert!(look.sideways.wide == Some(1.0) && look.sideways.x == Some(0.5));
}

#[test]
fn lines_that_are_too_large_for_the_screen_get_smaller() {
    for times in [1.0, 5.0, 40.0] {
        let fit = SubtitleSpread::of(&sizes(&[90.0, 60.0, 120.0], times), Breaking { breaks: &[], space: 7.0 * times, wide: None }, 195.0, PHONE);
        assert!(fit.size.w <= 390.0 && fit.size.h <= 844.0 && (fit.small < 1.0) == (times > 1.0), "{times}");
    }
}

#[test]
fn words_that_can_go_to_another_line() {
    let (english, japanese) = (SubtitleWords::new("That’s not an echo.\nIt’s asking."), SubtitleWords::new("こだま。\n誰だ"));
    assert!(english.all == ["That’s", "not", "an", "echo.", "It’s", "asking."] && english.breaks == [4]);
    assert!(japanese.all == ["こ", "だ", "ま。", "誰", "だ"] && japanese.breaks == [3] && japanese.space == 0.0);
}

/// Nobody can read what is behind the timeline.
#[test]
fn stands_above_the_controls() {
    let (usual, high) = (up(0), up(60));
    assert_eq!(usual.position(false, false, 29), 71);
    assert!(usual.position(false, true, 29) == 59 && usual.rest(false, 29) == 71);
    assert_eq!(high.rest(false, 29), high.rest(false, 0));       // it is above them already
    assert_eq!(usual.rest(true, 29), 96);        // there they are above the dock from the start
    let layout = |size, bottom| PlayerLayout::new(size, Insets { bottom, ..Insets::default() });
    let (dock, card) = (Covers::default(), |card| Covers { card: Some(card), ..Covers::default() });
    let (tracks, bar) = (Covers { tracks: true, ..Covers::default() }, |bar| Covers { bar: Some(bar), ..Covers::default() });
    let phone = layout(WIDE, 21.0);
    assert!(phone.covered(false, dock) == 0 && phone.covered(true, dock) == 29);
    assert!(phone.covered(true, card(LayoutCard::Pill)) == 46 && phone.covered(false, card(LayoutCard::Box)) == 50);
    assert_eq!(PlayerLayout::plain(0.0, 0.0).covered(true, dock), 0);
    // Above the sheet with the tracks there is only room on an iPad on its side, and in a window like it.
    assert!(PlayerLayout::new(size(1280.0, 674.0), Insets { top: 40.0, ..Insets::default() }).tracks_leave_subtitles());
    let pad = layout(size(1210.0, 834.0), 20.0);
    assert!(pad.tracks_leave_subtitles() && pad.covered(true, tracks) == 50);
    assert!(!phone.tracks_leave_subtitles() && phone.covered(true, tracks) == 29);
    assert!(phone.covered(true, bar(PlayerPanel::Speed)) as f64 / 100.0 * 390.0 >= phone.dock_top() + phone.speed_gap() + 58.0);
    assert_eq!(pad.covered(true, bar(PlayerPanel::Speed)), pad.covered(true, dock));
    let upright = layout(size(834.0, 1210.0), 20.0);
    assert!(upright.covered(true, bar(PlayerPanel::Speed)) as f64 / 100.0 * 1210.0 >= upright.dock_top() + upright.speed_gap() + 58.0);
    // Whoever moves the lines in time has to see them, so they stand above all four rows of that bar.
    assert!(pad.covered(true, bar(PlayerPanel::Timing)) as f64 / 100.0 * 834.0 >= pad.bar_gap() + 230.0);
    assert!(pad.covered(true, bar(PlayerPanel::Glow)) as f64 / 100.0 * 834.0 >= pad.dock_top() + 14.0 + 150.0);
}

/// Decided: upright they never stand on the picture.
#[test]
fn upright_the_highest_is_still_below_the_picture() {
    for shape in [4.0 / 3.0, 16.0 / 9.0, 2.39] {
        for (scale, has_second) in [(1.0, false), (1.0, true), (1.5, false), (1.5, true)] {
            let picture = PHONE.w / shape;
            let mut last = f64::NEG_INFINITY;
            for height in (-5..=5).rev().map(|step| step * 20) {
                let place = SubtitlePlace { scale, ..up(height) };
                let area = SubtitleArea::new(Some(shape), PHONE, 34.0, false).canvas(&place, has_second);
                let lowest = area.y + area.h * place.position(true, has_second, 0) as f64 / 100.0 - picture * 28.0 / 720.0;
                assert!(lowest - 2.0 * picture * 52.0 / 720.0 * scale > PHONE.h / 2.0 + picture / 2.0);
                let foot = area.y + area.h;
                assert!(foot >= last && foot <= PHONE.h);
                last = foot;
            }
        }
    }
}

#[test]
fn kinds() {
    for (codecs, kind) in [(&["ass", "S_TEXT/ASS"][..], SubtitleKind::Styled), (&["hdmv_pgs_subtitle", "S_VOBSUB", "sup"], SubtitleKind::Pictures), (&["subrip", "srt", ""], SubtitleKind::Plain)] {
        for codec in codecs { assert_eq!(SubtitleKind::of(codec), kind, "{codec}") }
    }
}

#[test]
fn the_letters_can_differ_from_the_style() {
    let mut look = SubtitleLook::default();
    look.set(|own| own.colour = Some("7CE8FF".into()));
    look.set(|own| own.edge = Some(3.0));
    look.set(|own| own.is_slanted = Some(true));
    look.set(|own| own.opacity = Some(0.7));
    look.set(|own| own.edge_opacity = Some(0.4));
    look.set(|own| own.blur = Some(2.5));
    look.set(|own| own.shadow_colour = Some("14142E".into()));
    let engine = look.engine(false, false, 0, None);
    assert!(engine.text_color_hex == "#7CE8FF" && engine.border_size == 3.0 && engine.italic && engine.bold);
    assert!(engine.text_opacity == 0.7 && engine.border_opacity == 0.4 && engine.blur == 2.5 && engine.back_color_hex == "#14142E");
    assert!(engine.shadow_offset == 1.6 && engine.border_style == "outline-and-shadow" && engine.border_color_hex == "#000000");
    // Another style starts afresh, and a box takes the edge's colour.
    look.choose(SubtitleStyle::Boxed);
    look.set(|own| own.edge_colour = Some("FFFFFF".into()));
    look.set(|own| own.box_opacity = Some(0.5));
    let engine = look.engine(false, false, 0, None);
    assert!(engine.text_color_hex == "#FFFFFF" && engine.border_style == "background-box" && engine.border_size == 0.0);
    assert!(engine.back_color_hex == "#FFFFFF" && engine.back_opacity == 0.5 && !engine.italic);
    // The style without a shadow gets one that can be seen.
    look.choose(SubtitleStyle::Bold);
    assert_eq!(look.engine(false, false, 0, None).back_opacity, 0.0);
    look.set(|own| own.shadow = Some(2.0));
    assert_eq!(look.engine(false, false, 0, None).back_opacity, 0.6);
}

#[test]
fn subtitles_with_a_look_of_their_own_can_take_ours() {
    let mut look = SubtitleLook::default();
    let taken = |look: &SubtitleLook| look.engine(false, false, 0, None).ass_override;
    assert!(taken(&look) == "no" && !look.shapes(SubtitleKind::Styled) && look.shapes(SubtitleKind::Plain));
    assert!(SubtitleKind::Styled.words(&look).unwrap().contains("height"));
    look.styled = Some(StyledSubtitles::Mine);
    assert!(taken(&look) == "spoken" && look.shapes(SubtitleKind::Styled) && !look.shapes(SubtitleKind::Pictures));
    assert!(SubtitleKind::Styled.words(&look).is_none() && SubtitleKind::Pictures.words(&look).is_some());
    look.styled = Some(StyledSubtitles::Plain);
    assert_eq!(taken(&look), "strip");
}

/// From before the letters could be changed.
#[test]
fn an_older_look_is_still_read() {
    Settings::alone();
    let old = r#"{"style":"yellow","font":"Georgia","brightness":0.5,"sideways":{"scale":1.5,"up":10},"upright":{"scale":1,"up":0}}"#;
    Settings::set(SubtitleSettings::KEY, old.as_bytes());
    let mut look = SubtitleSettings::look_given(false, None);
    assert!(look.style == SubtitleStyle::Yellow && look.font.as_deref() == Some("Georgia") && look.sideways == SubtitlePlace { scale: 1.5, ..up(10) });
    assert!(look.own.is_none() && look.styled.is_none());
    look.set(|own| own.spacing = Some(1.0));
    look.styled = Some(StyledSubtitles::Mine);
    SubtitleSettings::keep_given(&look, false, None);
    assert_eq!(SubtitleSettings::look_given(false, None), look);
}

#[test]
fn anime_can_have_a_look_of_its_own() {
    Settings::alone();
    let usual = SubtitleLook { font: Some("Georgia".into()), ..SubtitleLook::of(SubtitleStyle::Yellow) };
    SubtitleSettings::keep_given(&usual, false, None);
    // Nobody asked for one, so a change counts for all.
    assert!(!SubtitleSettings::anime_differs_given(None) && SubtitleSettings::look_given(true, None) == usual);
    // It starts as the others are, but for what people say.
    SubtitleSettings::set_anime_differs(true);
    let mut anime = SubtitleSettings::look_given(true, None);
    assert!(anime.styled == Some(StyledSubtitles::Mine) && anime.style == SubtitleStyle::Yellow && anime.font.as_deref() == Some("Georgia"));
    anime.choose(SubtitleStyle::Bold);
    SubtitleSettings::keep_given(&anime, true, None);
    assert!(SubtitleSettings::look_given(true, None) == anime && SubtitleSettings::look_given(false, None) == usual);
    SubtitleSettings::set_anime_differs(false);
    assert_eq!(SubtitleSettings::look_given(true, None), usual);
    SubtitleSettings::set_anime_differs(true);
    assert_eq!(SubtitleSettings::look_given(true, None), anime);
}

/// Someone who builds the app for their own devices can put a look into it.
#[test]
fn a_given_look_for_anime_counts_until_it_is_changed() {
    Settings::alone();
    let file = r#"{"style":"bold","font":"Georgia","brightness":1,"sideways":{"scale":0.924,"up":-50,"side":0},"upright":{"scale":0.924,"up":0,"side":0},"own":{"edge":2.6,"shadow":0.6},"styled":"mine"}"#;
    let given = read(file.as_bytes());
    let of = |is_anime| SubtitleSettings::look_given(is_anime, Some(&given));
    assert!(given.sideways.scale == 0.924 && given.letters().edge == 2.6 && given.letters().is_bold && given.styled == Some(StyledSubtitles::Mine));
    assert!(of(true) == given && of(false) == SubtitleLook::default());
    let mut changed = given.clone();
    changed.set(|own| own.colour = Some("FFE45C".into()));
    SubtitleSettings::keep_given(&changed, true, Some(&given));
    assert_eq!(of(true), changed);
    SubtitleSettings::set_anime_differs(false);
    assert_eq!(of(true), SubtitleLook::default());
}

#[test]
fn a_font_of_the_viewers_own() {
    world(0.0);
    let folder = std::env::temp_dir();
    let (file, text) = (folder.join(format!("Test {}.ttf", std::process::id())), folder.join(format!("Test {} no font.ttf", std::process::id())));
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../App/Look/Fonts/PPlayCinema-Regular.ttf"), &file).unwrap();
    let family = OwnFonts::family(&file).unwrap();
    assert_eq!(OwnFonts::add(&file).unwrap(), family);
    assert!(OwnFonts::families().contains(&family));
    OwnFonts::delete(&family);
    assert!(!OwnFonts::families().contains(&family));
    std::fs::write(&text, "no font").unwrap();
    assert!(OwnFonts::add(&text).is_err());
    for one in [file, text] { let _ = std::fs::remove_file(one); }
}
