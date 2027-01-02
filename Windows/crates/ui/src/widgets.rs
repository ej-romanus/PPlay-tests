//! What one presses, types into and chooses from.

use std::rc::Rc;

use pplay_base::Bind;
use pplay_base::exec::seconds;
use pplay_draw::{Axis, Color, H, INF, Insets, Point, Rect, Size, Unit, V, point, rect, size};
use pplay_window::Key;

use crate::anim::Animation;
use crate::cx::{Cx, part};
use crate::el::{Act, El, Flexible, Kind, PressSpec, Shape, Transition, color, empty, flexible, group, hstack, leaf, spacer, text, vstack};
use crate::env::EnvKey;
use crate::input::{Field, KeyPress, Shortcut};
use crate::layout::{Arranged, Kids, Layout, Prop};
use crate::scroll::{Scroller, scroll};
use crate::tree::with_animation;
use crate::{els, geo::Placed};

// MARK: Buttons

/// A button that looks as its closure says, which gets whether it is pressed now. Swift's `Button` with a `ButtonStyle`.
///
/// ```ignore
/// press(move || open(), |_, is_pressed| text("Open").scale(if is_pressed { 0.97 } else { 1.0 }).animation(PRESS, is_pressed))
/// ```
#[track_caller]
pub fn press(act: impl Fn() + 'static, look: impl Fn(&mut Cx, bool) -> El + 'static) -> El {
    let act: Act = Rc::new(act);
    part(move |cx| {
        let is_pressed = cx.state(|| false);
        let act = act.clone();
        look(cx, is_pressed.get()).wrap(Kind::Press(Rc::new(move |is| if is_pressed.is_alive() { is_pressed.set(is) }), Rc::new(move || act()), PressSpec { repeats: false, is_focusable: true }))
    })
}

impl El {
    /// A button without a look of its own: Swift's `.buttonStyle(.plain)`.
    #[track_caller] pub fn button(self, act: impl Fn() + 'static) -> El { self.wrap(Kind::Press(Rc::new(|_| {}), Rc::new(act), PressSpec { repeats: false, is_focusable: true })) }
    /// - `pressing`: when it goes down, and when it comes up or the pointer leaves it.
    #[track_caller] pub fn button_pressing(self, pressing: impl Fn(bool) + 'static, act: impl Fn() + 'static) -> El { self.wrap(Kind::Press(Rc::new(pressing), Rc::new(act), PressSpec { repeats: false, is_focusable: true })) }
    /// It counts again and again while it is held, Swift's `.buttonRepeatBehavior(.enabled)`.
    #[track_caller] pub fn button_pressing_again(self, pressing: impl Fn(bool) + 'static, act: impl Fn() + 'static) -> El { self.wrap(Kind::Press(Rc::new(pressing), Rc::new(act), PressSpec { repeats: true, is_focusable: true })) }
    #[track_caller] pub fn button_repeating(self, act: impl Fn() + 'static) -> El { self.wrap(Kind::Press(Rc::new(|_| {}), Rc::new(act), PressSpec { repeats: true, is_focusable: true })) }
}

// MARK: Text fields

/// Swift's `TextField`. It takes its letters and colour from around it.
///
/// `text_field(words.bind(), tr!("Search")).tint(theme.accent).on_submit(|| …)`
#[track_caller]
pub fn text_field(text: Bind<String>, prompt: impl Into<Rc<str>>) -> TextField {
    TextField(Field { text, prompt: prompt.into(), prompt_color: None, tint: Color::WHITE, is_secret: false, lines: 1, on_submit: None, allows: None, chosen: 0 }, std::panic::Location::caller())
}

pub struct TextField(Field, &'static std::panic::Location<'static>);

impl TextField {
    /// Shown as dots, Swift's `SecureField`.
    pub fn secret(mut self) -> Self { self.0.is_secret = true; self }
    /// Of the caret and of what is selected.
    pub fn tint(mut self, tint: Color) -> Self { self.0.tint = tint; self }
    pub fn prompt_color(mut self, color: Color) -> Self { self.0.prompt_color = Some(color); self }
    pub fn on_submit(mut self, act: impl Fn() + 'static) -> Self { self.0.on_submit = Some(Rc::new(act)); self }
    /// With another number all that stands in it is chosen, so that other words take its place.
    pub fn chosen(mut self, number: u64) -> Self { self.0.chosen = number; self }
    /// Only these letters can be typed or pasted.
    pub fn allows(mut self, allows: impl Fn(char) -> bool + 'static) -> Self { self.0.allows = Some(Rc::new(allows)); self }
    #[track_caller] pub fn el(self) -> El { let _ = self.1; leaf(Kind::Field(Rc::new(self.0))) }
}
impl From<TextField> for El { #[track_caller] fn from(field: TextField) -> El { field.el() } }
impl crate::el::IntoEls for TextField { #[track_caller] fn push_into(self, all: &mut Vec<El>, slot: usize) { self.el().push_into(all, slot) } }

// MARK: Over the window

/// How what lies over the window looks. The app sets it with the theme.
#[derive(Clone, PartialEq)]
pub struct OverLook {
    pub back: Color, pub edge: Color, pub fg: Color, pub muted: Color, pub accent: Color, pub danger: Color,
    /// Behind the row under the pointer, and the letters on it.
    pub lit: Color, pub lit_fg: Color,
    pub shade: Color,
    pub corner: f64,
    pub font: pplay_draw::text::Font, pub title_font: pplay_draw::text::Font,
}

pub static OVER: EnvKey<OverLook> = EnvKey::new(|| OverLook {
    back: Color::rgb(0.14, 0.14, 0.15), edge: Color::WHITE.opacity(0.12), fg: Color::WHITE, muted: Color::WHITE.opacity(0.6), accent: Color::rgb(0.4, 0.6, 1.0), danger: Color::rgb(1.0, 0.35, 0.35),
    lit: Color::WHITE.opacity(0.12), lit_fg: Color::WHITE, shade: Color::BLACK.opacity(0.45), corner: 12.0, font: pplay_draw::text::Font::system(13.0, 400), title_font: pplay_draw::text::Font::system(15.0, 600),
});

const OPEN: Animation = Animation::spring(0.28, 0.1);
const CLOSE: Animation = Animation::ease_out(0.14);

/// Everything behind it is darker, and a click there or Escape closes it.
fn shade(shade: Color, close: impl Fn() + Clone + 'static) -> El {
    let (one, two) = (close.clone(), close);
    color(shade).content_shape(Shape::RECT).on_tap(one).on_shortcut(Shortcut::new(Key::Escape), two).transition(Transition::Opacity)
}

impl El {
    /// Something over the page that has to be finished or closed first, Swift's `.sheet(isPresented:)` with `.sheetSize(width:height:)`.
    /// - `size`: as large as this, where the window has the room. Without a height it is as high as what is in it.
    #[track_caller]
    pub fn sheet(self, is: Bind<bool>, size: Size, make: impl Fn() -> El + 'static) -> El {
        let (me, make) = (std::cell::RefCell::new(Some(self)), Rc::new(make));
        let main = me.take().unwrap();
        part(move |cx| {
            let (look, is, make) = (cx.env(&OVER), is.clone(), make.clone());
            let close = { let is = is.clone(); move || with_animation(CLOSE, || is.set(false)) };
            let shown = is.get().then(|| crate::el::zstack(els![
                shade(look.shade, close),
                make().frame_opt(Some(size.w), (size.h > 0.0).then_some(size.h), pplay_draw::Align::TOP).back(look.back, Shape::rounded(look.corner + 4.0)).clip_shape(Shape::rounded(look.corner + 4.0))
                    .overlay(Shape::rounded(look.corner + 4.0).border(look.edge, 1.0).allows_hit_testing(false)).shadow(Color::BLACK.opacity(0.5), 30.0, 0.0, 12.0)
                    .content_shape(Shape::rounded(look.corner + 4.0)).padding(20.0).transition(Transition::Opacity.and(Transition::scale(0.96)).timed(OPEN)),
            ]).fg(look.fg).barrier());
            main.clone().over_window(shown)
        })
    }

    /// Swift's `.alert` and `.confirmationDialog`: a question with its answers. An answer closes it. Without one that cancels there is "OK".
    #[track_caller]
    pub fn dialog(self, is: Bind<bool>, make: impl Fn() -> Dialog + 'static) -> El {
        let (main, make) = (self, Rc::new(make));
        part(move |cx| {
            let (look, is, make) = (cx.env(&OVER), is.clone(), make.clone());
            let close = { let is = is.clone(); move || with_animation(CLOSE, || is.set(false)) };
            let shown = is.get().then(|| make().el(&look, close));
            main.clone().over_window(shown)
        })
    }

    /// What is chosen from with the right button, or with a finger that is held. Swift's `.contextMenu`.
    #[track_caller]
    pub fn context_menu(self, make: impl Fn() -> Vec<MenuItem> + 'static) -> El {
        let (main, make) = (self, Rc::new(make));
        part(move |cx| {
            let (at, place) = (cx.state(|| None::<Point>), cx.place());
            let (look, make) = (cx.env(&OVER), make.clone());
            let here = place.clone();
            let open = move |local: Point| if let Some(area) = here.global() { at.set(Some(point(area.x + local.x, area.y + local.y))) };
            let shown = at.get().map(|at_now| menu_over(&look, rect(at_now.x, at_now.y, 1.0, 1.0), None, make(), Rc::new(move || with_animation(CLOSE, || at.set(None)))));
            main.clone().placed(&place).on_secondary(open).over_window(shown)
        })
    }

    /// Something small beside this that a click outside closes, Swift's `.popover`.
    #[track_caller]
    pub fn popover(self, is: Bind<bool>, make: impl Fn() -> El + 'static) -> El {
        let (main, make) = (self, Rc::new(make));
        part(move |cx| {
            let (look, is, make, place) = (cx.env(&OVER), is.clone(), make.clone(), cx.place());
            let close = { let is = is.clone(); move || with_animation(CLOSE, || is.set(false)) };
            let shown = is.get().then(|| {
                let area = place.global().unwrap_or(Rect::ZERO);
                let card = make().back(look.back, Shape::rounded(look.corner)).clip_shape(Shape::rounded(look.corner)).overlay(Shape::rounded(look.corner).border(look.edge, 1.0).allows_hit_testing(false))
                    .shadow(Color::BLACK.opacity(0.45), 20.0, 0.0, 8.0).content_shape(Shape::rounded(look.corner));
                crate::el::zstack(els![
                    shade(Color::BLACK.opacity(0.001), close),
                    crate::el::custom(Beside { area, gap: 8.0, is_centered: true, most: f64::INFINITY }, els![card.transition(Transition::Opacity.and(Transition::scale(0.96)).timed(OPEN))]),
                ]).fg(look.fg).barrier()
            });
            main.clone().placed(&place).over_window(shown)
        })
    }

    /// A few words beside the pointer after it stays on this for a moment. Swift's `.help`.
    #[track_caller]
    pub fn help(self, words: impl Into<Rc<str>>) -> El {
        let (main, words) = (self, words.into());
        part(move |cx| {
            let (look, is_shown, place, wait) = (cx.env(&OVER), cx.state(|| false), cx.place(), cx.task_slot());
            let shown = is_shown.get().then(|| {
                let area = place.global().unwrap_or(Rect::ZERO);
                let card = text(words.clone()).font(pplay_draw::text::Font { size: look.font.size - 1.0, ..look.font.clone() }).line_limit(3).pad_x(9.0).pad_y(5.0)
                    .back(look.back, Shape::rounded(7.0)).overlay(Shape::rounded(7.0).border(look.edge, 1.0)).shadow(Color::BLACK.opacity(0.3), 8.0, 0.0, 3.0);
                crate::el::custom(Beside { area, gap: 6.0, is_centered: true, most: 338.0 }, els![card]).fg(look.fg).allows_hit_testing(false).transition(Transition::Opacity.timed(Animation::ease_out(0.12)))
            });
            main.clone().placed(&place).on_hover(move |is| if is { wait.start(async move { seconds(0.7).await; is_shown.set(true) }) } else { wait.cancel(); is_shown.set(false) }).over_window(shown)
        })
    }
}

/// Beside something in the window: below it, or above it where there is no room below.
struct Beside { area: Rect, gap: f64, /// In the middle of it, or else at its left edge.
    is_centered: bool, /// It is no wider than this, and no wider than its words.
    most: f64 }

impl Layout for Beside {
    fn lay_out(&self, offered: Prop, kids: &mut Kids) -> Arranged {
        let window = size(offered.w.unwrap_or(0.0), offered.h.unwrap_or(0.0));
        let edge = 8.0;
        let widest = (window.w - 2.0 * edge).min(self.most);
        let (below, above) = (window.h - self.area.max_y() - self.gap - edge, self.area.y - self.gap - edge);
        let places = (0..kids.len()).map(|number| {
            let like = kids.measure(number, Prop::new(Some(widest), None));
            let goes_down = like.h <= below || below >= above;
            let room = if goes_down { below } else { above }.max(60.0);
            let prop = Prop::new(Some(widest), (like.h > room).then_some(room));
            let takes = kids.measure(number, prop);
            let x = if self.is_centered { self.area.mid_x() - takes.w / 2.0 } else { self.area.x };
            (point(x.clamp(edge, (window.w - takes.w - edge).max(edge)), if goes_down { self.area.max_y() + self.gap } else { self.area.y - self.gap - takes.h }), prop)
        }).collect();
        Arranged { size: window, places }
    }
}

// MARK: Dialogs

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonRole { #[default] Usual, Cancel, /// Something is lost by it.
    Destructive }

/// A question over the page. `Dialog::new(tr!("Delete it?")).message(…).button(tr!("Delete"), ButtonRole::Destructive, || …)`
pub struct Dialog { title: Rc<str>, message: Option<Rc<str>>, buttons: Vec<(Rc<str>, ButtonRole, Act)>, field: Option<(Bind<String>, Rc<str>)> }

impl Dialog {
    pub fn new(title: impl Into<Rc<str>>) -> Dialog { Dialog { title: title.into(), message: None, buttons: vec![], field: None } }
    pub fn message(mut self, message: impl Into<Rc<str>>) -> Dialog { self.message = Some(message.into()).filter(|message: &Rc<str>| !message.is_empty()); self }
    pub fn button(mut self, title: impl Into<Rc<str>>, role: ButtonRole, act: impl Fn() + 'static) -> Dialog { self.buttons.push((title.into(), role, Rc::new(act))); self }
    /// With a line to type in.
    pub fn field(mut self, text: Bind<String>, prompt: impl Into<Rc<str>>) -> Dialog { self.field = Some((text, prompt.into())); self }

    fn el(self, look: &OverLook, close: impl Fn() + Clone + 'static) -> El {
        let mut buttons = self.buttons;
        // One button alone only says that something was read.
        if !buttons.iter().any(|(_, role, _)| *role == ButtonRole::Cancel) && !(buttons.len() == 1 && buttons[0].1 == ButtonRole::Usual) { buttons.push((if buttons.is_empty() { pplay_base::tr!("OK") } else { pplay_base::tr!("Cancel") }.into(), ButtonRole::Cancel, Rc::new(|| {}))) }
        buttons.sort_by_key(|(_, role, _)| *role == ButtonRole::Cancel);
        let is_wide = buttons.len() > 2;
        // Enter takes the first one, unless something is lost by it.
        let first = buttons.first().filter(|(_, role, _)| *role == ButtonRole::Usual).map(|(_, _, act)| act.clone());
        let look = Rc::new(look.clone());
        let rows: Vec<El> = buttons.into_iter().enumerate().map(|(number, (title, role, act))| {
            let (look, close) = (look.clone(), close.clone());
            press(move || { close(); act() }, move |cx, is_pressed| {
                let is_over = cx.state(|| false);
                let (back, fg) = match (number, role) { (_, ButtonRole::Destructive) => (look.danger.opacity(0.18), look.danger), (0, ButtonRole::Usual) => (look.accent, if light(look.accent) { Color::BLACK } else { Color::WHITE }), _ => (look.fg.opacity(0.1), look.fg) };
                text(title.clone()).font(pplay_draw::text::Font { size: look.font.size, ..look.title_font.clone() }).line_limit(1).minimum_scale_factor(0.7).fg(fg).pad_x(14.0).fill_width(H::Center).height(32.0)
                    .background(Shape::rounded(8.0).fill(back)).overlay(Shape::rounded(8.0).fill(look.fg.opacity(if is_pressed { 0.14 } else if is_over.get() { 0.07 } else { 0.0 })).allows_hit_testing(false))
                    .on_hover(move |is| is_over.set(is))
            }).id(number)
        }).collect();
        let card = vstack(6.0, els![
            text(self.title).font(look.title_font.clone()).text_align(H::Center).fixed(false, true),
            self.message.map(|message| text(message).font(look.font.clone()).fg(look.muted).text_align(H::Center).line_spacing(1.0).fixed(false, true)),
            self.field.map(|(text, prompt)| {
                let is_focused = Bind::new(|| true, |_| {});
                text_field(text, prompt).tint(look.accent).el().font(look.font.clone()).focused(is_focused).pad_x(10.0).height(32.0).background(Shape::rounded(8.0).fill(look.fg.opacity(0.08))).pad_top(8.0)
            }),
            if is_wide { vstack(8.0, rows) } else { hstack(8.0, rows.into_iter().rev().collect()) }.pad_top(12.0),
        ]).padding(20.0).width(320.0).back(look.back, Shape::rounded(look.corner + 4.0)).overlay(Shape::rounded(look.corner + 4.0).border(look.edge, 1.0).allows_hit_testing(false))
            .shadow(Color::BLACK.opacity(0.5), 30.0, 0.0, 12.0).content_shape(Shape::rounded(look.corner + 4.0)).transition(Transition::Opacity.and(Transition::scale(0.94)).timed(OPEN));
        let enter = close.clone();
        crate::el::zstack(els![shade(look.shade, close), card.on_shortcut(Shortcut::new(Key::Enter), move || if let Some(act) = &first { enter(); act() })]).fg(look.fg).barrier()
    }
}

fn light(color: Color) -> bool { 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b > 0.6 }

// MARK: Menus

/// One line of a menu.
#[derive(Clone)]
pub enum MenuItem {
    Row { title: Rc<str>, detail: Option<Rc<str>>, icon: Option<El>, is_on: bool, is_disabled: bool, role: ButtonRole, act: Act },
    /// A menu of its own beside it.
    More { title: Rc<str>, icon: Option<El>, items: Rc<[MenuItem]> },
    Header(Rc<str>),
    Divider,
}

impl MenuItem {
    pub fn new(title: impl Into<Rc<str>>, act: impl Fn() + 'static) -> MenuItem { MenuItem::Row { title: title.into(), detail: None, icon: None, is_on: false, is_disabled: false, role: ButtonRole::Usual, act: Rc::new(act) } }
    pub fn more(title: impl Into<Rc<str>>, items: Vec<MenuItem>) -> MenuItem { MenuItem::More { title: title.into(), icon: None, items: items.into() } }
    pub fn header(title: impl Into<Rc<str>>) -> MenuItem { MenuItem::Header(title.into()) }
    pub fn icon(mut self, of: El) -> MenuItem { if let MenuItem::Row { icon, .. } | MenuItem::More { icon, .. } = &mut self { *icon = Some(of) } self }
    /// With a tick in front of it.
    pub fn on(mut self, is: bool) -> MenuItem { if let MenuItem::Row { is_on, .. } = &mut self { *is_on = is } self }
    pub fn detail(mut self, words: impl Into<Rc<str>>) -> MenuItem { if let MenuItem::Row { detail, .. } = &mut self { *detail = Some(words.into()) } self }
    pub fn disabled(mut self, is: bool) -> MenuItem { if let MenuItem::Row { is_disabled, .. } = &mut self { *is_disabled = is } self }
    pub fn destructive(mut self) -> MenuItem { if let MenuItem::Row { role, .. } = &mut self { *role = ButtonRole::Destructive } self }
    fn can_be_chosen(&self) -> bool { matches!(self, MenuItem::Row { is_disabled: false, .. } | MenuItem::More { .. }) }
}

/// A button that opens a menu below it, Swift's `Menu`. `look` gets whether it is open or pressed.
#[track_caller]
pub fn menu(make: impl Fn() -> Vec<MenuItem> + 'static, look: impl Fn(&mut Cx, bool) -> El + 'static) -> El {
    let make = Rc::new(make);
    part(move |cx| {
        let (is_open, place, over) = (cx.state(|| false), cx.place(), cx.env(&OVER));
        let shown = is_open.get().then(|| {
            let area = place.global().unwrap_or(Rect::ZERO);
            menu_over(&over, area, Some(area.w), make(), Rc::new(move || with_animation(CLOSE, || is_open.set(false))))
        });
        look(cx, is_open.get()).button(move || is_open.set(true)).placed(&place).over_window(shown)
    })
}

/// A choice of one of several, Swift's `Picker` in a menu: `choices(&all, now, |one| name, |one| set)`.
pub fn choices<T: Clone + PartialEq + 'static>(all: &[T], now: &T, name: impl Fn(&T) -> String, set: impl Fn(T) + 'static) -> Vec<MenuItem> {
    let set = Rc::new(set);
    all.iter().map(|one| { let (set, value) = (set.clone(), one.clone()); MenuItem::new(name(one), move || set(value.clone())).on(one == now) }).collect()
}

thread_local! { static MENUS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; static WHEN_CLOSED: std::cell::RefCell<Option<Act>> = const { std::cell::RefCell::new(None) }; }
/// Somewhere a menu is open.
pub fn menu_is_open() -> bool { MENUS.get() > 0 }
/// Told when one closes. One at a time can listen.
pub fn when_menus_close(act: Option<Act>) { WHEN_CLOSED.set(act) }
fn menu_closed() { MENUS.set(MENUS.get().saturating_sub(1)); let act = WHEN_CLOSED.with_borrow(Clone::clone); if let Some(act) = act { act() } }

fn menu_over(look: &OverLook, area: Rect, least: Option<f64>, items: Vec<MenuItem>, close: Act) -> El {
    let (one, two) = (close.clone(), close.clone());
    let look = Rc::new(look.clone());
    crate::el::zstack(els![
        color(Color::BLACK.opacity(0.001)).content_shape(Shape::RECT).on_tap(move || one()).on_secondary({ let close = close.clone(); move |_| close() }).on_shortcut(Shortcut::new(Key::Escape), move || two()),
        crate::el::custom(Beside { area, gap: 4.0, is_centered: false, most: f64::INFINITY }, els![menu_card(look.clone(), least, items.into(), close, true).transition(Transition::Opacity.and(Transition::Scale { scale: 0.96, anchor: Unit::TOP }).timed(Animation::ease_out(0.12)))]),
    ]).fg(look.fg).barrier().on_appear(|| MENUS.set(MENUS.get() + 1)).on_disappear(menu_closed)
}

const ROW: f64 = 30.0;

fn menu_card(look: Rc<OverLook>, least: Option<f64>, items: Rc<[MenuItem]>, close: Act, has_keys: bool) -> El {
    part(move |cx| {
        let (lit, open, wait, scroller) = (cx.state(|| None::<usize>), cx.state(|| None::<(usize, Rect)>), cx.task_slot(), cx.keep(Scroller::default));
        let has_icons = items.iter().any(|item| matches!(item, MenuItem::Row { icon: Some(_), .. } | MenuItem::More { icon: Some(_), .. }));
        let has_ticks = items.iter().any(|item| matches!(item, MenuItem::Row { is_on: true, .. }));
        let rows: Vec<El> = items.iter().enumerate().map(|(number, item)| {
            let (look, wait) = (look.clone(), wait.clone());
            match item.clone() {
                MenuItem::Divider => color(look.edge).height(1.0).pad_x(8.0).pad_y(5.0),
                MenuItem::Header(title) => text(title).font(pplay_draw::text::Font { size: look.font.size - 2.0, ..look.title_font.clone() }).fg(look.muted).line_limit(1).fill_width(H::Leading).pad_x(12.0).insets(Insets::new(7.0, 0.0, 3.0, 0.0)),
                MenuItem::Row { title, detail, icon, is_on, is_disabled, role, act } => {
                    let is_lit = lit.get() == Some(number) && !is_disabled;
                    let fg = if role == ButtonRole::Destructive { look.danger } else if is_lit { look.lit_fg } else { look.fg };
                    let close = close.clone();
                    menu_row(&look, title, detail, icon, is_on, false, has_ticks, has_icons).fg(fg).opacity(if is_disabled { 0.4 } else { 1.0 })
                        .background(Shape::rounded(look.corner - 5.0).fill(if is_lit { look.lit } else { Color::CLEAR }).pad_x(5.0))
                        .wrap(Kind::Press(Rc::new(|_| {}), Rc::new(move || { close(); act() }), PressSpec::default())).disabled(is_disabled)
                        .on_hover(move |is| if is { lit.set(Some(number)); wait.cancel(); open.set(None) } else if lit.peek() == Some(number) { lit.set(None) })
                }
                MenuItem::More { title, icon, .. } => {
                    let (is_lit, place) = (lit.get() == Some(number) || open.get().is_some_and(|one| one.0 == number), cx_place(number));
                    let show = { let place = place.clone(); move || if let Some(area) = place.global() { open.set(Some((number, area))) } };
                    let now = show.clone();
                    menu_row(&look, title, None, icon, false, true, has_ticks, has_icons).fg(if is_lit { look.lit_fg } else { look.fg }).background(Shape::rounded(look.corner - 5.0).fill(if is_lit { look.lit } else { Color::CLEAR }).pad_x(5.0))
                        .placed(&place).wrap(Kind::Press(Rc::new(|_| {}), Rc::new(now), PressSpec::default()))
                        .on_hover(move |is| if is { lit.set(Some(number)); let show = show.clone(); wait.start(async move { seconds(0.15).await; show() }) } else { wait.cancel() })
                }
            }.id(number)
        }).collect();
        let inner = open.get().and_then(|(number, area)| match &items[number] { MenuItem::More { items, .. } => Some((area, items.clone())), _ => None });
        let (keys, close_all, page) = (items.clone(), close.clone(), scroller.clone());
        let move_by = move |press: &KeyPress| {
            if press.is_up || open.peek().is_some() { return false }
            let count = keys.len() as isize;
            let step = match press.key { Key::Down => 1, Key::Up => -1, _ => 0 };
            match press.key {
                Key::Down | Key::Up => {
                    let mut at = lit.peek().map_or(if step > 0 { -1 } else { count }, |at| at as isize);
                    for _ in 0..count { at = (at + step).rem_euclid(count); if keys[at as usize].can_be_chosen() { break } }
                    lit.set(Some(at as usize));
                    page.to_element(at as usize, Unit::CENTER, Animation::ease_out(0.12));
                    true
                }
                Key::Enter | Key::Space => { if let Some(MenuItem::Row { act, is_disabled: false, .. }) = lit.peek().and_then(|at| keys.get(at)) { close_all(); act() } true }
                Key::Char(letter) if !press.mods.ctrl => {
                    let from = lit.peek().map_or(0, |at| at + 1);
                    let found = (0..keys.len()).map(|step| (from + step) % keys.len()).find(|at| matches!(&keys[*at], MenuItem::Row { title, .. } | MenuItem::More { title, .. } if title.to_lowercase().starts_with(letter)));
                    if let Some(at) = found { lit.set(Some(at)) }
                    true
                }
                _ => false,
            }
        };
        let card = scroll(Axis::Down, vstack(0.0, rows).pad_y(5.0)).scroller(&scroller).el().flex(Flexible { min_w: Some(least.unwrap_or(0.0).max(160.0)), max_w: Some(420.0), ..flexible() }).fixed(true, false)
            .back(look.back, Shape::rounded(look.corner)).clip_shape(Shape::rounded(look.corner)).overlay(Shape::rounded(look.corner).border(look.edge, 1.0).allows_hit_testing(false)).shadow(Color::BLACK.opacity(0.4), 18.0, 0.0, 8.0);
        let (look, close) = (look.clone(), close.clone());
        let card = if has_keys { card.focused(Bind::new(|| true, |_| {})).on_key(move_by) } else { card };
        card.over_window(inner.map(|(area, items)| crate::el::custom(Aside { area }, els![menu_card(look.clone(), None, items, close, false)]).fg(look.fg).transition(Transition::Opacity.timed(Animation::ease_out(0.1)))))
    })
}

thread_local! { static PLACES: std::cell::RefCell<rustc_hash::FxHashMap<usize, Placed>> = std::cell::RefCell::default(); }
/// Only one menu is open at a time, so the places of its rows can be kept by number.
fn cx_place(number: usize) -> Placed { PLACES.with(|all| all.borrow_mut().entry(number).or_default().clone()) }

#[allow(clippy::too_many_arguments)]
fn menu_row(look: &OverLook, title: Rc<str>, detail: Option<Rc<str>>, icon: Option<El>, is_on: bool, is_more: bool, has_ticks: bool, has_icons: bool) -> El {
    let tick = |is: bool| if is { Shape::path(|area| { let mut path = pplay_draw::Path::new(); path.move_to(area.x + 1.0, area.mid_y()).line_to(area.x + area.w * 0.4, area.max_y() - 2.0).line_to(area.max_x() - 1.0, area.y + 2.0); path }).stroke(look.accent, pplay_draw::Line::round(1.8)).frame(11.0, 10.0) } else { empty() };
    hstack(8.0, els![
        has_ticks.then(|| tick(is_on).flex(Flexible { min_w: Some(12.0), max_w: Some(12.0), ..flexible() })).map(|tick| if is_on { tick } else { color(Color::CLEAR).frame(12.0, 1.0) }),
        has_icons.then(|| icon.unwrap_or_else(|| color(Color::CLEAR).frame(1.0, 1.0)).frame(18.0, 18.0)),
        text(title).font(look.font.clone()).line_limit(1),
        spacer(16.0),
        detail.map(|detail| text(detail).font(look.font.clone()).line_limit(1).opacity(0.6)),
        is_more.then(|| Shape::path(|area| { let mut path = pplay_draw::Path::new(); path.move_to(area.x, area.y).line_to(area.max_x(), area.mid_y()).line_to(area.x, area.max_y()); path }).stroke(look.muted, pplay_draw::Line::round(1.6)).frame(5.0, 9.0)),
    ]).pad_x(13.0).height(ROW)
}

/// A menu beside one of the lines of another.
struct Aside { area: Rect }
impl Layout for Aside {
    fn lay_out(&self, offered: Prop, kids: &mut Kids) -> Arranged {
        let window = size(offered.w.unwrap_or(0.0), offered.h.unwrap_or(0.0));
        let takes = kids.measure(0, Prop::new(Some(window.w - 16.0), None));
        let high = takes.h.min(window.h - 16.0);
        let x = if self.area.max_x() + takes.w - 4.0 <= window.w - 8.0 { self.area.max_x() - 4.0 } else { (self.area.x - takes.w + 4.0).max(8.0) };
        Arranged { size: window, places: vec![(point(x, (self.area.y - 5.0).min(window.h - 8.0 - high).max(8.0)), Prop::new(Some(window.w - 16.0), (takes.h > high).then_some(high)))] }
    }
}

#[allow(unused)] const _: (f64, V, fn(Vec<El>) -> El) = (INF, V::Top, group);
