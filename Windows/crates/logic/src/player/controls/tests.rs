//! The cases and numbers of Tests/ControlsTests.swift.

use super::*;
use crate::look::Theme;
use crate::player::look::{PictureLook, PicturePreset, SubtitlePlace, SubtitleSample};
use crate::player::{FilmShade, PlayerPick};
use pplay_base::{Date, Settings};
use pplay_draw::geom::{Insets, Point, Rect, Size, point, rect, size};

fn with(w: f64, h: f64, safe: Insets) -> PlayerLayout { PlayerLayout::new(size(w, h), safe) }
fn below(bottom: f64) -> Insets { Insets { bottom, ..Insets::default() } }
fn near(one: f64, other: f64, by: f64) -> bool { (one - other).abs() < by }
fn place(scale: f64, up: i64) -> SubtitlePlace { SubtitlePlace { scale, up, ..SubtitlePlace::default() } }
fn area(shape: f64, size: Size, below: f64) -> SubtitleArea { SubtitleArea::new(Some(shape), size, below, false) }
const WIDE: f64 = 16.0 / 9.0;

// Layout

#[test]
fn phone_on_its_side() {
    let layout = with(844.0, 390.0, Insets { top: 0.0, leading: 47.0, bottom: 21.0, trailing: 47.0 });
    assert!(!layout.is_big() && !layout.is_tall() && layout.has_words());
    assert!(layout.side() == 51.0 && layout.top() == 16.0 && layout.dock_top() == 112.0 && near(layout.middle(), 179.4, 0.01));
    assert!(layout.panel() == PanelShape::Card && layout.is_low() && layout.stacks_panels());
}

#[test]
fn phone_upright() {
    let layout = with(390.0, 844.0, Insets { top: 47.0, bottom: 34.0, ..Insets::default() });
    assert!(layout.is_compact() && !layout.has_words());
    assert!(layout.side() == 14.0 && layout.top() == 52.0 && layout.dock_top() == 140.0 && layout.middle() == 422.0);
    assert_eq!(layout.panel(), PanelShape::Sheet);
}

#[test]
fn tablet() {
    let safe = Insets { top: 24.0, bottom: 20.0, ..Insets::default() };
    let (wide, upright) = (with(1194.0, 834.0, safe), with(834.0, 1194.0, safe));
    assert!(wide.is_big() && wide.side() == 34.0 && wide.top() == 30.0 && wide.dock_gap() == 26.0 && wide.panel() == PanelShape::Card);
    assert!(!wide.is_low() && upright.panel() == PanelShape::Sheet && !upright.stacks_panels());
    assert!(upright.is_tall() && !upright.is_compact() && upright.has_words() && upright.top() == 34.0);
}

/// A card at the side leaves most of a wide film in sight, and the title, the dock and the window's buttons too where there is room.
#[test]
fn cards_stand_beside_the_film() {
    for (width, height, top) in [(1194.0, 834.0, 24.0), (1366.0, 1024.0, 24.0), (1280.0, 674.0, 40.0), (1512.0, 865.0, 40.0), (1000.0, 620.0, 40.0), (1024.0, 768.0, 24.0)] {
        let layout = with(width, height, Insets { top, ..Insets::default() });
        assert!(layout.panel() == PanelShape::Card && layout.card_leaves_bars(), "{width}");
        assert!(layout.card_width(false) >= 340.0 && (layout.card_width(false) + layout.side()) / width < 0.41);
        assert!(layout.tallest_card() >= 360.0);
        assert!(layout.card_gap() > layout.dock_top() && height - layout.card_gap() - layout.tallest_card() >= layout.top() + 50.0);
    }
}

/// There it takes the height of the screen, or it would have room for three lines.
#[test]
fn cards_on_a_low_screen_take_its_height() {
    for (width, height, side) in [(844.0, 390.0, 47.0), (667.0, 375.0, 0.0), (956.0, 440.0, 62.0), (800.0, 500.0, 0.0)] {
        let layout = with(width, height, Insets { top: 0.0, leading: side, bottom: 21.0, trailing: side });
        assert!(layout.panel() == PanelShape::Card && !layout.card_leaves_bars(), "{width}");
        assert!(layout.tallest_card() + layout.card_gap() + 16.0 == height && layout.tallest_card() > 330.0);
        assert!(layout.card_width(false) <= width / 2.0 + 10.0);
    }
}

/// In an upright window the film goes up, and the sheet ends below it.
#[test]
fn sheets_stand_below_the_film() {
    for (width, height, top) in [(390.0, 844.0, 47.0), (440.0, 956.0, 62.0), (834.0, 1194.0, 24.0), (800.0, 865.0, 40.0)] {
        let mut layout = with(width, height, Insets { top, ..Insets::default() });
        assert_eq!(layout.film_goes_up(), 0.0, "nobody knows yet how high it is");
        layout.picture = width * 9.0 / 16.0;
        let film = (height - layout.picture) / 2.0 - layout.film_goes_up();
        assert!(near(film, top, 0.01));
        assert!(layout.tallest_sheet() >= 340.0 && film + layout.picture < height - layout.tallest_sheet());
        assert!(layout.tracks_height() <= layout.tallest_sheet());
        // One that fills the screen stays where it is.
        layout.picture = height;
        assert!(layout.film_goes_up() == 0.0 && layout.tallest_sheet() >= 390.0_f64.min(height / 2.0));
    }
}

/// Or the field would leave the screen.
#[test]
fn the_panel_stays_above_the_keyboard() {
    let mut phone = with(390.0, 844.0, Insets { top: 47.0, bottom: 336.0, ..Insets::default() });
    phone.picture = 220.0;
    assert_eq!(phone.tallest_sheet(), 844.0 - 47.0 - 20.0);
    let tablet = with(1194.0, 834.0, Insets { top: 24.0, bottom: 400.0, ..Insets::default() });
    assert!(!tablet.card_leaves_bars() && tablet.card_gap() == 400.0 && tablet.tallest_card() == 418.0);
}

/// Back and forward are where the thumbs are, and never lie over play.
#[test]
fn the_buttons_in_the_middle() {
    for (width, height) in [(320.0, 568.0), (393.0, 852.0), (852.0, 393.0), (1194.0, 834.0), (834.0, 1194.0), (1366.0, 1024.0), (600.0, 400.0)] {
        let layout = PlayerLayout::plain(width, height);
        let back = width / 2.0 - layout.play() / 2.0 - layout.middle_gap() - layout.skip() / 2.0;
        assert!(near(back / width, 0.22, 0.001) && layout.middle_gap() >= 16.0, "{width}");
        // By itself it stands in the same place.
        assert!(near(layout.skip_place(-1), back, 0.001) && near(layout.skip_place(1), width - back, 0.001));
    }
}

#[test]
fn small_window_without_camera() { assert_eq!(PlayerLayout::plain(600.0, 400.0).side(), 20.0) }

// Where subtitles may be

#[test]
fn the_shade_leaves_the_black_alone() {
    let upright = size(390.0, 844.0);
    assert_eq!(area(WIDE, upright, 0.0).shade(), 220.0);
    assert_eq!(SubtitleArea::new(Some(WIDE), upright, 0.0, true).shade(), 844.0);
    assert_eq!(area(WIDE, size(844.0, 390.0), 0.0).shade(), 390.0);
}

/// It is upright on the screen, however the picture was turned.
#[test]
fn the_shade_stays_upright() {
    let (wide, tall) = (rect(0.0, 0.0, 800.0, 400.0), rect(0.0, 0.0, 400.0, 800.0));
    let turned = |turns: i64, bounds: Rect| FilmShade { turns, ..FilmShade::new([].into(), WIDE) }.place(bounds);
    let ends = |turns: i64, bounds: Rect| [turned(turns, bounds).start, turned(turns, bounds).end];
    let (top, bottom, left, right): (Point, Point, Point, Point) = (point(0.5, 0.0), point(0.5, 1.0), point(0.0, 0.5), point(1.0, 0.5));
    assert!(turned(0, wide).frame == wide && turned(1, tall).frame == tall);
    assert_eq!(ends(0, wide), [top, bottom]);
    assert_eq!(ends(2, wide), [bottom, top]);
    // Turned to the left, the right side of the view is at the top of the screen.
    assert_eq!(ends(1, tall), [right, left]);
    assert_eq!(ends(3, tall), [left, right]);
    // Upright, only the picture gets it, with the colours it has there.
    let part = turned(0, tall);
    assert_eq!(part.frame, rect(0.0, 287.5, 400.0, 225.0));
    assert!(near(part.start.y * 225.0 + 287.5, 0.0, 0.01) && near(part.end.y * 225.0 + 287.5, 800.0, 0.01));
}

/// Nobody can judge colours through a shade.
#[test]
fn the_film_is_bright_where_it_is_looked_at() {
    let shade = FilmShade::new(Theme::new(crate::look::ThemeName::Cinema, None, None).scrim, 2.0);
    let ends = shade.at_ends().stops;
    assert!(shade.stops.iter().any(|stop| stop.at > 0.2 && stop.at < 0.7 && stop.tone.opacity > 0.0));
    assert!(ends.iter().map(|stop| stop.at).eq(shade.stops.iter().map(|stop| stop.at)) && ends.first() == shade.stops.first() && ends.last() == shade.stops.last());
    assert!(ends[1..ends.len() - 1].iter().all(|stop| stop.tone.opacity == 0.0));
}

#[test]
fn lines_do_not_stand_half_on_the_picture() {
    let (pad, phone, usual) = (size(1210.0, 834.0), size(844.0, 390.0), SubtitlePlace::default());
    let edge = |shape: f64, size: Size, place: &SubtitlePlace| area(shape, size, 0.0).edge(place);
    // A series leaves 9 hundredths of black on an iPad, and with the players' own margin of 4 the lines end just above.
    assert!(edge(WIDE, pad, &usual) == 8 && edge(2.0, pad, &usual) == 12);
    // The black under a wide film has room for two lines, and a phone on its side has none below the picture.
    assert!(edge(2.39, pad, &usual) == 0 && edge(WIDE, phone, &usual) == 0 && edge(4.0 / 3.0, pad, &usual) == 0);
    assert!(edge(2.39, pad, &place(1.6, 0)) > 0);
    assert!(edge(WIDE, pad, &place(1.0, 10)) == 0 && SubtitleArea::new(Some(WIDE), pad, 0.0, true).edge(&usual) == 0);
    assert!(edge(WIDE, size(834.0, 1210.0), &usual) == 0 && SubtitleArea::new(None, pad, 0.0, false).edge(&usual) == 0);
}

const PHONE: Size = size(390.0, 844.0);
const TABLET: Size = size(834.0, 1194.0);

#[test]
fn is_under_the_picture_and_above_the_dock() {
    for (shape, scale) in [(4.0 / 3.0, 1.0), (WIDE, 1.0), (WIDE, 2.0), (2.39, 1.0), (2.39, 2.0)] {
        for (size, safe) in [(PHONE, 34.0), (TABLET, 20.0)] {
            let canvas = area(shape, size, safe).canvas(&place(scale, 0), false);
            let (picture, dock) = (size.w / shape, PlayerLayout::new(size, below(safe)).dock_top());
            assert_eq!(canvas.mid_y(), size.h / 2.0);
            assert!(canvas.max_y() > size.h / 2.0 + picture / 2.0 && canvas.max_y() < size.h - dock);
        }
    }
}

/// On an upright iPhone the picture is so low that letters made for it would be 10 points.
#[test]
fn letters_can_be_read_on_an_upright_phone() {
    for shape in [WIDE, 2.39] {
        let area = area(shape, size(402.0, 874.0), 0.0);
        let letters = SubtitleSample::letters(area.picture(), area.enlarges());
        assert!(area.enlarges() > 1.0 && near(letters, SubtitleArea::LEAST_LETTERS, 0.5), "{shape}: {letters}");
    }
    for (w, h) in [(874.0, 402.0), (1210.0, 834.0), (834.0, 1210.0)] { assert_eq!(area(WIDE, size(w, h), 0.0).enlarges(), 1.0, "{w}") }
}

/// Rather below the controls, which go away again, than on the picture.
#[test]
fn huge_subtitles_get_all_the_black() { assert_eq!(area(4.0 / 3.0, TABLET, 20.0).canvas(&place(2.0, 0), false).max_y(), TABLET.h) }

/// What libass makes of four lines, with the margins that the engine has.
#[test]
fn four_lines_stay_off_the_picture() {
    for size in [PHONE, TABLET] {
        let (canvas, picture) = (area(WIDE, size, 20.0).canvas(&SubtitlePlace::default(), false), size.w * 9.0 / 16.0);
        let lowest = canvas.min_y() + canvas.h * 0.96 - picture * 28.0 / 720.0;
        assert!(lowest - 4.0 * picture * 52.0 / 720.0 > size.h / 2.0 + picture / 2.0);
    }
}

#[test]
fn otherwise_the_whole_view() {
    let (usual, side) = (SubtitlePlace::default(), size(844.0, 390.0));
    assert_eq!(SubtitleArea::new(None, PHONE, 34.0, false).canvas(&usual, false), PHONE.rect());
    assert_eq!(SubtitleArea::new(Some(1.78), PHONE, 34.0, true).canvas(&usual, false), PHONE.rect());
    assert_eq!(area(0.4, PHONE, 34.0).canvas(&usual, false), PHONE.rect());
    assert_eq!(area(1.78, side, 21.0).canvas(&usual, false), side.rect());
}

// The timeline

#[test]
fn places() {
    assert_eq!(TimelinePlace::part(50.0, 200.0), 0.25);
    assert_eq!(TimelinePlace::part(300.0, 200.0), 1.0);
    assert_eq!(TimelinePlace::part(50.0, 0.0), 0.0);
    assert_eq!(TimelinePlace::part(f64::NAN, 200.0), 0.0);
    assert_eq!(TimelinePlace::time(50.0, 200.0, 1000.0), 250.0);
    assert_eq!(TimelinePlace::time(-9.0, 200.0, 1000.0), 0.0);
    assert_eq!(TimelinePlace::time(900.0, 200.0, 1000.0), 1000.0);
    assert_eq!(TimelinePlace::time(9.0, 0.0, 1000.0), 0.0);
}

#[test]
fn end() {
    let now = Date::now();
    assert_eq!(TimelinePlace::end(now, 100.0, 700.0, 1.5), Some(now + 400.0));
    assert_eq!(TimelinePlace::end(now, 800.0, 700.0, 1.0), Some(now));
    assert_eq!(TimelinePlace::end(now, 0.0, 0.0, 1.0), None);
}

// Words

#[test]
fn tracks() {
    assert_eq!(PlayerWords::parts("English, Dolby Atmos, 7.1"), ("English", ", Dolby Atmos, 7.1"));
    assert_eq!(PlayerWords::parts("Commentary"), ("Commentary", ""));
}

#[test]
fn episodes() {
    for (detail, short, spelled) in [
        ("S1 E2, Night Shift", "S1:E2 “Night Shift”", "Season 1, episode 2: Night Shift"), ("S12 E3", "S12:E3", "Season 12, episode 3"),
        ("E7, Seven, or Eight", "E7 “Seven, or Eight”", "Episode 7: Seven, or Eight"), ("Extended, 2025", "Extended, 2025", "Extended, 2025"),
        ("S3 E12, South End", "S3:E12 “South End”", "Season 3, episode 12: South End"),
    ] {
        assert_eq!(PlayerWords::episode(detail), short);
        assert_eq!(PlayerWords::spelled(detail), spelled);
    }
}

#[test]
fn which_player() {
    let now = |player, range, sound, pick| PlayerWords::now(Some(player), range, sound, pick, false);
    let said = |words: &str| Some(words.to_owned());
    assert_eq!(PlayerWords::now(None, None, None, PlayerPick::Automatic, false), None);
    assert_eq!(now("Apple’s", Some("Dolby Vision 8"), Some("Dolby Atmos"), PlayerPick::Automatic), said("Playing in Apple’s player, for Dolby Vision and Dolby Atmos."));
    assert_eq!(now("Apple’s", Some("SDR"), Some("DTS:X"), PlayerPick::Automatic), said("Playing in Apple’s player, for DTS:X."));
    assert_eq!(now("Apple’s", Some("HDR10"), Some("AC3"), PlayerPick::Automatic), said("Playing in Apple’s player, for HDR."));
    assert_eq!(now("Apple’s", Some("SDR"), Some("AC3"), PlayerPick::Automatic), said("Playing in Apple’s player."));
    assert_eq!(now("mpv", Some("HDR10"), None, PlayerPick::Apple), said("Playing in mpv, because Apple’s player can’t play this one."));
    assert_eq!(now("mpv", None, None, PlayerPick::Mpv), said("Playing in mpv, because you chose it."));
    assert_eq!(PlayerWords::now(Some("mpv"), Some("SDR"), None, PlayerPick::Automatic, true),
        said("Playing in mpv, for a shader or a sound option that Apple’s player can’t do."));
}

#[test]
fn the_pictures_button() {
    Settings::alone();
    assert_eq!(PlayerWords::picture_usually(&PictureLook::default(), PicturePreset::Plain), "Original");
    assert_eq!(PlayerWords::picture_usually(&PictureLook::default(), PicturePreset::Anime), PicturePreset::Anime.name());
    assert_eq!(PlayerWords::picture_usually(&PictureLook { reduces_noise: true, ..PictureLook::default() }, PicturePreset::Plain), "Adjusted");
}

#[test]
fn failures() {
    assert_eq!(PlayerWords::failure_at("It broke.", 1104.0, true), "It broke. Your place at 18:24 is saved. Another source can continue from there.");
    assert_eq!(PlayerWords::failure_at("It broke.", 0.0, true), "It broke. Another source may work.");
    assert_eq!(PlayerWords::failure_at("It broke.", 1104.0, false), "It broke. Your place at 18:24 is saved.");
    assert_eq!(PlayerWords::failure_at("It broke.", 3.0, false), "It broke.");
}
