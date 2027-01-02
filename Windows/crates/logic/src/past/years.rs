//! The year that can be looked back on now, for the card and the menu that lead to it.

use super::{KeptYear, PastWords, Year, YearPart};
use crate::core::{Account, Core, WatchedPast, Words};
use crate::home::HomeShown;
use crate::letterboxd::{Letterboxd, LetterboxdWords};
use crate::platform::Lane;
use pplay_base::dates::Style;
use pplay_base::seal::{Problem, Seal};
use pplay_base::{Calendar, Date, InWords, Signal, blocking, exec, places, shared, tr, untracked};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

type GivesSeal = Arc<dyn Fn() -> Result<Seal, Problem> + Send + Sync>;

/// The year that can be looked back on now, for the card and the menu that lead to it. Window's thread only.
#[derive(Clone)]
pub struct Years(Rc<Inner>);

struct Inner {
    year: Signal<Option<Arc<Year>>>,
    /// Whose it is. What the last account watched is nobody else's to see.
    owner: Signal<Option<String>>,
    /// What is on the device of an account's year.
    kept: RefCell<Option<(String, KeptYear)>>,
    has_tidied: Cell<bool>,
    folder: PathBuf,
    seal: GivesSeal,
    /// One after the other, so that nobody reads what is about to be written.
    disk: Lane,
}

shared!(Years);

impl Years {
    fn new() -> Years {
        #[cfg(debug_assertions)]
        if crate::core::Demo::is_on() { return Years::with(crate::core::Demo::folder(), Arc::new(Seal::current)) }
        Years::with(places::kept(), Arc::new(Seal::current))
    }

    pub fn with(folder: PathBuf, seal: GivesSeal) -> Years {
        Years(Rc::new(Inner { year: Signal::default(), owner: Signal::default(), kept: RefCell::default(), has_tidied: Cell::new(false), folder, seal, disk: Lane::default() }))
    }

    fn owner(account: &Account) -> String { account.email.as_deref().map_or_else(|| HomeShown::GUEST.to_owned(), |email| HomeShown::owner_of(Some(email))) }

    /// The one that can be looked back on, if it is this account's.
    pub fn year_of(&self, account: &Account, now: Date) -> Option<Arc<Year>> {
        let year = self.0.year.get()?;
        let is_theirs = self.0.owner.with(|owner| owner.as_deref() == Some(Years::owner(account).as_str()));
        (is_theirs && Some(year.number) == Year::to_show(now, &Calendar::viewers())).then_some(year)
    }

    /// - `again`: something was watched since the last time.
    pub async fn look(&self, core: &Core, again: bool) {
        if Year::to_show(Date::now(), &Calendar::viewers()).is_none() { return self.tidy() }
        // Every account button asks, and once is enough.
        if !again && self.year_of(&core.account.peek(), Date::now()).is_some() { return }
        let Some(past) = core.past().await else { return };
        self.look_at(Arc::new(past), &core.account.peek(), Date::now()).await;
    }

    pub async fn look_at(&self, past: Arc<WatchedPast>, account: &Account, now: Date) {
        let Some(number) = Year::to_show(now, &Calendar::viewers()) else { return };
        let found = self.year(number, past, account, now).await;
        self.0.owner.set(Some(Years::owner(account)));
        self.0.year.set(found);
    }

    /// Any year. The one that can be looked back on is told with all that was ever known of it, and that is kept.
    pub async fn year(&self, number: i64, past: Arc<WatchedPast>, account: &Account, now: Date) -> Option<Arc<Year>> {
        let (calendar, diary) = (Calendar::viewers(), untracked(|| Letterboxd::shared().films()));
        if Some(number) != Year::to_show(now, &calendar) {
            return blocking(move || Year::of(&past, &diary.diary, number, Vec::new(), &calendar).map(Arc::new)).await
        }
        let (result, inner, owner) = (Rc::new(Cell::new(None)), self.0.clone(), Years::owner(account));
        let told = result.clone();
        self.0.disk.add(async move {
            let before = inner.kept(number, &owner).await;
            let (folder, seal, writer) = (inner.folder.clone(), inner.seal.clone(), owner.clone());
            let (year, next) = blocking(move || {
                let Some(before) = before else { return (Year::of(&past, &diary.diary, number, Vec::new(), &calendar), None) };
                let next = before.with(Year::titles_of(&past, number, &calendar));
                if next != before { next.write(&writer, &folder, &*seal) }
                (Year::told(&past, &diary.diary, number, next.titles.clone()), Some(next))
            }).await;
            if let Some(next) = next { *inner.kept.borrow_mut() = Some((owner, next)) }
            told.set(year.map(Arc::new));
        }).await;
        result.take()
    }

    /// For a film that closes: what was watched is kept with its year at once.
    pub async fn film_closed(&self, core: &Core) {
        if Year::to_show(Date::now(), &Calendar::viewers()).is_none() { return }
        // Until the core has the last place too.
        exec::seconds(3.0).await;
        self.look(core, true).await;
    }

    fn tidy(&self) {
        if self.0.has_tidied.replace(true) { return }
        let folder = self.0.folder.clone();
        drop(self.0.disk.add(async move { blocking(move || KeptYear::remove_all(&folder)).await }));
    }

    /// For tests.
    pub async fn flush(&self) { self.0.disk.flush().await }
}

impl Inner {
    /// `None` while it can't be read.
    async fn kept(&self, number: i64, owner: &str) -> Option<KeptYear> {
        if let Some((_, year)) = self.kept.borrow().as_ref().filter(|(known, year)| known == owner && year.number == number) { return Some(year.clone()) }
        let (folder, seal, owner) = (self.folder.clone(), self.seal.clone(), owner.to_owned());
        blocking(move || KeptYear::read(number, &owner, &folder, &*seal)).await
    }
}

pub struct YearWords;

impl YearWords {
    pub fn name(year: i64) -> String { tr!("Your %@", year) }

    /// "38 films and 9 series"
    pub fn count(year: &Year) -> String {
        Words::list(&PastWords::figures_of(year.films(), year.series()).iter().map(|figure| format!("{} {}", figure.number(), figure.name)).collect::<Vec<_>>())
    }

    pub fn month(month: i64) -> String {
        let calendar = Calendar::new("UTC", 2);
        if !(1..=12).contains(&month) { return String::new() }
        calendar.date(2026, month, 15, 12, 0, 0).map(|day| day.formatted_in(Style::MonthName, &calendar).as_heading()).unwrap_or_default()
    }

    pub fn diary(year: &Year) -> Option<String> { year.has_diary().then(|| tr!("Films from your Letterboxd diary count too.")) }

    /// All that a page says, for the screen reader.
    pub fn sentence(part: YearPart, year: &Year) -> String {
        let name = |title: &super::YearTitle| Some(title.title.name.clone());
        let parts: Vec<Option<String>> = match part {
            YearPart::Start => vec![Some(YearWords::name(year.number)), Some(tr!("A look back at what you watched"))],
            YearPart::Numbers => vec![Some(tr!("In %@ you watched %@", year.number, YearWords::count(year))), YearWords::diary(year)],
            YearPart::Month => {
                let Some((month, titles)) = year.fullest() else { return String::new() };
                let first = [Some(tr!("Your fullest month")), Some(YearWords::month(month)), Some(tr!("%lld titles", count = titles.len()))];
                first.into_iter().chain(titles.iter().take(3).map(|title| name(title))).collect()
            }
            YearPart::Most => std::iter::once(Some(tr!("Most of your time")))
                .chain(year.most().into_iter().flat_map(|title| [name(title), PastWords::time(title.seconds)]))
                .chain([Some(tr!("All the time since you began each of them"))]).collect(),
            YearPart::Ends => {
                let Some((first, last)) = year.ends() else { return String::new() };
                vec![Some(tr!("The first film")), name(first), LetterboxdWords::day(&first.day), Some(tr!("The last title")), name(last), LetterboxdWords::day(&last.day)]
            }
            YearPart::Stars => {
                let Some((title, rating)) = year.starred().and_then(|title| Some((title, title.rating?))) else { return String::new() };
                vec![Some(tr!("Your most stars")), name(title), Some(tr!("your rating is %@ out of 5", pplay_base::dates::number(rating))), Some(tr!("On Letterboxd"))]
            }
            YearPart::Wall => vec![Some(YearWords::name(year.number)), Some(YearWords::count(year)), YearWords::diary(year)],
        };
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}
