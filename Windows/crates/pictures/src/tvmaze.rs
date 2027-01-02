//! TVmaze's open list of series.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pplay_base::dates::Date;
use pplay_base::net::Url;
use pplay_base::{clock, places, sleep};
use pplay_logic::anime::{AnimeIndex, AnimeNumber, Fetch, KeptAnswers, Now, PublicList, Site};
use pplay_logic::core::address;
use pplay_logic::pictures::WantedStill;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// TVmaze's open list of series, asked for pictures of them and of their episodes. It only gets the number of a series, and what
/// it says stays on this device for some days. Window's thread only; what takes time happens elsewhere.
pub struct TVmaze {
    shows: KeptAnswers<Show>,
    episodes: KeptAnswers<Arc<Vec<Listed>>>,
    /// Says which series on IMDb the sites for anime mean.
    anime: AnimeIndex,
    now: Now,
    rests_until: Cell<Option<Date>>,
    /// When it was last asked for a poster, by the clock that nobody sets.
    last_poster: Cell<Option<Instant>>,
}

/// One of its episodes. It counts some series in another way than the add-ons, such as One Piece by year.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<i64>,
    /// In seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aired: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Url>,
}

/// A series as it has it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Show {
    /// 0 for one that it doesn't have.
    pub number: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster: Option<Url>,
}

/// The list was asked. Its picture is `None` when the list has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found { pub picture: Option<Url> }

/// IMDb's number of a series, which is the one the list knows.
enum Series { Known(String), Unknown, Unreached }

const DAY: f64 = 24.0 * 60.0 * 60.0;
/// It answers twenty questions in ten seconds. A page of search results can have more series without a poster.
const PAUSE: Duration = Duration::from_millis(600);

impl TVmaze {
    /// Keeps what it says in the app's folder. There is one for the whole app, which [`crate::TitlePictures`] and [`crate::EpisodeStills`] share.
    pub(crate) fn usual() -> TVmaze { TVmaze::with(places::cache(), PublicList::live(), AnimeIndex::shared().clone(), Rc::new(Date::now)) }

    pub fn with(folder: PathBuf, fetch: Fetch, anime: AnimeIndex, now: Now) -> TVmaze {
        TVmaze {
            shows: KeptAnswers::new(folder.join("TVmazeShows.json"), 1000, fetch.clone(), now.clone(), TVmaze::read_show,
                Some(Show { number: 0, poster: None }),
                                    |show| if show.number == 0 { 3.0 * DAY } else if show.poster.is_none() { 14.0 * DAY } else { 60.0 * DAY }),
            // A series can have a thousand episodes, so fewer of these are kept. Pictures of new ones come after some days.
            episodes: KeptAnswers::new(folder.join("TVmazeEpisodes.json"), 60, fetch, now.clone(), |answer| TVmaze::read_episodes(answer).map(Arc::new),
                Some(Arc::default()), |_| 2.0 * DAY),
            anime, now, rests_until: Cell::new(None), last_poster: Cell::new(None),
        }
    }

    /// `None` when it couldn't be asked. Its picture is `None` when the list has none, or none that is surely of this episode.
    pub async fn picture(&self, wanted: &WantedStill) -> Option<Found> {
        match self.series(&wanted.id).await {
            Series::Unreached => None,
            Series::Unknown => Some(Found::default()),
            Series::Known(number) => self.list(&number).await.map(|all| Found { picture: TVmaze::matching(wanted, &all).and_then(|one| one.picture.clone()) }),
        }
    }

    /// `None` when it couldn't be asked. Its picture is `None` when the list has none.
    /// - `title`: the id of a series.
    pub async fn poster(&self, title: &str) -> Option<Found> {
        let number = match self.series(title).await {
            Series::Unreached => return None,
            Series::Unknown => return Some(Found::default()),
            Series::Known(number) => number,
        };
        if self.shows.known(&number).await.is_none() {
            // One after the other, and not for what was scrolled away meanwhile.
            while let Some(last) = self.last_poster.get() {
                let since = clock::now().saturating_duration_since(last);
                if since >= PAUSE { break }
                sleep(PAUSE - since).await;
            }
            self.last_poster.set(Some(clock::now()));
        }
        self.show(&number).await.map(|show| Found { picture: show.poster })
    }

    async fn series(&self, id: &str) -> Series {
        let Some(number) = AnimeNumber::of(id) else { return Series::Unknown };
        if number.site == Site::Imdb { return Series::Known(number.number) }
        if !number.site.is_for_anime() { return Series::Unknown }
        match self.anime.entries(id, &[]).await {
            None => Series::Unreached,
            Some(entries) => entries.into_iter().find_map(|entry| entry.imdb).map_or(Series::Unknown, Series::Known),
        }
    }

    async fn show(&self, series: &str) -> Option<Show> {
        // Each episode of a series asks. While the list can't be reached, they don't all wait for it one after the other.
        if self.rests_until.get().is_some_and(|until| until - (self.now)() > 0.0) { return None }
        let show = self.shows.value(series, address(&format!("https://api.tvmaze.com/lookup/shows?imdb={series}"))?).await;
        if show.is_none() { self.rest() }
        show
    }

    async fn list(&self, series: &str) -> Option<Arc<Vec<Listed>>> {
        let show = self.show(series).await?;
        if show.number == 0 { return Some(Arc::default()) }
        let all = self.episodes.value(&show.number.to_string(), address(&format!("https://api.tvmaze.com/shows/{}/episodes?specials=1", show.number))?).await;
        if all.is_none() { self.rest() }
        all
    }

    fn rest(&self) { self.rests_until.set(Some((self.now)() + 20.0)) }

    pub fn read_show(answer: &[u8]) -> Option<Show> {
        let entry: Value = serde_json::from_slice(answer).ok()?;
        Some(Show { number: entry["id"].as_i64()?, poster: picture(&entry) })
    }

    pub fn read_episodes(answer: &[u8]) -> Option<Vec<Listed>> {
        let list: Vec<serde_json::Map<String, Value>> = serde_json::from_slice(answer).ok()?;
        Some(list.into_iter().map(|entry| {
            let entry = Value::Object(entry);
            Listed { name: entry["name"].as_str().unwrap_or_default().to_owned(), season: entry["season"].as_i64(), number: entry["number"].as_i64(),
                     aired: entry["airstamp"].as_str().and_then(Date::from_iso).map(Date::since_1970), picture: picture(&entry) }
        }).collect())
    }

    // MARK: Which one it is

    /// A wrong picture is worse than none, so the number alone isn't enough: the name or the day has to agree too.
    pub fn matching<'a>(wanted: &WantedStill, all: &'a [Listed]) -> Option<&'a Listed> {
        let has_number = |it: &Listed| it.season.is_some() && it.season == wanted.season && it.number == wanted.episode;
        let apart = |it: &Listed| Some((wanted.released?.since_1970() - it.aired?).abs());
        // Lists disagree by a day or so, because of time zones and showings after midnight.
        let is_near = |it: &Listed| apart(it).is_some_and(|apart| apart < 2.1 * DAY);
        let name = plain(&wanted.name);
        if !name.is_empty() && !is_only_number(&name) {
            let named: Vec<&Listed> = all.iter().filter(|it| plain(&it.name) == name).collect();
            if let Some(one) = named.iter().find(|it| has_number(it)) { return Some(one) }
            let mut near = named.iter().filter(|it| is_near(it));
            if let (Some(one), None) = (near.next(), near.next()) { return Some(one) }
            // Months apart it is another season's episode of the same name. Within a season the add-on's day can be made up.
            match named[..] {
                [] => {}
                [one] => if one.season == wanted.season || apart(one).is_none_or(|apart| apart < 90.0 * DAY) { return Some(one) },
                _ => return None,
            }
        }
        // A special has no number in the list, and comes out on the day of any episode.
        if wanted.season == Some(0) { return None }
        let near: Vec<&Listed> = all.iter().filter(|it| it.number.is_some() && is_near(it)).collect();
        // "Episode 3" isn't the second, even if the lists are a week apart.
        if let [one] = near[..] { return (has_number(one) || !is_only_number(&name)).then_some(one) }
        // More came out that day. With names in two languages nothing says which is which, unless neither has a name.
        near.into_iter().find(|it| has_number(it) && (name.is_empty() || is_only_number(&name)) && is_only_number(&plain(&it.name)))
    }
}

/// The small one is 250 points wide, less than a card on a large screen.
fn picture(entry: &Value) -> Option<Url> {
    let images = &entry["image"];
    images["original"].as_str().or_else(|| images["medium"].as_str()).and_then(address)
}

/// Without accents, capitals and signs. "Part 2" and "(2)" are the same.
fn plain(name: &str) -> String {
    let mut base = '\0';
    let folded: String = name.chars().map(|letter| match letter { '\u{ff01}'..='\u{ff5e}' => char::from_u32(letter as u32 - 0xfee0).unwrap_or(letter),
        _ => letter }).nfd()
        // Accents are only accents in the alphabets of Europe. Elsewhere such signs make another letter.
        .filter(|letter| { let is_mark = is_combining_mark(*letter); if !is_mark { base = *letter } !is_mark || base >= '\u{0510}' })
            .flat_map(char::to_lowercase).nfc().collect();
    folded.split(|letter: char| !letter.is_alphanumeric() && !is_combining_mark(letter)).filter(|word| !word.is_empty() && *word != "part" && *word != "the")
        .collect()
}

/// "Episode 5", which every season has.
fn is_only_number(plain: &str) -> bool { plain.strip_prefix("episode").unwrap_or(plain).chars().all(char::is_numeric) }
