//! What the movements go by, apart from the views: the cases of `Tests/MotionTests.swift`.

use pplay_logic::look::{Measures, Theme, ThemeName};
use pplay_ui::stage::Stage;
use pplay_ui::{Insets, Shape, els, part, point, rect, size, vstack};

use super::card_place::{CARD_PLACE, CardPlace, TellsPlace};
use super::{FlightArc, LinesSeen, Openings, SheetCorners};
use crate::look::{Press, title_cut};

#[test]
fn a_card_goes_deeper_than_a_button() {
    assert!(Press::depth(true) < Press::depth(false));
    assert!(Press::depth(false) < 1.0 && Press::depth(true) >= 0.9);
    assert!(Press::motion(true) != Press::motion(false));
}

// MARK: The way of a poster into the library

const POSTER: pplay_ui::Rect = rect(40.0, 300.0, 116.0, 174.0);

#[test]
fn goes_from_the_poster_to_the_icon() {
    let arc = FlightArc::new(POSTER, rect(330.0, 790.0, 54.0, 28.0));
    assert_eq!(arc.middle(0.0), point(98.0, 387.0));
    assert!((arc.middle(1.0).x - 357.0).abs() < 0.001 && (arc.middle(1.0).y - 804.0).abs() < 0.001);
    assert!(arc.scale(0.0) == 1.0 && arc.scale(1.0) * 174.0 < 30.0);
    assert!(arc.opacity(0.5) == 1.0 && arc.opacity(1.0) < 0.5);
}

/// It bends, but it never leaves the window on its way.
#[test]
fn bends_and_stays_in_the_window() {
    for end in [rect(330.0, 790.0, 54.0, 28.0), rect(300.0, 30.0, 70.0, 40.0)] {
        let arc = FlightArc::new(POSTER, end);
        for step in 0..=20 {
            let at = arc.middle(step as f64 * 0.05);
            assert!((0.0..390.0).contains(&at.x) && (0.0..844.0).contains(&at.y), "{at:?}");
        }
        assert!(arc.middle(0.5).y < (arc.from.y + arc.to.y) / 2.0 - 20.0);
    }
}

#[test]
fn starts_in_the_middle_of_what_is_seen() {
    let (window, poster) = (rect(0.0, 0.0, 390.0, 844.0), size(116.0, 174.0));
    assert_eq!(FlightArc::start(POSTER, poster, window), POSTER);
    // A large card, of which half is above the window.
    let large = FlightArc::start(rect(20.0, -300.0, 350.0, 600.0), poster, window);
    assert!(large.w == 116.0 && large.h == 174.0 && large.mid_x() == 195.0 && large.mid_y() == 150.0);
    // A low one.
    assert_eq!(FlightArc::start(rect(0.0, 0.0, 212.0, 87.0), poster, window).w, 58.0);
}

// MARK: Lines

#[test]
fn starts_where_it_was_last_seen() {
    let (lines, line) = (LinesSeen::new(), "home/tt1/tt1".into());
    assert_eq!(lines.start("home/tt1/tt1", 0.4), 0.4);
    lines.saw(&line, 0.4);
    assert_eq!(lines.start("home/tt1/tt1", 0.7), 0.4);
    // The title's page has its own, and so has another episode.
    assert_eq!(lines.start("page/tt1/tt1", 0.7), 0.7);
    lines.saw(&line, 0.7);
    assert_eq!(lines.start("home/tt1/tt1", 0.2), 0.7);
}

// MARK: Pages that grow

/// Laying the page out holds everything up, so nothing may still be on its way then.
#[test]
fn the_sheet_is_there_before_the_page() { const { assert!(Openings::GROWTH < Openings::COVERED) } }

#[test]
fn the_sheet_is_round_on_its_way() {
    let corners = SheetCorners { small: 8.0, middle: 28.0, end: 0.0 };
    assert!(corners.radius(0.0) == 8.0 && corners.radius(1.0) == 0.0);
    assert!(corners.radius(0.125) == 18.0 && corners.radius(0.25) == 28.0 && corners.radius(0.94) == 28.0);
    assert!((corners.radius(0.97) - 14.0).abs() < 0.001);
    // A spring goes a little too far.
    assert!(corners.radius(-0.02) == 8.0 && corners.radius(1.02) == 0.0);
}

/// The store is asked for it at the tap, so it has to be what the page asks for later.
#[test]
fn the_artwork_is_cut_as_the_page_cuts_it() {
    let pad = Measures::new(size(1376.0, 1032.0), Insets::default());
    let theme = |name| Theme::new(name, None, None);
    let (wide, card) = (title_cut(&pad, &theme(ThemeName::Cinema), 2.0), title_cut(&pad, &theme(ThemeName::Daylight), 2.0));
    assert!(wide.size == size(pad.column(), pad.title_spread().unwrap_or(0.0)) && wide.melts);
    assert!(card.size == size(pad.column(), pad.title_hero()) && card.corner > 0.0 && !card.melts);
}

// MARK: Where a card is

/// A copy of a picture that has no size yet doesn't hide the one that has. Of two that have one, the newest counts.
#[test]
fn the_newest_place_counts() {
    let place = CardPlace::default();
    assert_eq!(place.area(), None);
    let (shown, picture) = (pplay_base::Signal::new(0), |w: f64, h: f64| Shape::RECT.el().frame(w, h).tells_place());
    let mut stage = Stage::new(400.0, 400.0, {
        let (place, shown) = (place.clone(), shown.clone());
        move |_| {
            let (place, shown) = (place.clone(), shown.clone());
            part(move |_| {
                let shown = shown.get();
                vstack(0.0, els![picture(56.0, 22.0).id("bar"), (shown == 1).then(|| picture(0.0, 0.0).id("empty")), (shown == 2).then(|| picture(24.0, 24.0).id("new"))])
                    .env(&CARD_PLACE, Some(place.clone()))
            })
        }
    });
    stage.pass(0.1);
    assert_eq!(place.area().map(|area| area.w), Some(56.0));
    shown.set(1);
    stage.pass(0.1);
    assert_eq!(place.area().map(|area| area.w), Some(56.0));
    shown.set(2);
    stage.pass(0.1);
    assert_eq!(place.area().map(|area| area.w), Some(24.0));
    shown.set(0);
    stage.pass(1.0);
    assert_eq!(place.area().map(|area| area.w), Some(56.0));
}

// MARK: The preview of a card

/// Otherwise a pointer that rests near a card's edge stands beside it at once, and it goes again.
#[test]
fn a_preview_covers_the_whole_of_a_wide_card() {
    for window in [size(1400.0, 840.0), size(1920.0, 1050.0), size(2560.0, 1415.0)] {
        let measures = Measures::new(window, Insets::default());
        let still = measures.wide_card();
        let card = rect(window.w / 2.0, window.h / 2.0, still.w, still.h);
        let area = super::GlancePlace::area(card, rect(0.0, 0.0, window.w, window.h), measures.growth(), super::GlancePlace::FOOT * measures.letters());
        assert!(area.x <= card.x && area.y <= card.y && area.max_x() >= card.max_x() && area.max_y() >= card.max_y());
    }
}
