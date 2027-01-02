//! Changes, movement, and what comes and goes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pplay_ui::stage::Stage;
use pplay_ui::*;
use pplay_window::{Key, Pointer};

fn block(name: &str, w: f64, h: f64) -> El { color(Color::WHITE).frame(w, h).name(name) }

#[test]
fn only_what_read_a_value_is_built_again() {
    let (page, inner) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let count = Signal::new(1);
    let (state, a, b) = (count.state(), page.clone(), inner.clone());
    let mut stage = Stage::new(100.0, 100.0, move |_| {
        a.set(a.get() + 1);
        let b = b.clone();
        vstack(0.0, els![part(move |_| { b.set(b.get() + 1); block("n", state.get() as f64, 10.0) })])
    });
    assert_eq!((page.get(), inner.get()), (1, 1));
    count.set(30);
    stage.draw();
    assert_eq!((page.get(), inner.get()), (1, 2));
    assert_eq!(stage.at("n").w, 30.0);
}

#[test]
fn a_state_stays_while_its_view_does() {
    let other = Signal::new(false);
    let is_other = other.state();
    let mut stage = Stage::new(300.0, 300.0, move |_| vstack(0.0, els![
        is_other.get().then(|| block("new", 10.0, 10.0)),
        part(|cx| { let count = cx.state(|| 0); text(format!("{} times", count.get())).button(move || count.update(|count| *count += 1)).name("count") }),
    ]));
    stage.click("count");
    stage.click("count");
    assert!(stage.find("2 times").is_some());
    other.set(true);
    stage.draw();
    assert!(stage.find("new").is_some() && stage.find("2 times").is_some());
}

#[test]
fn another_id_begins_anew() {
    let id = Signal::new(1);
    let now = id.state();
    let mut stage = Stage::new(300.0, 300.0, move |_| zstack(els![part(|cx| { let count = cx.state(|| 0); text(format!("{} times", count.get())).button(move || count.update(|count| *count += 1)) }).id(now.get())]));
    stage.click("0 times");
    assert!(stage.find("1 times").is_some());
    id.set(2);
    stage.draw();
    assert!(stage.find("0 times").is_some());
}

#[test]
fn a_change_moves_there() {
    let is_right = Signal::new(false);
    let right = is_right.state();
    let mut stage = Stage::new(400.0, 100.0, move |_| block("a", 50.0, 50.0).fill_width(if right.get() { H::Trailing } else { H::Leading }));
    assert_eq!(stage.at("a").x, 0.0);
    with_animation(Animation::linear(1.0), || is_right.set(true));
    stage.draw();
    assert!(stage.at("a").x < 10.0);
    stage.pass(0.5);
    assert!((stage.at("a").x - 175.0).abs() < 12.0, "{:?}", stage.at("a"));
    stage.pass(0.6);
    assert_eq!(stage.at("a").x, 350.0);
    // Without an animation it is there at once.
    is_right.set(false);
    stage.draw();
    assert_eq!(stage.at("a").x, 0.0);
}

#[test]
fn only_what_belongs_to_the_value_moves() {
    let (one, two) = (Signal::new(false), Signal::new(false));
    let (a, b) = (one.state(), two.state());
    let mut stage = Stage::new(400.0, 100.0, move |_| block("a", 50.0, 50.0).offset(if a.get() { 100.0 } else { 0.0 }, 0.0).animation(Animation::linear(1.0), a.get()).offset(if b.get() { 100.0 } else { 0.0 }, 0.0));
    let start = stage.at("a").x;
    one.set(true);
    stage.draw();
    stage.pass(0.5);
    assert!((stage.at("a").x - start - 50.0).abs() < 5.0);
    two.set(true);
    stage.draw();
    assert!((stage.at("a").x - start - 150.0).abs() < 8.0, "the outer one jumps, the inner goes on: {}", stage.at("a").x - start);
    stage.pass(0.7);
    assert!((stage.at("a").x - start - 200.0).abs() < 0.01);
}

#[test]
fn what_goes_is_seen_until_it_is_gone() {
    let gone = Rc::new(Cell::new(0));
    let is_there = Signal::new(true);
    let (there, note) = (is_there.state(), gone.clone());
    let mut stage = Stage::new(400.0, 400.0, move |_| { let note = note.clone(); vstack(0.0, els![there.get().then(move || block("a", 50.0, 50.0).on_disappear(move || note.set(note.get() + 1))), block("b", 50.0, 50.0)]) });
    let before = stage.scene.items.len();
    with_animation(Animation::linear(0.5), || is_there.set(false));
    stage.pass(0.25);
    assert_eq!((stage.scene.items.len(), gone.get()), (before, 0));
    assert!(stage.scene.items.iter().any(|item| (item.opacity - 0.5).abs() < 0.1), "it is half gone");
    assert!(stage.find("a").is_none(), "it can't be pressed any more");
    stage.pass(0.4);
    assert_eq!((stage.scene.items.len(), gone.get()), (before - 1, 1));
    // It comes back before it is gone.
    with_animation(Animation::linear(0.5), || is_there.set(true));
    stage.pass(0.25);
    with_animation(Animation::linear(0.5), || is_there.set(false));
    stage.pass(0.1);
    with_animation(Animation::linear(0.5), || is_there.set(true));
    stage.pass(1.0);
    assert_eq!((stage.scene.items.len(), gone.get()), (before, 1));
    assert!(stage.scene.items.iter().all(|item| item.opacity == 1.0));
}

#[test]
fn it_tells_when_it_comes_changes_and_goes() {
    let notes = Rc::new(RefCell::new(Vec::<String>::new()));
    let (count, is_there) = (Signal::new(1), Signal::new(true));
    let (number, there, log) = (count.state(), is_there.state(), notes.clone());
    let mut stage = Stage::new(100.0, 100.0, move |_| {
        let (one, two, three) = (log.clone(), log.clone(), log.clone());
        zstack(els![there.get().then(|| block("a", 10.0, 10.0).on_appear(move || one.borrow_mut().push("came".into())).on_change(number.get(), move |old, new| two.borrow_mut().push(format!("{old} to {new}"))).on_disappear(move || three.borrow_mut().push("went".into())))])
    });
    count.set(2);
    stage.draw();
    is_there.set(false);
    stage.draw();
    assert_eq!(*notes.borrow(), ["came", "1 to 2", "went"]);
}

#[test]
fn a_task_ends_with_its_view() {
    let (ticks, is_there) = (Rc::new(Cell::new(0)), Signal::new(true));
    let (there, count) = (is_there.state(), ticks.clone());
    let mut stage = Stage::new(100.0, 100.0, move |_| zstack(els![there.get().then(|| { let count = count.clone(); block("a", 10.0, 10.0).task(move || { let count = count.clone(); async move { loop { pplay_base::exec::seconds(0.1).await; count.set(count.get() + 1) } } }) })]));
    stage.pass(0.55);
    let seen = ticks.get();
    assert!((4..=6).contains(&seen), "{seen}");
    is_there.set(false);
    stage.pass(0.5);
    assert_eq!(ticks.get(), seen);
}

#[test]
fn a_name_flies_from_one_to_the_other() {
    let is_second = Signal::new(false);
    let second = is_second.state();
    let mut stage = Stage::new(400.0, 100.0, move |_| hstack(0.0, els![
        color(Color::CLEAR).overlay_at(Align::CENTER, if second.get() { empty() } else { color(Color::WHITE).frame(20.0, 20.0).name("dot").matched("dot") }),
        color(Color::CLEAR).overlay_at(Align::CENTER, if second.get() { color(Color::WHITE).frame(20.0, 20.0).name("dot").matched("dot") } else { empty() }),
    ]));
    assert_eq!(stage.at("dot").x, 90.0);
    with_animation(Animation::linear(1.0), || is_second.set(true));
    stage.pass(0.5);
    assert!((stage.at("dot").x - 190.0).abs() < 10.0, "{:?}", stage.at("dot"));
    stage.pass(0.6);
    assert_eq!(stage.at("dot").x, 290.0);
}

static TINT: EnvKey<u32> = EnvKey::new(|| 1);

#[test]
fn what_is_handed_down_reaches_those_who_ask() {
    struct Shows;
    impl View for Shows { fn body(&self, cx: &mut Cx) -> El { text(format!("tint {}", cx.env(&TINT))) } fn same(&self, _: &Self) -> bool { true } }
    let tint = Signal::new(5);
    let now = tint.state();
    let mut stage = Stage::new(200.0, 200.0, move |_| vstack(0.0, els![zstack(els![Shows]).env(&TINT, now.get()), zstack(els![Shows])]));
    assert!(stage.find("tint 5").is_some() && stage.find("tint 1").is_some());
    tint.set(7);
    stage.draw();
    assert!(stage.find("tint 7").is_some() && stage.find("tint 5").is_none() && stage.find("tint 1").is_some());
}

#[test]
fn the_wheel_moves_the_page_that_can() {
    let mut stage = Stage::new(300.0, 300.0, |_| scroll(Axis::Down, vstack(0.0, els![
        scroll(Axis::Across, hstack(0.0, for_each(0..20, |one| *one, |one| block(&format!("card {one}"), 100.0, 100.0)))).no_bar(),
        block("rest", 300.0, 900.0),
    ])).no_bar().el());
    stage.wheel(point(50.0, 50.0), 0.0, -40.0);
    stage.rest(2.0);
    assert_eq!(stage.at("rest").y, 60.0);
    stage.wheel(point(50.0, 20.0), -200.0, 0.0);
    stage.rest(2.0);
    assert_eq!((stage.at("card 2").x, stage.at("rest").y), (0.0, 60.0));
}

#[test]
fn a_finger_moves_the_page_and_presses_nothing() {
    let pressed = Rc::new(Cell::new(0));
    let count = pressed.clone();
    let mut stage = Stage::new(300.0, 300.0, move |_| { let count = count.clone(); scroll(Axis::Down, vstack(0.0, els![block("button", 300.0, 200.0).button(move || count.set(count.get() + 1)), block("rest", 300.0, 2000.0)])).no_bar().el() });
    let finger = Pointer::Touch(1);
    stage.drag(point(150.0, 180.0), point(150.0, 60.0), 0.2, finger);
    assert_eq!(pressed.get(), 0);
    stage.rest(4.0);
    assert!(stage.at("button").y < -140.0, "it rolls on: {:?}", stage.at("button"));
    stage.click("rest");
    assert_eq!(pressed.get(), 0);
}

#[test]
fn a_drag_and_a_hold() {
    let notes = Rc::new(RefCell::new(Vec::<String>::new()));
    let (one, two, three) = (notes.clone(), notes.clone(), notes.clone());
    let mut stage = Stage::new(300.0, 300.0, move |_| {
        let (one, two, three) = (one.clone(), two.clone(), three.clone());
        block("a", 200.0, 200.0).on_hold(0.5, 10.0, move || two.borrow_mut().push("held".into())).on_tap(move || three.borrow_mut().push("tapped".into()))
            .on_drag(DragSpec::default(), move |drag| if drag.phase != Phase::Moved { one.borrow_mut().push(format!("{:?} {:.0}", drag.phase, drag.dx)) })
    });
    let at = point(100.0, 100.0);
    stage.click_at(at);
    stage.drag(at, point(160.0, 100.0), 0.2, Pointer::Mouse);
    stage.press(at, Pointer::Mouse);
    stage.pass(0.6);
    stage.release(at, Pointer::Mouse);
    assert_eq!(*notes.borrow(), ["tapped", "Began 10", "Ended 60", "held"]);
}

#[test]
fn letters_are_typed_and_sent() {
    let sent = Rc::new(RefCell::new(String::new()));
    let words = Signal::new(String::new());
    let (text, to) = (words.state(), sent.clone());
    let mut stage = Stage::new(300.0, 100.0, move |_| { let to = to.clone(); text_field(text.bind(), "Search").on_submit(move || *to.borrow_mut() = text.peek()).el().name("field") });
    stage.click("field");
    stage.type_in("blade rumner");
    for _ in 0..3 { stage.key(Key::Left); }
    stage.key(Key::Backspace);
    stage.type_in("n");
    assert_eq!(words.get(), "blade runner");
    stage.key_with(Key::Char('a'), pplay_window::Mods { ctrl: true, ..Default::default() });
    stage.type_in("dune");
    stage.key(Key::Enter);
    assert_eq!(*sent.borrow(), "dune");
}

#[test]
fn a_menu_opens_chooses_and_closes() {
    let chosen = Signal::new(0);
    let now = chosen.state();
    let mut stage = Stage::new(400.0, 400.0, move |_| vstack(0.0, els![
        menu(move || choices(&[1, 2, 3], &now.peek(), |one| format!("Number {one}"), move |one| now.set(one)), |_, _| block("open", 100.0, 30.0)),
        block("below", 400.0, 100.0).button(move || now.set(99)),
    ]));
    stage.click("open");
    stage.pass(0.3);
    let row = stage.at("Number 2");
    assert!(row.y > stage.at("open").max_y(), "{row:?}");
    stage.click("Number 2");
    stage.pass(0.5);
    assert_eq!(chosen.get(), 2);
    assert!(stage.find("Number 2").is_none());
    // With the keys, and a click outside only closes it.
    stage.click("open");
    stage.pass(0.3);
    stage.key(Key::Down);
    stage.key(Key::Enter);
    stage.pass(0.5);
    assert_eq!(chosen.get(), 1);
    stage.click("open");
    stage.pass(0.3);
    stage.click_at(point(390.0, 395.0));
    stage.pass(0.5);
    assert!(stage.find("Number 2").is_none());
    assert_eq!(chosen.get(), 1);
}

#[test]
fn a_dialog_asks_and_a_sheet_lies_over_the_page() {
    let (asks, shows, deleted) = (Signal::new(false), Signal::new(false), Signal::new(false));
    let (a, b, c) = (asks.state(), shows.state(), deleted.state());
    let mut stage = Stage::new(600.0, 500.0, move |_| vstack(10.0, els![
        block("ask", 100.0, 30.0).button(move || a.set(true)).dialog(a.bind(), move || Dialog::new("Delete it?").message("It is gone then.").button("Delete", ButtonRole::Destructive, move || c.set(true))),
        block("show", 100.0, 30.0).button(move || b.set(true)).sheet(b.bind(), size(300.0, 200.0), || text("On the sheet")),
    ]));
    stage.click("ask");
    stage.pass(0.5);
    assert!(stage.find("It is gone then.").is_some());
    stage.click("show");
    assert!(!shows.get(), "the page behind it can't be reached");
    assert!(stage.find("Cancel").is_some(), "what loses something can be left alone");
    stage.click_at(point(20.0, 20.0));
    stage.pass(0.5);
    assert!(stage.find("It is gone then.").is_none() && !deleted.get());
    stage.click("ask");
    stage.pass(0.5);
    stage.click("Delete");
    stage.pass(0.5);
    assert!(deleted.get() && !asks.get() && stage.find("Delete").is_none());
    stage.click("show");
    stage.pass(0.6);
    let at = stage.at("On the sheet");
    assert!((at.mid_x() - 300.0).abs() < 1.0, "{at:?}");
    stage.key(Key::Escape);
    stage.pass(0.5);
    assert!(!shows.get());
}

#[test]
fn the_keys_go_from_button_to_button() {
    let pressed = Rc::new(RefCell::new(Vec::<u32>::new()));
    let log = pressed.clone();
    let mut stage = Stage::new(300.0, 300.0, move |_| { let log = log.clone(); vstack(0.0, for_each(1..=3, |one| *one, move |one| { let log = log.clone(); block(&format!("{one}"), 50.0, 50.0).button(move || log.borrow_mut().push(one)) })) });
    stage.key(Key::Tab);
    stage.key(Key::Tab);
    stage.key(Key::Enter);
    stage.key_with(Key::Tab, pplay_window::Mods { shift: true, ..Default::default() });
    stage.key(Key::Space);
    assert_eq!(*pressed.borrow(), [2, 1]);
}

#[test]
fn a_page_goes_to_an_element_that_isnt_there_yet() {
    let scroller = Scroller::default();
    let mine = scroller.clone();
    let mut stage = Stage::new(300.0, 200.0, move |_| scroll(Axis::Down, lazy_vstack(0.0, for_each(0..1000, |one| *one, |one| block(&format!("row {one}"), 300.0, 40.0))).guess(40.0)).scroller(&mine).no_bar().el());
    scroller.to_element(600, Unit::TOP, None);
    stage.draw();
    stage.draw();
    assert_eq!(stage.at("row 600").y, 0.0);
    scroller.to_start(Animation::ease_out(0.2));
    stage.pass(0.4);
    assert_eq!(stage.at("row 0").y, 0.0);
}

// MARK: For those who hear the screen

mod heard {
    use pplay_ui::reader;
    use pplay_ui::*;
    use pplay_window::accesskit::{Action, ActionRequest, NodeId, Role as Part, TreeId, TreeUpdate};

    fn all(update: &TreeUpdate) -> Vec<(Part, String)> {
        fn look(update: &TreeUpdate, id: NodeId, to: &mut Vec<(Part, String)>) {
            let node = &update.nodes.iter().find(|one| one.0 == id).unwrap().1;
            to.push((node.role(), node.label().or(node.value()).unwrap_or_default().to_owned()));
            for kid in node.children() { look(update, *kid, to) }
        }
        let mut told = vec![];
        look(update, update.tree.as_ref().unwrap().root, &mut told);
        told.retain(|one| !one.1.is_empty());
        told
    }

    #[test]
    fn a_page_is_told_in_words() {
        let pressed = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = pressed.clone();
        let stage = stage::Stage::new(400.0, 300.0, move |_| { let count = count.clone(); vstack(8.0, els![
            text("Films").says(Says { role: Some(Role::Heading), ..Says::default() }),
            hstack(4.0, els![text("Play"), text("12 min left")]).button(move || count.set(count.get() + 1)),
            text("x").button(|| {}).accessibility_label("Close"),
            text("Nobody hears this").accessibility_hidden(true),
            hstack(4.0, els![text("8.3"), text("IMDb")]).says(Says { is_whole: true, ..Says::default() }),
            text("Unseen").opacity(0.0),
        ]) });
        let update = reader::tell(&stage.tree);
        let expected = [(Part::Window, "PPlay"), (Part::Heading, "Films"), (Part::Button, "Play, 12 min left"), (Part::Button, "Close"), (Part::Label, "8.3, IMDb")];
        assert_eq!(all(&update), expected.map(|(part, words)| (part, words.to_owned())));
        let play = update.nodes.iter().find(|one| one.1.label() == Some("Play, 12 min left")).unwrap().0;
        assert!(reader::act(&stage.tree, &ActionRequest { action: Action::Click, target_tree: TreeId::ROOT, target_node: play, data: None }));
        assert_eq!(pressed.get(), 1);
    }
}
