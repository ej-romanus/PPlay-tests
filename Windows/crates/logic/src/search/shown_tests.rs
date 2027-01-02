use super::*;
use crate::core::{About, BoardRow, Choice, Discover, Filter, KeptTitle, LoadState, Poster, PosterShape, Search, address};
use crate::lists::TitleList;
use crate::taste::TasteTable;
use pplay_base::{AppLanguage, Settings, exec};
use rustc_hash::FxHashMap;
use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::Arc;

fn english() { AppLanguage::set_viewer(&["en"], "GB", None) }

fn poster(id: &str, genres: &[&str]) -> Poster {
    let genres = genres.iter().map(|one| (*one).to_owned()).collect();
    Poster { id: id.into(), r#type: "movie".into(), name: id.into(), poster: address(&format!("https://pictures.example/{id}.jpg")), genres, ..Poster::default() }
}

// What stands in the field

fn typed(text: &str) -> Typed { Typed::read(text) }

#[test]
fn tells_words_from_links() {
    assert_eq!(typed("  "), Typed::Nothing);
    assert_eq!(typed(" night  shift "), Typed::Words("night shift".into()));
    assert_eq!(typed("Se7en.part"), Typed::Words("Se7en.part".into()));
    assert_eq!(typed("https://films.example/a.mkv"), Typed::Link { is_magnet: false });
    assert_eq!(typed(&format!("magnet:?xt=urn:btih:{}", "a".repeat(40))), Typed::Link { is_magnet: true });
    assert_eq!(typed("https://mdblist.com/lists/snoak/heist"), Typed::List(TitleList::of("snoak", "heist")));
}

#[test]
fn knows_an_add_on_by_its_address() {
    for text in ["https://films.example/key/manifest.json", "stremio://films.example/manifest.json",
                 "Take these: https://films.example/manifest.json and https://words.example/manifest.json"] {
        assert!(typed(text) == Typed::Addon(text.into()) && typed(text).words().is_none());
    }
}

#[test]
fn says_that_a_link_is_bad() {
    for text in ["https://", "magnet:?dn=Film", "https://letterboxd.com/dave/list/official-top-250/"] {
        assert!(matches!(typed(text), Typed::BadLink(why) if !why.is_empty()), "{text}");
    }
}

// The last searches

#[test]
fn keeps_the_last_eight() {
    Settings::alone();
    let recents = RecentSearches::new();
    for number in 1..=10 { recents.add(&number.to_string()) }
    assert_eq!(recents.texts(), ["10", "9", "8", "7", "6", "5", "4", "3"]);
    assert_eq!(RecentSearches::new().texts(), recents.texts());
    recents.remove("9");
    assert_eq!(RecentSearches::new().texts().len(), 7);
}

#[test]
fn moves_the_same_one_to_the_top() {
    Settings::alone();
    let recents = RecentSearches::new();
    for text in ["tide", "motel", "Tide", ""] { recents.add(text) }
    assert_eq!(recents.texts(), ["Tide", "motel"]);
}

#[test]
fn keeps_the_name_of_what_was_opened() {
    Settings::alone();
    let recents = RecentSearches::new();
    recents.add("interst");
    recents.opened("Interstellar", "interst", true);
    assert_eq!(recents.texts(), ["Interstellar"]);
    recents.opened("Oldboy", "korean thrillers", false);
    assert_eq!(recents.texts(), ["korean thrillers", "Interstellar"]);
    recents.clear();
    assert!(recents.texts().is_empty());
}

// What is shown

/// A finder that only knows the titles it is given.
pub(super) fn finder(titles: Vec<Poster>, kept: Vec<KeptTitle>) -> TitleFinder {
    TitleFinder::with(Arc::new(Shelf::new(TasteTable::none(), Cow::Owned(SearchNames::default()))), titles.into_iter().enumerate().map(|(place, poster)| (poster, place)).collect(), kept)
}

pub(super) fn film(id: &str, name: &str, year: &str) -> Poster { title(id, name, year, "movie") }

fn title(id: &str, name: &str, year: &str, r#type: &str) -> Poster {
    let release = (!year.is_empty()).then(|| year.to_owned());
    Poster { id: id.into(), r#type: r#type.into(), name: name.into(), release, shape: PosterShape::Poster, ..Poster::default() }
}

fn row(addon: &str, r#type: &str, state: LoadState, items: Vec<Poster>) -> BoardRow {
    BoardRow { id: format!("{addon}{type}a"), name: "Popular".into(), r#type: r#type.into(), addon: addon.into(), state, items: Arc::new(items), ..BoardRow::default() }
}

fn kept(id: &str, name: &str) -> KeptTitle { KeptTitle { id: id.into(), r#type: "movie".into(), name: name.into(), ..KeptTitle::default() } }
fn found(words: &str, top: Vec<Poster>) -> SearchFound { SearchFound { words: words.into(), top, ..SearchFound::default() } }

#[derive(Default)]
struct Given<'a> { state: LoadState, after: Option<&'a SearchShown>, found: Option<SearchFound>, is_late: bool }

fn given<'a>() -> Given<'a> { Given { state: LoadState::Ready, ..Given::default() } }

/// What is shown once these have answered.
fn shown(words: &str, given: Given, rows: Vec<BoardRow>) -> SearchShown {
    english();
    let (finder, typed) = (finder(Vec::new(), Vec::new()), SearchWords::at(words, 2026));
    let search = Search { text: words.into(), state: given.state, rows, ..Search::default() };
    let found = given.found.unwrap_or_else(|| found(words, Vec::new()));
    SearchShown::next(given.after, Some(&search), &found, given.is_late, &|poster, place| finder.score(poster, &typed, place))
}

fn ids(posters: &[Poster]) -> Vec<&str> { posters.iter().map(|one| one.id.as_str()).collect() }
fn lines(shown: &SearchShown) -> Vec<&str> { shown.lines().map(|one| one.id.as_str()).collect() }

use LoadState::{Empty, Failed, Loading, Ready, Waiting};

#[test]
fn has_one_row_for_each_kind() {
    let films: Vec<Poster> = (0..20).map(|number| film(&format!("tt{number}"), &format!("Tide {number}"), "2001")).collect();
    let shown = shown("someone", given(), vec![
        row("One", "movie", Ready, films.clone()), row("Two", "movie", Ready, films.clone()), row("Three", "movie", Ready, films.clone()),
        row("One", "series", Ready, vec![title("s", "Low Tide", "", "series")]),
        row("Two", "anime", Ready, vec![title("k", "High Tide", "", "anime"), film("tt3", "Tide 3", "2001")]),
    ]);
    assert!(shown.groups.iter().map(SearchGroup::name).collect::<Vec<_>>() == ["Films", "Series"] && shown.top.is_empty());
    assert_eq!(ids(&shown.groups[0].items), ids(&films), "as the add-ons have them, because no name has the words");
    assert_eq!(ids(&shown.groups[1].items), ["s", "k"]);
    assert!(shown.is_done && shown.lack.is_none() && shown.spoken() == "22 results");
}

#[test]
fn has_each_title_once() {
    let rows = || {
        let one = row("One", "movie", Ready, vec![film("tt1160419", "Dune", "2021"), film("tt0087182", "Dune", "1984")]);
        let two = vec![film("tmdb:438631", "Dune", "2021"), film("tmdb:841", "Dune", "1984"), film("tmdb:9", "Ghost", "1990"), film("tmdb:10", "Ghost", "")];
        vec![row("Two", "movie", Ready, two), one]
    };
    let dune = shown("dune", given(), rows());
    assert!(ids(&dune.top) == ["tt1160419", "tt0087182", "tmdb:9", "tmdb:10"] && dune.groups.is_empty());
    assert_eq!(ids(&shown("ghost", given(), rows()).top)[..2], ["tmdb:9", "tmdb:10"], "nobody knows whether they are the same");
    let yours = SearchFound { yours: vec![kept("tt1160419", "Dune")], ..found("dune", Vec::new()) };
    let own = shown("dune", Given { found: Some(yours), ..given() }, rows().into_iter().rev().collect());
    assert!(!lines(&own).iter().any(|id| ["tt1160419", "tmdb:438631"].contains(id)), "it stands above, from the library");
}

#[test]
fn a_few_results_share_one_row() {
    let films = row("One", "movie", Ready, vec![film("a", "Office Space", "")]);
    let series = row("One", "series", Ready, vec![title("b", "The Office", "", "series"), title("c", "Someone", "", "series")]);
    let all = shown("office", given(), vec![films.clone(), series.clone()]);
    assert!(ids(&all.top) == ["b", "a", "c"] && all.groups.is_empty());
    let early = shown("office", given(), vec![films, series, row("Two", "movie", Loading, Vec::new())]);
    assert!(ids(&early.top) == ["b", "a"] && early.groups.len() == 1 && early.groups[0].r#type == "series", "more may come");
}

#[test]
fn nothing_moves_up_for_what_comes_later() {
    let found = || Some(found("night", vec![film("tt5", "Night", "1980")]));
    let one = || row("One", "movie", Ready, vec![film("tt1", "The Night Shift", "2001"), film("tt2", "Else", "2002")]);
    let first = shown("night", Given { state: Loading, found: found(), ..given() }, vec![one(), row("Two", "movie", Loading, Vec::new())]);
    assert!(ids(&first.top) == ["tt5", "tt1"] && ids(&first.groups[0].items) == ["tt2"] && !first.is_done);
    let late = shown("night", Given { after: Some(&first), found: found(), ..given() }, vec![
        one(), row("Two", "movie", Ready, vec![film("tt3", "Night", "2020"), film("tt4", "Other", "2004")]),
        row("Two", "series", Ready, vec![title("tt6", "Late", "", "series")]),
    ]);
    assert_eq!(ids(&late.top), ["tt5", "tt1", "tt3"]);
    assert_eq!(late.groups.iter().map(|group| ids(&group.items)).collect::<Vec<_>>(), [vec!["tt2", "tt4"], vec!["tt6"]]);
}

#[test]
fn the_last_answer_stays_while_the_next_is_looked_up() {
    let first = shown("kes", given(), vec![row("One", "movie", Ready, vec![film("tt1", "Kes", "1969"), film("tt2", "The Kestrel", "2001"), film("tt3", "Bird", "2002")])]);
    let waits = || vec![row("One", "movie", Loading, Vec::new())];
    let next = shown("kestr", Given { state: Loading, after: Some(&first), ..given() }, waits());
    assert!(next.is_held && !next.is_waiting && lines(&next) == ["tt2"], "only what still fits");
    let other = shown("night", Given { state: Loading, after: Some(&first), ..given() }, waits());
    assert!(!other.is_held && other.is_waiting && lines(&other).is_empty());
    let answered = shown("kestr", Given { after: Some(&next), ..given() }, vec![row("One", "movie", Ready, vec![film("tt9", "Kestrels", "2020")])]);
    assert!(!answered.is_held && lines(&answered) == ["tt9"]);
}

#[test]
fn a_well_known_one_may_come_first_with_the_first_answer() {
    let found = found("venom", vec![film("tt8", "Venom Rising", "1980")]);
    let shown = shown("venom", Given { found: Some(found), ..given() }, vec![row("One", "movie", Ready, vec![film("tt1", "Venom", "2018")])]);
    assert_eq!(ids(&shown.top), ["tt1", "tt8"]);
}

#[test]
fn says_why_there_is_nothing() {
    let rows = || vec![row("One", "movie", Failed, Vec::new()), row("Two", "movie", Waiting, Vec::new())];
    assert_eq!(shown("st", Given { state: Empty, ..given() }, Vec::new()).lack, Some(SearchLack::NothingFound));
    assert_eq!(shown("st", Given { state: Failed, ..given() }, vec![row("One", "movie", Failed, Vec::new())]).lack, Some(SearchLack::Failed));
    let waits = shown("st", Given { state: Loading, ..given() }, rows());
    assert!(waits.lack.is_none() && waits.is_waiting);
    let late = shown("st", Given { state: Loading, is_late: true, ..given() }, rows());
    assert!(late.lack == Some(SearchLack::NothingFound) && late.is_still_asking && late.has_failed && late.is_done);
    let found = found("st", vec![film("a", "Still", "")]);
    assert_eq!(shown("st", Given { state: Empty, found: Some(found), ..given() }, Vec::new()).lack, None);
}

// Words with a year or an episode, and the viewer's own

#[test]
fn a_year_or_an_episode_is_not_a_name() {
    let (year, episode) = (SearchWords::at("dune (2021)", 2026), SearchWords::at("breaking bad s2 e5", 2026));
    assert!(year.year == Some(2021) && year.rest_text.as_deref() == Some("dune") && !year.is_episode);
    assert!(episode.rest_text.as_deref() == Some("breaking bad") && episode.is_episode && episode.year.is_none());
    for (typed, rest) in [("Dark 2. Staffel", "Dark"), ("進撃の巨人 シーズン2", "進撃の巨人"), ("서울 시즌2", "서울"), ("dark 2x05", "dark"), ("dark s02e03", "dark")] {
        assert_eq!(SearchWords::at(typed, 2026).rest_text.as_deref(), Some(rest));
    }
    for text in ["1917", "blade runner 2049", "season of the witch", "Episode"] { assert!(SearchWords::at(text, 2026).rest.is_none(), "{text}") }
}

#[test]
fn the_viewers_own_come_in_their_order() {
    let names = ["Tidewater", "High Tide", "Tide", "Motel"].map(str::to_owned).into_iter().chain((0..20).map(|number| format!("Station {number}")));
    let known = finder(Vec::new(), names.map(|name| kept(&name, &name)).collect());
    assert_eq!(known.find("tide").yours.iter().map(|title| title.name.as_str()).collect::<Vec<_>>(), ["Tide", "Tidewater", "High Tide"]);
    assert_eq!(known.find("station").yours.len(), 12);
    assert!(known.find("t").is_empty() && known.find("  ").is_empty());
}

#[test]
fn what_fits_better_stands_first() {
    let heat = || vec![film("tt1", "Heat", "1995")];
    assert!(!finder(heat(), vec![kept("tt2", "Body Heat")]).find("heat").are_yours_first);
    assert!(finder(heat(), vec![kept("tt1", "Heat")]).find("heat").are_yours_first);
    assert!(finder(Vec::new(), vec![kept("tt2", "Body Heat")]).find("heat").are_yours_first);
}

// Discover

fn choice(id: &str, name: &str, addon: &str, selected: bool) -> Choice {
    Choice { id: id.into(), name: name.into(), addon: (!addon.is_empty()).then(|| addon.to_owned()), selected }
}

fn discover(state: LoadState, items: Vec<Poster>) -> Discover {
    english();
    Discover {
        types: vec![choice("m", "movie", "", true), choice("s", "series", "", false)],
        catalogues: vec![choice("p", "Popular", "One", true), choice("q", "Popular", "Two", false), choice("n", "New", "Two", false)],
        filters: vec![Filter { name: "genre".into(), options: vec![choice("g", "", "", true), choice("g1", "Horror", "", false), choice("g2", "Western", "", false)] }],
        state,
        items: Arc::new(items),
        ..Discover::default()
    }
}

#[test]
fn names_what_is_open() {
    let discover = discover(Ready, Vec::new());
    assert_eq!(discover.name().as_deref(), Some("Popular films"));
    assert_eq!(discover.catalogues.iter().map(|one| discover.name_of(one)).collect::<Vec<_>>(), ["Popular, One", "Popular, Two", "New"]);
    assert_eq!(discover.genres().iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), ["g1", "g2"]);
    let filter = &discover.filters[0];
    assert!(filter.name_of(filter.options.first()) == "Any genre" && filter.name_of(None) == "Any genre");
    assert_eq!(filter.name_of(filter.options.get(1)), "Horror");
}

#[test]
fn knows_how_it_stands() {
    assert_eq!(discover(Loading, Vec::new()).standing(), Standing::Loading);
    assert_eq!(discover(Loading, vec![poster("a", &[])]).standing(), Standing::Showing);
    assert_eq!(discover(Failed, Vec::new()).standing(), Standing::Failed);
    assert_eq!(discover(Empty, Vec::new()).standing(), Standing::Empty);
}

fn texts(texts: &[&str]) -> Vec<String> { texts.iter().map(|one| (*one).to_owned()).collect() }

#[test]
fn remembers_the_way_to_a_choice() {
    let mut discover = discover(Ready, Vec::new());
    for (choice, before, trail) in [("s", &["row"][..], &["s"][..]), ("n", &["row"], &["m", "n"]), ("g1", &["row"], &["m", "p", "g1"]), ("g2", &["m", "p", "g1"], &["m", "p", "g2"])] {
        assert_eq!(discover.trail(choice, &texts(before)), trail);
    }
    discover.filters.push(Filter { name: "year".into(), options: vec![choice("y", "2024", "", false)] });
    assert_eq!(discover.trail("y", &texts(&["m", "p", "g1"])), ["m", "p", "g1", "y"]);
}

/// - `known`: which choices the core knows after which one, with "" for the first list and "-" for none.
async fn follow(trail: &[&str], known: &FxHashMap<&str, Vec<&str>>) -> Vec<String> {
    let state = RefCell::new((Vec::new(), "-".to_owned()));
    DiscoverTrail::follow(&texts(trail), async |choice| {
        let (opened, now) = &mut *state.borrow_mut();
        if choice.is_some_and(|choice| !known.get(now.as_str()).is_some_and(|all| all.contains(&choice))) { return false }
        *now = choice.unwrap_or_default().to_owned();
        opened.push(now.clone());
        true
    }).await;
    state.into_inner().0
}

#[test]
fn finds_the_way_back_to_a_choice() {
    exec::run_until(async {
        let known: FxHashMap<&str, Vec<&str>> =
            [("-", vec!["m", "s", "row"]), ("", vec!["m", "s", "p", "g1"]), ("s", vec!["q"]), ("q", vec!["g2"]), ("row", vec!["m"])].into_iter().collect();
        // The fourth is from a genre on the search page, which belongs to the first list.
        for (trail, opened) in [(&[][..], &[""][..]), (&["row"], &["row"]), (&["s", "q", "g2"], &["s", "q", "g2"]), (&["g1"], &["", "g1"]), (&["gone"], &[""])] {
            assert_eq!(follow(trail, &known).await, opened);
        }
    });
}

#[test]
fn leaves_out_what_came_before() {
    let series = Poster { r#type: "series".into(), ..poster("a", &[]) };
    let once = Poster::unique(&[poster("a", &[]), poster("b", &[]), poster("a", &[]), series]);
    assert_eq!(once.iter().map(|one| one.r#type.as_str()).collect::<Vec<_>>(), ["movie", "movie", "series"]);
}

#[test]
fn gives_each_genre_a_picture_of_its_own() {
    let wide = address("https://pictures.example/wide.jpg");
    let about = About { id: "a".into(), r#type: "movie".into(), state: Ready, background: wide.clone(), genres: texts(&["horror"]), ..About::default() };
    let genres = ["Horror", "Western", "Comedy"];
    let mut pictures = FxHashMap::default();
    GenrePicture::add(&mut pictures, genres, &[about], [poster("b", &["Western", "Comedy"])].iter());
    let first = pictures.clone();
    assert!(Some(&first["Horror"].address) == wide.as_ref() && first["Horror"].is_wide);
    assert!(!first["Western"].is_wide && !first.contains_key("Comedy"));
    // One that has a picture keeps it.
    GenrePicture::add(&mut pictures, genres, &[], [poster("c", &["Western"]), poster("d", &["Comedy"])].iter());
    assert!(pictures["Horror"] == first["Horror"] && pictures["Western"] == first["Western"] && pictures.contains_key("Comedy"));
}
