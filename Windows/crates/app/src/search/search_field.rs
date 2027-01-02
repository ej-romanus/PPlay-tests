//! Where one types what is searched for.

use crate::prelude::*;

/// `SearchField { prompt: …, ..SearchField::new(text.bind(), is_typing.bind(), || …) }.el()`
#[derive(Clone)]
pub struct SearchField {
    pub text: Bind<String>,
    pub is_focused: Bind<bool>,
    pub prompt: Rc<str>,
    pub label: Rc<str>,
    pub height: f64,
    /// With another number all that stands in it is chosen, so that other words take its place.
    pub chosen: u64,
    pub submit: Act,
    /// What Escape does at once where the field goes away with it. Without it the words go first, and then the keys.
    pub leave: Option<Act>,
}

impl SearchField {
    pub fn new(text: Bind<String>, is_focused: Bind<bool>, submit: impl Fn() + 'static) -> SearchField {
        SearchField { text, is_focused, prompt: tr!("Films, series and people").into(), label: tr!("Search films, series and people").into(), height: 52.0, chosen: 0, submit: Rc::new(submit), leave: None }
    }
}

impl View for SearchField {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, me) = (cx.theme(), self.clone());
        let has_words = !self.text.get().is_empty();
        let (submit, leave) = (self.submit.clone(), self.clone());
        let field = text_field(self.text.clone(), self.prompt.clone()).prompt_color(theme.muted.into()).tint(theme.accent.into()).chosen(self.chosen).on_submit(move || submit()).el()
            .lettering(17.0, Regular).fg(theme.text).focused(self.is_focused.clone())
            // Escape takes the words away first, and then the keys.
            .on_key(move |press| press.key == Key::Escape && { if let Some(act) = &leave.leave { act() } else if leave.text.get().is_empty() { leave.is_focused.set(false) } else { leave.text.set(String::new()) } true })
            .accessibility_label(self.label.clone()).name("search field");
        hstack(10.0, els![
            icon(Icon::Search, 22.0).fg(theme.muted),
            field.fill_width(H::Leading),
            has_words.then(|| { let me = me.clone(); icon_button(tr!("Clear"), Icon::Close, 19.0, move || { me.text.set(String::new()); me.is_focused.set(true) }).fg(theme.muted) }),
        ]).pad_leading(16.0).pad_trailing(if has_words { 4.0 } else { 16.0 }).min_height(self.height)
            .back(theme.surface, Shape::rounded(theme.corner.min(26.0))).content_shape(Shape::RECT)
            .on_tap({ let is_focused = self.is_focused.clone(); move || is_focused.set(true) })
    }
}
