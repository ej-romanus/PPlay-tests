//! What tells of the downloads outside their page. How fast they come in belongs to the downloads' logic.

use pplay_logic::downloads::{DownloadSign, Downloads};

use crate::prelude::*;

/// A ring that fills around the viewer's picture or a button while something downloads, and a dot where one failed.
pub struct DownloadMark {
    /// The ring's.
    pub size: f64,
    /// What it lies on, which cuts the dot out.
    pub ground: Option<Tone>,
}

impl View for DownloadMark {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, sign, is_still) = (cx.theme(), Downloads::shared().sign.get(), cx.reduces_motion());
        zstack(match sign {
            DownloadSign::None => els![],
            DownloadSign::Moving { tenths, .. } => els![
                Shape::Circle.stroke(theme.faint(0.22), Line::new(2.5)),
                Shape::Circle.stroke(theme.ink, Line::round(2.5)).trim(0.0, tenths as f64 / 10.0).rotation(-90.0),
            ],
            DownloadSign::Failed(_) => els![
                Shape::Circle.fill(theme.accent).frame(9.0, 9.0).padding(2.0).back(self.ground.unwrap_or(theme.background), Shape::Circle).fill_all(Align::TOP_TRAILING),
            ],
        }).frame(self.size, self.size).animation((!is_still).then_some(Animation::ease_out(0.25)), sign).allows_hit_testing(false).accessibility_hidden(true)
    }
}

/// Downloads in a menu, with how they stand. A menu is made when it opens, so nothing else follows them.
pub fn downloads_item(act: impl Fn() + 'static) -> MenuItem {
    let name = tr!("Downloads");
    MenuItem::new(Downloads::shared().sign.peek().words().map_or_else(|| name.clone(), |words| format!("{name}, {words}")), act).icon(icon(Icon::Drop, 18.0))
}

/// The button that leads to them.
pub struct DownloadsButton { pub act: Act }

impl View for DownloadsButton {
    fn body(&self, _: &mut Cx) -> El {
        let act = self.act.clone();
        icon_button(tr!("Downloads"), Icon::Drop, 24.0, move || act()).overlay(DownloadMark { size: 36.0, ground: None })
            .accessibility_value(Downloads::shared().sign.get().words().unwrap_or_default())
    }
}
