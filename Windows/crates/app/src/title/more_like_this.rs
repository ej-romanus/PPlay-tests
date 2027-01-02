//! What is most like a title, at the end of its page.

use crate::prelude::*;
use crate::title::HasTitleMenu;
use pplay_logic::title::{AlikeLibrary, AlikeTitle, MoreLikeThis as Alike, TitlePage as Known};

/// Films or series that are most like this one, without those that the viewer has seen or begun. Left out when there are too few.
pub struct MoreLikeThis { pub page: Rc<Known> }

impl View for MoreLikeThis {
    fn body(&self, cx: &mut Cx) -> El {
        let (measures, found, core) = (cx.measures(), cx.state(Vec::<Poster>::new), Core::shared());
        let size = measures.poster();
        let shown: Vec<Poster> = if found.with(Vec::is_empty) { vec![] } else { let seen = core.seen_titles(); found.with(|found| Alike::shown(found, &seen).into_iter().cloned().collect()) };
        let page = self.page.clone();
        let genres = page.details().map(|details| details.genres.clone()).unwrap_or_default();
        let gap = if measures.kind() == MeasuresKind::Phone { 13.0 } else { 14.0 };
        let has_some = !shown.is_empty();
        let row = has_some.then(|| strip_out(0.0, Some(size.w), for_each(shown, |poster| poster.id.clone(), |poster| poster_card(&poster, size).title_menu(&poster))));
        // Also there while it is empty, or nothing would ask.
        vstack(gap, els![has_some.then(|| row_head(tr!("More like this"))), row]).align(H::Leading).pad_top(if has_some { 30.0 } else { 0.0 })
            .task_id((page.title.id.clone(), genres, core.is_offline.get()), move || {
                let page = page.clone();
                async move {
                    let Some(like) = page.details().map(|details| AlikeTitle::of(&page.title, details)) else { return };
                    let known: Vec<Poster> = core.board.peek().iter().flat_map(|row| row.items.iter().cloned()).collect();
                    let now = AlikeLibrary::shared().titles(&like, &known).await;
                    if !now.is_empty() { found.set(now) }
                }
            })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.page, &other.page) }
}
