//! A title of the viewer's, and pages full of posters.

use crate::prelude::*;
use crate::title::{HasTitleMenu, MenuWishes};
use pplay_logic::library::{Keeping, PosterGrid};

/// A title of the viewer's with how far they are.
#[derive(Clone)]
pub struct KeptPoster {
    pub title: KeptTitle,
    pub size: Size,
    /// Before it opens.
    pub on_open: Option<Act>,
    /// Begins to pick several, with this one. Only the library's page can.
    pub select: Option<Act>,
}

impl KeptPoster {
    pub fn new(title: KeptTitle, size: Size) -> KeptPoster { KeptPoster { title, size, on_open: None, select: None } }
}

impl View for KeptPoster {
    fn body(&self, _: &mut Cx) -> El {
        let (kept, size, shown) = (&self.title, self.size, TitleRef::from(&self.title));
        let (poster, is_forgotten) = (Poster::from(kept), kept.is_forgotten());
        let is_marked = Keeping::shared().marking.with(|marking| marking.contains(&kept.id));
        let label = PosterView::new(Some(shown.clone())).size(size).line(kept.shown_part()).el()
            .overlay_at(Align::TOP, KeptMarks { title: kept.clone(), is_marked }.el().frame(size.w, size.h));
        let pictured = shown.clone();
        let card = title_card(shown, move || TitlePicture::new(pictured.clone(), size).el(), label).preview(Some(poster.clone()));
        let card = match self.on_open.clone() { Some(act) => card.on_open(move || act()), None => card };
        let (forgets, removes) = (kept.clone(), kept.clone());
        let (forget, remove) = (Rc::new(move || Keeping::shared().forget(forgets.listed(), Core::shared())) as Act, Rc::new(move || Keeping::shared().remove(removes.listed(), None, Core::shared())) as Act);
        let actions = [(kept.progress > 0.0).then(|| (tr!("Start from the beginning next time").into(), forget.clone())), Some((tr!("Remove from library").into(), remove))].into_iter().flatten().collect();
        let wishes = MenuWishes { forget: (kept.progress > 0.0 && !is_forgotten).then_some(forget), select: self.select.clone(), is_kept: true, begun: None };
        card.title_menu_with(&poster, wishes).says(Says { value: Some(kept.spoken_place().into()), actions, ..Says::default() })
    }
}

/// What lies on such a poster.
struct KeptMarks {
    title: KeptTitle,
    /// They just marked it as watched.
    is_marked: bool,
}

impl View for KeptMarks {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let veil = theme.veil(0.7);
        zstack(els![
            self.title.news().map(|words| poster_badge(words).fill_all(Align::TOP_LEADING)),
            done_check(self.title.is_seen() || self.is_marked, move || {
                icon(Icon::Check, 17.0).fg(Tone::WHITE).flex(Flexible { min_w: Some(28.0), min_h: Some(28.0), ..flexible() }).back(veil, Shape::Circle).padding(6.0)
            }).fill_all(Align::TOP_TRAILING),
        ]).text_up_to(TextSize::XX_LARGE).allows_hit_testing(false).accessibility_hidden(true)
    }
}

/// A page full of posters, as many beside each other as fit.
#[track_caller]
pub fn poster_grid(grid: PosterGrid, between: f64, posters: Vec<El>) -> El {
    lazy_vgrid(Columns::Fixed(vec![grid.poster.w; grid.columns].into()), grid.gap, between, posters).align(H::Leading)
}
