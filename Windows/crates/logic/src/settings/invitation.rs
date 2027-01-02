//! The message that a friend gets, and the add-ons' addresses in one.

use pplay_base::net::Url;
use pplay_base::tr;
use rustc_hash::FxHashSet;

use crate::core::{Addon, address};

/// The message that a friend gets, with where PPlay is and which add-ons to start with.
#[derive(Clone, Debug, PartialEq)]
pub struct Invitation {
    /// Add-ons by their addresses, in the viewer's order.
    pub addons: Vec<String>,
    /// The page with the file for iPhone and iPad.
    pub touch_page: Url,
}

impl Invitation {
    /// Everybody can open it. It holds the app and nothing of anyone's.
    pub const MAC_PAGE: &str = "https://github.com/ej-romanus/PPlay-mac";

    /// The viewer's own add-ons: those a friend can have, and those that can hold a key. Everyone begins with the others.
    pub fn own(addons: &[Addon]) -> (Vec<Addon>, Vec<Addon>) { addons.iter().filter(|one| !one.fixed && !one.official).cloned().partition(Addon::is_shareable) }

    pub fn text(&self) -> String {
        let mut parts = vec![
            tr!("PPlay plays films and series on a Mac, iPad or iPhone."),
            tr!("On a Mac with an M1 chip or newer, get it from %@, move it to Applications and open it there.", Self::MAC_PAGE),
            tr!("For an iPad or iPhone, the file and how to install it are at %@. It needs a signing app, such as AltStore, SideStore or Signulous.", self.touch_page),
            tr!("Then sign in with a Stremio account, or make one in PPlay. It’s free."),
        ];
        if !self.addons.is_empty() {
            let first = tr!("For the add-ons I use, copy this whole message. In PPlay, open Add-ons, choose “Add an add-on” and tap Paste.");
            parts.push(std::iter::once(first).chain(self.addons.iter().cloned()).collect::<Vec<_>>().join("\n"));
        }
        parts.join("\n\n")
    }
}

impl Addon {
    /// Whether its address can go to someone else. Add-ons keep what their owner filled in there, such as the key of a paid account,
    /// so it can't unless every part of it is known to be harmless.
    pub fn is_shareable(&self) -> bool { !self.fixed && is_shareable(&self.url) }
}

pub fn is_shareable(text: &str) -> bool {
    let Some(parts) = address(text) else { return false };
    // What is left out is seen in the text only: an empty "?" or "#" can't be told from none afterwards.
    if !["https", "http"].contains(&parts.scheme()) || !parts.username().is_empty() || parts.password().is_some() || text.contains(['?', '#', '@']) { return false }
    let Some(host) = parts.host_str().filter(|host| !is_at_home(host)) else { return false };
    let _ = host;
    // As it was written: the address itself holds "|" in another form.
    let written = text.split_once("://").and_then(|(_, rest)| rest.split_once('/')).map_or("", |(_, path)| path);
    let mut path: Vec<&str> = written.split('/').filter(|part| !part.is_empty()).collect();
    if path.pop() != Some("manifest.json") { return false }
    path.is_empty() || path.len() == 1 && path[0].split('|').filter(|part| !part.is_empty()).all(is_harmless)
}

/// How torrentio and those made like it write what was chosen, such as "sort=size". Whatever has another name can be a key.
fn is_harmless(setting: &str) -> bool {
    let sides: Vec<&str> = setting.split('=').collect();
    sides.len() == 2 && ["providers", "sort", "language", "qualityfilter", "limit", "sizefilter"].contains(&&*sides[0].to_lowercase())
}

/// Nobody else gets there.
pub fn is_at_home(host: &str) -> bool {
    // A name without a dot, and any address in numbers.
    !host.contains('.')
        || host.ends_with(".local")
        || host.ends_with(".ts.net")
        || host.contains(':')
        || host.chars().all(|letter| letter.is_numeric() || letter == '.')
}

/// The add-ons' addresses in a text that was pasted, such as an invitation.
pub struct AddonLinks;

impl AddonLinks {
    /// What the "Install" button on an add-on's own page opens.
    pub const SCHEME: &str = "stremio";

    /// The address of one add-on.
    pub fn is_addon(text: &str) -> bool {
        let Some(address) = address(text) else { return false };
        ["https", "http", Self::SCHEME].contains(&address.scheme()) && address.host_str().is_some_and(|host| !host.is_empty()) && address.path().to_lowercase().ends_with("/manifest.json")
    }

    /// One address, or a message with some in it.
    pub fn are_in(text: &str) -> bool { !AddonLinks::all(text).is_empty() || AddonLinks::is_addon(text.trim()) }

    /// Empty when it is just one address, or something else that was typed in.
    pub fn all(text: &str) -> Vec<String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.len() < 2 { return vec![] }
        let mut seen = FxHashSet::default();
        words.iter().map(|word| word.trim_matches(|letter| "<>()[]\"“”',;.".contains(letter))).filter(|word| {
            let low = word.to_lowercase();
            ["https://", "http://", "stremio://"].iter().any(|start| low.starts_with(start)) && low.ends_with("/manifest.json") && seen.insert(*word)
        }).map(Into::into).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(addons: &[&str]) -> Invitation {
        Invitation { addons: addons.iter().map(|one| one.to_string()).collect(), touch_page: Url::parse("https://github.com/ej-romanus/PPlay-mac/releases/tag/ipad-1500").unwrap() }
    }

    #[test]
    fn addresses_with_nothing_of_anyone_go() {
        for address in ["https://addon.example/manifest.json", "https://torrentio.strem.fun/providers=yts,eztv|sort=size|qualityfilter=cam/manifest.json"] { assert!(is_shareable(address), "{address}") }
    }

    #[test]
    fn addresses_that_can_hold_a_key_stay() {
        for address in [
            "https://torrentio.strem.fun/sort=size|realdebrid=ABCDEF/manifest.json", "https://addon.example/eyJrZXkiOiJhIn0/manifest.json", "https://addon.example/someone/manifest.json",
            "https://addon.example/manifest.json?key=1", "https://me:secret@addon.example/manifest.json", "https://addon.example/manifest.json#a", "http://192.168.1.4:7000/manifest.json",
            "http://nas.local/manifest.json", "http://localhost:7000/manifest.json", "http://[::1]/manifest.json", "https://box.tail1234.ts.net/manifest.json", "https://addon.example/sort=size/other/manifest.json",
            "stremio://addon.example/manifest.json", "nonsense", "",
        ] { assert!(!is_shareable(address), "{address}") }
    }

    /// What one sends is what the other can paste.
    #[test]
    fn a_friend_finds_every_add_on_in_the_message() {
        let addons = ["https://one.example/manifest.json", "https://two.example/sort=size|limit=5/manifest.json"];
        assert_eq!(AddonLinks::all(&message(&addons).text()), addons);
        assert_eq!(AddonLinks::all("<https://one.example/manifest.json>, https://one.example/manifest.json and stremio://two.example/manifest.json."),
                   ["https://one.example/manifest.json", "stremio://two.example/manifest.json"]);
        assert!(AddonLinks::all(&message(&[]).text()).is_empty());
    }

    #[test]
    fn it_says_where_the_files_are() {
        assert!(message(&[]).text().contains("releases/tag/ipad-1500."));
        assert!(message(&[]).text().contains("https://github.com/ej-romanus/PPlay-mac, "));
    }

    /// What everyone begins with is no news to a friend, and nobody has a key in it.
    #[test]
    fn only_the_viewers_own_are_shared() {
        let addon = |address: &str, official: bool| Addon { url: address.into(), name: "Films".into(), version: "1".into(), official, ..Addon::default() };
        let (can, cannot) = Invitation::own(&[addon("https://watchhub.strem.io/manifest.json", true), addon("https://one.example/manifest.json", false), addon("https://two.example/key/manifest.json", false)]);
        assert!(can.len() == 1 && can[0].url == "https://one.example/manifest.json" && cannot.len() == 1 && cannot[0].url == "https://two.example/key/manifest.json");
    }

    #[test]
    fn tells_an_add_on_from_another_link() {
        for (text, is_addon) in [("stremio://one.example/manifest.json", true), ("https://one.example/a/manifest.json", true), ("https://one.example/film.mkv", false),
                                 ("magnet:?xt=urn:btih:a", false), ("manifest.json", false), ("stremio:///manifest.json", false), ("", false)] {
            assert_eq!(AddonLinks::is_addon(text), is_addon, "{text}");
        }
    }

    #[test]
    fn one_address_is_no_message() { assert!(AddonLinks::all(" https://one.example/manifest.json\n").is_empty()) }
}
