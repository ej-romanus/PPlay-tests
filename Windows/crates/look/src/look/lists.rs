//! Cards with lines in them, and what stands in the place of a list that has nothing.

use std::rc::Rc;

use pplay_logic::look::Measures;
use pplay_pictures::Icon;
use pplay_ui::{Axis, Cx, El, Flexible, H, IntoEls, Shape, color, els, flexible, hstack, part, spacer, stack, text, vstack, Align};

use crate::env::{LookCx, MEASURES};
use crate::look::{Bold, EmptyScene, Letters, Medium, Presses, Regular, icon};

/// A card with lines in it, between the margins.
#[track_caller]
pub fn card(lines: Vec<El>) -> El { let lines = vstack(0.0, lines).align(H::Leading); part(move |cx| { let margin = cx.measures().margin(); plain_card(cx, lines.clone()).pad_x(margin) }) }

fn plain_card(cx: &mut Cx, lines: El) -> El {
    let theme = cx.theme();
    let shape = Shape::rounded(theme.still_corner);
    lines.fill_width(H::Leading).back(theme.surface, shape.clone()).clip_shape(shape)
}

/// Between two lines of a card.
#[track_caller]
pub fn rule() -> El { part(|cx| color(cx.theme().line).height(1.0)) }

/// The lines of a card with a rule between each two.
pub fn ruled(lines: impl IntoIterator<Item = El>) -> Vec<El> {
    let mut all = vec![];
    for (number, line) in lines.into_iter().enumerate() { if number > 0 { all.push(rule().id(("rule", number))) } all.push(line) }
    all
}

/// A name with its value at the end of the line, or below it when the text is very large.
#[track_caller]
pub fn named_value(name: impl Into<Rc<str>>, value: Option<El>) -> El {
    let name: Rc<str> = name.into();
    part(move |cx| {
        let is_large = cx.text_size().is_accessibility();
        // It only takes what it needs, or half of the line would be its own while a longer value is cut off.
        let words = text(name.clone()).lettering(16.0, Medium);
        let words = if is_large { words.fill_width(H::Leading) } else { words };
        stack(if is_large { Axis::Down } else { Axis::Across }, if is_large { 2.0 } else { 13.0 }, if is_large { Align::LEADING } else { Align::CENTER },
              els![words, (!is_large).then(|| spacer(0.0)), value.clone().map(|value| value.line_limit_opt((!is_large).then_some(1)))]).text_align(H::Leading)
    })
}

/// A line that opens something. Swift's `Line`.
///
/// `row_line(tr!("Account")).icon(Icon::User).value(name).button(move || open())`
#[track_caller]
pub fn row_line(text: impl Into<Rc<str>>) -> RowLine { RowLine { text: text.into(), icon: None, value: "".into(), note: "".into(), opens: true } }

#[derive(Clone)]
pub struct RowLine {
    text: Rc<str>,
    icon: Option<Icon>,
    value: Rc<str>,
    note: Rc<str>,
    opens: bool,
}

impl RowLine {
    pub fn icon(self, icon: impl Into<Option<Icon>>) -> RowLine { RowLine { icon: icon.into(), ..self } }
    pub fn value(self, value: impl Into<Rc<str>>) -> RowLine { RowLine { value: value.into(), ..self } }
    /// What is behind it, in a few words below the name.
    pub fn note(self, note: impl Into<Rc<str>>) -> RowLine { RowLine { note: note.into(), ..self } }
    /// The small arrow at the end.
    pub fn opens(self, opens: bool) -> RowLine { RowLine { opens, ..self } }

    #[track_caller]
    pub fn button(self, act: impl Fn() + 'static) -> El { self.el().press_button(act) }

    #[track_caller]
    pub fn el(self) -> El {
        part(move |cx| {
            let theme = cx.theme();
            let value = (!self.value.is_empty()).then(|| text(self.value.clone()).lettering(15.0, Regular).fg(theme.muted));
            hstack(13.0, els![
                self.icon.map(|one| icon(one, 22.0)),
                vstack(1.0, els![
                    named_value(self.text.clone(), value),
                    (!self.note.is_empty()).then(|| text(self.note.clone()).lettering(14.0, Regular).fg(theme.muted).text_align(H::Leading)),
                ]).align(H::Leading).fill_width(H::Leading),
                self.opens.then(|| icon(Icon::Right, 16.0).fg(theme.muted)),
            ]).fg(theme.text).pad_x(14.0).pad_y(10.0).min_height(54.0).content_shape(Shape::RECT)
        })
    }
}

impl From<RowLine> for El { #[track_caller] fn from(line: RowLine) -> El { line.el() } }
impl IntoEls for RowLine { #[track_caller] fn push_into(self, all: &mut Vec<El>, slot: usize) { self.el().push_into(all, slot) } }

/// Nothing here yet, or nothing found: what happened, what to do, and the buttons that do it.
#[track_caller]
pub fn notice(icon: Icon, title: impl Into<Rc<str>>, words: impl Into<Rc<str>>, buttons: Vec<El>) -> El { notice_with(icon, None, title, words, buttons) }

/// - `scene`: in the place of the icon, where nothing went wrong.
#[track_caller]
pub fn notice_with(show: Icon, scene: Option<EmptyScene>, title: impl Into<Rc<str>>, words: impl Into<Rc<str>>, buttons: Vec<El>) -> El {
    let (title, words): (Rc<str>, Rc<str>) = (title.into(), words.into());
    part(move |cx| {
        let theme = cx.theme();
        let sign = match &scene { Some(scene) => pplay_ui::View::el(scene.clone()), None => icon(show, 40.0).fg(theme.ink) };
        vstack(14.0, els![
            sign,
            text(title.clone()).lettering(21.0, Bold).says(pplay_ui::Says { role: Some(pplay_ui::Role::Heading), ..Default::default() }),
            text(words.clone()).lettering(16.0, Regular).line_spacing(2.4).fg(theme.muted).max_width(300.0),
            (!buttons.is_empty()).then(|| vstack(10.0, buttons.clone()).max_width(320.0).pad_top(6.0)),
        ]).text_align(H::Center).fill_width(H::Center)
    })
}

pub trait Boxed {
    /// Text to type into, in a box of the theme's.
    fn boxed(self) -> El;
    /// The same colour everywhere where nobody is between the margins: `.padding(.horizontal, measures.margin)`.
    fn in_margins(self) -> El;
}

impl Boxed for El {
    #[track_caller]
    fn boxed(self) -> El {
        part(move |cx| {
            let theme = cx.theme();
            let shape = Shape::rounded(theme.corner.min(26.0));
            self.clone().lettering(17.0, Medium).fg(theme.text).pad_x(16.0).flex(Flexible { min_h: Some(52.0), ..flexible() })
                .back(theme.surface, shape.clone()).overlay(shape.border(theme.line, 1.0).allows_hit_testing(false))
        })
    }
    #[track_caller]
    fn in_margins(self) -> El { part(move |cx| { let measures: Measures = *cx.env(&MEASURES); self.clone().pad_x(measures.margin()) }) }
}
