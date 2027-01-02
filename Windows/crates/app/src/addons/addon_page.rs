//! What one add-on is and does, its settings, and the way to be rid of it.

use crate::prelude::*;
use pplay_logic::core::TypeName;

/// What one add-on is and does, its settings, and the way to be rid of it.
pub struct AddonPage { pub address: String, pub go_back: Option<Act> }

impl View for AddonPage {
    fn body(&self, cx: &mut Cx) -> El {
        let core = Core::shared();
        // It leaves the list before the page is gone.
        let last = cx.keep(|| std::cell::RefCell::new(None::<Addon>));
        let addon = core.addons.get().iter().find(|one| one.url == self.address).cloned();
        if addon.is_some() { last.replace(addon.clone()); }
        let addon = addon.or_else(|| last.borrow().clone());
        let name = addon.as_ref().map_or_else(|| tr!("Add-on"), |addon| addon.name.clone());
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(name, addon.map_or_else(Vec::new, |addon| self.about(cx, &addon))) }.el()
    }
}

impl AddonPage {
    fn about(&self, cx: &mut Cx, addon: &Addon) -> Vec<El> {
        let (theme, asks_to_remove) = (cx.theme(), cx.state(|| false));
        let (gives, types) = (addon.gives_text(), TypeName::list(&addon.types));
        let page = if addon.configurable { addon.settings() } else { None };
        let (address, remove, go_back) = (addon.url.clone(), addon.url.clone(), self.go_back.clone());
        let name = addon.name.clone();
        els![
            hstack(15.0, els![
                addon_tile(&addon.name, addon.shown_logo().cloned(), 64.0),
                addon.description.clone().map(|words| text(words).lettering(16.0, Regular).line_spacing(2.0).fg(theme.muted).fixed(false, true)),
            ]).in_margins(),
            card(ruled([
                (!gives.is_empty()).then(|| info_line(tr!("Gives you"), gives)),
                Some(info_line(tr!("Version"), addon.version.clone())),
                (!types.is_empty()).then(|| info_line(tr!("Works for"), types)),
            ].into_iter().flatten())),
            (page.is_some() || !addon.fixed).then(|| card(ruled([
                page.map(|page| row_line(tr!("Set it up")).icon(Icon::Gear).button(move || {
                    Places::shared().setting_up.set(Some(address.clone()));
                    open_url(&page);
                })),
                (!addon.fixed).then(|| CopyLine { addon: addon.clone() }.el()),
            ].into_iter().flatten()))),
            (!addon.fixed).then(|| ThemeButton::new(ButtonLook::Quiet).fills().button(move || asks_to_remove.set(true), text(tr!("Remove %@", addon.name)).fg(theme.ink))
                .in_margins().dialog(asks_to_remove.bind(), move || {
                    let (address, go_back) = (remove.clone(), go_back.clone());
                    Dialog::new(tr!("Remove %@?", name))
                        .message(if Core::shared().account.peek().state == AccountState::SignedIn { tr!("It goes from your account, so from your other devices too. Copy its link first if you may want it back.") }
                            else { tr!("Copy its link first if you may want it back.") })
                        .button(tr!("Remove"), ButtonRole::Destructive, move || {
                            if let Some(url) = pplay_logic::core::address(&address) { Core::shared().send(CoreCommand::RemoveAddon { url }) }
                            if let Some(back) = &go_back { back() }
                        })
                })),
        ]
    }
}

/// Whoever set it up with a key would have to do all of that again without its link.
struct CopyLine { addon: Addon }

impl View for CopyLine {
    fn body(&self, cx: &mut Cx) -> El {
        let (is_copied, slot, address) = (cx.state(|| false), cx.task_slot(), self.addon.url.clone());
        row_line(if is_copied.get() { tr!("Copied") } else { tr!("Copy its link") }).icon(if is_copied.get() { Icon::Check } else { Icon::Link })
            .note(if self.addon.is_shareable() { String::new() } else { tr!("It can hold a key of yours. Don’t pass it on.") }).opens(false)
            .button(move || {
                pplay_window::copy_privately(&address);
                is_copied.set(true);
                announce(&tr!("Copied"));
                slot.start(async move { seconds(2.0).await; is_copied.set(false) });
            })
    }
}
