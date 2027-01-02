//! From a link to an add-on that is there, and the lists to find one in. All of it is made up.

use super::*;
use crate::core::tests::world::{FakeWorld, sign_in, with_core};
use crate::core::{Addon, Core, Gift};
use crate::shell::{Places, SettingsStep};
use pplay_base::exec::millis;
use std::rc::Rc;
use std::sync::Arc;

const FILMS: &str = "https://films.example/manifest.json";

fn places() -> &'static Places { Box::leak(Box::new(Places::new())) }
fn names(sheet: &AddAddon) -> Vec<String> { sheet.buttons().into_iter().map(|button| button.text).collect() }
fn says(sheet: &AddAddon) -> String { sheet.answer().message.map(|message| message.title).unwrap_or_default() }

/// Everything that was asked has answered, and the sheet has heard of it.
async fn settle(core: &'static Core) {
    core.settle().await;
    millis(5).await;
    core.settle().await;
}

async fn press(sheet: &Rc<AddAddon>, name: &str, core: &'static Core) -> bool {
    let button = sheet.buttons().into_iter().find(|button| button.text == name).unwrap();
    assert!(button.is_on, "{name}");
    let goes = sheet.press(&button.act, |_| {});
    settle(core).await;
    goes
}

#[test]
fn a_link_becomes_an_addon() {
    with_core(async |core, _world: Arc<FakeWorld>| {
        let places = places();
        let sheet = AddAddon::new(core, places);
        assert_eq!(names(&sheet), ["Check the link", "No link? Find one in the list"]);
        assert!(!sheet.buttons()[0].is_on && sheet.head() == "Add an add-on");
        sheet.type_link("that is none");
        press(&sheet, "Check the link", core).await;
        assert!(says(&sheet) == "That isn’t a link" && names(&sheet) == ["Check again"]);
        // Another text begins again.
        sheet.type_link("https://nobody.example/manifest.json");
        assert_eq!(sheet.check(), AddonCheck::Typing);
        press(&sheet, "Check the link", core).await;
        assert_eq!(says(&sheet), "That link isn’t an add-on");
        sheet.take(&format!("  {FILMS}\n"));
        settle(core).await;
        assert_eq!(sheet.link.peek(), FILMS);
        let (addon, note) = sheet.answer().card.unwrap();
        assert!(addon.name == "Films" && note.as_deref() == Some("Gives you rows, details and sources"), "{note:?}");
        assert!(!press(&sheet, "Add Films", core).await);
        assert!(sheet.check().is_done() && core.addons.peek().iter().any(|one| one.url == FILMS));
        // It is the first one with something to play, or it only joins the others.
        assert!(["You’re ready", "Films is ready"].contains(&&*says(&sheet)));
        assert!(press(&sheet, "Done", core).await);
        drop(sheet);
        settle(core).await;
        assert!(core.addon_found.peek().is_none());
    });
}

#[test]
fn a_message_with_several_goes_one_after_the_other() {
    with_core(async |core, _world| {
        let places = places();
        places.addon_link.set(Some(format!("Mine: {FILMS} and https://nobody.example/manifest.json")));
        let sheet = AddAddon::new(core, places);
        settle(core).await;
        assert!(places.addon_link.peek().is_none());
        assert!(sheet.head() == "Add-on 1 of 2" && names(&sheet) == ["Add Films", "Leave this one out"]);
        press(&sheet, "Leave this one out", core).await;
        assert!(sheet.head() == "Add-on 2 of 2" && sheet.link.peek() == "https://nobody.example/manifest.json" && names(&sheet) == ["Check again"]);
    });
}

#[test]
fn what_it_was_goes_once_the_new_one_is_there() {
    with_core(async |core, _world| {
        let places = places();
        let sheet = AddAddon::new(core, places);
        let mut found = crate::core::AddonFound { url: FILMS.into(),
            addon: Some(Addon { url: FILMS.into(), name: "Films".into(), manifest_id: Some("example.films".into()),
                                                  ..Addon::default() }), ..Default::default() };
        found.state = crate::core::LoadState::Ready;
        let old = Addon { url: "https://films.example/old/manifest.json".into(), name: "Films".into(), manifest_id: Some("example.films".into()),
            ..Addon::default() };
        core.addons.put(Arc::new(vec![old.clone()]));
        core.addon_found.set(Some(found.clone()));
        places.open(SettingsStep::Addons);
        places.settings.update(|steps| steps.push(SettingsStep::Addon(old.url.clone())));
        assert_eq!(names(&sheet), ["Replace it", "Keep both"]);
        let replace = sheet.buttons().remove(0);
        assert!(replace.act == AddonAct::Add { instead_of: Some(old.url.clone()) } && !sheet.press(&replace.act, |_| {}));
        assert!(sheet.buttons().iter().all(|button| !button.is_on), "it waits");
        found.installed = true;
        core.addon_found.set(Some(found));
        millis(5).await;
        assert_eq!(places.settings.peek().last(), Some(&SettingsStep::Addon(FILMS.into())));
    });
}

#[test]
fn the_lists_show_what_fits() {
    with_core(async |core, _world| {
        let places = places();
        sign_in(core).await;
        places.find_addons();
        let page = ShopPage::new(core, places);
        assert_eq!(page.content(), ShopContent::Loading);
        settle(core).await;
        assert!(places.shop_gift.peek().is_none() && page.gift.peek() == Some(Gift::Sources));
        let shown = || match page.content() { ShopContent::Items(items) => items.iter().map(|item| item.addon.name.clone()).collect(), _ => vec![] };
        assert!(page.can_search() && shown() == ["Films", "Others"]);
        page.text.set("other".into());
        assert_eq!(shown(), ["Others"]);
        page.text.set("nothing of that".into());
        assert!(matches!(page.content(), ShopContent::Nothing(_)));
        // None of them has words, so nothing would be left.
        page.gift.set(Some(Gift::Subtitles));
        millis(1).await;
        assert_eq!(page.gift.peek(), None);
        page.tap(Gift::Rows);
        assert_eq!(page.gift.peek(), Some(Gift::Rows));
        page.tap(Gift::Rows);
        assert_eq!(page.gift.peek(), None);
        let shop = core.shop.peek().unwrap();
        assert_eq!(page.tap_item(&shop.items[0]), Some(SettingsStep::Addon(FILMS.into())));
        assert!(page.tap_item(&shop.items[1]).is_none() && places.addon_link.peek().as_deref() == Some("https://others.example/manifest.json"));
        // Its page is still somewhere below, and then it isn't.
        page.disappears();
        settle(core).await;
        assert!(core.shop.peek().is_some());
        places.leave_addons();
        page.disappears();
        settle(core).await;
        assert!(core.shop.peek().is_none());
    });
}

#[test]
fn an_addon_says_what_it_is_and_goes() {
    with_core(async |core, _world| {
        sign_in(core).await;
        let page = AddonPage::new(core, FILMS);
        let addon = page.addon().unwrap();
        let lines: Vec<String> = AddonPage::lines(&addon).into_iter().map(|(name, value)| format!("{name}: {value}")).collect();
        assert_eq!(lines, ["Gives you: Rows, details and sources", "Version: 1.2.3", "Works for: Films and series"]);
        let (button, question, text) = page.removal(&addon).unwrap();
        assert!(button == "Remove Films" && question == "Remove Films?" && text.starts_with("It goes from your account"));
        let at = |url: &str| Addon { url: url.into(), ..Addon::default() };
        assert!(AddonPage::copy_note(&at(FILMS)).is_empty() && !AddonPage::copy_note(&at("https://films.example/key/manifest.json")).is_empty());
        assert_eq!(AddonsPage::buttons(core), [AddonsButton::Add { is_main: true }]);
        page.remove(&addon);
        settle(core).await;
        assert!(core.addons.peek().iter().all(|one| one.url != FILMS));
        // Its page keeps what it shows until it is gone.
        assert_eq!(page.name(), "Films");
    });
}
