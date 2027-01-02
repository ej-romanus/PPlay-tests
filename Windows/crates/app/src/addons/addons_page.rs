//! The viewer's add-ons.

use crate::prelude::*;
use crate::shell::follow;

pub struct AddonsPage {
    /// `None` below the bar at the top, where this is a place of its own.
    pub go_back: Option<Act>,
}

impl View for AddonsPage {
    fn body(&self, cx: &mut Cx) -> El {
        let core = Core::shared();
        let (addons, has_failed) = (core.addons.get(), core.account.get().addons_failed);
        // Someone who has none that plays much has no link to one either.
        let is_new = !core.gives_sources();
        // No room beside the page's name.
        let is_stacked = cx.measures().kind() == MeasuresKind::Phone || cx.text_size().is_accessibility();
        let buttons = buttons(is_stacked, is_new, has_failed);
        let (beside, below) = if is_stacked { (None, Some(vstack(10.0, buttons).in_margins())) } else { (Some(hstack(10.0, buttons)), None) };
        NamedPage { go_back: self.go_back.clone(), aside: beside, ..NamedPage::new(tr!("Add-ons"), els![
            below,
            (!is_new || has_failed).then(|| card(els![row_line(tr!("Find add-ons")).icon(Icon::Search).button(|| follow(SettingsStep::Shop))])),
            has_failed.then(|| message(Icon::Info, tr!("Your account’s add-ons didn’t load"), tr!("These are the ones on this device. You can change them once your account’s have loaded.")).in_margins()),
            (!addons.is_empty()).then(|| card(ruled(addons.iter().map(|addon| {
                let address = addon.url.clone();
                addon_line(addon).press_button(move || follow(SettingsStep::Addon(address.clone()))).id(addon.url.clone())
            })))),
            remark(tr!("Add-ons come from other people. Add only what you trust.")),
        ]) }.el()
    }
}

fn buttons(is_stacked: bool, is_new: bool, has_failed: bool) -> Vec<El> {
    let style = |look| if is_stacked { ThemeButton::new(look).fills() } else { ThemeButton::new(look).height(46.0).padding(18.0) };
    if has_failed {
        // None can be added before that.
        return els![style(ButtonLook::Main).button(|| Core::shared().refresh(), text(tr!("Try again")))]
    }
    if !is_new { return els![style(ButtonLook::Main).button(|| Places::shared().add_addon(None), caption(tr!("Add an add-on"), Icon::Plus, 22.0))] }
    els![
        style(ButtonLook::Main).button(|| follow(SettingsStep::Shop), caption(tr!("Find add-ons"), Icon::Search, 22.0)),
        style(ButtonLook::Quiet).button(|| Places::shared().add_addon(None), text(tr!("Add an add-on"))),
    ]
}

fn addon_line(addon: &Addon) -> El {
    let addon = addon.clone();
    part(move |cx| {
        let (theme, is_large) = (cx.theme(), cx.text_size().is_accessibility());
        let gives = addon.gives_text();
        let fixed = || text(tr!("Built in")).lettering(14.0, Regular).fg(theme.muted);
        hstack(13.0, els![
            addon_tile(&addon.name, addon.shown_logo().cloned(), 44.0),
            vstack(2.0, els![
                text(addon.name.clone()).lettering(16.0, SemiBold).fg(theme.text),
                (!gives.is_empty()).then(|| text(gives).lettering(14.0, Regular).fg(theme.muted)),
                (addon.fixed && is_large).then(fixed),
            ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
            (addon.fixed && !is_large).then(fixed),
            icon(Icon::Right, 16.0).fg(theme.muted),
        ]).pad_x(14.0).pad_y(10.0).min_height(72.0).content_shape(Shape::RECT)
    })
}
