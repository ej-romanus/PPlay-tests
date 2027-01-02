//! The one thing that speaks most for a title, as a line over its artwork.

use crate::prelude::*;
use pplay_logic::home::{Charts, Newness};
use pplay_logic::title::{Callout, CalloutFacts, CalloutTitle, TitlePage as Known};

/// Nothing for a title that nothing speaks for.
#[derive(Clone)]
pub struct CalloutLine {
    pub title: TitleRef,
    pub rating: Option<f64>,
    /// What its own page knows besides: its episodes, and when a film comes out. `None` on Home.
    pub page: Option<Rc<Known>>,
}

const SWAP: Animation = Animation::ease_out(0.2);

impl CalloutLine {
    pub fn new(title: TitleRef) -> CalloutLine { CalloutLine { title, rating: None, page: None } }
    /// What it says now.
    pub fn best(&self) -> Option<Callout> {
        let rank = Charts::shared().rank(&self.title.id, &self.title.r#type);
        if let Some(page) = &self.page { return page.callout(rank) }
        let about = CalloutFacts::shared().shown(&self.title.id);
        Callout::best(CalloutTitle {
            coming: None, rank, is_series: self.title.is_series(), episodes: &[],
            rating: self.rating, is_new: Newness::is_new(about.as_ref().and_then(|about| about.day.as_deref())), about: about.as_deref(),
        }, Date::now())
    }
}

impl View for CalloutLine {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, best) = (cx.theme(), self.best());
        // When a better one comes in late, it takes the place of the other.
        zstack(els![best.map(|best| {
            let sign = match best.icon() {
                Some(name) => icon(icon_of(name), 17.0),
                None => vstack(-2.0, els![text("TOP").lettering(8.0, Bold), text("10").lettering(13.0, Bold)]),
            };
            let words: Rc<str> = best.words().into();
            hstack(8.0, els![
                sign.fg(theme.on_accent).frame(25.0, 27.0).back(theme.accent, Shape::rounded(theme.corner.min(4.0))),
                text(words.clone()).lettering(15.0, SemiBold).fg(theme.hero_text),
            ]).text_up_to(TextSize::X_LARGE).says(Says { label: Some(words.clone()), is_whole: true, ..Says::default() }).transition(Transition::Opacity.timed(SWAP)).id(words)
        })]).align(Align::LEADING)
    }
}
