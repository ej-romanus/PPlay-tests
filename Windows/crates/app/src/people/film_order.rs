//! The films that belong together with one, on its page.

use crate::home::home_section;
use crate::people::WorkCard;
use crate::prelude::*;
use pplay_logic::people::{FilmOrder, FilmOrderRow as Ordered};

/// The row of them, in the order they came out.
#[derive(PartialEq)]
pub struct FilmOrderRow { pub title: TitleRef }

impl View for FilmOrderRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (row, scroller, is_still, width) = (cx.keep(Ordered::default), cx.keep(Scroller::default), cx.reduces_motion(), cx.measures().poster().w);
        let (films, id, asked) = (row.films.get(), self.title.id.clone(), self.title.clone());
        let section = (!films.is_empty()).then(|| {
            let (own, first, mover, to) = (id.clone(), Ordered::first(&films, &id).is_some(), (*scroller).clone(), id.clone());
            let cards = for_each(&films, |film| film.id.clone(), |film| {
                // It would open the page it is on.
                let is_this = film.id == own;
                WorkCard { poster: film.poster(), note: is_this.then(|| tr!("This one")) }.el().allows_hit_testing(!is_this)
            });
            home_section(tr!("The films in order"), strip_with(&scroller, width, cards)).el().pad_top(30.0)
                .on_appear(move || if first { mover.to_element(&to, Unit::CENTER, None) })
        });
        // Also there while it is empty, or nothing would ask.
        vstack(0.0, els![section]).align(H::Leading).animation(Motion::page(is_still), films.len()).task_id((id, cx.is_offline()), move || {
            let (row, title) = (row.clone(), asked.clone());
            async move { row.look(FilmOrder::shared(), &title).await }
        })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}
