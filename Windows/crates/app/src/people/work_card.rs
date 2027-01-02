//! A film or series that someone made, with its year.

use crate::prelude::*;
use crate::title::HasTitleMenu;

pub struct WorkCard {
    pub poster: Poster,
    /// In place of the year.
    pub note: Option<String>,
}

impl View for WorkCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, title) = (cx.theme(), cx.measures().poster(), TitleRef::from(&self.poster));
        let facts = self.note.clone().or_else(|| self.poster.release.clone());
        let label = vstack(6.0, els![
            PosterView::new(Some(title.clone())).size(size),
            facts.as_deref().map(|facts| text(facts).lettering(14.0, SemiBold).fg(theme.muted).line_limit(1)),
        ]).align(H::Leading);
        let spoken = [Some(self.poster.name.clone()), facts].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let art = title.clone();
        title_card(title, move || TitlePicture::new(art.clone(), size).el(), label).preview(Some(self.poster.clone())).el().accessibility_label(spoken).title_menu(&self.poster)
    }
}
