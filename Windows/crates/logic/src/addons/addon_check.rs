use crate::core::{Addon, AddonFound, LoadState};

/// How far adding an add-on is, from the link that was typed in to the add-on that is there.
#[derive(Clone, Debug, PartialEq)]
pub enum AddonCheck {
    /// No link was looked at yet.
    Typing,
    Looking,
    /// The text isn't an address.
    Nonsense,
    /// Nobody is at the address, or not now.
    Silent,
    /// There is something at the address, but no add-on.
    NotAddon,
    Found(Addon),
    /// The viewer has the same one with other settings, from another address.
    Replaces(Addon, /** The old one. */ Addon),
    /// It does nothing until it is set up on its own page, which then gives another link.
    NeedsSetup(Addon),
    /// It was there before.
    Here(Addon),
    Added(Addon),
}

impl AddonCheck {
    /// - `is_nonsense`: the core refused the address.
    /// - `was_added`: with this sheet.
    /// - `own`: the viewer's add-ons.
    /// - `setting_up`: the address of the one whose settings they opened last.
    pub fn new(found: Option<&AddonFound>, is_nonsense: bool, was_added: bool, own: &[Addon], setting_up: Option<&str>) -> AddonCheck {
        if is_nonsense { return AddonCheck::Nonsense }
        let Some(found) = found else { return AddonCheck::Typing };
        match (found.state, &found.addon) {
            (LoadState::Failed, _) => if has_answered(found.problem.as_deref().unwrap_or("")) { AddonCheck::NotAddon } else { AddonCheck::Silent },
            (_, Some(addon)) => {
                let addon = addon.clone();
                if found.installed { if was_added { AddonCheck::Added(addon) } else { AddonCheck::Here(addon) } }
                else if addon.must_configure { AddonCheck::NeedsSetup(addon) }
                else if let Some(old) = old_for(&addon, own, setting_up) { AddonCheck::Replaces(addon, old) }
                else { AddonCheck::Found(addon) }
            }
            (_, None) => AddonCheck::Looking,
        }
    }

    /// It is among the viewer's own by now.
    pub fn is_done(&self) -> bool { matches!(self, AddonCheck::Here(_) | AddonCheck::Added(_)) }
    pub fn can_add(&self) -> bool { matches!(self, AddonCheck::Found(_) | AddonCheck::Replaces(..)) }
    /// Nothing came of the link that is there, if there is one.
    pub fn wants_link(&self) -> bool {
        matches!(self, AddonCheck::Typing | AddonCheck::Nonsense | AddonCheck::Silent | AddonCheck::NotAddon | AddonCheck::NeedsSetup(_)) }
}

fn old_for(addon: &Addon, own: &[Addon], setting_up: Option<&str>) -> Option<Addon> {
    let id = addon.manifest_id.as_ref()?;
    let mut same = own.iter().filter(|one| one.manifest_id.as_ref() == Some(id) && one.url != addon.url && !one.fixed);
    same.clone().find(|one| Some(&*one.url) == setting_up).or_else(|| same.next()).cloned()
}

/// These are the core's own words, from Libraries/Core/src/view.rs and env.rs. Everything else comes from the network.
fn has_answered(problem: &str) -> bool {
    ["The answer makes no sense", "The answer is too large", "The server answered 2", "The server answered 3", "The server answered 4"].iter()
        .any(|start| problem.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Gift;

    fn addon(must_configure: bool) -> Addon {
        Addon {
            url: "https://films.example/key/manifest.json".into(), name: "Films".into(), version: "1.0.0".into(), types: vec!["movie".into(), "series".into()],
            configurable: must_configure, must_configure, gives: vec![Gift::Rows, Gift::Sources], ..Addon::default()
        }
    }

    fn found(state: LoadState, addon: Option<Addon>, problem: Option<&str>, installed: bool) -> AddonFound {
        AddonFound { url: "https://films.example/key/manifest.json".into(), state, problem: problem.map(Into::into), addon, installed }
    }

    fn check(found: Option<AddonFound>, is_nonsense: bool, was_added: bool) -> AddonCheck { AddonCheck::new(found.as_ref(), is_nonsense, was_added, &[], None) }

    #[test]
    fn tells_what_is_there() {
        use LoadState::*;
        assert_eq!(check(None, false, false), AddonCheck::Typing);
        assert_eq!(check(None, true, false), AddonCheck::Nonsense);
        assert_eq!(check(Some(found(Loading, None, None, false)), false, false), AddonCheck::Looking);
        assert_eq!(check(Some(found(Ready, Some(addon(false)), None, false)), false, false), AddonCheck::Found(addon(false)));
        assert_eq!(check(Some(found(Ready, Some(addon(true)), None, false)), false, false), AddonCheck::NeedsSetup(addon(true)));
        assert_eq!(check(Some(found(Ready, Some(addon(false)), None, true)), false, false), AddonCheck::Here(addon(false)));
        assert_eq!(check(Some(found(Ready, Some(addon(false)), None, true)), false, true), AddonCheck::Added(addon(false)));
        assert_eq!(check(Some(found(Ready, Some(addon(false)), None, false)), false, true), AddonCheck::Found(addon(false)));
    }

    #[test]
    fn the_same_one_with_other_settings_takes_the_place_of_the_old() {
        let same = |address: &str, id: Option<&str>, fixed: bool| Addon { url: address.into(), manifest_id: id.map(Into::into), fixed, ..addon(false) };
        let usual = |address: &str| same(address, Some("example.films"), false);
        let (new, old, other) = (usual("https://films.example/key/manifest.json"), usual("https://films.example/a/manifest.json"),
            usual("https://films.example/b/manifest.json"));
        let check = |new: &Addon, own: &[Addon],
            setting_up: Option<&str>| AddonCheck::new(Some(&found(LoadState::Ready, Some(new.clone()), None, false)), false, false, own, setting_up);
        let own = [old.clone(), other.clone()];
        assert_eq!(check(&new, &own, None), AddonCheck::Replaces(new.clone(), old.clone()));
        assert_eq!(check(&new, &own, Some(&other.url)), AddonCheck::Replaces(new.clone(), other.clone()));
        assert_eq!(check(&new, &[same(&old.url, Some("example.words"), false), same(&other.url, Some("example.films"), true)], None),
            AddonCheck::Found(new.clone()));
        // An older core doesn't say what it calls itself.
        let nameless = same(&new.url, None, false);
        assert_eq!(check(&nameless, &[same(&old.url, None, false)], None), AddonCheck::Found(nameless.clone()));
    }

    #[test]
    fn tells_a_page_from_silence() {
        for (problem, expected) in [("The answer makes no sense", AddonCheck::NotAddon), ("The server answered 404", AddonCheck::NotAddon),
                                    ("The server answered 503", AddonCheck::Silent), ("The request timed out.", AddonCheck::Silent)] {
            assert_eq!(check(Some(found(LoadState::Failed, None, Some(problem), false)), false, false), expected);
        }
    }
}
