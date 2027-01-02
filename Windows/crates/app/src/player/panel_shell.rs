//! A panel over the film, and the lines that stand in panels.

use pplay_logic::player::controls::{PanelShape, PanelShell as Shell, PlayerLayout, PlayerPanel, PlayerWords, PulledSheet as Pull};

use crate::player::PlayerState;
use crate::prelude::*;

/// A panel over the film: a card at its right side, or a sheet from below in an upright window. The film stays in sight, because most of what is
/// in panels changes something in it.
///
/// `PanelShell::new(tr!("Chapters"), &state, layout).whole().el(els![…])`
pub struct PanelShell {
    name: Rc<str>,
    state: Rc<PlayerState>,
    layout: PlayerLayout,
    /// Below everything else.
    note: Option<Rc<str>>,
    /// For content that scrolls by itself.
    is_whole: bool,
    /// Its name stands at the top, and stays there while the rest scrolls. Without it, the content has a first line of its own.
    has_head: bool,
    /// To the panel that opened this one.
    back: Option<(Rc<str>, PlayerPanel)>,
    /// How much lower than a plain title the middle of the first line is. The way out goes along.
    lowers: f64,
}

impl PanelShell {
    pub fn new(name: impl Into<Rc<str>>, state: &Rc<PlayerState>, layout: PlayerLayout) -> PanelShell {
        PanelShell { name: name.into(), state: state.clone(), layout, note: None, is_whole: false, has_head: true, back: None, lowers: 0.0 }
    }
    pub fn note(self, note: Option<String>) -> PanelShell { PanelShell { note: note.map(Into::into), ..self } }
    pub fn whole(self, is_whole: bool) -> PanelShell { PanelShell { is_whole, ..self } }
    pub fn own_head(self, lowers: f64) -> PanelShell { PanelShell { has_head: false, lowers, ..self } }
    /// - `place`: where it goes, such as "picture".
    pub fn back(self, place: String, panel: PlayerPanel) -> PanelShell { PanelShell { back: Some((place.into(), panel)), ..self } }

    #[track_caller]
    pub fn el(self, content: Vec<El>) -> El {
        let (label, layout) = (self.name.clone(), self.layout);
        part(move |cx| {
            let (theme, is_huge) = (cx.theme(), cx.text_size().is_accessibility());
            let fitted = self.fitted(&theme, &content);
            match layout.panel() {
                PanelShape::Sheet => {
                    let close = self.state.clone();
                    PulledSheet { width: layout.size.w, close: Rc::new(move || close.close_panel()), content: fitted }.el()
                        .flex(Flexible { max_h: Some(layout.tallest_sheet()), align: Align::BOTTOM, ..flexible() }).fill_height(Align::BOTTOM)
                }
                PanelShape::Card => fitted.width(layout.card_width(is_huge)).flex(Flexible { max_h: Some(layout.tallest_card()), align: Align::BOTTOM, ..flexible() })
                    .pad_trailing(layout.side()).pad_bottom(layout.card_gap()).fill_all(Align::BOTTOM_TRAILING),
            }
        }).says(Says { label: Some(label), ..Says::default() })
    }

    /// It only scrolls when there is more than fits.
    fn fitted(&self, theme: &Theme, content: &[El]) -> El {
        let inside = || { let mut all = content.to_vec(); all.extend(self.words(theme)); all };
        if self.is_whole { return self.boxed(theme, inside()) }
        fits(Some(Axis::Down), els![
            self.boxed(theme, inside()),
            // The lines can end just where the panel does, and then nothing else says that there are more.
            self.boxed(theme, els![scroll(Axis::Down, vstack(10.0, inside()).align(H::Leading).beside_scroll_bar().pad_bottom(14.0)).el().bar_at_the_edge().fades_below()]),
        ])
    }

    fn words(&self, theme: &Theme) -> Option<El> { self.note.as_ref().map(|note| text(note.clone()).lettering(14.0, Regular).fg(theme.muted).fixed(false, true)) }

    fn head(&self) -> El {
        match &self.back {
            Some((place, panel)) => {
                let (state, panel) = (self.state.clone(), *panel);
                panel_back(self.name.clone(), place, move || { state.panel.set(Some(panel)); state.touch() }).beside_close().as_panel_top()
            }
            None => panel_head(self.name.clone()).beside_close(),
        }
    }

    fn boxed(&self, theme: &Theme, inside: Vec<El>) -> El {
        let ((top, trailing), close, shape) = (Shell::close_at(&self.layout, self.lowers), self.state.clone(), self.shape(theme));
        let mut all = els![self.has_head.then(|| self.head())];
        all.extend(inside);
        vstack(10.0, all).align(H::Leading).fill_width(H::Leading).fg(theme.text).insets(Shell::insets(&self.layout))
            // Beside its buttons, it doesn't close. Around the content, this would take the clicks of a list's own buttons.
            .background(shape.clone().fill(theme.sheet).on_tap(|| {}))
            .overlay(shape.border(theme.line, 1.0).allows_hit_testing(false))
            .overlay_at(Align::TOP_TRAILING, icon_button(tr!("Close"), Icon::Close, 24.0, move || close.close_panel()).fg(theme.text).pad_top(top).pad_trailing(trailing))
    }

    fn shape(&self, theme: &Theme) -> Shape {
        let is_sheet = self.layout.panel() == PanelShape::Sheet;
        let (corner, below) = if is_sheet { (Shell::SHEET_CORNER, 0.0) } else { (theme.panel_corner, theme.panel_corner) };
        Shape::uneven(corner, below, below, corner)
    }
}

/// A sheet from below that is pulled down by its head to close it. Lists in it scroll as ever. Only this moves with the hand. What is in the sheet isn't made anew.
pub struct PulledSheet { pub width: f64, pub close: Act, pub content: El }

impl View for PulledSheet {
    fn body(&self, cx: &mut Cx) -> El {
        let (pull, held, is_still) = (cx.state(|| 0.0), cx.keep(|| std::cell::RefCell::new(Pull::default())), cx.reduces_motion());
        let (width, close) = (self.width, self.close.clone());
        self.content.clone()
            .overlay_at(Align::TOP, Shape::Capsule.fill(Tone::WHITE.opacity(0.35)).frame(36.0, 5.0).pad_top(7.0).allows_hit_testing(false).accessibility_hidden(true))
            .offset(0.0, pull.get())
            // Measured where it rests, or it would run away from the hand.
            .on_drag(DragSpec::after(Pull::LEAST).beside(), move |hand| {
                let mut held = held.borrow_mut();
                match hand.phase {
                    DragPhase::Began | DragPhase::Moved => { held.moves(hand.start, point(hand.dx, hand.dy), width); pull.set(held.pull) }
                    DragPhase::Ended | DragPhase::Cancelled => {
                        // About where it would come to rest if it ran out.
                        let closes = hand.phase == DragPhase::Ended && held.ends(hand.dy, hand.dy + hand.speed.y * 0.25);
                        if held.is_let_go() { with_animation((!is_still).then(|| Animation::spring(Pull::BACK.0, Pull::BACK.1)), || pull.set(0.0)) }
                        drop(held);
                        if closes { close() }
                    }
                }
            })
    }
}

/// What the lines of panels are laid out with.
pub trait InPanel: Sized {
    /// For the first line of a panel with something at its end, where the way out is.
    fn beside_close(self) -> El;
    /// For a title with buttons beside it. They are taller than it, but its words stay where a plain title has them.
    fn as_panel_top(self) -> El;
    /// Lines go under the lower edge softly.
    fn fades_below(self) -> El;
    /// These two put the scroll bar into the empty edge of the panel, so that it doesn't run over switches.
    fn beside_scroll_bar(self) -> El;
    fn bar_at_the_edge(self) -> El;
}

impl InPanel for El {
    #[track_caller] fn beside_close(self) -> El { self.pad_trailing(36.0) }
    #[track_caller] fn as_panel_top(self) -> El { self.min_height(44.0).pad_top(-11.0).pad_bottom(-5.0) }
    #[track_caller] fn fades_below(self) -> El {
        self.mask(vstack(0.0, els![color(Color::BLACK), fill(linear(&[Color::BLACK, Color::CLEAR], Unit::TOP, Unit::BOTTOM)).height(18.0)]))
    }
    #[track_caller] fn beside_scroll_bar(self) -> El { self.pad_trailing(14.0) }
    #[track_caller] fn bar_at_the_edge(self) -> El { self.pad_trailing(-14.0) }
}

/// Two parts of a panel, beside each other where there is room.
#[track_caller]
pub fn panel_parts(layout: PlayerLayout, gap: f64, first: Vec<El>, second: Vec<El>) -> El {
    part(move |cx| {
        let is_stacked = layout.stacks_panels() || cx.text_size().is_accessibility();
        let parts = [&first, &second].map(|lines| vstack(0.0, lines.clone()).align(H::Leading).fill_width(H::Leading)).into();
        if is_stacked { stack(Axis::Down, 18.0, Align::LEADING, parts) } else { stack(Axis::Across, gap, Align::TOP, parts) }
    })
}

#[track_caller]
pub fn panel_head(words: impl Into<Rc<str>>) -> El { text(words.into()).lettering(18.0, Bold).pad_bottom(2.0).says(Says { role: Some(Role::Heading), ..Says::default() }) }

/// The title of a panel that another one opened, with the way back there.
/// - `place`: where it goes, such as "picture".
#[track_caller]
pub fn panel_back(words: impl Into<Rc<str>>, place: &str, back: impl Fn() + 'static) -> El {
    hstack(4.0, els![icon_button(tr!("Back to %@", place), Icon::Back, 24.0, back).pad_leading(-11.0), panel_head(words)])
}

/// Something to look for in a panel.
pub struct PanelField { pub text: Bind<String>, pub prompt: String, pub label: String, /// The viewer writes, so keys are letters.
    pub is_writing: State<bool> }

impl View for PanelField {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, clears, is_writing) = (cx.theme(), self.text.clone(), self.is_writing);
        let has_words = !self.text.get().is_empty();
        hstack(10.0, els![
            icon(Icon::Search, 20.0).fg(theme.muted),
            text_field(self.text.clone(), self.prompt.clone()).prompt_color(theme.muted.into()).tint(theme.accent.into()).el().lettering(16.0, Regular).fg(theme.text)
                .focused(self.is_writing.bind()).accessibility_label(self.label.clone()).fill_width(H::Leading),
            has_words.then(|| icon_button(tr!("Clear"), Icon::Close, 18.0, move || clears.set(String::new())).fg(theme.muted)),
        ]).pad_leading(14.0).pad_trailing(4.0).min_height(44.0).back(theme.surface, Shape::rounded(theme.corner.min(22.0)))
            .on_disappear(move || is_writing.set(false))
    }
}

/// A line to choose, with a tick when it is chosen.
pub struct PickLine { text: String, /// Below it, in small letters.
    note: String, is_on: bool, is_loading: bool, act: Act }

impl PickLine {
    pub fn new(text: impl Into<String>, is_on: bool, act: impl Fn() + 'static) -> PickLine { PickLine { text: text.into(), note: String::new(), is_on, is_loading: false, act: Rc::new(act) } }
    pub fn note(self, note: impl Into<String>) -> PickLine { PickLine { note: note.into(), ..self } }
    pub fn loading(self, is_loading: bool) -> PickLine { PickLine { is_loading, ..self } }
}

impl View for PickLine {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_on, act, size) = (cx.theme(), self.is_on, self.act.clone(), 16.0 * cx.text_size().0 * cx.letters());
        let (name, rest) = PlayerWords::parts(&self.text);
        let label = if self.note.is_empty() { self.text.clone() } else { format!("{}, {}", self.text, self.note) };
        hstack(10.0, els![
            vstack(1.0, els![
                text(vec![
                    Run { text: name.into(), font: Some(theme.fixed_font(size, if is_on { Bold } else { Medium })), color: Some(if is_on { theme.ink } else { theme.text }.into()), ..Run::default() },
                    Run { text: rest.into(), font: Some(theme.fixed_font(size, Medium)), color: Some(theme.muted.into()), ..Run::default() },
                ]),
                (!self.note.is_empty()).then(|| text(self.note.clone()).lettering(14.0, Regular).fg(theme.muted)),
            ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
            is_on.then(|| LineTick { size: 21.0, is_loading: self.is_loading }.el().fg(theme.ink)),
        ]).pad_y(4.0).min_height(44.0).press_button(move || act())
            .says(Says {
                label: Some(label.into()), value: self.is_loading.then(|| tr!("Loading").into()), role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default()
            })
    }
}

/// The tick of the line that is chosen, and a ring in its place while what it stands for is still on its way.
pub struct LineTick { pub size: f64, pub is_loading: bool }

impl View for LineTick {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, takes_long, size, is_loading) = (cx.theme(), cx.state(|| false), self.size, self.is_loading);
        zstack(els![if is_loading && takes_long.get() { spinner(16.0, theme.text) } else { icon(Icon::Check, size) }]).frame(size, size)
            .task_id(is_loading, move || async move {
                takes_long.set(false);
                // Most are there at once, and a ring would only flash.
                if is_loading { millis(300).await; takes_long.set(true) }
            })
    }
}

/// A line that does something, with an icon and maybe how it is set now.
#[track_caller]
pub fn act_line(words: impl Into<Rc<str>>, show: Icon, value: impl Into<Rc<str>>, act: impl Fn() + 'static) -> El {
    let (words, value, act): (Rc<str>, Rc<str>, Act) = (words.into(), value.into(), Rc::new(act));
    part(move |cx| {
        let (theme, act) = (cx.theme(), act.clone());
        hstack(12.0, els![
            icon(show, 22.0),
            text(words.clone()).lettering(16.0, Medium).text_align(H::Leading).fill_width(H::Leading),
            (!value.is_empty()).then(|| text(value.clone()).lettering(15.0, Medium).fg(theme.muted)),
        ]).pad_y(4.0).min_height(44.0).press_button(move || act())
            .says(Says { label: Some(words.clone()), value: (!value.is_empty()).then(|| value.clone()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    })
}

/// A value with less and more.
/// - `step`: is told -1 or 1.
#[track_caller]
pub fn step_line(words: impl Into<Rc<str>>, value: impl Into<Rc<str>>, step: impl Fn(f64) + 'static) -> El {
    let (words, value, step): (Rc<str>, Rc<str>, Rc<dyn Fn(f64)>) = (words.into(), value.into(), Rc::new(step));
    part(move |cx| {
        let (theme, is_huge) = (cx.theme(), cx.text_size().is_accessibility());
        let sign = |sign: &str, way: f64| {
            let step = step.clone();
            // The signs stand low in the letters' own height.
            text(sign).font(theme.fixed_font(21.0, Medium)).offset(0.0, -1.5).frame(34.0, 34.0).back(theme.surface, Shape::rounded(theme.corner.min(17.0))).frame(44.0, 44.0)
                .button_repeating(move || step(way))
        };
        let adjusts = step.clone();
        // Very large letters need the whole line for the name.
        stack(if is_huge { Axis::Down } else { Axis::Across }, if is_huge { 2.0 } else { 12.0 }, if is_huge { Align::LEADING } else { Align::CENTER }, els![
            text(words.clone()).lettering(16.0, Medium).fill_width(H::Leading),
            hstack(0.0, els![
                sign("−", -1.0).pad_leading(if is_huge { -5.0 } else { 0.0 }),
                text(value.clone()).lettering(15.0, SemiBold).monospaced_digit().line_limit(1).min_width(58.0),
                sign("+", 1.0),
            ]),
        ]).min_height(44.0).pad_trailing(-5.0).says(Says {
            label: Some(words.clone()), value: Some(value.clone()), role: Some(Role::Slider), is_whole: true,
            adjusts: Some(Rc::new(move |is_more| adjusts(if is_more { 1.0 } else { -1.0 }))), ..Says::default()
        })
    })
}
