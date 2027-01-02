//! What plays from the device, as a row of Home while there is no connection.

use pplay_logic::downloads::{DownloadGroup, Downloads, ReadyRow as Listed};

use crate::home::{PlayBadge, home_section};
use crate::prelude::*;

/// A title's page can't load then, so all of a card plays.
#[derive(PartialEq)]
pub struct ReadyRow {
    /// Films or series alone.
    pub only: Option<HomeKind>,
}

impl View for ReadyRow {
    fn body(&self, _: &mut Cx) -> El {
        let groups = Listed::groups(&Downloads::shared().items(), self.only);
        if groups.is_empty() { return empty() }
        home_section(tr!("Ready without a connection"), strip(for_each(groups.into_iter().take(Listed::MOST), |group| group.id.clone(), |group| ReadyCard { group }.el()))).el()
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

struct ReadyCard { group: DownloadGroup }

impl View for ReadyCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size) = (cx.theme(), cx.measures().still());
        let (Some(first), Some(next)) = (self.group.items.first(), Listed::next(&self.group, Core::shared())) else { return empty() };
        let (title, about, spoken) = (next.title.clone(), next.about.clone(), tr!("Play %@", next.spoken_name()));
        let face = vstack(8.0, els![
            TitlePicture::new(next.pictured(), size).wide().shape(ArtShape::Still).anchor(unit(0.5, 0.3)).without_name().el().overlay(PlayBadge.el()),
            vstack(2.0, els![
                text(first.title.name.as_str()).lettering(15.0, SemiBold).fg(theme.text).line_limit(1),
                text(Listed::line(&self.group, next)).lettering(13.0, Regular).fg(theme.muted).line_limit(1),
                // The next card's words begin right after the picture.
            ]).align(H::Leading).text_align(H::Leading).pad_trailing(10.0),
        ]).align(H::Leading).width_at(size.w, H::Leading);
        PlainPress::LIFT.button(move || Stage::shared().play(&title, PlayWishes { about: Some(about.clone()), from_start: false }, Core::shared()), face)
            .says(Says { label: Some(spoken.into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    }
}
