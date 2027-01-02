//! What stands in the search field.

use crate::lists::{LinkedTo, ListWords, TitleList};
use crate::player::LinkParser;
use crate::settings::AddonLinks;
use crate::torrents::Magnet;
use pplay_base::tr;

#[derive(Clone, Debug, PartialEq)]
pub enum Typed {
    Nothing,
    /// To ask the add-ons for.
    Words(String),
    /// The address of a public list, which opens as a page.
    List(TitleList),
    /// A web address or a magnet link, which plays instead.
    Link { is_magnet: bool },
    /// The address of an add-on, or a message with some in it.
    Addon(String),
    /// One that can't be opened, and why.
    BadLink(String),
}

impl Typed {
    pub fn read(text: &str) -> Typed {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() { return Typed::Nothing }
        if AddonLinks::are_in(&text) { return Typed::Addon(text) }
        if Magnet::is_link(&text) {
            return match Magnet::read(&text) {
                Ok(_) => Typed::Link { is_magnet: true },
                Err(why) => Typed::BadLink(why.to_string()),
            }
        }
        match ListWords::linked(&text) {
            Some(LinkedTo::List(list)) => return Typed::List(list),
            Some(LinkedTo::Closed(site)) => {
                return Typed::BadLink(tr!(
                    "%@ lets no other app read its lists. Import this one at mdblist.com and paste its address from there, or search for its name here.", site
                ))
            }
            None => {}
        }
        let small = text.to_lowercase();
        if small.starts_with("http://") || small.starts_with("https://") {
            return if LinkParser::url(&text).is_none() { Typed::BadLink(tr!("This web address isn’t complete.")) } else { Typed::Link { is_magnet: false } }
        }
        Typed::Words(text)
    }

    pub fn words(&self) -> Option<&str> { if let Typed::Words(words) = self { Some(words) } else { None } }
}
