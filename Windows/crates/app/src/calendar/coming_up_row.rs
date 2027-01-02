//! What comes out this week of the series in the library, as a row of Home.

use pplay_base::{Calendar, tidy::Today};
use pplay_logic::calendar::{ComingSoon, ComingUp};
use pplay_logic::home::HomeShelf;

use crate::home::home_section;
use crate::prelude::*;
use crate::title::HasTitleMenu;

/// Home's row of them.
#[derive(PartialEq)]
pub struct ComingUpRow { pub coming: Vec<ComingUp> }

impl View for ComingUpRow {
    fn body(&self, _: &mut Cx) -> El {
        // The titles stay the same at midnight, and only these words change.
        let (now, calendar) = (Today::shared().start(), Calendar::viewers());
        home_section(tr!("Coming this week"), strip(for_each(self.coming.iter().cloned(), |one| one.id().to_owned(), |one| { let when = one.when(now, &calendar); ComingUpCard { coming: one, when }.el() })))
            .open(|| Places::shared().choose(Place::Calendar)).el()
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// - `when`: "Today"
struct ComingUpCard { coming: ComingUp, when: String }

impl View for ComingUpCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, episode) = (cx.theme(), cx.measures().poster(), &self.coming.episode);
        let poster = Poster { id: episode.title.clone(), r#type: episode.r#type.clone(), name: episode.name.clone(), poster: episode.poster.clone(), shape: PosterShape::Poster, ..Poster::default() };
        let (title, art) = (TitleRef::from(&poster), TitleRef::from(&poster));
        let label = vstack(6.0, els![
            PosterView::new(Some(title.clone())).size(size),
            vstack(1.0, els![
                text(self.when.as_str()).lettering(14.0, SemiBold).fg(theme.text).line_limit(1),
                text(self.coming.what()).lettering(13.0, Regular).fg(theme.muted).line_limit(1),
            ]).align(H::Leading),
        ]).align(H::Leading).width_at(size.w, H::Leading);
        title_card(title, move || TitlePicture::new(art.clone(), size).el(), label).preview(Some(poster.clone())).el().accessibility_label(self.coming.spoken(&self.when)).title_menu(&poster)
    }
}

/// Asks what is coming once the app is quiet, for Home's row. It shows nothing.
pub fn asks_what_is_coming() -> El {
    part(|_| {
        let core = Core::shared();
        let is_wanted = HomeShelf::shared().order.with(|order| order.shows_coming) && core.phase.get() == Phase::Ready && !core.is_offline.get() && MainWindow::shared().is_seen();
        empty().task_id((is_wanted, core.saved.with(|saved| saved.len())), move || async move {
            if is_wanted && core.saved.peek_with(|saved| !saved.is_empty()) { ComingSoon::shared().ask_when_quiet(core, || Places::shared().current() == Place::Calendar).await }
        })
    })
}
