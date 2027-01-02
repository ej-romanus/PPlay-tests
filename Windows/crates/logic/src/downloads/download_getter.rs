//! Waits for the best source as Play does, and hands it to the store.

use super::{DownloadError, DownloadProblem, Downloads, EpisodeName};
use crate::core::{Core, CoreCommand, Phase, Sources};
use crate::shell::{FilmAbout, TitleRef};
use crate::title::{DataLimit, SourceAim, SourceChoice, SourceChooser, SourceTaste};
use pplay_base::exec::seconds;
use pplay_base::tidy::Saved;
use pplay_base::{Signal, TaskSlot, clock, dates, places, shared, tr, untracked};
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GetterProblem {
    pub title: String,
    pub text: String,
    /// The others that wait would come to the same.
    pub goes_for_all: bool,
}

impl GetterProblem {
    fn new(title: String, text: String) -> GetterProblem { GetterProblem { title, text, goes_for_all: false } }

    fn of(error: &DownloadError) -> GetterProblem {
        GetterProblem { title: tr!("The download didn’t start"), text: error.to_string(), goes_for_all: error.problem() == Some(DownloadProblem::NoRoom) }
    }

    pub fn missed(missed: &[String], series: &str) -> GetterProblem {
        GetterProblem::new(
            tr!("%lld episodes are missing", count = missed.len() as i64),
            tr!("None of your add-ons has a source that PPlay can download for %@ of %@.", dates::list_in("en", missed), series),
        )
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WantedDownload {
    /// With the film or episode in `video`.
    pub title: TitleRef,
    pub about: FilmAbout,
    /// Picked by hand. Otherwise the best one is looked for.
    #[serde(skip)]
    pub choice: Option<SourceChoice>,
    /// One of a season's, which are asked for together.
    pub is_of_many: bool,
}

impl WantedDownload {
    fn is(&self, title: &TitleRef) -> bool { self.title.id == title.id && self.title.video == title.video }

    fn example() -> WantedDownload {
        let title = TitleRef { video: Some(String::new()), ..TitleRef::new("series", "", "") };
        WantedDownload { title, about: FilmAbout::default(), choice: None, is_of_many: true }
    }

    /// "S1 E4", or the whole name of what has no number.
    fn number(&self) -> String {
        let detail = self.about.detail.as_deref();
        EpisodeName::of(detail).map(|episode| episode.short()).unwrap_or_else(|| detail.unwrap_or(&self.title.name).to_owned())
    }

    fn name(&self) -> String {
        if EpisodeName::of(self.about.detail.as_deref()).is_none() { self.title.name.clone() } else { format!("{}, {}", self.title.name, self.number()) }
    }
}

/// What became of one that was looked for.
enum End {
    Added,
    Problem(GetterProblem),
    /// Something else needs the core now.
    Later,
}

/// Even the slowest add-on should have answered by then.
const LIMIT: Duration = Duration::from_secs(45);
/// Nobody waits for the picture here, so slow add-ons get longer than Play gives them.
const PATIENCE: Duration = Duration::from_secs(10);
const STEP: f64 = 0.2;
/// So many steps without its sources mean that something else opened another title.
const MOST_LOST: usize = 10;

/// Waits for the best source as Play does, and hands it to the store. One after the other, because the core has one title open.
///
/// While that belongs to a film that plays, or to another title's page, the rest waits. So nobody has to stay on a page for it.
/// The episodes of a season are kept, and go on when PPlay is opened again.
pub struct DownloadGetter {
    /// Those that still need a source.
    wanted: Signal<Arc<Vec<WantedDownload>>>,
    /// The one that the core is asked for now.
    pub current: Signal<Option<WantedDownload>>,
    /// Stays until the viewer has seen it.
    pub problem: Signal<Option<GetterProblem>>,
    holder: Signal<Option<String>>,
    is_free: RefCell<Rc<dyn Fn(&TitleRef) -> bool>>,
    /// Those of a season without a source.
    missed: RefCell<Vec<WantedDownload>>,
    work: TaskSlot,
    core: Cell<Option<&'static Core>>,
    store: &'static Downloads,
    file: Option<PathBuf>,
}

shared!(DownloadGetter);

impl DownloadGetter {
    fn new() -> DownloadGetter { DownloadGetter::with(Downloads::shared(), Some(places::kept().join("DownloadsToFind.json"))) }

    /// - `file`: where the episodes of seasons are kept. `None` keeps nothing.
    pub fn with(store: &'static Downloads, file: Option<PathBuf>) -> DownloadGetter {
        let wanted = file.as_ref().and_then(|file| std::fs::read(file).ok()).map(|data| Saved::list(Some(&data), &WantedDownload::example(), &["title.id"]).0);
        DownloadGetter {
            wanted: Signal::new(Arc::new(wanted.unwrap_or_default())), current: Signal::new(None), problem: Signal::new(None), holder: Signal::new(None),
            is_free: RefCell::new(Rc::new(|_| true)), missed: RefCell::default(), work: TaskSlot::new(), core: Cell::new(None), store, file,
        }
    }

    pub fn wanted(&self) -> Arc<Vec<WantedDownload>> { self.wanted.get() }
    pub fn is_busy(&self) -> bool { self.wanted.with(|wanted| !wanted.is_empty()) }

    /// The title whose sources the viewer looks through, which needs the core for itself.
    pub fn holder(&self) -> Option<String> { self.holder.get() }
    pub fn set_holder(&'static self, holder: Option<String>) {
        if holder == self.holder.peek() { return }
        let is_over = holder.is_none();
        self.holder.set(holder);
        if is_over { self.begin() }
    }

    /// Whether the core may be asked for this title now.
    pub fn set_is_free(&self, is_free: impl Fn(&TitleRef) -> bool + 'static) { *self.is_free.borrow_mut() = Rc::new(is_free) }

    /// How many episodes of a series still need a source.
    pub fn left(&self, title: &str) -> usize { self.wanted.with(|wanted| wanted.iter().filter(|one| one.is_of_many && one.title.id == title).count()) }

    /// The series with episodes that still need a source, in their order.
    pub fn series(&self) -> Vec<TitleRef> {
        self.wanted.with(|wanted| {
            let mut seen = FxHashSet::default();
            wanted.iter().filter(|one| one.is_of_many && seen.insert(&one.title.id)).map(|one| one.title.clone()).collect()
        })
    }

    pub fn is_asking(&self, title: &TitleRef) -> bool { self.wanted.with(|wanted| wanted.iter().any(|one| one.is(title))) }

    fn edit(&self, edit: impl FnOnce(&mut Vec<WantedDownload>)) { self.wanted.update(|wanted| edit(Arc::make_mut(wanted))) }

    // Asking for something

    /// - `title`: with the film or episode in `video`.
    pub fn get(&'static self, title: TitleRef, about: FilmAbout, choice: Option<SourceChoice>, core: &'static Core) {
        // Someone waits for this one, so it doesn't stand behind a whole season.
        let is_current = self.current.peek_with(|current| current.as_ref().is_some_and(|current| current.is(&title)));
        if !is_current { self.edit(|wanted| wanted.retain(|one| !((one.is_of_many || choice.is_some()) && one.is(&title)))) }
        if untracked(|| self.is_asking(&title)) { return }
        self.edit(|wanted| {
            let place = wanted.iter().position(|one| one.is_of_many).unwrap_or(wanted.len());
            wanted.insert(place, WantedDownload { title, about, choice, is_of_many: false });
        });
        self.go_on(core);
    }

    /// Several episodes, one after the other. What goes wrong is said once, at the end.
    pub fn get_many(&'static self, episodes: Vec<(TitleRef, FilmAbout)>, core: &'static Core) {
        let new: Vec<_> = episodes.into_iter().filter(|(title, _)| !untracked(|| self.is_asking(title)))
            .map(|(title, about)| WantedDownload { title, about, choice: None, is_of_many: true }).collect();
        self.edit(|wanted| wanted.extend(new));
        self.go_on(core);
    }

    /// Goes on with what was left when PPlay was closed. Call it once the core has started.
    pub fn go_on(&'static self, core: &'static Core) {
        self.core.set(Some(core));
        self.keep();
        self.begin();
    }

    /// The other episodes of this series aren't wanted any more.
    pub fn stop(&'static self, title: &str) {
        self.work.cancel();
        self.current.set(None);
        self.edit(|wanted| wanted.retain(|one| !(one.is_of_many && one.title.id == title)));
        self.missed.borrow_mut().retain(|one| one.title.id != title);
        self.keep();
        self.begin();
    }

    fn keep(&self) {
        let Some(file) = &self.file else { return };
        let many: Vec<WantedDownload> = self.wanted.peek_with(|wanted| wanted.iter().filter(|one| one.is_of_many).cloned().collect());
        // It is small, and PPlay may be closed right after.
        if many.is_empty() { let _ = std::fs::remove_file(file); } else if let Ok(data) = serde_json::to_vec(&many) { let _ = places::write_lightly(file, &data); }
    }

    // One after the other

    fn begin(&'static self) {
        let Some(core) = self.core.get().filter(|_| self.current.peek_with(Option::is_none) && !self.wanted.peek_with(|wanted| wanted.is_empty())) else { return };
        // It may be in the middle of a wait.
        self.work.start(async move {
            while !self.wanted.peek_with(|wanted| wanted.is_empty()) {
                let next = self.wanted.peek_with(|wanted| wanted.iter().find(|one| self.may_ask(one, core)).cloned());
                let Some(next) = next else { seconds(2.0).await; continue };
                self.current.set(Some(next.clone()));
                let end = self.fetch(&next, core).await;
                self.current.set(None);
                match end { End::Later => {} End::Added => self.finish(next, None), End::Problem(problem) => self.finish(next, Some(problem)) }
            }
        });
    }

    fn may_ask(&self, wanted: &WantedDownload, core: &Core) -> bool {
        // A single one says at once that there is no connection. A season can wait for it.
        let is_free = self.is_free.borrow().clone();
        core.phase.peek() == Phase::Ready && self.holder.peek().as_ref() != Some(&wanted.title.id) && untracked(|| is_free(&wanted.title))
            && !(wanted.is_of_many && core.is_offline.peek())
    }

    fn finish(&self, one: WantedDownload, problem: Option<GetterProblem>) {
        self.edit(|wanted| wanted.retain(|other| !other.is(&one.title)));
        let series = one.title.clone();
        if let Some(problem) = problem {
            let goes_for_all = problem.goes_for_all;
            if !one.is_of_many || goes_for_all { self.problem.set(Some(problem)) } else { self.missed.borrow_mut().push(one) }
            if goes_for_all { self.edit(|wanted| wanted.retain(|one| !one.is_of_many)) }
        }
        if untracked(|| self.left(&series.id)) == 0 {
            let (others, rest): (Vec<_>, Vec<_>) = self.missed.take().into_iter().partition(|one| one.title.id == series.id);
            *self.missed.borrow_mut() = rest;
            if !others.is_empty() && self.problem.peek_with(Option::is_none) {
                let numbers: Vec<String> = others.iter().map(WantedDownload::number).collect();
                self.problem.set(Some(GetterProblem::missed(&numbers, &series.name)));
            }
        }
        self.keep();
    }

    /// It takes up room here, so not the largest there is. But a film that has no light one in 4K may take up to half of what is free.
    fn taste(&self, wanted: &WantedDownload, core: &Core) -> SourceTaste {
        let title = &wanted.title;
        untracked(|| {
            let open = core.title.get().filter(|_| core.is_at(title));
            let mut taste = SourceTaste::saved(title, None, SourceAim::Compatibility, open.as_ref().and_then(|open| open.details.as_ref()));
            taste.is_kept = true;
            // Nobody waits in front of it, so it may come slowly.
            taste.too_large = None;
            // Of a season each takes less, or a few episodes would fill the device.
            if wanted.is_of_many { taste.light = 12 << 30 } else { taste.room = self.store.free.get() / 2 }
            taste.cap = self.store.cap(title.is_series());
            // It waits for Wi-Fi.
            if self.store.only_wifi() { taste.limit = DataLimit::None }
            taste
        })
    }

    async fn fetch(&'static self, wanted: &WantedDownload, core: &'static Core) -> End {
        let title = &wanted.title;
        // It came another way in the meantime.
        if wanted.is_of_many && untracked(|| self.store.find(&title.id, title.video.as_deref())).is_some_and(|there| !there.state.is_failed()) { return End::Added }
        let open = || core.send(CoreCommand::OpenTitle { r#type: title.r#type.clone(), id: title.id.clone(), video: title.video.clone() });
        open();
        // Until this has run, the core can still have another title open.
        core.save(Duration::ZERO).await;
        let (mut taste, mut hints) = (self.taste(wanted, core), untracked(|| core.source_hints(title)));
        let (mut read, mut ranked, mut lost) = (None::<Arc<Sources>>, Vec::<SourceChoice>::new(), 0);
        // While the device is asleep no add-on can answer, so that doesn't count.
        let (mut time, mut last) = (Duration::ZERO, clock::now());
        // Those that turned out not to be files, and why the last one wasn't.
        let (mut tried, mut why) = (FxHashSet::<String>::default(), None::<DownloadError>);
        loop {
            if !self.may_ask(wanted, core) { return End::Later }
            let now = clock::now();
            time += now.saturating_duration_since(last).min(Duration::from_secs(1));
            last = now;
            let is_late = time > LIMIT;
            if let Some(sources) = untracked(|| core.sources_of(title, title.video.as_deref())) {
                lost = 0;
                if let Some(choice) = &wanted.choice {
                    if sources.groups.iter().any(|group| group.items.iter().any(|item| item.id == choice.id())) {
                        return match self.add(choice, wanted, core).await {
                            Ok(()) => End::Added,
                            Err(error) => if self.may_ask(wanted, core) { End::Problem(GetterProblem::of(&error)) } else { End::Later },
                        };
                    }
                    if is_late || SourceChooser::has_answered(&sources) {
                        return End::Problem(GetterProblem::new(tr!("The download didn’t start"), tr!("This source isn’t there any more. Choose another one.")));
                    }
                    seconds(STEP).await;
                    continue;
                }
                let now = untracked(|| core.source_hints(title));
                if hints != now { (hints, taste, read) = (now, self.taste(wanted, core), None) }
                if read.as_ref() != Some(&sources) {
                    ranked = SourceChooser::ranked_away(sources.clone(), taste.clone(), FxHashSet::default()).await;
                    read = Some(sources.clone());
                }
                if let Some(best) = ranked.iter().find(|one| !tried.contains(one.id())) {
                    let is_ready = SourceChooser::is_settled(&sources, best, &taste) || time > PATIENCE && SourceChooser::is_easy(best);
                    if is_ready || is_late {
                        let Err(error) = self.add(best, wanted, core).await else { return End::Added };
                        // The core went to another title in between.
                        if !self.may_ask(wanted, core) { return End::Later }
                        // The next one will do, but not without end.
                        if !error.is_about_the_link() || tried.len() >= 20 { return End::Problem(GetterProblem::of(&error)) }
                        tried.insert(best.id().to_owned());
                        why = Some(error);
                        continue;
                    }
                } else if is_late || SourceChooser::has_answered(&sources) {
                    if let Some(why) = why.filter(|_| tried.len() == 1) { return End::Problem(GetterProblem::of(&why)) }
                    // The connection went away meanwhile. A season waits for it.
                    let is_offline = core.is_offline.peek();
                    if is_offline && wanted.is_of_many { return End::Later }
                    let text = if is_offline { tr!("Connect to the internet, then try again.") }
                        else { tr!("None of your add-ons has a source for %@ that PPlay can download.", wanted.name()) };
                    return End::Problem(GetterProblem::new(tr!("No source found"), text));
                }
            } else {
                lost += 1;
                if lost > MOST_LOST {
                    lost = 0;
                    if is_late {
                        return End::Problem(GetterProblem::new(tr!("The download didn’t start"), tr!("PPlay couldn’t look for a source of %@.", wanted.name())));
                    }
                    open();
                }
            }
            seconds(STEP).await;
        }
    }

    async fn add(&self, choice: &SourceChoice, wanted: &WantedDownload, core: &'static Core) -> Result<(), DownloadError> {
        let mut about = wanted.about.clone();
        about.source = Some(choice.summary());
        self.store.add(&choice.source, &wanted.title, about, Some(&choice.addon), wanted.choice.is_some(), core).await
    }
}
