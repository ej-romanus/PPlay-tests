//! The viewer's add-ons.

use crate::core::{Addon, Core};
use crate::title::NoticeWords;
use pplay_base::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddonsButton {
    TryAgain,
    /// - `is_main`: it is the one that stands out.
    Find { is_main: bool },
    Add { is_main: bool },
}

impl AddonsButton {
    pub fn name(self) -> String {
        match self {
            AddonsButton::TryAgain => tr!("Try again"),
            AddonsButton::Find { .. } => tr!("Find add-ons"),
            AddonsButton::Add { .. } => tr!("Add an add-on"),
        }
    }
}

pub struct AddonsPage;

impl AddonsPage {
    /// Someone who has none that plays much has no link to one either.
    fn is_new(core: &Core) -> bool { !core.gives_sources() }

    fn has_failed(core: &Core) -> bool { core.account.with(|account| account.addons_failed) }

    /// Beside the page's name, or below it where there is no room.
    pub fn buttons(core: &Core) -> Vec<AddonsButton> {
        // None can be added before that.
        if AddonsPage::has_failed(core) { return vec![AddonsButton::TryAgain] }
        if AddonsPage::is_new(core) { vec![AddonsButton::Find { is_main: true }, AddonsButton::Add { is_main: false }] }
            else { vec![AddonsButton::Add { is_main: true }] }
    }

    /// The lists of add-ons have a line of their own.
    pub fn has_shop_line(core: &Core) -> bool { !AddonsPage::is_new(core) || AddonsPage::has_failed(core) }

    pub fn message(core: &Core) -> Option<NoticeWords> {
        AddonsPage::has_failed(core).then(|| NoticeWords {
            icon: "info", title: tr!("Your account’s add-ons didn’t load"),
            text: tr!("These are the ones on this device. You can change them once your account’s have loaded."),
        })
    }

    pub fn remark() -> String { tr!("Add-ons come from other people. Add only what you trust.") }

    /// "Built in", at the end of its line.
    pub fn mark(addon: &Addon) -> Option<String> { addon.fixed.then(|| tr!("Built in")) }
}
