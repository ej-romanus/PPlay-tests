//! Which episodes of a season can be downloaded together.

use pplay_logic::downloads::{DownloadGetter, DownloadWords, Downloads};
use crate::prelude::*;
use pplay_logic::core::Episode;
use pplay_logic::title::{Season, SeasonOffer};

/// Beside a season's name: asks which of its episodes to download, and says how many still need a source.
#[derive(Clone)]
pub struct SeasonDownloadButton {
    pub season: Season,
    pub next: Option<String>,
    /// The id of the series.
    pub title: String,
    pub download: Rc<dyn Fn(Vec<Episode>)>,
    /// How far the icon's room for a finger goes out into the margin, so that the icon itself ends there.
    pub outset: f64,
}

impl View for SeasonDownloadButton {
    fn body(&self, cx: &mut Cx) -> El {
        let (getter, theme, is_offline, is_asking, offers) = (DownloadGetter::shared(), cx.theme(), cx.is_offline(), cx.state(|| false), cx.state(Vec::<SeasonOffer>::new));
        let left = getter.left(&self.title);
        if left > 0 {
            let title = self.title.clone();
            return hstack(7.0, els![text(DownloadWords::finding(left, is_offline)).lettering(14.0, SemiBold).monospaced_digit(), icon(Icon::Close, 15.0)]).fg(theme.muted).min_height(44.0)
                .press_button(move || getter.stop(&title)).accessibility_hint(tr!("Stops looking"))
        }
        if !SeasonOffer::is_offered(&self.season) { return empty() }
        let (me, asked) = (self.clone(), self.clone());
        // The store changes every second while something comes in, so it is only looked at now.
        let ask = move || {
            offers.set(SeasonOffer::all(&me.season, me.next.as_deref(), |episode| pplay_base::untracked(|| {
                Downloads::shared().items().iter().any(|one| one.title.id == me.title && one.title.video.as_ref() == Some(&episode.id))
            })));
            is_asking.set(true);
        };
        icon_button(tr!("Download episodes"), Icon::Drop, 22.0, ask).fg(theme.text).pad_trailing(-self.outset).dialog(is_asking.bind(), move || {
            let offers = offers.peek();
            let (title, words) = SeasonOffer::question(&asked.season, &offers);
            let leave = SeasonOffer::leave(&offers);
            offers.into_iter().fold(Dialog::new(title).message(words), |question, offer| {
                let download = asked.download.clone();
                question.button(offer.name, ButtonRole::Usual, move || download(offer.episodes.clone()))
            }).button(leave, ButtonRole::Cancel, || {})
        })
    }
}
