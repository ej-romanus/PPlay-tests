//! Something to know above the rows of Home.

use crate::prelude::*;

/// Something to know above the rows of Home, in two short lines, with one thing to do about it.
///
/// `short_card(Icon::Cloud, tr!("You’re offline"), tr!("…")).act(tr!("Downloads"), tr!("Shows …"), open).close(act)`
#[track_caller]
pub fn short_card(icon: Icon, title: impl Into<Rc<str>>, text: impl Into<Rc<str>>) -> ShortCard { ShortCard { icon, title: title.into(), text: text.into(), act: None, close: None } }

#[derive(Clone)]
pub struct ShortCard {
    icon: Icon,
    title: Rc<str>,
    text: Rc<str>,
    /// What to do: its name, what it leads to for the screen reader, and the way there.
    act: Option<(Rc<str>, Rc<str>, Act)>,
    /// Takes the card away.
    close: Option<Act>,
}

impl ShortCard {
    /// - `hint`: what it leads to, for the screen reader.
    pub fn act(self, name: impl Into<Rc<str>>, hint: impl Into<Rc<str>>, act: impl Fn() + 'static) -> ShortCard { ShortCard { act: Some((name.into(), hint.into(), Rc::new(act))), ..self } }
    pub fn close(self, act: impl Fn() + 'static) -> ShortCard { ShortCard { close: Some(Rc::new(act)), ..self } }
}

impl View for ShortCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, is_large) = (cx.theme(), cx.measures(), cx.text_size().is_accessibility());
        let words = hstack(12.0, els![
            icon(self.icon, 24.0).fg(theme.ink),
            vstack(1.0, els![
                text(self.title.clone()).lettering(15.0, SemiBold),
                text(self.text.clone()).lettering(13.0, Regular).fg(theme.muted),
            ]).align(H::Leading).fixed(false, true),
        ]).fill_width(H::Leading).says(Says { is_whole: true, ..Says::default() });
        let act = self.act.clone().map(|(name, hint, act)| {
            text(name).lettering(15.0, Bold).fg(theme.ink).pad_x(14.0).min_height(44.0).back(theme.selected, Shape::rounded(theme.small_corner)).press_button(move || act()).accessibility_hint(hint)
        });
        let close = self.close.clone().map(|close| icon_button(tr!("Close"), Icon::Close, 18.0, move || close()).fg(theme.muted));
        let end = if close.is_none() { 8.0 } else { 2.0 };
        let parts = els![words, hstack(0.0, els![act, close])];
        if is_large { vstack(10.0, parts).align(H::Leading) } else { hstack(12.0, parts) }
            .insets(Insets::new(8.0, 16.0, 8.0, end)).flex(Flexible { max_w: Some(560.0), min_h: Some(60.0), ..flexible() })
            .back(theme.surface, Shape::rounded(theme.corner.min(30.0))).pad_x(measures.margin())
    }
}
