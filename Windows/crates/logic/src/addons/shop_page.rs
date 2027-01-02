//! Add-ons that can be added, from the lists that the viewer's own add-ons have. A tap looks at one first, as its link would.

use crate::core::{Core, CoreCommand, Gift, LoadState, Shop, ShopItem};
use crate::shell::{Places, SettingsStep};
use crate::title::NoticeWords;
use pplay_base::signal::Effect;
use pplay_base::{Signal, spawn, tr, untracked};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// What stands below the chips.
#[derive(Clone, Debug, PartialEq)]
pub enum ShopContent {
    Loading,
    /// None of the viewer's add-ons has a list. A button adds one with its link.
    NoList(NoticeWords),
    /// It can be asked again, and a link can be typed in.
    Failed(NoticeWords),
    Nothing(NoticeWords),
    /// What fits.
    Items(Vec<ShopItem>),
}

pub struct ShopPage {
    core: &'static Core,
    places: &'static Places,
    pub text: Signal<String>,
    pub gift: Signal<Option<Gift>>,
    /// None of the viewer's add-ons has such a list.
    has_none: Signal<bool>,
    was_offline: Cell<bool>,
    follows: RefCell<Vec<Effect>>,
}

impl ShopPage {
    pub fn new(core: &'static Core, places: &'static Places) -> Rc<ShopPage> {
        let page = Rc::new(ShopPage {
            core, places, text: Signal::default(), gift: Signal::default(), has_none: Signal::default(), was_offline: Cell::new(core.is_offline.peek()),
                follows: RefCell::default(),
        });
        let follow = |act: fn(&Rc<ShopPage>)| {
            let page = Rc::downgrade(&page);
            Effect::new(move || if let Some(page) = page.upgrade() { act(&page) })
        };
        *page.follows.borrow_mut() = vec![follow(ShopPage::follow_gift), follow(ShopPage::follow_connection)];
        page.appears();
        page
    }

    /// Each time it comes on screen.
    pub fn appears(self: &Rc<Self>) { if self.core.shop.peek_with(Option::is_none) { self.open(None) } }

    /// It goes from the screen. An add-on's own page or another place only hides this one.
    pub fn disappears(&self) {
        let holds = |steps: &Signal<Vec<SettingsStep>>| steps.peek_with(|steps| steps.contains(&SettingsStep::Shop));
        if !holds(&self.places.addons) && !holds(&self.places.settings) { self.core.send(CoreCommand::CloseShop {}) }
    }

    fn follow_gift(self: &Rc<Self>) {
        if let Some(wanted) = self.places.shop_gift.get() {
            untracked(|| {
                self.places.shop_gift.set(None);
                self.gift.set(Some(wanted));
            })
        }
        // Nothing in this list gives what was asked for, and its chip isn't there to turn that off.
        let Some(gift) = self.gift.get() else { return };
        let lacks = self.core.shop.with(|shop| shop.as_ref().is_some_and(|shop| shop.state == LoadState::Ready && !shop.gifts().contains(&gift)));
        if lacks { untracked(|| self.gift.set(None)) }
    }

    fn follow_connection(self: &Rc<Self>) {
        let is_offline = self.core.is_offline.get();
        if self.was_offline.replace(is_offline) && !is_offline
            && self.core.shop.peek_with(|shop| shop.as_ref().is_some_and(|shop| shop.state == LoadState::Failed)) {
            untracked(|| self.ask_again())
        }
    }

    fn selected(&self) -> Option<String> { self.core.shop.peek_with(|shop| shop.as_ref()?.lists.iter().find(|list| list.selected).map(|list| list.id.clone())) }

    pub fn ask_again(self: &Rc<Self>) { self.open(self.selected()) }

    /// For the pull that asks everything again.
    pub async fn refresh(self: Rc<Self>) { self.core.refresh_and_wait(self.clone().ask(self.selected())).await }

    pub fn open(self: &Rc<Self>, list: Option<String>) { spawn(self.clone().ask(list)); }

    async fn ask(self: Rc<Self>, list: Option<String>) {
        let answer = self.core.run(CoreCommand::OpenShop { list }).await;
        self.has_none.set(answer.is_err() && self.core.shop.peek_with(Option::is_none));
    }

    /// A tap on a list's chip.
    pub fn choose(self: &Rc<Self>, list: &str) {
        self.gift.set(None);
        if self.selected().as_deref() != Some(list) { self.open(Some(list.to_owned())) }
    }

    /// A tap on a chip with what they give, which also turns it off.
    pub fn tap(&self, gift: Gift) { self.gift.set(Some(gift).filter(|gift| self.gift.peek() != Some(*gift))) }

    /// The field and the way to a link are there.
    pub fn can_search(&self) -> bool { self.core.shop.with(|shop| shop.as_ref().is_some_and(|shop| shop.state == LoadState::Ready)) }

    /// The chips of the lists, with their ids, and those of what they give. Neither is there for just one.
    #[expect(clippy::type_complexity)]
    pub fn chips(&self) -> (Vec<(String, String, bool)>, Vec<(Gift, String, bool)>) {
        let (shop, now) = (self.core.shop.get(), self.gift.get());
        let Some(shop) = shop else { return Default::default() };
        let (lists, gifts) = (&shop.lists, shop.gifts());
        (if lists.len() > 1 { lists.iter().map(|list| (list.id.clone(), Shop::name(list), list.selected)).collect() } else { vec![] },
         if gifts.len() > 1 { gifts.into_iter().map(|gift| (gift, gift.name(), now == Some(gift))).collect() } else { vec![] })
    }

    pub fn content(&self) -> ShopContent {
        let shop: Option<Arc<Shop>> = self.core.shop.get();
        let notice = |icon, title, text| NoticeWords { icon, title, text };
        let nothing = || ShopContent::Nothing(notice("puzzle", tr!("Nothing here"), tr!("No add-on in this list fits. Try another word or another list.")));
        let Some(shop) = shop else {
            if !self.has_none.get() { return ShopContent::Loading }
            return ShopContent::NoList(notice("puzzle", tr!("No list to look through"),
                tr!("None of your add-ons has a list of others. You can still add one with its link.")));
        };
        match shop.state {
            LoadState::Waiting | LoadState::Loading => ShopContent::Loading,
            LoadState::Failed if self.core.is_offline.get() => {
                ShopContent::Failed(notice("cloud", tr!("You’re offline"), tr!("It comes in as soon as you’re online again.")))
            }
            LoadState::Failed => ShopContent::Failed(notice("refresh", tr!("This list didn’t load"), tr!("It may be busy, or your connection may be weak."))),
            LoadState::Empty => nothing(),
            LoadState::Ready => {
                let gift = self.gift.get();
                let items: Vec<ShopItem> = self.text.with(|text| shop.items(text, gift).into_iter().cloned().collect());
                if items.is_empty() { nothing() } else { ShopContent::Items(items) }
            }
        }
    }

    pub fn remark() -> String { tr!("Other people make these add-ons, and nobody at PPlay has checked them. Add only what you trust.") }

    /// A tap on an add-on: its page if it is one of the viewer's, and otherwise the sheet that looks at it.
    /// - Returns: the page to go to.
    pub fn tap_item(&self, item: &ShopItem) -> Option<SettingsStep> {
        if item.installed { return Some(SettingsStep::Addon(item.addon.url.clone())) }
        self.places.add_addon(Some(item.addon.url.clone()));
        None
    }

    /// "Added", at the end of its line.
    pub fn mark(item: &ShopItem) -> Option<String> { item.installed.then(|| tr!("Added")) }

    pub fn hint() -> String { tr!("Looks at it before you add it") }
}
