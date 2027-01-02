use super::wished_tests::folder;
use super::*;
use crate::core::Url;
use crate::home::HomePlan;
use crate::lists::{MdbList, Rater};
use crate::people::{PeopleFinder, Person};
use crate::taste::TasteTable;
use crate::title::PopularLists;
use pplay_base::exec::{run_until, spawn, yield_now};
use pplay_base::{AppLanguage, Date, net};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

static FACTS: LazyLock<Vec<Fact>> = LazyLock::new(|| FactTable::read(Cow::Borrowed(b"\
tt0000001\tM\tThe Long Road\t1962\t227\tGB\tbh\tQ100\tQ201\t7*\t\t100\t95\t70\t\t120
tt0000002\tM\tSmall Hours\t1999\t92\tKR\tr\tQ101\tQ202,Q201\t0\t\t61\t80\t12.5\t\t40
tt0000003\tM\tGolden Reef\t2009\t162\tUS\tap\tQ101\tQ203\t3\t\t83\t81\t2923\t\t150
tt0000004\tM\tFlicker\t1901\t2\tFR\tj\tQ102\t\t0\t\t\t\t\t\t90
tt0000005\tM\tBad Weather\t2011\t100\tUS\te\tQ103\tQ202\t0\t\t9\t4\t1\t\t30
tt0000006\tS\tHarbour\t2008\t\tUS\tf\tQ104\tQ202\t0\t16\t\t\t\t5\t110
tt0000007\tS\tLong Shift\t1994\t\tUS\th\tQ104\tQ203\t0\t23\t\t\t\t15\t100
broken line")));

static PEOPLE: LazyLock<PeopleFinder> = LazyLock::new(|| {
    let people = [("Q101", "Ida Marlow"), ("Q201", "Peter Fenn"), ("Q202", "Ruth Okafor")];
    PeopleFinder::of(people.map(|(id, name)| Cow::Owned(Person { id: id.into(), name: name.into(), picture: None, about: None })))
});

type Base = fn(&Url) -> (u16, String);

/// - `base`: what MDBList says to a question. `None` for no key.
fn answers(base: Option<Base>) -> Answers {
    answers_of(base.is_some(), move |address| base.map_or((500, String::new()), |base| base(address)))
}

fn answers_of(has_key: bool, base: impl Fn(&Url) -> (u16, String) + 'static) -> Answers {
    AppLanguage::set("en");
    let listed = |address: Url| {
        if !address.path().contains("genre=Drama.json") { return r#"{"metas":[]}"#.to_owned() }
        let r#type = if address.path().contains("/series/") { "series" } else { "movie" };
        let ids: &[(&str, &str)] = if r#type == "movie" { &[("tt0000001", "8.3"), ("tt0000003", "7.9"), ("tt0000005", "3.1")] } else { &[("tt0000006", "9.5"), ("tt0000007", "7.8")] };
        let titles: Vec<String> =
            ids.iter().map(|(id, rating)| format!(r#"{{"id":"{id}","type":"{type}","name":"{id}","imdbRating":"{rating}","releaseInfo":"2005"}}"#)).collect();
        format!(r#"{{"metas":[{}]}}"#, titles.join(","))
    };
    let fetch = move |address: Url| -> crate::platform::Later<Option<net::Answer>> {
        let (status, body) = base(&address);
        let answer = net::Answer { status, headers: std::iter::empty::<(&str, &str)>().collect(), body: body.into_bytes().into(), url: address };
        Box::pin(async { Some(answer) })
    };
    Answers {
        facts: || &FACTS,
        people: || &PEOPLE,
        lists: PopularLists::with(folder("answers"), Rc::new(move |address| Box::pin(std::future::ready(Some((200, listed(address).into_bytes()))))), Rc::new(Date::now)),
        table: TasteTable::none,
        base: MdbList::with(folder("base"), Arc::new(move || has_key.then(|| "k".to_owned())), Rc::new(fetch), Rc::new(Date::now)),
        works: Rc::new(|_| Box::pin(async { None })),
        ratings: Rc::new(|_| Box::pin(async { Default::default() })),
    }
}

fn answer(text: &str, answers: Answers) -> Option<Answer> {
    let question = Question::read(text, 2026, &[]).unwrap_or_else(|| panic!("{text}"));
    run_until(async move { answers.answer(question, "2026-12-31").await })
}

fn names_from(text: &str, answers: Answers) -> Vec<String> {
    let Some(answer) = answer(text, answers) else { return vec!["nothing".to_owned()] };
    answer.parts.into_iter().flat_map(|part| {
        let head = part.r#type.to_owned() + &part.rater.map(|rater| format!(" {}", rater.raw())).unwrap_or_default();
        std::iter::once(head).chain(part.entries.into_iter().map(|entry| entry.poster.name + &entry.value.map(|value| format!(" {value}")).unwrap_or_default())).collect::<Vec<_>>()
    }).collect()
}

fn names(text: &str) -> Vec<String> { names_from(text, answers(None)) }

#[test]
fn puts_the_facts_in_order() {
    assert_eq!(names("longest movie ever"), ["movie", "The Long Road 3 h 47 min", "Golden Reef 2 h 42 min", "Bad Weather 1 h 40 min", "Small Hours 1 h 32 min"]);
    assert_eq!(names("shortest film")[1], "Small Hours 1 h 32 min", "and not one of two minutes");
    assert_eq!(names("most oscars"), ["movie", "The Long Road 7 Oscars", "Golden Reef 3 Oscars"]);
    assert_eq!(names("best picture winners"), ["movie", "The Long Road 1962"]);
    // "$2.9B" in America is "$2.9bn" in Britain.
    let (billions, millions) = (names("highest grossing movie"), |dollars: f64| std::thread::spawn(move || Answers::money(dollars)).join().unwrap());
    assert_eq!(billions[..3], ["movie".to_owned(), format!("Golden Reef {}", millions(2_923_000_000.0)), format!("The Long Road {}", millions(70_000_000.0))]);
    assert_eq!(names("most emmys"), ["series", "Long Shift 23 Emmys", "Harbour 16 Emmys"]);
    assert_eq!(names("longest series")[1..], ["Long Shift 15 seasons", "Harbour 5 seasons"]);
}

#[test]
fn asks_metacritic_without_a_key() {
    let answer = answer("highest rated metacritic movie/show", answers(None)).unwrap();
    // Four films are too few to say it is the best of all, and there is no series at all.
    assert!(answer.parts.iter().map(|part| part.rater).eq([Some(Rater::Imdb); 2]) && answer.lack == Some(Lack::Key(Rater::Metacritic)));
    assert!(answer.parts[1].entries.iter().map(|entry| entry.value.as_deref()).eq([Some("9.5"), Some("7.8")]));
}

#[test]
fn knows_who_made_and_who_played() {
    assert_eq!(names("ida marlow films in order"), ["movie", "Small Hours 1999", "Golden Reef 2009"]);
    assert_eq!(names("best films with ruth okafor on metacritic"), ["movie metacritic", "Small Hours 61", "Bad Weather 9"]);
    assert_eq!(names("oldest film by ruth okafor"), ["nothing"]);
    assert_eq!(names("best film by nobody known"), ["nothing"]);
}

/// One title with ten votes and a hundred, one that everybody knows, and one that isn't out.
fn catalogue(address: &Url) -> (u16, String) {
    if !address.path().contains("catalog/movie") { return (200, r#"{"shows":[]}"#.to_owned()) }
    let title = |id: usize, name: String, value: f64, votes: i64| format!(
        r#"{{"imdb_id":"tt{}","title":"{name}","release_year":2001,"mediatype":"movie","ratings":[{{"source":"letterboxd","value":{value},"votes":{votes}}}]}}"#, 1_000_000 + id);
    let others = address.query().is_some_and(|asked| asked.contains("letterrating")).then(|| title(50, "Three friends".into(), 5.0, 3));
    let all: Vec<String> = others.into_iter().chain((0..9).map(|id| title(id, format!("Known {id}"), 4.0 - id as f64 / 10.0, 500_000))).collect();
    (200, format!(r#"{{"movies":[{}]}}"#, all.join(",")))
}

#[test]
fn a_handful_of_votes_is_not_enough() {
    let found = names_from("highest rated movie on letterboxd", answers(Some(catalogue)));
    assert!(found[..3] == ["movie letterboxd", "Known 0 4.0", "Known 1 3.9"] && !found.iter().any(|name| name.starts_with("Three")), "{found:?}");
    assert_eq!(names_from("lowest rated movie on letterboxd", answers(Some(catalogue)))[1], "Known 8 3.2");
}

#[test]
fn says_why_it_asks_somebody_else() {
    let asked = |base: Option<Base>| answer("highest rated movie on letterboxd", answers(base)).unwrap();
    let (refused, used) = (asked(Some(|_| (401, String::new()))), asked(Some(|_| (429, String::new()))));
    assert!(refused.lack == Some(Lack::Refused) && used.lack == Some(Lack::UsedUp) && refused.parts[0].rater == Some(Rater::Imdb));
    assert_eq!(asked(None).lack, Some(Lack::Key(Rater::Letterboxd)));
}

/// What is asked of MDBList, word for word.
#[test]
fn asks_for_what_was_said() {
    let heard = Rc::new(RefCell::new(Vec::<Url>::new()));
    let place = heard.clone();
    let answers = answers_of(true, move |address| { place.borrow_mut().push(address.clone()); (200, r#"{"movies":[]}"#.to_owned()) });
    answer("best sci-fi horror films from the 90s under 2 hours on letterboxd", answers);
    let heard = heard.borrow();
    assert!(heard.len() == 3 && heard.iter().all(|address| address.path() == "/catalog/movie"));
    // All three go out at once, so any of them can be the first.
    let asked = |address: &Url| address.query_pairs().filter(|(name, _)| name != "apikey").map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("&");
    let mut lines: Vec<String> = heard.iter().map(asked).collect();
    lines.sort_unstable();
    let common = "limit=100&released_to=2026-12-31&append_to_response=poster,ratings_all,genres&genre=science-fiction&genre=horror&genre_mode=and&year_min=1990&year_max=1999\
                  &runtime_min=41&runtime_max=120";
    assert_eq!(lines, ["imdbvotes&sort_order=desc", "imdbvotes&sort_order=desc&score_min=70", "letterrating&sort_order=desc"].map(|end| format!("{common}&sort={end}")));
}

/// With a key the site is asked about each title of a person that it has no number for.
#[test]
fn asks_about_someones_titles() {
    let answers = answers_of(true, |address| {
        assert!(address.path().starts_with("/imdb/movie/tt"));
        let value = if address.path().ends_with("tt0000003") { 4.1 } else { 3.2 };
        (200, format!(r#"{{"ratings":[{{"source":"letterboxd","value":{value}}}]}}"#))
    });
    let base = answers.base.clone();
    let answers = Answers { ratings: Rc::new(move |title| { let base = base.clone(); Box::pin(async move { base.ratings_of(&title).await }) }), ..answers };
    assert_eq!(names_from("ida marlow films ranked on letterboxd", answers), ["movie letterboxd", "Golden Reef 4.1", "Small Hours 3.2"]);
}

#[test]
fn keeps_the_answer_until_something_else_is_asked() {
    let asking = Rc::new(Asking::new(answers(None)));
    let look = |words: &str, rater: Option<Rater>| {
        let (asking, wish) = (asking.clone(), Wish { words: words.into(), rater, is_here: true });
        run_until(async move { asking.look(wish, None).await });
    };
    look("best movies on imdb", None);
    assert!(asking.answer.peek().is_some() && !asking.is_looking.peek() && asking.raters() == [Rater::Imdb, Rater::Metacritic]);
    asking.answer.set(None);
    look("best movies on imdb", None);
    assert!(asking.answer.peek().is_none(), "it was there already, so nobody looked again");
    look("best movies", None);
    look("best movies on imdb", None);

    // Only the site is another one, so what was there stays while it looks.
    let (one, wish) = (asking.clone(), Wish { words: "best movies on imdb".into(), rater: Some(Rater::Letterboxd), is_here: true });
    let task = spawn(async move { one.look(wish, Some(std::time::Duration::from_secs(60))).await });
    let one = asking.clone();
    run_until(async move { while !one.is_looking.peek() { yield_now().await } });
    assert!(asking.answer.peek().is_some() && asking.raters() == [Rater::Imdb, Rater::Metacritic, Rater::Letterboxd]);
    task.cancel();

    look("Tom Hanks", None);
    assert!(asking.question.peek().is_none() && asking.answer.peek().is_none() && !asking.is_looking.peek());
}

#[test]
fn says_what_stands_above_an_answer() {
    AppLanguage::set("en");
    let question = Question::read("best korean thrillers from the 90s", 2026, &[]).unwrap();
    assert_eq!(AnswerWords::heading(&question, Some(Rater::Tomatoes)), "Highest on Rotten Tomatoes");
    assert_eq!(AnswerWords::about(&question, HomePlan::FILMS, None), "Films · Thriller · South Korea · 1990–1999");
    let entry = Entry { poster: FACTS[0].poster(), value: Some("97%".into()) };
    assert_eq!(AnswerWords::spoken(1, &entry, Some(Rater::Tomatoes)), "Number 1, The Long Road, 1962, Rotten Tomatoes 97%");
    assert_eq!(AskedRows::facts(&entry.poster).as_deref(), Some("1962 · Adventure · Drama"));
    assert!(AskedRows::mark(Some(Rater::Tomatoes), "42%") == Some("mark-tomato-rotten") && AskedRows::mark(Some(Rater::Imdb), "8.4").is_none());
}

/// So long an answer takes with everything that comes with PPlay, or with the demo's titles when PPLAY_DEMO is the address of its server.
/// `cargo test --release -p pplay-logic -- --ignored --nocapture how_long`
#[test]
#[ignore = "only measures"]
fn how_long_an_answer_takes() {
    use std::time::Instant;
    let begin = Instant::now();
    let facts = FactTable::shipped();
    println!("{} facts read in {:?}", facts.len(), begin.elapsed());
    assert!(!facts.is_empty());
    for code in super::wish_words_tests::CODES {
        let begin = Instant::now();
        Question::read("la película más larga", 2026, &[WishWords::questions(code).unwrap()]);
        println!("the first question in {code} is read in {:?}", begin.elapsed());
    }
    for text in ["longest film ever", "most oscars", "best korean thrillers on metacritic", "best films by ida marlow", "best documentaries"] {
        let mut all = answers(None);
        all.facts = FactTable::shipped;
        // As full as the real lists: 50 titles on each page, each with a story.
        let title = |fact: &Fact| serde_json::json!({
            "id": fact.id, "type": fact.r#type, "name": fact.name, "imdbRating": "7.0", "releaseInfo": fact.year.map(|year| year.to_string()),
            "genres": fact.genres, "description": "Somebody looks for something in a town by the sea. ".repeat(4),
        });
        let pages: Vec<Vec<u8>> = facts.chunks(50).map(|facts| serde_json::json!({ "metas": facts.iter().map(title).collect::<Vec<_>>() }).to_string().into_bytes()).collect();
        let next = std::cell::Cell::new(0);
        all.lists = PopularLists::with(folder("long"), Rc::new(move |_| { next.set(next.get() + 1); Box::pin(std::future::ready(Some((200, pages[next.get() % pages.len()].clone())))) }),
                                       Rc::new(Date::now));
        let begin = Instant::now();
        let question = Question::new(text, 2026).unwrap();
        let read = begin.elapsed();
        let found = run_until(async move { all.answer(question, "2026-12-31").await });
        // It counts what the lists took too, which the net does otherwise.
        println!("{text}: read in {read:?}, answered in {:?}, {} parts", begin.elapsed(), found.map_or(0, |found| found.parts.len()));
    }
}
