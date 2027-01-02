//! Buttons in the theme's looks, and how all of them give way when they are pressed.

use std::rc::Rc;

use pplay_logic::look::{Theme, Tone};
use pplay_pictures::Icon;
use pplay_ui::{Animation, Cx, El, Flexible, Says, Shape, els, flexible, hstack, part, press, text};

use crate::env::{LookCx, TextSize, Themes};
use crate::look::{Bold, Letters, SemiBold, icon, spinner};
use crate::motion::Motion;

/// What a button is for, which says how it looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonLook {
    /// The one thing to do.
    Main,
    /// Beside it.
    Quiet,
    /// In the accent, but not filled with it.
    Tinted,
    /// The same two over artwork.
    HeroMain, Hero,
    /// Over a film, on whatever it shows.
    Film,
}

/// A button in one of the theme's looks. Its label brings the text and the icon. Swift's `.buttonStyle(.theme(.main, height: 38))`.
///
/// `ThemeButton::new(ButtonLook::Main).height(38.0).button(move || play(), caption(tr!("Play"), Icon::Play, 18.0))`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeButton {
    pub look: ButtonLook,
    pub height: f64,
    /// As wide as there is room for.
    pub fills: bool,
    pub padding: f64,
    /// With round ends, in a theme with round corners.
    pub is_pill: bool,
}

impl ThemeButton {
    pub const fn new(look: ButtonLook) -> ThemeButton { ThemeButton { look, height: 50.0, fills: false, padding: 20.0, is_pill: false } }
    pub const fn height(self, height: f64) -> ThemeButton { ThemeButton { height, ..self } }
    pub const fn padding(self, padding: f64) -> ThemeButton { ThemeButton { padding, ..self } }
    pub const fn fills(self) -> ThemeButton { ThemeButton { fills: true, ..self } }
    pub const fn pill(self) -> ThemeButton { ThemeButton { is_pill: true, ..self } }

    #[track_caller]
    pub fn button(self, act: impl Fn() + 'static, label: impl Into<El>) -> El {
        let label = label.into();
        press(act, move |cx, is_pressed| self.face(cx, label.clone(), is_pressed))
    }

    /// It counts again and again while it is held.
    #[track_caller]
    pub fn button_repeating(self, act: impl Fn() + 'static, label: impl Into<El>) -> El {
        let (label, act): (El, Rc<dyn Fn()>) = (label.into(), Rc::new(act));
        part(move |cx| {
            let (is_pressed, act) = (cx.state(|| false), act.clone());
            self.face(cx, label.clone(), is_pressed.get()).button_pressing_again(move |is| is_pressed.set(is), move || act())
        })
    }

    /// Only how it looks, for what isn't pressed but opens, such as a menu.
    pub fn face(self, cx: &mut Cx, label: El, is_pressed: bool) -> El {
        let (theme, is_enabled) = (cx.theme(), cx.is_enabled());
        let shape = Shape::rounded(if self.is_pill && theme.corner >= 10.0 { self.height / 2.0 } else { theme.corner.min(self.height / 2.0) });
        let (back, front) = self.colours(&theme, is_enabled);
        // The page's one large button.
        let is_large = self.look == ButtonLook::Main && self.height >= 50.0 || self.look == ButtonLook::HeroMain && self.height > 50.0;
        let weight = if matches!(self.look, ButtonLook::Quiet | ButtonLook::Hero | ButtonLook::Film) { SemiBold } else { Bold };
        let edge = theme.main_edge().filter(|_| is_enabled && self.look == ButtonLook::Main).map(|edge| shape.clone().border(edge, 2.0).allows_hit_testing(false));
        let size = if is_large { 17.0 } else { 16.0 };
        let face = label.lettering(size, weight).line_limit(1).minimum_scale_factor(0.75).fg(front).pad_x(self.padding)
            .flex(Flexible { max_w: self.fills.then_some(f64::INFINITY), min_h: Some(self.height), ..flexible() }).back(back, shape.clone())
            .when(edge.is_some(), |face| face.overlay(edge.unwrap_or_else(pplay_ui::empty))).content_shape(shape);
        pressed(cx, face, is_pressed, Gives { is_dimmed: true, ..Gives::default() })
    }

    fn colours(self, theme: &Theme, is_enabled: bool) -> (Tone, Tone) {
        if !is_enabled { return if self.look == ButtonLook::Main { (theme.main_off(), theme.on_main_off()) } else { (theme.surface, theme.muted) } }
        match self.look {
            ButtonLook::Main => (theme.main_back(), theme.on_main()),
            ButtonLook::Quiet => (theme.surface, theme.text),
            ButtonLook::Tinted => (theme.selected, theme.ink),
            ButtonLook::HeroMain => (theme.hero_main(), theme.on_hero_main()),
            ButtonLook::Hero => (theme.hero_button, theme.on_hero_button),
            ButtonLook::Film => (if theme.is_solid() { Theme::SOLID_OVER_FILM } else { Tone::WHITE.opacity(0.18) }, Tone::WHITE),
        }
    }
}

/// For what has a look of its own, such as a poster or a line in a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlainPress {
    /// Grows a little under the pointer, rather than getting a little darker.
    pub lifts: bool,
    /// Goes a little paler when it is pressed.
    pub pales: bool,
}

impl PlainPress {
    pub const PRESS: PlainPress = PlainPress { lifts: false, pales: true };
    pub const LIFT: PlainPress = PlainPress { lifts: true, pales: true };

    #[track_caller]
    pub fn button(self, act: impl Fn() + 'static, label: impl Into<El>) -> El {
        let label = label.into();
        press(act, move |cx, is_pressed| self.face(cx, label.clone(), is_pressed))
    }

    pub fn face(self, cx: &mut Cx, label: El, is_pressed: bool) -> El {
        // Only posters and other cards lift. They are larger, so they go a little deeper too.
        pressed(cx, label.content_shape(Shape::RECT), is_pressed, Gives { is_dimmed: !self.lifts, pales: self.pales, is_card: self.lifts })
    }
}

pub trait Presses {
    /// Swift's `Button(action:) { self }.buttonStyle(.press)`.
    fn press_button(self, act: impl Fn() + 'static) -> El;
    /// The same with `.buttonStyle(.lift)`, for a poster or another card.
    fn lift_button(self, act: impl Fn() + 'static) -> El;
}

impl Presses for El {
    #[track_caller] fn press_button(self, act: impl Fn() + 'static) -> El { PlainPress::PRESS.button(act, self) }
    #[track_caller] fn lift_button(self, act: impl Fn() + 'static) -> El { PlainPress::LIFT.button(act, self) }
}

/// How something gives way: down at once, and back with a small spring, as if it had some weight.
pub struct Press;

impl Press {
    pub fn depth(is_card: bool) -> f64 { if is_card { 0.95 } else { 0.97 } }
    pub fn motion(is_pressed: bool) -> Animation { if is_pressed { Animation::ease_out(0.1) } else { Animation::spring(0.3, 0.28) } }
}

#[derive(Clone, Copy)]
struct Gives { is_dimmed: bool, pales: bool, is_card: bool }
impl Default for Gives { fn default() -> Gives { Gives { is_dimmed: false, pales: true, is_card: false } } }

/// One view does both, what a pointer does to it and what a press does, because there are many of these.
fn pressed(cx: &mut Cx, face: El, is_pressed: bool, gives: Gives) -> El {
    let (is_over, is_still, is_enabled) = (cx.state(|| false), cx.reduces_motion(), cx.is_enabled());
    let over = is_over.get() && is_enabled;
    let under = if gives.is_dimmed { face.opacity(if over { 0.82 } else { 1.0 }).animation(Motion::FADE, over) }
        else { face.scale(if over && !is_still { 1.03 } else { 1.0 }).animation(Motion::quick(is_still), over) };
    under.on_hover(move |is| is_over.set(is))
        .opacity(if is_pressed && gives.pales { 0.75 } else { 1.0 }).scale(if is_pressed && !is_still { Press::depth(gives.is_card) } else { 1.0 })
        .animation((!is_still).then(|| Press::motion(is_pressed)), is_pressed)
}

/// Only an icon, with room for a finger. 24 is the usual size.
#[track_caller]
pub fn icon_button(label: impl Into<Rc<str>>, icon: Icon, size: f64, act: impl Fn() + 'static) -> El { icon_button_on(label, icon, size, None, act) }

/// The same on a disc.
#[track_caller]
pub fn icon_button_on(label: impl Into<Rc<str>>, show: Icon, size: f64, disc: Option<Tone>, act: impl Fn() + 'static) -> El {
    let label: Rc<str> = label.into();
    let face = icon(show, size).min_size(44.0, 44.0);
    let face = match disc { Some(disc) => face.background(Shape::Circle.fill(disc)), None => face };
    // The icon would grow out of its disc.
    face.press_button(act).text_up_to(TextSize::XXX_LARGE).accessibility_label(label.clone()).help(label)
}

/// One of a few choices beside each other.
#[track_caller]
pub fn chip(words: impl Into<Rc<str>>, is_on: bool, act: impl Fn() + 'static) -> El { ChipFace::new(words).on(is_on).button(act) }

/// How one looks, also for a menu. What is chosen stands in the page's colour on the text's, because the accent is for what is on.
#[derive(Clone)]
pub struct ChipFace {
    /// Empty for an icon alone.
    pub text: Rc<str>,
    pub is_on: bool,
    pub icon: Option<Icon>,
    /// Of the icon, if it isn't the text's.
    pub tone: Option<Tone>,
    /// Something goes on in the place of the icon.
    pub is_busy: bool,
    /// A menu, which a small arrow says.
    pub opens: bool,
    /// The corners at each end. Two that belong together have small ones where they meet.
    pub leading: f64,
    pub trailing: f64,
}

impl ChipFace {
    pub const HEIGHT: f64 = 38.0;
    pub const ROUND: f64 = ChipFace::HEIGHT / 2.0;

    pub fn new(text: impl Into<Rc<str>>) -> ChipFace {
        ChipFace { text: text.into(), is_on: false, icon: None, tone: None, is_busy: false, opens: false, leading: ChipFace::ROUND, trailing: ChipFace::ROUND }
    }
    pub fn on(self, is_on: bool) -> ChipFace { ChipFace { is_on, ..self } }
    pub fn icon(self, icon: impl Into<Option<Icon>>) -> ChipFace { ChipFace { icon: icon.into(), ..self } }
    pub fn tone(self, tone: impl Into<Option<Tone>>) -> ChipFace { ChipFace { tone: tone.into(), ..self } }
    pub fn busy(self, is_busy: bool) -> ChipFace { ChipFace { is_busy, ..self } }
    pub fn opens(self) -> ChipFace { ChipFace { opens: true, ..self } }
    pub fn corners(self, leading: f64, trailing: f64) -> ChipFace { ChipFace { leading, trailing, ..self } }

    #[track_caller]
    pub fn button(self, act: impl Fn() + 'static) -> El { let is_on = self.is_on; self.el().press_button(act).says(Says { is_selected: is_on.then_some(true), ..Says::default() }) }

    #[track_caller]
    pub fn el(self) -> El {
        part(move |cx| {
            let (theme, is_on, needs_shapes) = (cx.theme(), self.is_on, cx.needs_shapes());
            let shape = Shape::uneven(self.leading, self.leading, self.trailing, self.trailing);
            let words = if is_on { theme.background } else { theme.text };
            let face = hstack(6.0, els![
                (is_on && needs_shapes).then(|| icon(Icon::Check, 15.0)),
                self.is_busy.then(|| spinner(16.0, theme.ink)),
                self.icon.filter(|_| !self.is_busy).map(|one| icon(one, 17.0).fg(self.tone.unwrap_or(words))),
                (!self.text.is_empty()).then(|| text(self.text.clone()).lettering(15.0, SemiBold).line_limit(1)),
                self.opens.then(|| icon(Icon::Down, 14.0)),
            ]);
            // Only the colours, not the room that a tick takes.
            face.fg(words).pad_x(if self.text.is_empty() { 13.5 } else { 17.0 }).min_height(ChipFace::HEIGHT)
                .animation_of(Motion::FADE, |label| label.back(if is_on { theme.text } else { theme.faint(0.08) }, shape.clone())
                    .overlay(shape.border(theme.faint(0.22), 1.0).opacity(if is_on { 0.0 } else { 1.0 }).allows_hit_testing(false)))
                // Room for a finger.
                .min_size(44.0, 44.0).content_shape(Shape::RECT)
        })
    }
}

/// For whoever can't rely on colours alone: a tick beside what is chosen, where otherwise only the colour behind it says so.
#[track_caller]
pub fn chosen_tick(is_on: bool, size: f64) -> El { part(move |cx| if is_on && cx.needs_shapes() { icon(Icon::Check, size) } else { pplay_ui::empty() }) }

/// A word that does something, without a shape around it. 16 is the usual size.
#[track_caller]
pub fn word_button(words: impl Into<Rc<str>>, size: f64, act: impl Fn() + 'static) -> El { word(words.into(), size, false, act) }

/// The same for what takes something away.
#[track_caller]
pub fn danger_button(words: impl Into<Rc<str>>, size: f64, act: impl Fn() + 'static) -> El { word(words.into(), size, true, act) }

#[track_caller]
fn word(words: Rc<str>, size: f64, is_dangerous: bool, act: impl Fn() + 'static) -> El {
    part(move |cx| {
        let theme = cx.theme();
        let words = pplay_ui::Run { text: words.clone(), underline: cx.needs_shapes(), ..Default::default() };
        text(vec![words]).lettering(size, SemiBold).fg(if is_dangerous { theme.danger() } else { theme.ink }).min_size(44.0, 44.0)
    }).press_button(act)
}
