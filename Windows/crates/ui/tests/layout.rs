//! Sizes and places as SwiftUI gives them.

use pplay_ui::stage::Stage;
use pplay_ui::*;

fn near(one: Rect, two: Rect) -> bool { (one.x - two.x).abs() < 0.01 && (one.y - two.y).abs() < 0.01 && (one.w - two.w).abs() < 0.01 && (one.h - two.h).abs() < 0.01 }
#[track_caller]
fn is_at(stage: &Stage, name: &str, x: f64, y: f64, w: f64, h: f64) { let at = stage.at(name); assert!(near(at, rect(x, y, w, h)), "{name} is at {at:?}, not at {:?}", rect(x, y, w, h)) }

fn bar(name: &str) -> El { color(Color::WHITE).name(name) }
fn block(name: &str, w: f64, h: f64) -> El { color(Color::WHITE).frame(w, h).name(name) }

#[test]
fn a_page_stands_in_the_middle() {
    let stage = Stage::new(400.0, 300.0, |_| block("a", 100.0, 50.0));
    is_at(&stage, "a", 150.0, 125.0, 100.0, 50.0);
}

#[test]
fn a_stack_shares_what_is_left() {
    let stage = Stage::new(400.0, 100.0, |_| hstack(10.0, els![bar("a"), block("b", 50.0, 20.0), bar("c")]));
    is_at(&stage, "a", 0.0, 0.0, 165.0, 100.0);
    is_at(&stage, "b", 175.0, 40.0, 50.0, 20.0);
    is_at(&stage, "c", 235.0, 0.0, 165.0, 100.0);
}

#[test]
fn a_spacer_takes_what_nobody_wants() {
    let stage = Stage::new(400.0, 100.0, |_| hstack(10.0, els![block("a", 50.0, 20.0), spacer(8.0), block("b", 60.0, 30.0)]));
    is_at(&stage, "a", 0.0, 40.0, 50.0, 20.0);
    is_at(&stage, "b", 340.0, 35.0, 60.0, 30.0);
    // Two of them share it, and without room they keep their least.
    let stage = Stage::new(400.0, 100.0, |_| hstack(0.0, els![spacer(0.0), block("a", 50.0, 20.0), spacer(0.0), block("b", 50.0, 20.0)]));
    is_at(&stage, "a", 150.0, 40.0, 50.0, 20.0);
    let stage = Stage::new(100.0, 100.0, |_| hstack(0.0, els![block("a", 50.0, 20.0), spacer(8.0), block("b", 50.0, 20.0)]).name("all"));
    is_at(&stage, "all", -4.0, 40.0, 108.0, 20.0);
}

#[test]
fn a_higher_priority_is_asked_first() {
    let stage = Stage::new(300.0, 100.0, |_| hstack(0.0, els![bar("a").min_width(40.0), bar("b").max_width(200.0).layout_priority(1.0)]));
    is_at(&stage, "b", 100.0, 0.0, 200.0, 100.0);
    let stage = Stage::new(300.0, 100.0, |_| hstack(0.0, els![bar("a").min_width(40.0).name("frame"), bar("b").layout_priority(1.0)]));
    is_at(&stage, "frame", 0.0, 0.0, 40.0, 100.0);
    is_at(&stage, "b", 40.0, 0.0, 260.0, 100.0);
}

#[test]
fn the_least_flexible_is_asked_first() {
    // Each would get 100. The one that takes only 60 leaves 120 for each of the others.
    let stage = Stage::new(300.0, 50.0, |_| hstack(0.0, els![bar("a"), bar("b").max_width(60.0), bar("c")]));
    is_at(&stage, "a", 0.0, 0.0, 120.0, 50.0);
    is_at(&stage, "b", 120.0, 0.0, 60.0, 50.0);
    is_at(&stage, "c", 180.0, 0.0, 120.0, 50.0);
}

#[test]
fn nothing_takes_no_room() {
    let stage = Stage::new(400.0, 400.0, |_| vstack(20.0, els![block("a", 50.0, 50.0), None::<El>, empty().padding(30.0), part(|_| empty()), group(vec![]), block("b", 50.0, 50.0)]));
    is_at(&stage, "a", 175.0, 140.0, 50.0, 50.0);
    is_at(&stage, "b", 175.0, 210.0, 50.0, 50.0);
}

#[test]
fn groups_and_views_of_groups_are_looked_through() {
    let stage = Stage::new(400.0, 400.0, |_| vstack(10.0, els![block("a", 50.0, 50.0), group(els![block("b", 50.0, 50.0), part(|_| group(els![block("c", 50.0, 50.0), block("d", 50.0, 50.0)]))])]));
    for (number, name) in ["a", "b", "c", "d"].into_iter().enumerate() { is_at(&stage, name, 175.0, 85.0 + 60.0 * number as f64, 50.0, 50.0) }
}

#[test]
fn flexible_frames() {
    let stage = Stage::new(400.0, 200.0, |_| block("a", 50.0, 20.0).fill_width(H::Leading).name("row"));
    is_at(&stage, "row", 0.0, 90.0, 400.0, 20.0);
    is_at(&stage, "a", 0.0, 90.0, 50.0, 20.0);
    let stage = Stage::new(400.0, 200.0, |_| block("a", 50.0, 20.0).fill_all(Align::BOTTOM_TRAILING));
    is_at(&stage, "a", 350.0, 180.0, 50.0, 20.0);
    let stage = Stage::new(400.0, 200.0, |_| block("a", 50.0, 20.0).min_size(100.0, 60.0).name("box"));
    is_at(&stage, "box", 150.0, 70.0, 100.0, 60.0);
    let stage = Stage::new(400.0, 200.0, |_| bar("a").max_width(300.0));
    is_at(&stage, "a", 50.0, 0.0, 300.0, 200.0);
}

#[test]
fn shapes_of_a_ratio() {
    let stage = Stage::new(400.0, 200.0, |_| bar("a").aspect_ratio(1.0, true));
    is_at(&stage, "a", 100.0, 0.0, 200.0, 200.0);
    let stage = Stage::new(400.0, 200.0, |_| bar("a").aspect_ratio(1.0, false));
    is_at(&stage, "a", 0.0, -100.0, 400.0, 400.0);
    let stage = Stage::new(400.0, 600.0, |_| vstack(0.0, els![bar("a").aspect_ratio(2.0, true), bar("b")]));
    is_at(&stage, "a", 0.0, 0.0, 400.0, 200.0);
    is_at(&stage, "b", 0.0, 200.0, 400.0, 400.0);
}

#[test]
fn behind_and_before() {
    let stage = Stage::new(400.0, 200.0, |_| block("a", 100.0, 60.0).padding(10.0).background(bar("back")).overlay_at(Align::TOP_TRAILING, block("badge", 20.0, 20.0).offset(5.0, -5.0)));
    is_at(&stage, "back", 140.0, 60.0, 120.0, 80.0);
    is_at(&stage, "badge", 245.0, 55.0, 20.0, 20.0);
}

#[test]
fn the_first_that_fits() {
    let page = |w: f64| Stage::new(w, 100.0, |_| fits(Some(Axis::Across), els![block("wide", 300.0, 20.0), block("middle", 150.0, 20.0), block("small", 50.0, 20.0)]));
    assert_eq!(page(400.0).at("wide").w, 300.0);
    assert!(page(200.0).find("wide").is_none());
    assert_eq!(page(200.0).at("middle").w, 150.0);
    assert_eq!(page(20.0).at("small").w, 50.0);
}

#[test]
fn a_lower_edge_as_the_line() {
    // Swift's `.alignmentGuide(.top) { $0[.bottom] }`.
    let stage = Stage::new(400.0, 400.0, |_| zstack(els![block("a", 100.0, 100.0), block("b", 40.0, 40.0).guide(V::Top, |size| size.h)]).align(Align::TOP).name("all"));
    is_at(&stage, "all", 150.0, 130.0, 100.0, 140.0);
    is_at(&stage, "b", 180.0, 130.0, 40.0, 40.0);
    is_at(&stage, "a", 150.0, 170.0, 100.0, 100.0);
}

#[test]
fn what_it_takes_is_told_to_a_reader() {
    let stage = Stage::new(400.0, 300.0, |_| vstack(0.0, els![block("top", 400.0, 100.0), geometry(|geo, _| block("half", geo.size.w / 2.0, geo.size.h / 2.0))]));
    is_at(&stage, "half", 0.0, 100.0, 200.0, 100.0);
}

#[test]
fn a_grid_as_wide_as_there_is_room() {
    let stage = Stage::new(430.0, 400.0, |_| scroll(Axis::Down, lazy_vgrid(Columns::Adaptive { least: 100.0, most: 200.0 }, 10.0, 20.0, for_each(0..30, |one| *one, |one| bar("").height(50.0).name(format!("{one}"))))).no_bar().el());
    // Three columns of (430 - 20) / 3, because four would need 430 and have 100 each.
    let wide = (430.0 - 30.0) / 4.0;
    is_at(&stage, "0", 0.0, 0.0, wide, 50.0);
    is_at(&stage, "3", 3.0 * (wide + 10.0), 0.0, wide, 50.0);
    is_at(&stage, "5", wide + 10.0, 70.0, wide, 50.0);
}

#[test]
fn a_long_list_makes_only_what_is_near() {
    let mut stage = Stage::new(300.0, 400.0, |_| scroll(Axis::Down, lazy_vstack(10.0, for_each(0..5000, |one| *one, |one| bar("").height(40.0).name(format!("row {one}"))))).no_bar().el().name("page"));
    assert!(stage.find("row 0").is_some() && stage.find("row 7").is_some() && stage.find("row 100").is_none());
    assert!(stage.tree.borrow().count() < 400, "{}", stage.tree.borrow().count());
    for _ in 0..40 { stage.wheel(point(150.0, 200.0), 0.0, -500.0); }
    stage.rest(3.0);
    is_at(&stage, "row 400", 0.0, 0.0, 300.0, 40.0);
    assert!(stage.find("row 0").is_none());
    assert!(stage.tree.borrow().count() < 1200, "{}", stage.tree.borrow().count());
}

#[test]
fn rows_of_other_heights_than_thought_dont_jump() {
    let mut stage = Stage::new(300.0, 400.0, |_| {
        let page = scroll(Axis::Down, lazy_vstack(0.0, for_each(0..1000, |one| *one, |one| bar("").height(30.0 + (one % 7) as f64 * 20.0).name(format!("row {one}"))))).no_bar();
        page.el()
    });
    for _ in 0..30 { stage.wheel(point(150.0, 200.0), 0.0, -300.0); stage.pass(0.05) }
    stage.rest(3.0);
    // Going back up, what can be seen moves by as much as the wheel turned, whatever the rows above turn out to take.
    let first = (0..1000).find(|one| stage.find(&format!("row {one}")).is_some_and(|at| at.y >= 0.0)).unwrap();
    let before = stage.at(&format!("row {first}")).y;
    for turn in 1..=5 {
        stage.wheel(point(150.0, 200.0), 0.0, 60.0);
        stage.rest(3.0);
        let now = stage.at(&format!("row {first}")).y;
        assert!((now - before - 60.0 * turn as f64).abs() < 0.5, "{now} {before} {turn}");
    }
}

#[test]
fn text_wraps_and_counts_its_lines() {
    let words = "A lighthouse keeper finds a door in the sea and decides to knock before the tide turns.";
    let stage = Stage::new(200.0, 600.0, move |_| vstack(0.0, els![text(words).name("whole"), text(words).line_limit(2).name("cut"), text(words).line_limit(1).name("one"), text("Short").name("short")]));
    let (whole, cut, one) = (stage.at("whole"), stage.at("cut"), stage.at("one"));
    assert!(whole.w <= 200.0 && whole.h > cut.h && cut.h > one.h && (cut.h - 2.0 * one.h).abs() < 2.0, "{whole:?} {cut:?} {one:?}");
    assert!(stage.at("short").w < 80.0);
}

#[test]
fn letters_of_two_sizes_stand_on_one_line() {
    let stage = Stage::new(400.0, 200.0, |_| hstack(4.0, els![text("Big").font(Font::system(40.0, 700)).name("big"), text("small").font(Font::system(12.0, 400)).name("small")]).align(V::FirstBaseline));
    let (big, small) = (stage.at("big"), stage.at("small"));
    assert!(small.y > big.y + 15.0 && small.max_y() < big.max_y(), "{big:?} {small:?}");
}
