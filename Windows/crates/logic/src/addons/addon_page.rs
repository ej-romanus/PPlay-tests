//! What one add-on is and does, its settings, and the way to be rid of it.

use crate::core::{AccountState, Addon, Core, TypeName, Url};
use crate::shell::Places;
use pplay_base::{Signal, TaskSlot, exec, tr};
use std::cell::RefCell;
use std::rc::Rc;

pub struct AddonPage {
    core: &'static Core,
    address: String,
    /// It leaves the list before the page is gone.
    last: RefCell<Option<Addon>>,
    /// Its link was copied a moment ago.
    pub is_copied: Signal<bool>,
    forgets: TaskSlot,
}

impl AddonPage {
    pub fn new(core: &'static Core, address: &str) -> Rc<AddonPage> {
        Rc::new(AddonPage { core, address: address.to_owned(), last: RefCell::default(), is_copied: Signal::default(), forgets: TaskSlot::new() })
    }

    pub fn addon(&self) -> Option<Addon> {
        let addon = self.core.addons.with(|addons| addons.iter().find(|one| one.url == self.address).cloned());
        if addon.is_some() { self.last.replace(addon.clone()); }
        addon.or_else(|| self.last.borrow().clone())
    }

    pub fn name(&self) -> String { self.addon().map_or_else(|| tr!("Add-on"), |addon| addon.name) }

    /// What it gives, its version and what it works for, each with its name.
    pub fn lines(addon: &Addon) -> Vec<(String, String)> {
        let (gives, types) = (addon.gives_text(), TypeName::list(&addon.types));
        let mut lines = Vec::with_capacity(3);
        if !gives.is_empty() { lines.push((tr!("Gives you"), gives)) }
        lines.push((tr!("Version"), addon.version.clone()));
        if !types.is_empty() { lines.push((tr!("Works for"), types)) }
        lines
    }

    /// Where it is set up. `None` for one without settings.
    pub fn page(addon: &Addon) -> Option<Url> { if addon.configurable { addon.settings() } else { None } }

    pub fn set_up_words() -> String { tr!("Set it up") }

    /// Before its page opens, so that the link that comes back takes this one's place.
    pub fn sets_up(addon: &Addon, places: &Places) { places.setting_up.set(Some(addon.url.clone())) }

    // Whoever set it up with a key would have to do all of that again without its link.

    pub fn copy_words(&self) -> String { if self.is_copied.get() { tr!("Copied") } else { tr!("Copy its link") } }

    /// Below the line that copies. Empty for one whose link anybody may have.
    pub fn copy_note(addon: &Addon) -> String { if addon.is_shareable() { String::new() } else { tr!("It can hold a key of yours. Don’t pass it on.") } }

    /// Once the link is where things are pasted from.
    pub fn copied(self: &Rc<Self>) {
        self.is_copied.set(true);
        let page = Rc::downgrade(self);
        self.forgets.start(async move {
            exec::seconds(2.0).await;
            if let Some(page) = page.upgrade() { page.is_copied.set(false) }
        });
    }

    /// The button, the question, and what stands below that. `None` for one that is built in.
    pub fn removal(&self, addon: &Addon) -> Option<(String, String, String)> {
        if addon.fixed { return None }
        let text = if self.core.account.with(|account| account.state == AccountState::SignedIn) {
            tr!("It goes from your account, so from your other devices too. Copy its link first if you may want it back.")
        } else { tr!("Copy its link first if you may want it back.") };
        Some((tr!("Remove %@", addon.name), tr!("Remove %@?", addon.name), text))
    }

    /// The page goes with it.
    pub fn remove(&self, addon: &Addon) { super::remove(self.core, &addon.url) }
}
