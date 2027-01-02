//! Everything the viewer has watched, as Letterboxd knows it.

use pplay_logic::letterboxd::{Letterboxd, LetterboxdFilm, LetterboxdFilmsPage as FilmsLogic};

use crate::prelude::*;
use crate::search::SearchField;

/// Everything the viewer has watched, as Letterboxd knows it.
pub struct LetterboxdFilmsPage { pub go_back: Option<Act> }

impl View for LetterboxdFilmsPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (page, is_focused, letterboxd) = (cx.keep(FilmsLogic::default), cx.state(|| false), Letterboxd::shared());
        let films = page.films();
        let shown = page.shown();
        let field = SearchField {
            prompt: tr!("Search your films").into(),
            label: tr!("Search your films").into(),
            ..SearchField::new((&page.text).into(), is_focused.bind(), move || is_focused.set(false))
        }.el().in_margins();
        let empty_note = (shown.is_empty() && page.has_films()).then(|| remark(tr!("None of your films has that in its name.")));
        let rows = lazy_vstack(0.0, shown.into_iter().filter_map(|place| films.get(place).cloned().map(|film| film_line(film).id(place))).collect()).align(H::Leading);
        let reader = page.clone();
        NamedPage { go_back: self.go_back.clone(), limit: Some(640.0), ..NamedPage::new(tr!("Your films"), els![field, empty_note, rows]) }.el()
            .task_id(letterboxd.films(), move || { let reader = reader.clone(); async move { reader.read(Letterboxd::shared()).await } })
    }
}

fn film_line(film: LetterboxdFilm) -> El {
    let (name, facts, rating) = (film.name.clone(), FilmsLogic::facts(&film), film.rating);
    let search = film.name.clone();
    part(move |cx| {
        let (theme, margin) = (cx.theme(), cx.measures().margin());
        let search = search.clone();
        hstack(12.0, els![
            vstack(2.0, els![
                text(name.as_str()).lettering(16.0, Medium).fg(theme.text),
                (!facts.is_empty()).then(|| text(facts.as_str()).lettering(14.0, Regular).fg(theme.muted)),
            ]).align(H::Leading).fixed(false, true),
            spacer(0.0),
            rating.map(|rating| text(LetterboxdFilm::stars(rating)).lettering(15.0, Regular).fg(theme.ink).accessibility_label(FilmsLogic::spoken(rating))),
        ]).pad_x(margin).pad_y(9.0).min_height(54.0).content_shape(Shape::RECT)
            .press_button(move || Places::shared().search(&search))
            .says(Says { hint: Some(tr!("Searches for it").into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    })
}
