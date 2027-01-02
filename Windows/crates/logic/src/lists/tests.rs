use super::*;
use crate::core::{BoardRow, LoadState, Poster, Url};
use pplay_base::exec::run_until;
use pplay_base::{Date, Settings, net};
use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Shaped as MDBList's own description of its answers has it.
const ANSWER: &str = r#"
    [{"id": 2236, "user_id": 5, "user_name": "snoak", "user_avatar_url": null, "user_avatar_frame": "", "name": "Lighthouse Films, Ranked", "slug": "lighthouse",
      "description": "All of them.", "mediatype": "movie", "items": 120, "movies": 120, "shows": 0, "seasons": 0, "episodes": 0, "likes": 41, "private": false,
      "dynamic": false, "liked": null, "poster": ["https://p.example/1.jpg", "/2.jpg", "http://p.example/3.jpg"]},
     {"id": "7", "user_name": null, "name": "Mixed", "description": "  ", "mediatype": "", "items": 12, "movies": null, "shows": null, "likes": null, "dynamic": true},
     {"id": 8, "user_name": "a", "name": "Only counted together", "mediatype": "show", "items": 9, "movies": null, "shows": null, "poster": {"poster": "https://p.example/8.jpg"}},
     {"id": 9, "name": "Episodes", "mediatype": "episode", "items": 60, "movies": 0, "shows": 0},
     {"id": 10, "name": "Empty", "mediatype": "movie", "items": 0},
     {"id": 11, "name": "Nobody else’s", "mediatype": "movie", "items": 4, "private": true},
     {"id": 12, "mediatype": "movie", "items": 4}, {"name": "Without a number"}, 7, null]"#;

fn paths(lists: &[TitleList]) -> Vec<&str> { lists.iter().map(|list| list.path.as_str()).collect() }

#[test]
fn reads_lists_however_odd_they_are() {
    let lists = TitleList::read(ANSWER.as_bytes()).unwrap();
    assert_eq!(paths(&lists), ["lists/2236", "lists/7", "lists/8"]);
    assert!(lists[0].owner.as_deref() == Some("snoak") && lists[0].about.as_deref() == Some("All of them.") && lists[0].size() == Some(120));
    assert!(lists[0].kinds() == [ListKind::Films] && lists[0].is_ranked());
    assert_eq!(lists[0].posters.as_ref().unwrap().iter().map(Url::as_str).collect::<Vec<_>>(), ["https://p.example/1.jpg", "https://image.tmdb.org/t/p/w342/2.jpg"]);
    assert!(lists[1].owner.is_none() && lists[1].about.is_none() && lists[1].size() == Some(12) && lists[1].kinds() == [ListKind::Films, ListKind::Series]);
    assert!(!lists[1].is_ranked());
    assert!(lists[2].kinds() == [ListKind::Series] && lists[2].size() == Some(9) && lists[2].posters.as_ref().unwrap().len() == 1);
    for odd in ["", "{}", "null", "<html>", r#"{"error": "Invalid API key!"}"#] { assert!(TitleList::read(odd.as_bytes()).is_none(), "{odd}") }
    assert_eq!(TitleList::read_one(br#"{"id": 3, "name": "One", "movies": 2, "shows": 30}"#).unwrap().kinds(), [ListKind::Series, ListKind::Films]);
    assert!(TitleList::read_one(b"[]").is_none());
}

fn list(id: i64, name: &str, likes: Option<i64>, count: i64) -> TitleList {
    TitleList { path: format!("lists/{id}"), name: name.into(), count: Some(count), likes, ..TitleList::default() }
}

#[test]
fn the_best_fit_comes_first_and_the_most_liked_of_the_same() {
    let found = vec![list(1, "All about horror", Some(900), 10), list(2, "Horror", Some(3), 10), list(3, "horror!", Some(20), 10), list(4, "Horror movies", Some(5), 80),
                     list(5, "Horror of the 80s", Some(60), 10), list(6, "Something else", Some(5000), 10), list(7, "Horror of the 90s", None, 10)];
    assert_eq!(paths(&TitleList::sorted(found.clone(), "horror")), ["lists/3", "lists/4", "lists/5", "lists/7", "lists/1", "lists/6"]);
    assert_eq!(TitleList::once(found.into_iter().chain([list(1, "Another name", None, 10)]).collect()).len(), 6);
}

#[test]
fn reads_titles_that_can_be_opened() {
    let answer = r#"
        {"movies": [
          {"id": 1, "rank": 1, "title": "The Long Low Tide", "imdb_id": "tt9000002", "mediatype": "movie", "release_year": 2025, "poster": "https://p.example/a.jpg",
           "ratings": [{"source": "imdb", "value": 8.4, "votes": 5}, {"source": "letterboxd", "value": "4.2"}, {"source": "tomatoes", "value": null},
                       {"source": "metacritic", "value": 0}, {"source": "popcorn", "value": 700}, {"source": "somebody", "value": 5}, 3]},
          {"id": 2, "title": "Nobody numbered it", "imdb_id": null, "mediatype": "movie"}, {"id": 3, "title": "Oddly numbered", "imdb_id": "9", "mediatype": "movie"},
          {"id": 4, "title": null, "imdb_id": "tt9000004"}, {"title": "Only in ids", "ids": {"imdb": "tt9000005"}, "release_year": 0}, null],
         "shows": [{"title": "Kestrel Station", "imdb_id": "tt9000001", "mediatype": "show", "release_year": "2026"}, {"title": "A season", "imdb_id": "tt9000009", "mediatype": "season"}],
         "seasons": [], "pagination": {"has_more": true, "next_cursor": "abc"}}"#;
    let page = ListedTitle::read(answer.as_bytes()).unwrap();
    let titles = &page.titles;
    assert_eq!(page.next.as_deref(), Some("abc"));
    assert_eq!(titles.iter().map(|title| title.id.as_str()).collect::<Vec<_>>(), ["tt9000002", "tt9000005", "tt9000001"]);
    assert_eq!(titles.iter().map(|title| title.r#type.as_str()).collect::<Vec<_>>(), ["movie", "movie", "series"]);
    assert_eq!(titles[0].ratings, [(Rater::Imdb, 8.4), (Rater::Letterboxd, 4.2)].into_iter().collect());
    assert!(titles[1].year.is_none() && titles[2].poster().release.as_deref() == Some("2026"));
    assert!(ListOrder::Rated(Rater::Letterboxd).note(&titles[0]).as_deref() == Some("4.2") && ListOrder::Rated(Rater::Tomatoes).note(&titles[0]).is_none());
    assert!(ListOrder::Newest.note(&titles[0]).as_deref() == Some("2025") && ListOrder::Own.note(&titles[0]).is_none());
    assert_eq!(ListedTitle::read(br#"[{"title": "Flat", "imdb_id": "tt9000003", "mediatype": "show"}]"#).unwrap().titles[0].r#type, "series");
    assert_eq!(ListedTitle::read(br#"{"movies": [], "pagination": {"has_more": false, "next_cursor": "abc"}}"#), Some(ListedPage::default()));
    for odd in ["", "null", "{}", r#"{"error": "no"}"#, r#"{"movies": 4}"#] { assert!(ListedTitle::read(odd.as_bytes()).is_none(), "{odd}") }
}

#[test]
fn every_order_has_a_word_at_mdblist() {
    assert_eq!(ListOrder::all(true).into_iter().filter(|order| order.sort().is_none()).collect::<Vec<_>>(), [ListOrder::Own]);
    assert!(ListOrder::all(true).contains(&ListOrder::Rated(Rater::Anime)) && !ListOrder::all(false).contains(&ListOrder::Rated(Rater::Anime)));
    assert!(list(1, "Best anime", None, 10).is_anime() && !list(1, "Animated", None, 10).is_anime());
}

// The words

/// What `Wished` makes of the words that come up here is tested with it.
fn asks(words: &str) -> bool { ListWords::asks(words, 2026, |rest, _| ["horror", "terror"].contains(&rest)) }

#[test]
fn asks_for_a_list() {
    for words in ["letterboxd top 500", "Letterboxd", "imdb top 250", "rotten tomatoes certified fresh", "top 100 horror", "best horror list", "horror list", "lists about time travel",
                  "list of heist films", "listas de terror", "liste horror", "ホラー リスト", "топ 100", "top 250"] { assert!(asks(words), "{words}") }
}

#[test]
fn is_a_title_or_something_else() {
    for words in ["top gun", "Top Gun: Maverick", "the list", "list", "schindler's list", "Schindler’s List", "the black list", "the blacklist", "the bucket list", "the hit list",
                  "top 5", "the wish list", "best in show", "a24", "criterion", "christmas films", "nolan", "", "300"] { assert!(!asks(words), "{words}") }
}

#[test]
fn asks_again_without_what_only_says_that_a_list_is_wanted() {
    assert_eq!(ListWords::questions("a24"), ["a24"]);
    assert_eq!(ListWords::questions("Letterboxd  top 500"), ["Letterboxd top 500"]);
    assert_eq!(ListWords::questions("letterboxd list of heist films"), ["letterboxd list of heist films", "heist"]);
    assert_eq!(ListWords::questions("lists about space"), ["lists about space", "space"]);
    assert_eq!(ListWords::questions("the imdb top 250 list"), ["the imdb top 250 list", "imdb top 250"]);
    assert_eq!(ListWords::questions("list of films"), ["list of films", "films"]);
    assert_eq!(ListWords::questions("the list"), ["the list"]);
}

#[test]
fn tells_how_well_a_name_fits() {
    assert_eq!(ListWords::fit("IMDb Top 250 Movies", "imdb top 250"), ListFit::Whole);
    assert_eq!(ListWords::fit("Christmas", "christmas films"), ListFit::Whole);
    assert_eq!(ListWords::fit("A24: Everything", "a24"), ListFit::Beginning);
    assert_eq!(ListWords::fit("Every A24 film", "a24"), ListFit::Words);
    assert_eq!(ListWords::fit("Best of Pixar", "a24"), ListFit::None);
    assert_eq!(ListWords::fit("Films", "the films"), ListFit::Whole);
}

#[test]
fn knows_an_address() {
    let Some(LinkedTo::List(list)) = ListWords::linked("https://www.mdblist.com/lists/Snoak/latest-horror?sort=rank") else { panic!() };
    assert!(list.path == "lists/snoak/latest-horror" && list.name == "Latest horror" && list.owner.as_deref() == Some("snoak") && list.size().is_none());
    assert_eq!(ListWords::linked("mdblist.com/lists/snoak/latest-horror/"), Some(LinkedTo::List(list)));
    assert_eq!(ListWords::linked("https://letterboxd.com/dave/list/official-top-250/"), Some(LinkedTo::Closed("Letterboxd")));
    assert_eq!(ListWords::linked("https://www.imdb.com/chart/top/"), Some(LinkedTo::Closed("IMDb")));
    assert_eq!(ListWords::linked("https://m.imdb.com/de/list/ls012345678/"), Some(LinkedTo::Closed("IMDb")));
    for other in ["https://mdblist.com/lists/snoak", "https://mdblist.com/movie/tt1", "https://letterboxd.com/film/heat-1995/", "https://www.imdb.com/title/tt0113277/",
                  "https://films.example/lists/a/b", "schindler's list", "a24", "", "https://mdblist.com/lists/../user"] { assert!(ListWords::linked(other).is_none(), "{other}") }
}

#[test]
fn leads_to_letterboxds_own_search() {
    assert_eq!(ListWords::letterboxd_search("letterboxd list heist films").unwrap().as_str(), "https://letterboxd.com/search/lists/heist+films/");
    assert_eq!(ListWords::letterboxd_search("what/ever? é").unwrap().as_str(), "https://letterboxd.com/search/lists/what%2Fever%3F+%C3%A9/");
    assert_eq!(ListWords::letterboxd_search("Letterboxd").unwrap().as_str(), "https://letterboxd.com/lists/");
}

#[test]
fn finds_the_lists_of_the_viewers_own_addons() {
    fn row(addon: &str, name: &str, r#type: &str, state: LoadState) -> BoardRow {
        let item = Poster { id: "tt1".into(), r#type: r#type.into(), poster: Url::parse("https://p.example/1.jpg").ok(), ..Poster::default() };
        BoardRow { id: format!("{addon}/{name}/{type}"), name: name.into(), r#type: r#type.into(), addon: addon.into(), state, problem: None, items: Arc::new(vec![item]) }
    }
    fn ids(lists: &[AddonList]) -> Vec<&str> { lists.iter().map(|list| list.id.as_str()).collect() }
    use LoadState::{Failed, Ready, Waiting};
    let board = [row("Trakt", "Late heists", "movie", Ready), row("Stremboxd", "Top 250", "movie", Waiting), row("Trakt", "Heist", "movie", Ready), row("Trakt", "Heist", "series", Ready),
                 row("Trakt", "Heist again", "movie", Failed)];
    let heists = AddonList::fitting("heist films", &board);
    assert_eq!(ids(&heists), ["Trakt/Heist/movie", "Trakt/Heist/series", "Trakt/Late heists/movie"]);
    assert!(heists[0].posters.len() == 1 && heists[0].name != heists[1].name);
    assert_eq!(ids(&AddonList::fitting("stremboxd top 250", &board)), ["Stremboxd/Top 250/movie"]);
    assert!(AddonList::fitting("tide", &board).is_empty());
}

// Asking

/// Answers like MDBList, and notes what it was asked.
struct Asked { questions: RefCell<Vec<String>>, answers: Vec<(&'static str, u16, String)> }

fn asked(answers: &[(&'static str, u16, &str)]) -> Rc<Asked> {
    Rc::new(Asked { questions: RefCell::default(), answers: answers.iter().map(|(part, status, answer)| (*part, *status, (*answer).to_owned())).collect() })
}

impl Asked {
    fn answer(&self, address: Url) -> net::Answer {
        let text = address.as_str().replace("https://api.mdblist.com/", "");
        let found = self.answers.iter().find(|(part, ..)| text.contains(part));
        self.questions.borrow_mut().push(text);
        let (status, body) = found.map_or((404, String::new()), |(_, status, answer)| (*status, answer.clone()));
        net::Answer { status, headers: std::iter::empty::<(&str, &str)>().collect(), body: body.into_bytes().into(), url: address }
    }

    fn base(self: &Rc<Self>) -> MdbList { self.base_with(Some("k")) }

    fn base_with(self: &Rc<Self>, key: Option<&str>) -> MdbList {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let folder = std::env::temp_dir().join(format!("pplay-lists-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let (asked, key) = (self.clone(), key.map(str::to_owned));
        let fetch = move |address| {
            let asked = asked.clone();
            // It takes a moment, as the net does.
            Box::pin(async move { pplay_base::exec::millis(20).await; Some(asked.answer(address)) }) as Pin<Box<dyn Future<Output = _>>>
        };
        MdbList::with(folder, Arc::new(move || key.clone()), Rc::new(fetch), Rc::new(Date::now))
    }
}

fn page(ids: std::ops::RangeInclusive<i64>, next: Option<&str>, r#type: &str) -> String {
    let entries: Vec<String> = ids.map(|id| format!(r#"{{"title": "Title {id}", "imdb_id": "tt900{id}", "mediatype": "{type}"}}"#)).collect();
    format!(r#"{{"{type}s": [{}], "pagination": {{"next_cursor": {}}}}}"#, entries.join(","), next.map_or("null".to_owned(), |next| format!("\"{next}\"")))
}

#[test]
fn goes_on_from_page_to_page() {
    // The second page has nothing that can be opened, and the third begins with one that was there before.
    let asked = asked(&[("cursor=b", 200, r#"{"movies": [{"title": "Unnumbered"}], "pagination": {"next_cursor": "c"}}"#), ("cursor=c", 200, &page(3..=5, None, "movie")),
                        ("lists/1/items", 200, &page(1..=3, Some("b"), "movie"))]);
    let reader = ListReader::new(asked.base());
    run_until(async move {
        let wish = ListWish { path: "lists/1".into(), kind: ListKind::Films, order: ListOrder::Rated(Rater::Letterboxd) };
        reader.open(wish.clone()).await;
        assert!(reader.state() == ListState::Showing && reader.titles().len() == 3 && reader.has_more());
        reader.more().await;
        assert_eq!(reader.titles().iter().map(|title| title.name.as_str()).collect::<Vec<_>>(), ["Title 1", "Title 2", "Title 3", "Title 4", "Title 5"]);
        assert!(!reader.has_more());
        reader.more().await;
        reader.open(wish).await;
        let questions = asked.questions.borrow();
        assert_eq!(questions.len(), 3);
        assert!(questions[0].starts_with("lists/1/items?limit=100&mediatype=movie&append_to_response=poster%2Cratings_all&sort=letterrating&order=asc"), "{}", questions[0]);
    });
}

#[test]
fn says_why_there_is_nothing() {
    let state = |status: u16, answer: &str, key: Option<&str>| {
        let reader = ListReader::new(asked(&[("lists/1/items", status, answer)]).base_with(key));
        run_until(async move {
            reader.open(ListWish { path: "lists/1".into(), kind: ListKind::Series, order: ListOrder::Own }).await;
            reader.state()
        })
    };
    let (films, series) = (page(1..=2, None, "movie"), page(1..=2, None, "show"));
    assert_eq!(state(200, &films, Some("k")), ListState::Empty);
    assert_eq!(state(200, "<html>", Some("k")), ListState::Failed(MdbFailure::Unreachable));
    assert_eq!(state(403, "", Some("k")), ListState::Failed(MdbFailure::Refused));
    assert_eq!(state(429, "", Some("k")), ListState::Failed(MdbFailure::UsedUp));
    assert_eq!(state(200, &series, None), ListState::Failed(MdbFailure::NoKey));
    assert_eq!(state(200, &series, Some("k")), ListState::Showing);
}

#[test]
fn what_is_there_stays_when_the_next_page_does_not_come() {
    let reader = ListReader::new(asked(&[("cursor=b", 500, ""), ("lists/1/items", 200, &page(1..=3, Some("b"), "movie"))]).base());
    run_until(async move {
        reader.open(ListWish { path: "lists/1".into(), kind: ListKind::Films, order: ListOrder::Own }).await;
        reader.more().await;
        assert!(reader.state() == ListState::Showing && reader.titles().len() == 3 && reader.is_stuck() && reader.has_more());
    });
}

#[test]
fn looks_for_a_list_twice_at_most() {
    run_until(async {
        let asked = asked(&[("query=heist&", 200, r#"[{"id": 1, "name": "Heist", "items": 5, "mediatype": "movie"}]"#), ("lists/search", 200, "[]")]);
        let found = ListFinder { base: asked.base() }.lists("list of heist films").await.unwrap();
        assert!(found.len() == 1 && found[0].name == "Heist");
        assert_eq!(asked.questions.borrow().len(), 2);
        assert!(ListFinder { base: asked.base() }.lists("nothing at all").await.unwrap().is_empty());
        let refused = ListFinder { base: self::asked(&[("lists/search", 401, "")]).base() };
        assert_eq!(refused.lists("heist").await, Err(MdbFailure::Refused));
    });
}

#[test]
fn popular_lists_take_turns() {
    fn lists(ids: std::ops::RangeInclusive<i64>) -> String {
        format!("[{}]", ids.map(|id| format!(r#"{{"id": {id}, "name": "List {id}", "items": 5}}"#)).collect::<Vec<_>>().join(","))
    }
    run_until(async {
        let both = asked(&[("lists/top", 200, &lists(1..=3)), ("lists/curated", 200, &lists(3..=9))]);
        let names: Vec<String> = ListFinder { base: both.base() }.popular(6).await.into_iter().map(|list| list.name).collect();
        assert_eq!(names, ["List 1", "List 3", "List 2", "List 4", "List 5", "List 6"]);
        let one = asked(&[("lists/curated", 200, &lists(1..=2))]);
        assert_eq!(ListFinder { base: one.base() }.popular(ListFinder::MOST_POPULAR).await.len(), 2);
    });
}

#[test]
fn an_answer_is_kept_for_a_day_and_forgotten_with_the_key() {
    run_until(async {
        let asked = asked(&[("lists/1", 200, r#"{"id": 1, "name": "One", "items": 5}"#)]);
        let base = asked.base();
        let (one, two) = (base.page("lists/1", &[]).await.unwrap(), base.page("lists/1", &[]).await.unwrap());
        assert!(one == two && asked.questions.borrow().len() == 1);
        assert!(asked.questions.borrow()[0].ends_with("?apikey=k"));
        base.forget().await;
        base.page("lists/1", &[]).await.unwrap();
        assert_eq!(asked.questions.borrow().len(), 2);
    });
    // As the Swift app writes it.
    let page = MdbPage { answer: Arc::new(b"{}".to_vec()), has_more: true, total: None };
    assert_eq!(serde_json::to_string(&page).unwrap(), r#"{"answer":"e30=","hasMore":true}"#);
}

#[test]
fn asks_of_two_at_once_only_once() {
    run_until(async {
        let asked = asked(&[("lists/1", 500, "")]);
        let base = asked.base();
        let both = pplay_base::exec::all([base.page("lists/1", &[]), base.page("lists/1", &[])]).await;
        assert!(both.iter().all(|found| *found == Err(MdbFailure::Unreachable)) && asked.questions.borrow().len() == 1);
    });
}

// What is kept

#[test]
fn keeps_the_newest_thirty() {
    Settings::alone();
    let kept = KeptLists::new();
    for number in 1..=32 { kept.toggle(&TitleList { path: format!("lists/{number}"), name: format!("List {number}"), ..TitleList::default() }) }
    assert!(kept.lists().len() == 30 && kept.lists()[0].name == "List 32");
    let last = TitleList { path: "lists/32".into(), name: "Another name by now".into(), ..TitleList::default() };
    kept.toggle(&last);
    assert!(!kept.holds(&last) && KeptLists::new().lists() == kept.lists());
}

#[test]
fn survive_an_update() {
    Settings::alone();
    Settings::set(KeptLists::KEY, br#"[{"path": "lists/1", "name": "Old", "posters": 7, "new": true}, {"path": "lists/2"}, {"name": "Nowhere"}]"#.to_vec());
    assert_eq!(paths(&KeptLists::new().lists()), ["lists/1", "lists/2"]);
}

// The page

#[test]
fn the_page_turns_to_the_kind_that_there_is() {
    Settings::alone();
    let asked = asked(&[("mediatype=movie", 200, r#"{"movies": []}"#), ("mediatype=show", 200, &page(1..=12, None, "show")),
                        ("lists/a/b", 200, r#"{"id": 5, "name": "Best of them", "user_name": "a"}"#)]);
    let list = ListPage::with(TitleList::of("a", "b"), asked.base());
    run_until(async move {
        list.read(true).await;
        assert_eq!(list.list.peek().path, "lists/5");
        list.read(true).await;
        assert_eq!(list.chosen.peek(), Some(ListKind::Series));
        list.read(true).await;
        assert!(list.reader.titles().len() == 12 && list.is_numbered() && list.kinds().len() == 2);
        assert_eq!(list.facts(), "By a on MDBList");
        list.hides_seen.set(true);
        let seen = || crate::letterboxd::SeenTitles::new(["tt9002".to_owned()], Default::default());
        assert_eq!(list.lines(seen), (0..12).filter(|place| *place != 1).collect::<Vec<_>>());
        assert_eq!(list.spoken(2, &list.reader.titles()[1]), "Number 2, Title 2");
        list.toggle_kept();
        assert!(list.is_kept() && KeptLists::shared().lists()[0].posters.as_ref().unwrap().len() == 3);
    });
    assert!(ListPage::mark(30, 5, true) == Some(19) && ListPage::mark(4, 5, true) == Some(3) && ListPage::mark(0, 5, true).is_none() && ListPage::mark(30, 5, false).is_none());
}
