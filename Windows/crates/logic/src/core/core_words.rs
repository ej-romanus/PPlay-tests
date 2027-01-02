//! What the core knows, in the words of the screens.

use super::{Addon, Choice, CoreNotice, Gift, NoticeKind, Reason, Shop, ShopItem, Url, address};
use crate::languages::standard_contains;
use pplay_base::words::InWords;
use pplay_base::{tr, tr_known, tr_str};

impl CoreNotice {
    /// What didn't work, and why.
    pub fn text(&self) -> String {
        let what = match self.kind {
            NoticeKind::SignInFailed => tr_str!("You couldn’t be signed in."),
            NoticeKind::AddonsNotLoaded => tr_str!("Your account’s add-ons didn’t load."),
            NoticeKind::AddonNotChanged => tr_str!("The add-on wasn’t changed."),
            NoticeKind::AddonsNotSent => tr_str!("Your add-ons changed on this device, but your account wasn’t reached. PPlay tries again later."),
            NoticeKind::LibraryNotLoaded => tr_str!("Your account’s library didn’t load."),
            NoticeKind::ProgressNotSent => tr_str!("Your place didn’t reach your account."),
            NoticeKind::NotStored => tr_str!("PPlay couldn’t save this on the device. There may be no room left on it."),
            NoticeKind::SignedOut => tr_str!("You were signed out"),
            NoticeKind::Other => tr_str!("Something didn’t work."),
        };
        if self.message.is_empty() { what.to_owned() } else { format!("{what}\n{}", self.why()) }
    }

    /// The reason alone, for where the rest stands already.
    pub fn why(&self) -> String { if self.message.is_empty() { tr!("Try again in a moment.") } else { tr_known(&self.message) } }

    /// Why the viewer couldn't be signed in. What the account service says is in English only, so PPlay says what it knows itself.
    pub fn why_not_signed_in(&self, is_offline: bool) -> String {
        match self.reason {
            Some(Reason::NoAccount) => tr!("There is no account with this email."),
            Some(Reason::WrongPassword) => tr!("That password isn’t right."),
            Some(Reason::EmailTaken) => tr!("There is already an account with this email."),
            Some(Reason::Unreached) if is_offline => tr!("You’re offline. Connect to the internet, then try again."),
            Some(Reason::Unreached) => tr!("The account service isn’t answering. Try again in a few minutes."),
            None => self.why(),
        }
    }
}

/// The types that add-ons sort titles into, as a viewer would call them.
pub struct TypeName;

impl TypeName {
    pub fn of(r#type: &str) -> String {
        match r#type.to_lowercase().as_str() {
            "movie" => tr!("Films"),
            "series" => tr!("Series"),
            "channel" => tr!("Channels"),
            "tv" => tr!("TV"),
            _ => r#type.as_heading(),
        }
    }

    /// "Films and series".
    pub fn list(types: &[String]) -> String {
        let names: Vec<String> = types.iter().enumerate().map(|(place, r#type)| {
            let name = TypeName::of(r#type);
            if place > 0 && ["movie", "series", "channel"].contains(&r#type.to_lowercase().as_str()) { name.in_sentence() } else { name }
        }).collect();
        Words::list(&names)
    }
}

impl Shop {
    pub fn name(list: &Choice) -> String { tr_known(&list.name.as_heading()) }

    /// What the add-ons in this list can be sorted by.
    pub fn gifts(&self) -> Vec<Gift> { Gift::ALL.into_iter().filter(|gift| self.items.iter().any(|item| item.addon.gives.contains(gift))).collect() }

    /// Every word has to be in the name or in what it says about itself. Those with a word in their name come first.
    pub fn items(&self, text: &str, gift: Option<Gift>) -> Vec<&ShopItem> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut kept: Vec<&ShopItem> = self
            .items
            .iter()
            .filter(|item| {
                gift.is_none_or(|gift| item.addon.gives.contains(&gift))
                    && words.iter().all(|word| {
                        standard_contains(&item.addon.name, word) || item.addon.description.as_ref().is_some_and(|text| standard_contains(text, word))
                    })
            })
            .collect();
        // Those that are equal stay in their order.
        kept.sort_by_cached_key(|item| !words.iter().any(|word| standard_contains(&item.addon.name, word)));
        kept
    }
}

pub struct Words;

impl Words {
    /// "Rows, sources and subtitles".
    pub fn list(words: &[impl AsRef<str>]) -> String {
        let Some((last, others)) = words.split_last() else { return String::new() };
        if others.is_empty() { return last.as_ref().to_owned() }
        let others: Vec<&str> = others.iter().map(AsRef::as_ref).collect();
        tr!("%@ and %@", others.join(tr_str!(", ")), last.as_ref())
    }
}

impl Gift {
    pub fn name(self) -> String {
        match self {
            Gift::Rows => tr!("Rows"),
            Gift::Details => tr!("Details"),
            Gift::Sources => tr!("Sources"),
            Gift::Subtitles => tr!("Subtitles"),
        }
    }
}

impl Addon {
    /// The page with its settings, which is next to its manifest.
    pub fn settings(&self) -> Option<Url> {
        let mut page = address(&self.url)?;
        page.path_segments_mut().ok()?.pop_if_empty().pop().push("configure");
        Some(page)
    }

    /// "Rows and sources". Empty for one that doesn't say.
    pub fn gives_text(&self) -> String {
        if self.gives == [Gift::Details] { return tr!("Titles, artwork and episodes") }
        let names: Vec<String> = self.gives.iter().map(|gift| gift.name().in_sentence()).collect();
        Words::list(&names).as_heading()
    }
}
