use crate::core::{Addon, Choice, Gift, LoadState, Shop, ShopItem, TypeName, Url, has_key};
use pplay_base::AppLanguage;

fn addon(gives: &[Gift]) -> Addon {
    Addon {
        url: "https://films.example/key/manifest.json".into(),
        name: "Films".into(),
        version: "1.0.0".into(),
        types: vec!["movie".into(), "series".into()],
        gives: gives.to_vec(),
        ..Addon::default()
    }
}

#[test]
fn what_everyone_begins_with_is_not_much_to_play() {
    for (address, is_much) in [
        ("https://films.example/key/manifest.json", true),
        ("https://watchhub.strem.io/manifest.json", false),
        ("https://caching.stremio.net/publicdomainmovies.now.sh/manifest.json", false),
        ("http://127.0.0.1:11470/local-addon/manifest.json", false),
    ] {
        assert_eq!(Addon { url: address.into(), ..addon(&[Gift::Sources]) }.has_much_to_play(), is_much);
        assert!(!Addon { url: address.into(), ..addon(&[Gift::Subtitles]) }.has_much_to_play());
    }
}

#[test]
fn only_logos_of_their_own_are_shown() {
    for (address, is_shown) in [
        ("https://films.example/logo.png", true),
        ("http://films.example/logo.png", false),
        ("https://www.stremio.com/logo.png", false),
        ("https://images.strem.io/logo.png", false),
        ("https://192.168.1.4/logo.png", false),
        ("https://notstremio.com/logo.png", true),
    ] {
        assert_eq!(Addon { logo: Url::parse(address).ok(), ..addon(&[]) }.shown_logo().is_some(), is_shown, "{address}");
    }
}

#[test]
fn says_what_an_addon_gives() {
    AppLanguage::set("en");
    assert_eq!(addon(&[Gift::Rows, Gift::Sources]).gives_text(), "Rows and sources");
    assert_eq!(addon(&[Gift::Details]).gives_text(), "Titles, artwork and episodes");
    assert_eq!(addon(&[Gift::Rows, Gift::Details, Gift::Subtitles]).gives_text(), "Rows, details and subtitles");
    assert!(addon(&[]).gives_text().is_empty());
    assert_eq!(addon(&[]).settings().unwrap().as_str(), "https://films.example/key/configure");
}

#[test]
fn finds_an_addon_in_a_list() {
    AppLanguage::set("en");
    let item = |name: &str, about: Option<&str>, gives: &[Gift]| ShopItem {
        addon: Addon { url: format!("https://{name}.example/manifest.json"), name: name.into(), description: about.map(str::to_owned), ..addon(gives) },
        installed: false,
    };
    let shop = Shop {
        state: LoadState::Ready,
        items: vec![
            item("Mirror", Some("Copies of old films"), &[Gift::Sources]),
            item("Films", None, &[Gift::Rows, Gift::Sources]),
            item("Words", Some("Subtitles for Films"), &[Gift::Subtitles]),
        ],
        ..Shop::default()
    };
    let found = |text: &str, gift: Option<Gift>| shop.items(text, gift).into_iter().map(|item| item.addon.name.as_str()).collect::<Vec<_>>();
    assert_eq!(shop.gifts(), [Gift::Rows, Gift::Sources, Gift::Subtitles]);
    assert_eq!(found(" ", None), ["Mirror", "Films", "Words"]);
    assert_eq!(found("films", None), ["Films", "Mirror", "Words"]);
    assert_eq!(found("FILMS sub", None), ["Words"]);
    assert_eq!(found("films", Some(Gift::Sources)), ["Films", "Mirror"]);
    assert!(found("nothing", None).is_empty());
    assert_eq!(Shop::name(&Choice { id: "1".into(), name: "community".into(), addon: None, selected: true }), "Community");
}

#[test]
fn names_types() {
    AppLanguage::set("en");
    let list = |types: &[&str]| TypeName::list(&types.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>());
    assert_eq!(list(&["movie", "series"]), "Films and series");
    assert_eq!(list(&["series", "tv", "podcast"]), "Series, TV and Podcast");
    assert_eq!(TypeName::of("anime"), "Anime");
}

#[test]
fn answers_with_a_key_in_their_address_are_not_kept() {
    for (address, expected) in [
        ("https://v3-cinemeta.strem.io/catalog/movie/top.json", false),
        ("https://v3-cinemeta.strem.io/manifest.json", false),
        ("https://cinemeta-catalogs.strem.io/top/catalog/series/top/skip=100.json", false),
        ("https://addon.example/realdebrid=MYKEY/stream/movie/tt1.json", true),
        ("https://addon.example/eyJrZXkiOiJNWUtFWSJ9/manifest.json", true),
        ("https://addon.example/manifest.json?token=MYKEY", true),
        ("https://user:MYKEY@addon.example/manifest.json", true),
        ("https://addon.example/something/else", true),
    ] {
        assert_eq!(has_key(&Url::parse(address).unwrap()), expected, "{address}");
    }
}
