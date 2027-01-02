//! Everything a friend needs to start, in one message.

use rustc_hash::FxHashSet;

use pplay_logic::settings::Invitation;

use crate::home::home_section;
use crate::prelude::*;

/// Everything a friend needs to start, in one message.
pub struct SharePage { pub go_back: Option<Act> }

impl View for SharePage {
    fn body(&self, cx: &mut Cx) -> El {
        let (left, is_copied, slot) = (cx.state(FxHashSet::<String>::default), cx.state(|| false), cx.task_slot());
        let addons = Core::shared().addons.get();
        let (can, cannot) = Invitation::own(&addons);
        let included: Vec<String> = can.iter().filter(|addon| !left.with(|set| set.contains(&addon.url))).map(|addon| addon.url.clone()).collect();
        let touch_page = Url::parse(&format!("{}/releases/tag/ipad-1397", Invitation::MAC_PAGE)).unwrap_or_else(|_| Url::parse(Invitation::MAC_PAGE).expect("MAC_PAGE is a valid URL"));
        let invitation = Invitation { addons: included, touch_page };
        let text_to_copy = invitation.text();

        let lead = if can.is_empty() {
            tr!("One message with where to get PPlay for a Mac, iPad or iPhone, and how to start. Your account and what you watch aren’t in it.")
        } else {
            tr!("One message with where to get PPlay for a Mac, iPad or iPhone, how to start, and your add-ons. Your account and what you watch aren’t in it.")
        };
        let send = ThemeButton::new(ButtonLook::Main).height(50.0).padding(18.0).button(move || {
            pplay_window::copy(&text_to_copy);
            is_copied.set(true);
            announce(&tr!("Copied"));
            slot.start(async move { seconds(2.0).await; is_copied.set(false) });
        }, caption(if is_copied.get() { tr!("Copied") } else { tr!("Send it to a friend") }, if is_copied.get() { Icon::Check } else { Icon::Send }, 22.0)).in_margins();

        let addon_card = (!can.is_empty()).then(|| {
            let rows = can.iter().map(|addon| {
                let (url_get, url_set) = (addon.url.clone(), addon.url.clone());
                let bind = Bind::new(move || !left.with(|set| set.contains(&url_get)), move |on| left.update(|set| {
                    if on { set.remove(&url_set); } else { set.insert(url_set.clone()); }
                }));
                switch_line(bind, line_words(addon.name.clone(), addon.url.clone())).id(addon.url.clone())
            });
            home_section(tr!("Add-ons in it"), card(ruled(rows))).el()
        });

        let held_note = (!cannot.is_empty()).then(|| {
            let names: Vec<String> = cannot.iter().map(|addon| addon.name.clone()).collect();
            let title = if cannot.len() == 1 { tr!("%@ stays here", cannot[0].name) } else { tr!("%@ stay here", Words::list(&names)) };
            message(Icon::Lock, title, tr!("What you filled in, such as a key of yours, can be in the address. A friend sets these up with their own.")).in_margins()
        });

        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Share PPlay"), els![
            remark(lead),
            send,
            addon_card,
            held_note,
        ]) }.el()
    }
}
