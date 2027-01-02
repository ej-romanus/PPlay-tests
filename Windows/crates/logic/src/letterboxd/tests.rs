use super::*;
use crate::anime::Fetch;
use crate::core::Url;
use crate::platform::Later;
use crate::title::AlikeTitle;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use pplay_base::exec::run_until;
use pplay_base::{AppLanguage, Date};
use pplay_draw::Picture;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

const FEED: &str = r#"<?xml version='1.0' encoding='utf-8'?>
<rss version="2.0" xmlns:letterboxd="https://letterboxd.com" xmlns:tmdb="https://themoviedb.org"><channel><title>Letterboxd - Marlow</title>
<item><title>Dust Choir, 2026 - ★★★½</title><guid isPermaLink="false">letterboxd-review-2</guid><pubDate>Thu, 24 Dec 2026 06:44:44 +1300</pubDate>
<letterboxd:watchedDate>2026-12-22</letterboxd:watchedDate><letterboxd:rewatch>Yes</letterboxd:rewatch>
<letterboxd:filmTitle>Dust Choir</letterboxd:filmTitle><letterboxd:filmYear>2026</letterboxd:filmYear>
<letterboxd:memberRating>3.5</letterboxd:memberRating><letterboxd:memberLike>No</letterboxd:memberLike><tmdb:movieId>1</tmdb:movieId>
<description><![CDATA[<p>Loud & long.</p>]]></description></item>
<item><title>Films with rain</title><guid isPermaLink="false">letterboxd-list-1</guid><pubDate>Wed, 23 Dec 2026 06:44:44 +1300</pubDate></item>
<item><title>Salt &amp; Smoke, 1999</title><guid isPermaLink="false">letterboxd-watch-1</guid><pubDate>Tue, 1 Dec 2026 20:00:00 +1300</pubDate>
<letterboxd:watchedDate>2026-11-30</letterboxd:watchedDate><letterboxd:rewatch>No</letterboxd:rewatch>
<letterboxd:filmTitle>Salt &amp; Smoke</letterboxd:filmTitle><letterboxd:filmYear>1999</letterboxd:filmYear><letterboxd:memberLike>Yes</letterboxd:memberLike></item>
</channel></rss>"#;

/// The file with all films. Made with other names and the same tables as Letterboxd's own.
const EXPORT: &str = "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\
    AABwAHAJ0BAAATBAAAAAA=";

fn export() -> Vec<u8> { STANDARD.decode(EXPORT).unwrap() }

fn film(name: &str, year: Option<i64>) -> LetterboxdFilm { LetterboxdFilm::new(name, year) }
fn some(text: &str) -> Option<String> { Some(text.to_owned()) }

#[test]
fn reads_the_diary_without_the_lists() {
    assert_eq!(LetterboxdFeed::read(FEED.as_bytes()).unwrap(), [
        LetterboxdEntry { name: "Dust Choir".into(), year: Some(2026), rating: Some(3.5), day: "2026-12-23".into(), watched_on: some("2026-12-22"), is_liked: false, is_review: true },
        LetterboxdEntry { name: "Salt & Smoke".into(), year: Some(1999), rating: None, day: "2026-12-01".into(), watched_on: some("2026-11-30"), is_liked: true, is_review: false },
    ]);
    assert!(LetterboxdFeed::read(b"<html><body>One moment</body></html>").is_none());
    assert!(LetterboxdFeed::read(b"").is_none());
}

#[test]
fn the_newest_rating_counts() {
    fn entry(rating: Option<f64>, day: &str) -> LetterboxdEntry {
        LetterboxdEntry { name: "Dust Choir".into(), year: Some(2026), rating, day: day.into(), watched_on: some(day), ..LetterboxdEntry::default() }
    }
    let mut diary = LetterboxdDiary::default();
    diary.take(&[entry(None, "2026-12-03"), entry(Some(4.0), "2026-12-02"), entry(Some(2.0), "2026-12-01")]);
    assert_eq!(diary.films(), [LetterboxdFilm { rating: Some(4.0), rated_on: some("2026-12-02"), watched_on: some("2026-12-03"), ..film("Dust Choir", Some(2026)) }]);
    // The film's page knows better than an entry from the same day, and an entry from a later day counts again.
    diary.rate("Dust Choir", Some(2026), 5.0, "2026-12-04");
    diary.take(&[entry(Some(3.0), "2026-12-04")]);
    assert_eq!(diary.films()[0].rating, Some(5.0));
    diary.take(&[entry(Some(1.0), "2026-12-05")]);
    assert!(diary.films()[0].rating == Some(1.0) && diary.films().len() == 1);
}

#[test]
fn a_rating_finds_its_film() {
    let mut diary = LetterboxdDiary::new(vec![film("Tide", Some(1990)), film("Tide", Some(2020))], None);
    diary.rate("TIDE", Some(2021), 4.0, "2026-12-04");
    assert_eq!(diary.films().iter().map(|film| film.rating).collect::<Vec<_>>(), [None, Some(4.0)]);
    diary.rate("Tide", Some(2005), 2.0, "2026-12-04");
    assert_eq!(diary.films().len(), 3);
}

// The file with all films

#[test]
fn reads_the_file_with_all_films() {
    let date = Date::now();
    let diary = LetterboxdExport::read(&export(), date).unwrap();
    let films = LetterboxdFilms::new(diary.clone());
    assert!(diary.films().len() == 4 && diary.brought_in == Some(date));
    // The diary has 3 stars, and they were changed later.
    assert_eq!(films.film("Dust Choir", Some("2026")).unwrap(), &LetterboxdFilm {
        rating: Some(2.5), rated_on: some("2024-01-02"), is_rating_sure: Some(true), watched_on: some("2024-02-01"), is_reviewed: true, ..film("Dust Choir", Some(2026))
    });
    assert_eq!(films.film("Salt, Smoke and Silver", Some("2000")).unwrap().name, "Salt, Smoke & \"Silver\"");
    assert_eq!(films.film("Cafe Lumen", None).unwrap().rating, Some(4.0));
    assert!(films.film("Nine Floors Down", Some("2026–")).unwrap().is_liked);
    assert!(films.film("Dial Tone", Some("2024")).is_none());        // deleted there
    assert_eq!(diary.loved().iter().map(|film| film.name.as_str()).collect::<Vec<_>>(), ["Café Lumen", "Nine Floors Down"]);
}

#[test]
fn other_files_are_no_export() {
    let file = export();
    assert!(LetterboxdExport::read(b"", Date::now()).is_none());
    assert!(LetterboxdExport::read(b"<html></html>", Date::now()).is_none());
    for end in [10, 200, file.len() - 30, file.len() - 1] { assert!(LetterboxdExport::read(&file[..end], Date::now()).is_none(), "{end}") }
    // Damaged anywhere, it may be read or not, and nothing worse.
    for place in (0..file.len()).step_by(7) {
        let mut damaged = file.clone();
        damaged[place] = 0xFF;
        LetterboxdExport::read(&damaged, Date::now());
    }
}

// What is seen

#[test]
fn names_are_compared_loosely() {
    assert_eq!(FilmName::plain("WALL·E"), FilmName::plain("Wall-E"));
    assert_eq!(FilmName::plain("Amélie"), "amelie");
    assert_eq!(FilmName::plain("Fire & Ice"), FilmName::plain("Fire and Ice"));
    assert_ne!(FilmName::plain("千と千尋の神隠し"), FilmName::plain("もののけ姫"));
    assert_eq!(FilmName::plain("…"), "…");
}

#[test]
fn knows_what_was_seen() {
    let films = LetterboxdFilms::new(LetterboxdDiary::new(vec![film("Dust Choir", Some(2026)), film("Tide", None)], None));
    let seen = SeenTitles { films: films.years.clone(), ..SeenTitles::new(["tt1".to_owned()], Default::default()) };
    assert!(seen.contains("tt1", "series", "Other", None));
    assert!(seen.contains("tt2", "movie", "Dust choir", Some("2025")));
    assert!(!seen.contains("tt2", "movie", "Dust Choir", Some("2020")));
    assert!(!seen.contains("tt2", "series", "Dust Choir", Some("2026")));
    assert!(seen.contains("tt3", "movie", "Tide", Some("1950")));
    assert!(!SeenTitles::default().contains("tt3", "movie", "Tide", Some("1950")));
}

#[test]
fn says_what_the_viewer_thought() {
    AppLanguage::set_viewer(&["en"], "GB", None);
    assert_eq!([0.5, 1.0, 3.5, 5.0].map(LetterboxdFilm::stars), ["½", "★", "★★★½", "★★★★★"]);
    assert_eq!(LetterboxdWords::line(None).main, "Rate or review");
    assert_eq!(LetterboxdWords::line(Some(&LetterboxdFilm { rating: Some(3.5), ..film("Tide", None) })).below, "Your rating");
    let watched = LetterboxdWords::line(Some(&LetterboxdFilm { rating: Some(3.5), watched_on: some("2026-12-23"), ..film("Tide", None) }));
    assert!(watched.main == "★★★½" && watched.below == "Your rating, watched 23 December 2026", "{watched:?}");
    assert_eq!(watched.spoken, "your rating is 3.5 out of 5, watched 23 December 2026");
    assert!(LetterboxdWords::day("soon").is_none());
}

// The ids of loved films

#[test]
fn finds_the_right_film() {
    fn title(id: &str, name: &str, release: &str) -> AlikeTitle {
        AlikeTitle { id: id.into(), r#type: "movie".into(), name: name.into(), release: some(release), ..AlikeTitle::default() }
    }
    let (film, titles) = (film("Tide", Some(2020)), [title("tt1", "Tides", "2020"), title("tt2", "Tide", "1990"), title("tt3", "Tide", "2021")]);
    assert_eq!(LetterboxdFinder::pick(&film, &titles).unwrap().id, "tt3");
    assert!(LetterboxdFinder::pick(&film, &titles[..2]).is_none());
    assert_eq!(LetterboxdFinder::address("Either/Or & more?").unwrap().as_str(), "https://v3-cinemeta.strem.io/catalog/movie/top/search=Either%2FOr%20%26%20more%3F.json");
}

// The profile

struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        Folder(std::env::temp_dir().join(format!("pplay-letterboxd-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))))
    }
}

impl Drop for Folder { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

fn someone() -> LetterboxdProfile { LetterboxdProfile::new("Marlow_7", "Marlow Finch") }

/// What is a picture here. The real ones are read by `pplay_pictures`.
fn reads(data: &[u8]) -> Option<Picture> { data.starts_with(b"picture").then(|| Picture::new(1, 1, vec![0; 4])) }

fn answers() -> Fetch {
    Rc::new(|address| Box::pin(async move {
        if address.as_str() == "https://letterboxd.com/marlow_7/rss/" {
            return Some((200, br#"
            <rss xmlns:letterboxd="https://letterboxd.com"><channel><item><guid>letterboxd-watch-1</guid><pubDate>Tue, 1 Dec 2026 20:00:00 +1300</pubDate>
            <letterboxd:filmTitle>Tide</letterboxd:filmTitle><letterboxd:filmYear>2020</letterboxd:filmYear><letterboxd:memberRating>4.5</letterboxd:memberRating>
            </item></channel></rss>"#.trim_ascii_start().to_vec()));
        }
        if address.path().contains("search=Tide") { return Some((200, br#"{"metas": [{"id": "tt3", "type": "movie", "name": "Tide", "releaseInfo": "2020"}]}"#.to_vec())) }
        Some((404, Vec::new()))
    }))
}

fn nobody() -> Fetch { Rc::new(|_| Box::pin(async { None })) }

fn rating(letterboxd: &Letterboxd) -> Option<f64> { letterboxd.films().film("Tide", Some("2020")).and_then(|film| film.rating) }
fn loved(letterboxd: &Letterboxd) -> Vec<String> { letterboxd.loved().iter().map(|title| title.id.clone()).collect() }

#[test]
fn the_films_stay_with_their_owner() {
    let folder = Folder::new();
    let path = folder.0.clone();
    run_until(async move {
        let first = Letterboxd::with(path.clone(), answers(), reads);
        first.refresh(false).await;
        assert!(first.films().diary.films().is_empty());        // nobody is signed in
        first.keep(someone(), None).await;
        first.refresh(false).await;
        assert_eq!(rating(&first), Some(4.5));
        assert_eq!(loved(&first), ["tt3"]);
        first.flush().await;

        let next = Letterboxd::with(path.clone(), nobody(), reads);
        next.refresh(false).await;
        assert_eq!(rating(&next), Some(4.5));
        assert_eq!(loved(&next), ["tt3"]);
        next.rate("Tide", Some(2020), 2.0).await;
        assert_eq!(Letterboxd::with(path.clone(), nobody(), reads).profile(), Some(someone()));
        assert_eq!(rating(&next), Some(2.0));
        next.keep(LetterboxdProfile::new("other", "Other"), None).await;
        assert!(next.films().diary.films().is_empty() && next.loved().is_empty());
        assert!(!path.join("Diary.json").exists());
    });
}

#[test]
fn a_wrong_file_changes_nothing() {
    let folder = Folder::new();
    let path = folder.0.clone();
    run_until(async move {
        let letterboxd = Letterboxd::with(path, answers(), reads);
        letterboxd.keep(someone(), None).await;
        letterboxd.refresh(false).await;
        assert!(!letterboxd.bring_in(b"something else".to_vec()).await);
        assert_eq!(letterboxd.films().diary.films().len(), 1);
        letterboxd.flush().await;
    });
}

#[test]
fn the_profile_is_there_at_the_next_start() {
    let folder = Folder::new();
    let path = folder.0.clone();
    run_until(async move {
        let first = Letterboxd::with(path.clone(), nobody(), reads);
        assert!(first.profile().is_none() && first.portrait().is_none());
        first.keep(someone(), Some(b"picture".to_vec())).await;
        let next = Letterboxd::with(path.clone(), nobody(), reads);
        assert_eq!(next.profile(), Some(someone()));
        next.flush().await;
        assert!(next.portrait().is_some());
        next.sign_out().await;
        assert!(next.profile().is_none() && next.portrait().is_none() && !path.exists());
    });
}

#[test]
fn the_picture_stays_only_with_its_owner() {
    let folder = Folder::new();
    let path = folder.0.clone();
    run_until(async move {
        let letterboxd = Letterboxd::with(path.clone(), nobody(), reads);
        letterboxd.keep(someone(), Some(b"picture".to_vec())).await;
        letterboxd.keep(LetterboxdProfile::new("marlow_7", "Marlow"), None).await;
        assert!(letterboxd.portrait().is_some() && letterboxd.profile().unwrap().name == "Marlow");
        letterboxd.keep(someone(), Some(b"not a picture".to_vec())).await;
        assert!(letterboxd.portrait().is_some());
        letterboxd.keep(LetterboxdProfile::new("other", "Other"), None).await;
        let next = Letterboxd::with(path, nobody(), reads);
        next.flush().await;
        assert!(letterboxd.portrait().is_none() && next.portrait().is_none());
    });
}

#[test]
fn damaged_files_count_as_nobody() {
    let folder = Folder::new();
    std::fs::create_dir_all(&folder.0).unwrap();
    std::fs::write(folder.0.join("Profile.json"), r#"{"username": "../x", "name": "X"}"#).unwrap();
    assert!(Letterboxd::with(folder.0.clone(), nobody(), reads).profile().is_none());
}

#[test]
fn only_real_usernames_make_an_address() {
    assert_eq!(LetterboxdProfile::page_of("Marlow_7").unwrap().as_str(), "https://letterboxd.com/marlow_7/");
    for name in ["", "a", "a/b", "a b", "..", "marlow?x=1"] { assert!(LetterboxdProfile::page_of(name).is_none(), "{name}") }
}

// The visit

fn address(text: &str) -> Url { Url::parse(text).unwrap() }

#[test]
fn knows_letterboxd_from_others() {
    assert!(LetterboxdVisit::is_letterboxd(&address("https://letterboxd.com/sign-in/")));
    for other in ["http://letterboxd.com/", "https://notletterboxd.com/", "https://letterboxd.com.example/"] { assert!(!LetterboxdVisit::is_letterboxd(&address(other)), "{other}") }
    assert!(LetterboxdVisit::is_picture(&address("https://a.ltrbxd.com/resized/avatar/x.jpg")));
    assert!(!LetterboxdVisit::is_picture(&address("https://pictures.example/avatar/x.jpg")));
    assert!(LetterboxdVisit::is_profile(&address("https://letterboxd.com/marlow_7/"), "Marlow_7"));
    assert!(!LetterboxdVisit::is_profile(&address("https://letterboxd.com/marlow_7/films/"), "Marlow_7"));
    assert!(!LetterboxdVisit::is_profile(&address("https://letterboxd.com/someone/"), "Marlow_7"));
}

fn cookie(name: &str, value: &str, domain: &str) -> Cookie { Cookie { name: name.into(), value: value.into(), domain: domain.into() } }

#[test]
fn reads_who_is_signed_in() {
    let right = cookie("letterboxd.signed.in.as", "Marlow_7", ".letterboxd.com");
    assert_eq!(LetterboxdVisit::username(&[cookie("other", "x", ".letterboxd.com"), right]).as_deref(), Some("Marlow_7"));
    assert!(LetterboxdVisit::username(&[cookie("letterboxd.signed.in.as", "Marlow_7", ".films.example")]).is_none());
    assert!(LetterboxdVisit::username(&[cookie("letterboxd.signed.in.as", "", ".letterboxd.com")]).is_none());
    assert!(LetterboxdVisit::username(&[]).is_none());
}

#[test]
fn only_films_of_imdb_have_a_page() {
    let page = |id: &str| VisitFilm { id: id.into(), name: String::new(), year: None }.page();
    assert_eq!(page("tt0111161").unwrap().as_str(), "https://letterboxd.com/imdb/tt0111161/");
    for id in ["kitsu:12", "tt12/..", "", "tmdb:278"] { assert!(page(id).is_none(), "{id}") }
}

/// Stands in for the view: goes wherever it is sent, and says what the page would have said.
#[derive(Default)]
struct FakeWeb { url: RefCell<Option<Url>>, cookies: RefCell<Vec<Cookie>>, says: RefCell<Value>, reloads: Cell<u32> }

impl LetterboxdWeb for FakeWeb {
    fn url(&self) -> Option<Url> { self.url.borrow().clone() }
    fn load(&self, page: Url) { *self.url.borrow_mut() = Some(page) }
    fn reload(&self) { self.reloads.set(self.reloads.get() + 1) }
    fn run(&self, _: &str) -> Later<Option<Value>> { let says = self.says.borrow().clone(); Box::pin(async move { Some(says) }) }
    fn cookies(&self) -> Later<Vec<Cookie>> { let cookies = self.cookies.borrow().clone(); Box::pin(async move { cookies }) }
}

fn visit(purpose: Purpose, web: &Rc<FakeWeb>, path: &Path) -> (Rc<LetterboxdVisit>, Letterboxd) {
    let keeper = Letterboxd::with(path.to_owned(), answers(), reads);
    (LetterboxdVisit::with(purpose, web.clone(), keeper.clone(), Rc::new(|_| Box::pin(async { Some(b"picture".to_vec()) }))), keeper)
}

async fn until(holds: impl Fn() -> bool) { for _ in 0..500 { if holds() { return } pplay_base::exec::millis(10).await } panic!("it never came") }

#[test]
fn signing_in_keeps_the_name_and_the_picture() {
    let folder = Folder::new();
    let path = folder.0.clone();
    run_until(async move {
        let web = Rc::new(FakeWeb::default());
        let (visit, keeper) = visit(Purpose::SignIn, &web, &path);
        visit.start(|_| {});
        assert_eq!(web.url().unwrap().as_str(), "https://letterboxd.com/sign-in/");
        web.cookies.borrow_mut().push(cookie("letterboxd.signed.in.as", "Marlow_7", ".letterboxd.com"));
        *web.says.borrow_mut() = json!({"picture": "https://a.ltrbxd.com/avatar/large.jpg", "name": " Marlow Finch "});
        visit.finished();
        until(|| visit.step() == VisitStep::Reading).await;
        assert_eq!(web.url().unwrap().as_str(), "https://letterboxd.com/marlow_7/");
        visit.finished();
        until(|| visit.step() == VisitStep::Done).await;
        assert!(keeper.profile() == Some(someone()) && keeper.portrait().is_some());
        keeper.flush().await;
    });
}

#[test]
fn reads_the_viewers_own_stars() {
    let stars = |now: Value| run_until(async move { LetterboxdVisit::rating(&FakeWeb { says: RefCell::new(now), ..FakeWeb::default() }).await });
    assert_eq!(stars(json!(0.7)), Some(3.5));
    for none in [json!(0.0), json!(null), json!(0.73), json!(1.5)] { assert_eq!(stars(none), None) }
}

#[test]
fn takes_the_file_with_all_films() {
    let folder = Folder::new();
    let path = folder.0.clone();
    run_until(async move {
        let web = Rc::new(FakeWeb::default());
        let (visit, keeper) = visit(Purpose::BringIn, &web, &path);
        keeper.keep(someone(), None).await;
        visit.start(|_| {});
        assert_eq!(visit.answers(true, None), WebPolicy::Allow);
        assert_eq!(visit.answers(true, Some("Attachment; filename=all.zip")), WebPolicy::Download);
        let file = visit.file_begins(&path);
        std::fs::write(&file, export()).unwrap();
        visit.file_is_here();
        until(|| visit.step() == VisitStep::Done).await;
        assert!(!file.exists() && keeper.films().diary.films().len() == 5);
        visit.file_is_here();
        assert_eq!(visit.step(), VisitStep::NoFile);
        keeper.flush().await;
    });
}

#[test]
fn links_that_lead_away_open_elsewhere() {
    let folder = Folder::new();
    let opened = Rc::new(RefCell::new(Vec::new()));
    let web = Rc::new(FakeWeb::default());
    let (visit, _keeper) = visit(Purpose::Look, &web, &folder.0);
    let notes = opened.clone();
    visit.start(move |link| notes.borrow_mut().push(link));
    assert_eq!(visit.goes_to(&address("https://letterboxd.com/films/"), true, false), WebPolicy::Allow);
    assert_eq!(visit.goes_to(&address("https://checks.example/"), false, false), WebPolicy::Allow);
    assert_eq!(visit.goes_to(&address("https://films.example/"), true, false), WebPolicy::Cancel);
    assert_eq!(visit.goes_to(&address("mailto:a@films.example"), true, false), WebPolicy::Cancel);
    assert_eq!(visit.goes_to(&address("https://letterboxd.com/data/export/"), true, true), WebPolicy::Cancel);
    assert_eq!(opened.borrow().len(), 1);
}

/// Whatever is wrong with a file, it may say nothing, but reading it has to come back. Each round is always the same.
#[test]
fn nonsense_in_the_file_does_no_harm() {
    let good = export();
    let mut state = 0_u64;
    let mut dice = |most: usize| {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % most as u64) as usize
    };
    // What is packed hardly ever gets as far as the tables, so one of those comes in between.
    let table = b"Date,Name,Year,Letterboxd URI,Rating,Watched Date\n2024-01-02,\"A, \"\"film\"\"\",1994,https://a.example,4.5,2024-01-01\n";
    for round in 0..8000 {
        let mut bytes = if round % 2 == 0 { good.clone() } else { table.to_vec() };
        for _ in 0..=dice(6) {
            if bytes.is_empty() { break }
            let place = dice(bytes.len());
            let end = bytes.len().min(place + 1 + dice(12));
            match dice(5) {
                0 => bytes[place] = [0, 0xFF, 0x7F, 0x80, b'9', b'-'][dice(6)],
                1 => drop(bytes.drain(place..end)),
                2 => { let part = bytes[place..end].to_vec(); bytes.splice(place..place, part); }
                3 => bytes[place..end].fill(b'9'),
                _ => bytes.truncate(bytes.len() - dice(21).min(bytes.len())),
            }
        }
        if round % 2 == 0 { let _ = LetterboxdExport::read(&bytes, Date::now()); } else { let _ = super::letterboxd_export::Table::read(&bytes); }
    }
}
