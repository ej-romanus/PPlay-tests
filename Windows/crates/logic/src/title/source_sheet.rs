//! Every source of a film or episode: what the list shows, and what it does.

use super::{DataLimit, GivenUp, KeptSources, NoticeWords, ShownSources, SourceAim, SourceChoice, SourceChooser, SourceList, SourcePart, SourceTaste, SourceWish,
            SourceWords};
use super::title_sources::{AsksForAdvice, are_same};
use super::DearData;
use crate::anime::{AnimeAdvice, ReleaseAdvice};
use crate::core::{Core, LoadState, Source, SourceKind, Sources, Url};
use crate::shell::{FilmAbout, TitleRef};
use pplay_base::signal::Effect;
use pplay_base::{Date, Setting, Signal, TaskSlot, clock, exec, tr, tr_known, untracked};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What the list is opened with.
#[derive(Clone, Default)]
pub struct SheetStart {
    pub title: TitleRef,
    /// `None` for a film whose own id is all there is.
    pub video: Option<String>,
    pub about: FilmAbout,
    /// "Comes out on March 14", for what nobody can have yet.
    pub coming: Option<String>,
    /// What plays now, for the list over the player.
    pub playing: Option<SourceChoice>,
    /// What was tried there.
    pub given_up: GivenUp,
    /// Sources can be downloaded from here. The player's can't.
    pub can_download: bool,
    /// The list can offer to add an add-on.
    pub can_add_addons: bool,
}

/// What a tap on a source does.
#[derive(Clone, Debug, PartialEq)]
pub enum SheetAct {
    /// A page for the browser.
    Open(Url),
    /// The list goes, and then this one plays.
    /// - `keeps`: the title stays with it.
    Play { source: SourceChoice, title: TitleRef, keeps: bool },
}

/// A line in the menu of a source.
#[derive(Clone, Debug, PartialEq)]
pub enum SheetLine {
    /// Only to read: what its symbols mean.
    Words(String),
    Play(String),
    /// The same file, for when one add-on's link doesn't work.
    PlayFrom(String, SourceChoice),
    File(String),
    Download(String),
}

/// What the list shows where it has nothing, and which ways there are out of that.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetNotice { pub words: NoticeWords, pub asks_again: bool, pub adds_addon: bool }

#[derive(Clone)]
struct Asked { round: i64, sources: Option<Arc<Sources>>, advice: Option<ReleaseAdvice>, limit: DataLimit, hints: Vec<String>, kept: i64 }

impl PartialEq for Asked {
    fn eq(&self, other: &Asked) -> bool {
        (self.round, self.limit, self.kept) == (other.round, other.limit, other.kept) && self.advice == other.advice && self.hints == other.hints
            && are_same(&self.sources, &other.sources)
    }
}

/// Every source of a film or episode, as the list shows them. It follows the core for as long as it is kept.
pub struct SourceSheet {
    core: &'static Core,
    start: SheetStart,
    /// All of the title is on the device.
    is_here: Box<dyn Fn() -> bool>,
    pub shown: Signal<ShownSources>,
    /// Everything there is now, the best first.
    pub listed: Signal<Rc<SourceList>>,
    /// What the lists above were made from. The words follow these, so that they never run ahead of the list.
    pub read: Signal<Option<Arc<Sources>>>,
    /// How often the viewer asked again.
    round: Signal<i64>,
    /// There was no connection since it last asked.
    was_offline: Cell<bool>,
    /// Something else was opened in the core while this is up, and the list asked for its own title once more.
    has_returned: Cell<bool>,
    pub part: Signal<SourcePart>,
    pub wish: Signal<SourceWish>,
    /// When there was something to read.
    since: Cell<Option<Instant>>,
    /// The viewer asked for the best first, so what comes in has its place at once.
    sorts_again: Cell<bool>,
    /// The title is on the device, and Play goes for that.
    pub plays_download: Signal<bool>,
    /// How often the list began again at its top. Another part of it starts there too, and so does another order.
    pub top: Signal<i64>,
    /// When the rows at the top last changed places.
    moved: Cell<Option<Instant>>,
    /// The hint about holding a row stands above the list, until it was there a few times.
    pub is_new: bool,
    follows: RefCell<Vec<Effect>>,
    _advice: AsksForAdvice,
}

const HINT_TIMES: Setting<i64> = Setting::new("SourceHintTimes", 0);

impl SourceSheet {
    /// - `is_here`: all of the title is on the device.
    pub fn new(core: &'static Core, start: SheetStart, is_here: impl Fn() -> bool + 'static) -> Rc<SourceSheet> {
        let times = HINT_TIMES.peek();
        let is_new = start.can_download && times < 3;
        if is_new { HINT_TIMES.set(times + 1) }
        let advice = AsksForAdvice::new(core, start.title.clone(), { let video = start.video.clone(); move || video.clone() });
        let sheet = Rc::new(SourceSheet {
            core, start, is_here: Box::new(is_here), shown: Signal::default(), listed: Signal::default(), read: Signal::default(), round: Signal::default(),
            was_offline: Cell::default(), has_returned: Cell::default(), part: Signal::new(SourcePart::All), wish: Signal::default(), since: Cell::default(),
            sorts_again: Cell::default(), plays_download: Signal::default(), top: Signal::default(), moved: Cell::default(), is_new,
                follows: RefCell::default(), _advice: advice,
        });
        if untracked(|| sheet.sources().is_none()) { sheet.open() }
        *sheet.follows.borrow_mut() = vec![sheet.follow_sources(), sheet.follow_connection()];
        sheet
    }

    fn sources(&self) -> Option<Arc<Sources>> { self.core.sources_of(&self.start.title, self.start.video.as_deref()) }

    fn follow_sources(self: &Rc<Self>) -> Effect {
        let (sheet, work, last) = (Rc::downgrade(self), TaskSlot::new(), RefCell::new(None::<Asked>));
        Effect::new(move || {
            let Some(sheet) = sheet.upgrade() else { return };
            let title = &sheet.start.title;
            let asked = Asked { round: sheet.round.get(), sources: sheet.sources(), advice: AnimeAdvice::shared()
                .known(Some(sheet.start.video.as_deref().unwrap_or(&title.id))),
                                limit: DearData::shared().limit(), hints: sheet.core.source_hints(title), kept: KeptSources::changes() };
            if last.borrow().as_ref() == Some(&asked) { return }
            let went = last.borrow_mut().replace(asked.clone()).is_some_and(|last| last.sources.is_some()) && asked.sources.is_none();
            if went && sheet.read.peek_with(Option::is_some) && !sheet.has_returned.replace(true) { sheet.open() }
            let sheet = Rc::downgrade(&sheet);
            work.start(async move {
                // The answers from before are still there for a moment after asking again.
                let waits = |sheet: &SourceSheet| asked.round > 0 && sheet.read.peek_with(Option::is_none);
                if sheet.upgrade().is_some_and(|sheet| waits(&sheet)) { exec::millis(150).await }
                let Some(sources) = asked.sources else { return };
                let taste = {
                    let Some(sheet) = sheet.upgrade() else { return };
                    let (title, open) = (&sheet.start.title, sheet.core.title.peek());
                    let details = open.as_ref().filter(|open| open.id == title.id && open.r#type == title.r#type).and_then(|open| open.details.as_ref());
                    SourceTaste::saved(title, sheet.start.video.as_deref(), SourceAim::saved(), details)
                };
                let now = SourceChooser::listed_away(sources.clone(), taste).await;
                if let Some(sheet) = sheet.upgrade() { sheet.take(now, sources) }
            });
        })
    }

    /// What failed without a connection comes in by itself, and what came in stays. A new one needs a moment until it carries something.
    fn follow_connection(self: &Rc<Self>) -> Effect {
        let (sheet, work) = (Rc::downgrade(self), TaskSlot::new());
        Effect::new(move || {
            let Some(sheet) = sheet.upgrade() else { return };
            work.cancel();
            if sheet.core.is_offline.get() { return sheet.was_offline.set(true) }
            if !sheet.was_offline.get() { return }
            let sheet = Rc::downgrade(&sheet);
            work.start(async move {
                exec::millis(600).await;
                let Some(sheet) = sheet.upgrade() else { return };
                sheet.was_offline.set(false);
                let has_all = sheet.read.peek_with(|read| read.as_ref().is_some_and(|read| read.groups.iter().all(|group| group.state != LoadState::Failed)));
                if !has_all { sheet.open() }
            });
        })
    }

    fn take(&self, now: SourceList, sources: Arc<Sources>) {
        let (before, is_done) = (untracked(|| self.leading()), SourceChooser::has_answered(&sources));
        self.plays_download.set(self.start.can_download && untracked(|| (self.is_here)()));
        // Nobody has read much of it yet. Later, what is new goes to the end, and a button brings it up.
        let sorts = self.sorts_again.take() || self.since.get().is_none_or(|since| clock::now() - since < Duration::from_millis(2500));
        self.shown.update(|shown| {
            shown.take(&now.all, is_done);
            if sorts { shown.sort(&now.all) }
        });
        if self.since.get().is_none() && !now.all.is_empty() { self.since.set(Some(clock::now())) }
        self.listed.put(Rc::new(now));
        self.read.put(Some(sources));
        if !before.is_empty() && before != untracked(|| self.leading()) { self.moved.set(Some(clock::now())) }
        if is_done && !self.shown.peek_with(|shown| shown.has(self.part.peek())) { self.part.set(SourcePart::All) }
    }

    // What its parts say

    /// Every add-on has answered.
    pub fn is_done(&self) -> bool { self.read.with(|read| read.as_ref().is_some_and(|read| SourceChooser::has_answered(read))) }

    /// The episode, or the film's name.
    pub fn subject(&self) -> &str {
        let about = &self.start.about;
        about.detail.as_deref().filter(|_| self.start.title.is_series() && self.start.video.is_some()).unwrap_or(&about.title)
    }

    /// "23 sources", and who is still asked. `None` once it is known that there are none.
    pub fn count(&self) -> Option<String> {
        let (count, is_done) = (self.shown.with(|shown| shown.all().len()), self.is_done());
        if count == 0 && is_done { return None }
        Some(self.read.with(|read| SourceWords::count(count, &read.as_ref().map(|read| SourceChooser::still_asking(read)).unwrap_or_default(), is_done)))
    }

    /// That Play keeps to the limit for mobile data.
    pub fn limit_words(&self) -> Option<String> {
        self.listed.with(|listed| {
            let first = listed.all.first().filter(|_| listed.is_limited)?;
            let limit = DataLimit::saved();
            Some(if limit.excess(&first.facts) == 0 { tr!("On mobile data, Play picks at most %@.", limit.name()) }
                else { tr!("All of these are over your limit for mobile data. Play picks the one closest to it.") })
        })
    }

    fn played_id(&self) -> &str { self.start.video.as_deref().unwrap_or(self.start.title.played_id()) }

    /// Play stays with the source used before, and there is a button against that.
    pub fn stays_with_last(&self) -> bool {
        KeptSources::changes();
        if !KeptSources::has(&self.start.title.id) && !KeptSources::has_lately(self.played_id(), Date::now()) { return false }
        let read = self.read.get();
        let last = read.as_ref().and_then(|read| read.last.as_deref());
        self.listed.with(|listed| listed.all.iter().any(|one| !one.is_stray && one.holds(last)))
    }

    pub fn takes_the_best(&self) {
        self.sorts_again.set(true);
        KeptSources::free(&self.start.title.id, self.played_id());
    }

    /// How many came in below where they belong. "3 new, sort again"
    pub fn new_above(&self) -> Option<String> {
        let leading = self.leading();
        let leading: Vec<&str> = leading.iter().map(String::as_str).collect();
        let new = self.listed.with(|listed| self.shown.with(|shown| shown.new_above(&listed.all, &leading)));
        (new > 0).then(|| tr!("%lld new, sort again", count = new as i64))
    }

    fn sort(&self) { let listed = self.listed.peek(); self.shown.update(|shown| shown.sort(&listed.all)) }

    pub fn sort_again(&self) {
        self.sort();
        self.top.update(|top| *top += 1);
    }

    /// The parts that can be chosen, with their names, and whether there is nothing in one. Each keeps its place, so that no other one comes under
    /// the finger.
    pub fn parts(&self) -> Vec<(SourcePart, String, bool)> {
        let (is_done, now) = (self.is_done(), self.part.get());
        self.shown.with(|shown| shown.parts().into_iter().map(|part| (part, tr_known(part.raw()), is_done && part != now && !shown.has(part))).collect())
    }

    pub fn choose_part(&self, part: SourcePart) {
        self.part.set(part);
        self.sort();
    }

    fn is_usual(&self) -> bool { self.part.get() == SourcePart::All && self.wish.with(|wish| *wish == SourceWish::default()) }

    /// The ids of what stands at the top: what Play takes, and the two picks.
    pub fn leading(&self) -> Vec<String> {
        if !self.is_usual() { return vec![] }
        let taken = self.taken();
        self.listed.with(|listed| {
            let picks: Vec<String> = listed.picks(SourceAim::saved()).into_iter().filter(|id| taken.as_deref() != Some(*id)).map(str::to_owned).collect();
            taken.into_iter().chain(picks).collect()
        })
    }

    /// What Play would start. In the player something plays already.
    pub fn taken(&self) -> Option<String> {
        if !self.start.can_download || self.plays_download.get() { return None }
        self.listed.with(|listed| listed.all.iter().find(|one| SourceSheet::plays(one) && !one.is_stray).map(|one| one.id().to_owned()))
    }

    /// The rows. What leads stands above everything else, and not in the list a second time.
    pub fn rows(&self) -> Vec<SourceChoice> {
        let (leading, part) = (self.leading(), self.part.get());
        let mut rows: Vec<SourceChoice> =
            self.listed.with(|listed| leading.iter().filter_map(|id| listed.all.iter().find(|one| one.id() == id).cloned()).collect());
        self.wish.with(|wish| self.shown.with(|shown| {
            rows.extend(shown.part(part, wish).into_iter().filter(|one| !leading.iter().any(|id| id == one.id())).cloned());
        }));
        rows
    }

    pub fn is_playing(&self, choice: &SourceChoice) -> bool {
        self.start.playing.as_ref().is_some_and(|playing| choice.holds(Some(playing.id())) || choice.file_key() == playing.file_key())
    }

    /// It was tried just now and never showed a picture.
    pub fn did_not_open(&self, choice: &SourceChoice) -> bool { !self.is_playing(choice) && self.start.given_up.has_died(choice) }

    /// "Best quality", "Used before".
    /// - `taken`: what `taken()` says, asked once for all rows.
    pub fn marks(&self, choice: &SourceChoice, taken: Option<&str>) -> Vec<String> {
        let is_playing = self.is_playing(choice);
        let was_used = !choice.is_stray && !is_playing && self.read.with(|read| choice.holds(read.as_ref().and_then(|read| read.last.as_deref())));
        // Only at the top of the usual list. Elsewhere the row stands among others.
        let is_taken = taken == Some(choice.id()) && self.is_usual();
        [is_playing.then(|| tr!("Playing now")), is_taken.then(|| tr!("Play takes this one")), self.listed.with(|listed| listed.pick_name(choice.id())),
         choice.advice.map(|advice| advice.name()), was_used.then(|| tr!("Used before"))].into_iter().flatten().collect()
    }

    fn hint_words() -> String { tr!("Right-click a source to download it, or to read what its symbols mean.") }

    /// Above the list while the viewer is new to it, and otherwise at its end.
    pub fn hint(&self, above: bool) -> Option<String> {
        let has_hint = self.start.can_download && self.is_new == above && self.shown.with(|shown| shown.all().iter().any(SourceSheet::plays));
        has_hint.then(SourceSheet::hint_words)
    }

    pub fn torrent_words() -> String {
        tr!("Sources that people share come from their devices, and yours can send parts of them on. They can see your internet address meanwhile.")
    }

    /// Where there are some, and none fits what the viewer wants to see.
    pub fn nothing_fits(&self) -> String {
        match (self.wish.with(|wish| wish.name().is_none()), self.is_done()) {
            (true, true) => tr!("None of the sources is in this size."),
            (true, false) => tr!("None of the sources so far is in this size."),
            (false, true) => tr!("None of the sources fits."),
            (false, false) => tr!("None of the sources so far fits."),
        }
    }

    pub fn show_all(&self) {
        self.wish.set(SourceWish::default());
        self.part.set(SourcePart::All);
    }

    /// The add-ons that failed.
    pub fn silent(&self) -> Vec<String> {
        self.read.with(|read| read.as_ref().map(|read| SourceWords::silent(read).iter().map(|name| tr!("%@ didn’t answer", name)).collect())
            .unwrap_or_default())
    }

    /// There are none, and every add-on has answered.
    pub fn nothing(&self) -> Option<SheetNotice> {
        if !self.is_done() || self.shown.with(|shown| !shown.all().is_empty()) { return None }
        let has_much = self.core.may_have_much();
        let (has_groups, are_silent) = self.read.with(|read| read.as_ref().map_or((false, false), |read| {
            (!read.groups.is_empty(), !read.groups.is_empty() && read.groups.iter().all(|group| group.state == LoadState::Failed))
        }));
        let notice = |icon, title, text, asks_again, adds_addon| Some(SheetNotice { words: NoticeWords { icon, title, text }, asks_again, adds_addon });
        let can_add = self.start.can_add_addons;
        if are_silent {
            if self.core.is_offline.get() { return notice("cloud", tr!("You’re offline"), tr!("It comes in as soon as you’re online again."), true, false) }
            notice("cloud", tr!("Your add-ons didn’t answer"), tr!("They may be busy. You can ask them again."), true, false)
        } else if has_groups && has_much && let Some(coming) = &self.start.coming {
            notice("calendar", tr!("Not out yet"), tr!("%@. Add-ons usually have it soon after.", coming), true, false)
        } else if has_groups && has_much {
            notice("search", tr!("No add-on has this one yet"),
                tr!("New and rare titles can take a while to turn up. You can ask again, or add an add-on that covers more."),
                   true, can_add)
        } else {
            notice("puzzle", tr!("No add-on has sources yet"), tr!("Add-ons find where films and series can be played."), !can_add, can_add)
        }
    }

    /// On the button that leads to the add-ons.
    pub fn add_words(&self) -> String { if self.core.may_have_much() { tr!("Add an add-on") } else { tr!("Find an add-on") } }

    /// The badges in words, and which player it is for.
    pub fn words_of(choice: &SourceChoice) -> Vec<String> {
        let player = if choice.facts.uses_apple_player { tr!("Plays in Apple’s player") } else { tr!("Plays in mpv") };
        choice.facts.badges().into_iter().map(|badge| badge.words).chain([player]).collect()
    }

    /// The menu of a source. Empty for one that doesn't play.
    /// - `has_download`: another one of this title is on the device, or on its way there.
    pub fn menu(&self, choice: &SourceChoice, has_download: bool) -> Vec<SheetLine> {
        if !SourceSheet::plays(choice) { return vec![] }
        let mut lines: Vec<SheetLine> = SourceSheet::words_of(choice).into_iter().map(SheetLine::Words).collect();
        lines.push(SheetLine::Play(tr!("Play")));
        let others = choice.also.iter().filter(|other| !other.addon.is_empty() && other.addon != choice.addon);
        lines.extend(others.map(|other| SheetLine::PlayFrom(tr!("Play from %@", other.addon), other.clone())));
        if let Some(file) = choice.source.file.as_ref().filter(|file| !file.is_empty()) { lines.push(SheetLine::File(file.clone())) }
        if self.start.can_download { lines.push(SheetLine::Download(if has_download { tr!("Download this one instead") } else { tr!("Download") })) }
        lines
    }

    // What it does

    pub fn plays(choice: &SourceChoice) -> bool { matches!(choice.source.kind, SourceKind::Link | SourceKind::Torrent) }

    /// A tap does something.
    pub fn is_on(choice: &SourceChoice) -> bool { SourceSheet::plays(choice) || choice.source.page.is_some() }

    /// `None` where nothing comes of it.
    pub fn tap(&self, choice: &SourceChoice) -> Option<SheetAct> {
        // What stood there a moment ago was another one.
        if self.moved.get().is_some_and(|moved| clock::now() - moved < Duration::from_millis(400)) { return None }
        self.pick(choice, None)
    }

    /// - `other`: the same file from the add-on that the viewer wants it from.
    pub fn pick(&self, choice: &SourceChoice, other: Option<&SourceChoice>) -> Option<SheetAct> {
        if !SourceSheet::plays(choice) {
            let Source { kind, page, .. } = &*choice.source;
            return page.clone().filter(|_| *kind == SourceKind::Page).map(SheetAct::Open);
        }
        let last = self.read.peek_with(|read| read.as_ref().and_then(|read| read.last.clone()));
        let source = other.or_else(|| choice.also.iter().find(|one| last.as_deref() == Some(one.id()))).unwrap_or(choice).clone();
        // Whoever takes the best one wants the best the next time too, and not this one for ever.
        let is_best = self.listed.peek_with(|listed| {
            let best = listed.picks(SourceAim::saved()).first().copied().or_else(|| listed.all.first().map(SourceChoice::id));
            !listed.is_limited && best == Some(choice.id())
        });
        Some(SheetAct::Play { source, title: TitleRef { video: self.start.video.clone(), ..self.start.title.clone() }, keeps: !is_best })
    }

    fn open(&self) { self.core.ask_for_title(&self.start.title, self.start.video.as_deref()) }

    pub fn ask_again(&self) {
        self.read.put(None);
        self.since.set(None);
        self.core.ask_again_for_title(&self.start.title, self.start.video.as_deref());
        self.round.update(|round| *round += 1);
    }
}
