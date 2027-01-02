//! What the viewer thought of a film on Letterboxd.

use crate::prelude::*;
use pplay_logic::letterboxd::{FilmYears, Letterboxd, LetterboxdWords, VisitFilm};

/// What the viewer thought of this film on Letterboxd, and the way to its page there, where they rate and review.
#[derive(PartialEq)]
pub struct LetterboxdLine { pub id: String, pub name: String, pub release: Option<String> }

impl View for LetterboxdLine {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, height, letterboxd) = (cx.theme(), cx.scaled(14.0), Letterboxd::shared());
        let words = LetterboxdWords::line(letterboxd.films().film(&self.name, self.release.as_deref()));
        let film = VisitFilm { id: self.id.clone(), name: self.name.clone(), year: FilmYears::year(self.release.as_deref()) };
        hstack(11.0, els![
            named_icon("mark-letterboxd", 400.0, height),
            vstack(1.0, els![
                text(words.main).lettering(17.0, Bold).fg(theme.text),
                text(words.below).lettering(13.0, Regular).fg(theme.muted),
            ]).align(H::Leading).fixed(false, true),
            icon(Icon::Right, 16.0).fg(theme.muted),
        ]).min_height(44.0).content_shape(Shape::RECT)
            // Stands in until `LetterboxdSheet` can show a page of the web inside of the app: `Purpose::Film(film)`.
            .press_button(move || if let Some(page) = film.page() { open_url(&page) })
            .says(Says { label: Some(tr!("Letterboxd, %@", words.spoken).into()), hint: Some(tr!("Opens the film’s page on Letterboxd").into()), is_whole: true, ..Says::default() })
            .task(|| async { Letterboxd::shared().refresh(false).await })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}
