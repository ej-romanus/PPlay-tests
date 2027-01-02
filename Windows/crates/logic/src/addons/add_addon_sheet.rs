//! Looks at a link first, shows whose it is, and only then offers to add it.

use super::AddonCheck;
use crate::core::{Addon, Core, CoreCommand, NoticeKind, Url, Words};
use crate::settings::AddonLinks;
use crate::shell::Places;
use crate::title::NoticeWords;
use pplay_base::signal::Effect;
use pplay_base::words::InWords;
use pplay_base::{Signal, spawn, tr, untracked};
use std::cell::RefCell;
use std::rc::Rc;

/// What a button of the sheet does.
#[derive(Clone, Debug, PartialEq)]
pub enum AddonAct {
    /// Looks at what is in the field.
    Take,
    /// The sheet goes, and the lists of add-ons come.
    FindOne,
    Look,
    /// Asks for the account's add-ons once more.
    Refresh,
    /// - `instead_of`: the address of the one that goes.
    Add { instead_of: Option<String> },
    Open(Url),
    /// The sheet goes, and what they came from is back.
    Leave,
    Done,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddonLook { Main, Quiet, Word }

#[derive(Clone, Debug, PartialEq)]
pub struct AddonButton { pub text: String, pub act: AddonAct, pub look: AddonLook, pub is_on: bool }

/// What came of looking at the link.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AddonAnswer {
    /// "Looking for the add-on", beside a wheel.
    pub looks: Option<String>,
    /// The add-on, and the line below its name.
    pub card: Option<(Addon, Option<String>)>,
    pub message: Option<NoticeWords>,
}

pub struct AddAddon {
    core: &'static Core,
    places: &'static Places,
    pub link: Signal<String>,
    /// The link that was looked at last.
    asked: Signal<Option<String>>,
    is_nonsense: Signal<bool>,
    /// The field and the buttons wait.
    pub adds: Signal<bool>,
    /// Why the add-on wasn't added.
    pub problem: Signal<Option<String>>,
    /// Of a message with several, the ones after this.
    others: Signal<Vec<String>>,
    count: Signal<usize>,
    /// Something played before this sheet.
    played_before: bool,
    /// The address of the add-on that goes once the new one is there.
    replaced: RefCell<Option<String>>,
    follows: RefCell<Vec<Effect>>,
}

impl AddAddon {
    pub fn new(core: &'static Core, places: &'static Places) -> Rc<AddAddon> {
        core.send(CoreCommand::ForgetAddon {});
        let sheet = Rc::new(AddAddon {
            core, places, link: Signal::default(), asked: Signal::default(), is_nonsense: Signal::default(), adds: Signal::default(),
                problem: Signal::default(),
            others: Signal::default(), count: Signal::default(), played_before: untracked(|| core.gives_sources()), replaced: RefCell::default(),
                follows: RefCell::default(),
        });
        let follow = |act: fn(&Rc<AddAddon>)| {
            let sheet = Rc::downgrade(&sheet);
            Effect::new(move || if let Some(sheet) = sheet.upgrade() { act(&sheet) })
        };
        *sheet.follows.borrow_mut() = vec![follow(AddAddon::follow_link), follow(AddAddon::follow_notice), follow(AddAddon::follow_found)];
        sheet
    }

    /// One can also come from the add-on's own page while this is open.
    fn follow_link(self: &Rc<Self>) {
        let Some(chosen) = self.places.addon_link.get() else { return };
        untracked(|| {
            self.places.addon_link.set(None);
            self.take(&chosen);
        })
    }

    fn follow_notice(self: &Rc<Self>) {
        let Some(notice) = self.core.notice(NoticeKind::AddonNotChanged) else { return };
        untracked(|| {
            self.problem.set(Some(notice.why()));
            self.adds.set(false);
            self.replaced.take();
            self.core.drop_notice(NoticeKind::AddonNotChanged);
        })
    }

    fn follow_found(self: &Rc<Self>) {
        let Some(new) = self.core.addon_found.with(|found| found.as_ref().filter(|found| found.installed).map(|found| found.url.clone())) else { return };
        let Some(old) = self.replaced.take() else { return };
        untracked(|| {
            super::remove(self.core, &old);
            self.places.addon_moved(&old, &new);
        })
    }

    // What it says

    pub fn check(&self) -> AddonCheck {
        let setting_up = self.places.setting_up.get();
        self.core.addon_found.with(|found| self.core.addons.with(|own| AddonCheck::new(found.as_ref(), self.is_nonsense.get(), self.adds.get(), own,
            setting_up.as_deref())))
    }

    /// The first add-on with something to play is in.
    fn is_ready(&self, check: &AddonCheck) -> bool {
        matches!(check, AddonCheck::Added(_)) && !self.played_before && self.core.gives_sources() && self.others.with(Vec::is_empty)
    }

    pub fn head(&self) -> String {
        let count = self.count.get();
        if count > 1 { tr!("Add-on %@ of %@", count - self.others.with(Vec::len), count) } else { tr!("Add an add-on") }
    }

    pub fn answer(&self) -> AddonAnswer {
        let check = self.check();
        let is_ready = self.is_ready(&check);
        let message = |icon, title, text| Some(NoticeWords { icon, title, text });
        let card = |addon: &Addon, note: Option<String>| {
            let note = note.or_else(|| {
                let gives = Words::list(&addon.gives.iter().map(|gift| gift.name().in_sentence()).collect::<Vec<_>>());
                if gives.is_empty() { addon.description.clone() } else { Some(tr!("Gives you %@", gives)) }
            });
            Some((addon.clone(), note))
        };
        let (mut looks, mut shown, mut says) = (None, None, None);
        match &check {
            AddonCheck::Typing => {}
            AddonCheck::Looking => looks = Some(tr!("Looking for the add-on")),
            AddonCheck::Nonsense => says = message("info", tr!("That isn’t a link"), tr!("Copy the add-on’s whole link. It usually ends in manifest.json.")),
            AddonCheck::Silent => {
                says = message("info", tr!("Nothing answers there"), tr!("Check the link and your connection. The add-on may also be down for now."))
            }
            AddonCheck::NotAddon => {
                says = message("info", tr!("That link isn’t an add-on"),
                               tr!("Something answered, but there is no add-on on that page. Links to add-ons usually end in manifest.json."))
            }
            AddonCheck::Found(addon) => shown = card(addon, None),
            AddonCheck::Replaces(addon, _) => shown = card(addon, Some(tr!("You have this one already, with other settings."))),
            AddonCheck::NeedsSetup(addon) => {
                shown = card(addon, None);
                says = message("gear", tr!("Set it up first"),
                               tr!("This add-on has a page of its own for that. Choose Install there and come back, or copy its link and paste it here."))
            }
            AddonCheck::Here(addon) => shown = card(addon, Some(tr!("It’s one of your add-ons already"))),
            AddonCheck::Added(_) if is_ready => says = message("check", tr!("You’re ready"), tr!("Choose a film and press Play.")),
            AddonCheck::Added(addon) => says = message("check", tr!("%@ is ready", addon.name), tr!("It is asked from now on.")),
        }
        AddonAnswer { looks, card: shown, message: says }
    }

    /// What stands between the answer and the buttons.
    pub fn messages(&self) -> Vec<NoticeWords> {
        let problem = self.problem.get().map(|text| NoticeWords { icon: "info", title: tr!("It wasn’t added"), text });
        let waits = (self.check().can_add() && self.core.account.with(|account| account.addons_failed)).then(|| NoticeWords {
            icon: "info", title: tr!("Your account’s add-ons didn’t load"),
            text: tr!("The add-ons in your account haven't loaded yet. Try again once you are connected."),
        });
        problem.into_iter().chain(waits).collect()
    }

    pub fn buttons(&self) -> Vec<AddonButton> {
        let (check, adds, has_link) = (self.check(), self.adds.get(), self.link.with(|link| !link.is_empty()));
        let (has_failed, has_others) = (self.core.account.with(|account| account.addons_failed), self.others.with(|others| !others.is_empty()));
        let button = |text, act, look, is_on| AddonButton { text, act, look, is_on };
        let main = |text, act, is_on| button(text, act, AddonLook::Main, is_on);
        let add = |old: Option<&Addon>| AddonAct::Add { instead_of: old.map(|old| old.url.clone()) };
        let mut all = match &check {
            AddonCheck::Typing => {
                let mut all = vec![main(tr!("Check the link"), AddonAct::Take, has_link)];
                if !has_link { all.push(button(tr!("No link? Find one in the list"), AddonAct::FindOne, AddonLook::Word, true)) }
                all
            }
            AddonCheck::Looking => vec![main(tr!("Checking"), AddonAct::Look, false)],
            AddonCheck::Nonsense | AddonCheck::Silent | AddonCheck::NotAddon => vec![main(tr!("Check again"), AddonAct::Look, has_link)],
            AddonCheck::Found(_) | AddonCheck::Replaces(..) if has_failed => vec![main(tr!("Try again"), AddonAct::Refresh, true)],
            AddonCheck::Found(addon) => vec![main(tr!("Add %@", addon.name), add(None), !adds)],
            AddonCheck::Replaces(_, old) => {
                vec![main(tr!("Replace it"), add(Some(old)), !adds), button(tr!("Keep both"), add(None), AddonLook::Quiet, !adds)]
            }
            AddonCheck::NeedsSetup(addon) => addon.settings().map(|page| main(tr!("Open its page"), AddonAct::Open(page), true)).into_iter().collect(),
            AddonCheck::Added(_) if self.is_ready(&check) => {
                let back = self.places.waiting_title().map_or_else(|| tr!("Find something to watch"), |title| tr!("Back to %@", title.name));
                vec![main(back, AddonAct::Leave, true), button(tr!("Done"), AddonAct::Done, AddonLook::Quiet, true)]
            }
            AddonCheck::Here(_) | AddonCheck::Added(_) => {
                vec![if has_others { main(tr!("Next"), AddonAct::Next, true) } else { main(tr!("Done"), AddonAct::Done, true) }]
            }
        };
        if has_others && !check.is_done() { all.push(button(tr!("Leave this one out"), AddonAct::Next, AddonLook::Quiet, !adds)) }
        all
    }

    // What it does

    /// - Returns: the sheet goes.
    pub fn press(self: &Rc<Self>, act: &AddonAct, opens: impl FnOnce(&Url)) -> bool {
        match act {
            AddonAct::Take => { let link = self.link.peek(); self.take(&link) }
            AddonAct::FindOne => self.places.find_addons(),
            AddonAct::Look => self.look(),
            AddonAct::Refresh => self.core.refresh(),
            AddonAct::Add { instead_of } => self.add(instead_of.clone()),
            AddonAct::Open(page) => opens(page),
            AddonAct::Leave => self.places.leave_addons(),
            AddonAct::Done => {}
            AddonAct::Next => self.next(),
        }
        matches!(act, AddonAct::FindOne | AddonAct::Leave | AddonAct::Done)
    }

    /// What the viewer typed. What was known about the link before is gone with it.
    pub fn type_link(&self, text: &str) {
        if self.link.peek_with(|link| link == text) { return }
        self.link.set(text.to_owned());
        if self.asked.peek_with(|asked| asked.as_deref().is_some_and(|asked| asked != text)) { self.start_again() }
    }

    fn add(&self, instead_of: Option<String>) {
        self.problem.set(None);
        self.adds.set(true);
        *self.replaced.borrow_mut() = instead_of;
        self.core.send(CoreCommand::InstallAddon {});
    }

    /// One address, or a message with some in it.
    pub fn take(self: &Rc<Self>, text: &str) {
        let others = AddonLinks::all(text);
        self.count.set(others.len());
        let is_one = others.is_empty();
        self.others.put(others);
        if !is_one { return self.next() }
        self.link.set(text.trim().to_owned());
        self.look()
    }

    pub fn next(self: &Rc<Self>) {
        if self.others.peek_with(Vec::is_empty) { return }
        let mut first = String::new();
        self.others.update(|others| first = others.remove(0));
        self.link.set(first);
        self.look()
    }

    pub fn look(self: &Rc<Self>) {
        let text = self.link.peek();
        if text.is_empty() { return }
        self.start_again();
        self.asked.set(Some(text.clone()));
        let (sheet, finds) = (Rc::downgrade(self), self.core.run(CoreCommand::FindAddon { url: text.clone() }));
        spawn(async move {
            if finds.await.is_err() && let Some(sheet) = sheet.upgrade() { sheet.is_nonsense.set(sheet.asked.peek_with(|asked| *asked == Some(text))) }
        });
    }

    fn start_again(&self) {
        self.asked.set(None);
        self.is_nonsense.set(false);
        self.adds.set(false);
        self.replaced.take();
        self.problem.set(None);
        self.core.send(CoreCommand::ForgetAddon {});
    }
}

impl Drop for AddAddon { fn drop(&mut self) { self.core.send(CoreCommand::ForgetAddon {}) } }
