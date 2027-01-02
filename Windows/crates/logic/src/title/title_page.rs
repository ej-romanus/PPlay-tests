//! A film with its sources, or a series with its episodes: what its page knows, and what it says.

use super::{Callout, CalloutFacts, CalloutTitle, NextUp, NoticeWords, Season, SourceChoice, TitleAct, TitleAction, TitleSources, TitleWords};
use crate::core::{Core, Details, Episode, LoadState, Poster, Title, Url};
use crate::home::{HomeWords, Newness, Thumb};
use crate::look::{Measures, MeasuresKind};
use crate::queue::FilmQueue;
use crate::shell::{FilmAbout, TitleRef};
use pplay_base::{Date, Signal, TaskSlot, exec, tr};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

/// What a title's page shows, worked out once for each change, as putting a thousand episodes in order takes a moment and the page asks for it
/// many times.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TitlePage {
    pub title: TitleRef,
    /// With the details, once there are some.
    open: Option<Arc<Title>>,
    /// What Play starts.
    pub next: Option<NextUp>,
    /// The episode that the list opens at.
    pub opens_at: Option<String>,
    /// `None` while the core has another title open.
    pub state: Option<LoadState>,
}

/// Where the page's parts stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageParts {
    /// The buttons lie in the artwork when there is room beside its subject, and otherwise below it.
    pub is_wide: bool,
    /// Low artwork has room for the name and what one does with it. The story is the first thing below, and the ratings stand beside it.
    pub has_story_below: bool,
    /// Below upright artwork Play and its source stand on one side, and the story on the other, so that the episodes come sooner.
    pub is_in_two: bool,
}

impl PageParts {
    /// - `has_large_text`: larger than `xxLarge`.
    pub fn of(measures: &Measures, has_large_text: bool) -> PageParts {
        let has_room = measures.has_top_bar() && !has_large_text;
        let is_wide = measures.has_wide_hero() && has_room;
        PageParts { is_wide, has_story_below: is_wide && measures.title_hero() < 440.0, is_in_two: !is_wide && has_room }
    }

    /// Between the words and the artwork's end.
    pub fn below(self) -> f64 { if self.is_wide { 26.0 } else { 24.0 } }

    /// How large the title's name is written.
    pub fn name(self, measures: &Measures) -> f64 {
        let hero = measures.title_hero();
        if self.is_wide && hero < 480.0 { if hero < 400.0 { 44.0 } else { 54.0 } } else if measures.kind() == MeasuresKind::Phone { 48.0 } else { 64.0 }
    }

    /// How many lines of the story stand in the artwork.
    /// - `has_larger_text`: larger than usual.
    pub fn story_lines(measures: &Measures, has_larger_text: bool) -> usize { if measures.title_hero() < 480.0 || has_larger_text { 2 } else { 3 } }

    /// How wide what stands below the artwork gets. Below wide artwork it goes on to the artwork's edge, as long as that isn't far.
    pub fn column(self, measures: &Measures) -> f64 {
        if measures.kind() == MeasuresKind::Phone { f64::INFINITY } else if self.is_in_two { 1100.0 } else if measures.has_wide_hero() { 760.0 } else { 560.0 }
    }
}

/// What can be done with the title besides playing it, as far as the page doesn't know it by itself.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageOffers {
    /// An add-on has sources.
    pub gives_sources: bool,
    pub is_queued: bool,
}

impl TitlePage {
    /// An add-on that comes first in the viewer's order has so much time to answer.
    pub const FIRST_WAIT: Duration = Duration::from_millis(700);
    /// After this long without details the page says that it takes long.
    pub const LONG_WAIT: Duration = Duration::from_secs(7);

    /// - `before`: what the page showed until now. It stays when the core opens another title.
    /// - `has_waited`: an add-on that comes first in the viewer's order had its time to answer.
    pub fn now(core: &Core, title: &TitleRef, before: &TitlePage, has_waited: bool) -> TitlePage {
        let open = core.open_title(title);
        let state = open.as_ref().map(|open| open.state);
        // Or the page would fill with one add-on's words and pictures, and change to another's a moment later.
        let news = open.filter(|open| open.details.is_some() && (open.settled || has_waited || before.open.is_some()));
        match news {
            Some(news) if !before.open.as_ref().is_some_and(|open| Arc::ptr_eq(open, &news)) => TitlePage::of(title.clone(), Some(news), state),
            _ => TitlePage { title: title.clone(), state, ..before.clone() },
        }
    }

    pub fn of(title: TitleRef, open: Option<Arc<Title>>, state: Option<LoadState>) -> TitlePage {
        let details = open.as_ref().and_then(|open| open.details.as_ref());
        let next = details.and_then(NextUp::of);
        let opens_at = details.and_then(|details| next.as_ref().map(|next| next.opens_at(details).to_owned()));
        TitlePage { title, open, next, opens_at, state }
    }

    pub fn details(&self) -> Option<&Details> { self.open.as_ref()?.details.as_ref() }

    // What is known

    pub fn video(&self) -> Option<&str> {
        self.next.as_ref().map(|next| next.id.as_str()).or(self.title.video.as_deref()).or_else(|| self.details()?.default_video.as_deref())
    }

    pub fn name(&self) -> &str { self.details().map_or(&self.title.name, |details| &details.name) }
    pub fn poster(&self) -> Option<&Url> { self.title.poster.as_ref().or_else(|| self.details()?.poster.as_ref()) }

    /// A film can list itself as its only video.
    pub fn has_episodes(&self) -> bool {
        self.title.is_series() || self.details()
            .is_some_and(|details| details.videos.len() > 1 || details.videos.first().is_some_and(|first| first.number().is_some()))
    }

    pub fn is_watched(&self) -> bool {
        let Some(details) = self.details() else { return false };
        if !self.has_episodes() || details.videos.is_empty() { return details.watched }
        let usual = || details.videos.iter().filter(|episode| episode.season != Some(0));
        if usual().next().is_none() { Season::are_watched(&details.videos) } else { Season::are_watched(usual()) }
    }

    /// "Comes out on March 14", for a film that nobody can have yet.
    pub fn coming(&self) -> Option<String> { if self.has_episodes() { None } else { TitleWords::coming_now(self.details()?.released) } }

    /// The same below the artwork: when a series goes on, and for a film where the artwork doesn't say it.
    pub fn coming_below(&self, has_callout: bool) -> Option<String> {
        if self.has_episodes() {
            return TitleWords::series_goes_on(&self.details()?.videos, self.opens_at.as_deref() != self.next.as_ref().map(|next| next.id.as_str()));
        }
        if has_callout { None } else { self.coming() }
    }

    /// New episodes are told of what is in the library, so whoever wants to be told has it put there. A film has none.
    pub fn is_kept_for_notices(&self) -> bool { self.has_episodes() && !self.details().is_some_and(|details| details.in_library) }

    /// Something of it can be watched.
    pub fn is_out(&self) -> bool {
        if self.has_episodes() { self.details().is_some_and(|details| details.videos.iter().any(|episode| !episode.upcoming)) } else { self.coming().is_none() }
    }

    pub fn is_lost(&self) -> bool { self.details().is_none() && matches!(self.state, Some(LoadState::Empty | LoadState::Failed)) }
    pub fn is_blank(&self) -> bool { self.details().is_none() && !self.is_lost() }
    /// The episode that comes next isn't known yet.
    pub fn waits(&self) -> bool { self.details().is_none() && self.has_episodes() && self.video().is_none() }

    /// How long the film still takes, in seconds. Of a series only an episode's length would help, which nobody says.
    pub fn ends_in(&self) -> Option<f64> { if self.has_episodes() { None } else { self.details().and_then(TitleWords::rest) } }

    /// Where Continue goes on, and in words.
    pub fn place(&self, is_spoken: bool) -> Option<(f64, String)> { TitleWords::place(self.next.as_ref(), self.details(), is_spoken) }

    pub fn play_label(&self, is_spoken: bool) -> String { TitleWords::play(self.next.as_ref(), self.details(), is_spoken) }

    /// Under its name.
    pub fn facts(&self) -> Option<Vec<String>> { self.details().map(|details| TitleWords::facts(details, self.has_episodes())) }

    /// - `rank`: its place in the charts.
    pub fn callout(&self, rank: Option<i64>) -> Option<Callout> {
        let (about, coming) = (CalloutFacts::shared().shown(&self.title.id), self.coming());
        let details = self.details();
        Callout::best(CalloutTitle {
            coming: coming.as_deref(), rank, is_series: self.title.is_series(), episodes: details.filter(|_| self.has_episodes())
                .map_or(&[], |details| &details.videos),
            about: about.as_deref(), rating: details.and_then(|details| details.rating.as_ref()?.parse().ok()),
            is_new: Newness::is_new(about.as_ref().and_then(|about| about.day.as_deref())),
        }, Date::now())
    }

    // What the viewer has of it

    /// Films only: Letterboxd has few series.
    /// - `is_signed_in`: with Letterboxd.
    pub fn can_rate(&self, is_signed_in: bool) -> bool {
        is_signed_in && self.details().is_some() && self.title.r#type == "movie" && !self.has_episodes() && self.coming().is_none()
            // `LetterboxdVisit.Film.isKnown`: it finds a film by IMDb's number.
            && self.title.id.strip_prefix("tt").is_some_and(|number| (5..=12).contains(&number.len()) && number.bytes().all(|one| one.is_ascii_digit()))
    }

    /// The line that asks what they thought will be there, which is known before the details are.
    pub fn expects_thumbs(&self, core: &Core, said: Option<Thumb>) -> bool { self.is_blank()
        && (said.is_some() || core.seen.with(|seen| seen.contains(&self.title.id))) }

    /// Whether to ask what the viewer thought. Only looked at anew after a film, so that nothing moves under a finger.
    /// - `is_on_letterboxd`: as a film that they have seen.
    pub fn sees_it_seen(&self, said: Option<Thumb>, is_on_letterboxd: bool) -> bool {
        let Some(details) = self.details() else { return false };
        details.watched || details.progress > 0.0 || details.last_video.is_some() || details.videos.iter().any(|episode| episode.watched)
            || said.is_some() || !self.has_episodes() && is_on_letterboxd
    }

    /// The title as the viewer's opinion of it is kept.
    pub fn as_poster(&self) -> Option<Poster> {
        let details = self.details()?;
        Some(Poster { id: self.title.id.clone(), r#type: self.title.r#type.clone(), name: self.name().to_owned(), poster: self.poster().cloned(),
            shape: details.shape,
                      release: details.release.clone(), genres: details.genres.clone(), ..Poster::default() })
    }

    /// The line that speaks for the title makes way before the name goes up to the bar. It only comes back once there is room for it too, or
    /// it would come and go for ever.
    /// - `words`: how high the words in the artwork are.
    pub fn is_crowded(&self, parts: PageParts, hero: f64, words: f64, was_crowded: bool) -> bool {
        parts.is_wide && self.details().is_some() && words + if was_crowded { 42.0 } else { 0.0 } > hero - 8.0
    }

    /// Another one than `other` shows something else. Much faster than comparing a thousand episodes.
    pub fn is_same(&self, other: &TitlePage) -> bool {
        self.state == other.state && self.title == other.title && match (&self.open, &other.open) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other), (None, None) => true, _ => false,
        }
    }
    pub fn open(&self) -> Option<&Arc<Title>> { self.open.as_ref() }

    // What is said where there is nothing

    /// - `has_others`: some episodes are on the device.
    pub fn notice(&self, is_offline: bool, has_others: bool) -> NoticeWords {
        if self.state == Some(LoadState::Empty) {
            return NoticeWords { icon: "search", title: tr!("No add-on knows this title"), text: tr!("An add-on that covers more may have its details.") }
        }
        let text = if !is_offline { tr!("The add-on with its details didn’t answer.") }
            else if has_others { tr!("The other episodes come in as soon as you’re online again.") }
            else { tr!("It comes in as soon as you’re online again.") };
        NoticeWords { icon: "cloud", title: if is_offline { tr!("You’re offline") } else { tr!("This page didn’t load") }, text }
    }

    /// Asks before every episode is marked: the question, the button, and what it means.
    pub fn question_about_all(&self) -> [String; 3] {
        let (question, button) = if self.is_watched() { (tr!("Mark every episode as not watched?"), tr!("Mark all as not watched")) }
            else { (tr!("Mark every episode as watched?"), tr!("Mark all as watched")) };
        [question, button, tr!("This goes for all seasons of %@.", self.name())]
    }

    // What can be done

    pub fn actions(&self, offers: PageOffers) -> Vec<TitleAction> {
        let Some(details) = self.details() else { return vec![] };
        let (has_episodes, is_watched) = (self.has_episodes(), self.is_watched());
        let mut actions = vec![if details.in_library { TitleAction::new(tr!("In library"), "saved", 0, TitleAct::Keep(false))
            .lit(tr!("Removes it from your library")) }
            else { TitleAction::new(tr!("Add to library"), "library", 0, TitleAct::Keep(true)) }];
        if let Some(trailer) = &details.trailer { actions.push(TitleAction::new(tr!("Trailer"), "film", 1, TitleAct::Watch(trailer.clone()))) }
        let marks = if has_episodes { TitleAct::AskAboutAll } else { TitleAct::SetWatched(!is_watched) };
        actions.push(if is_watched { TitleAction::new(tr!("Watched"; "single"), "check", 2, marks).lit(tr!("Marks it as not watched")) }
            else { TitleAction::new(tr!("Mark watched"; "button"), "eye", 2, marks) });
        if offers.gives_sources && !has_episodes && FilmQueue::takes(&self.title.r#type) && (offers.is_queued || self.coming().is_none()) {
            let action = |name: String, icon: &'static str,
                hint: String| TitleAction { hint, is_on: offers.is_queued, ..TitleAction::new(name, icon, 3, TitleAct::ToggleQueue) };
            actions.push(if offers.is_queued { action(tr!("In queue"), "check", tr!("Removes it from your queue")) }
                else { action(tr!("Add to queue"), "rows", tr!("It plays after what you are watching")) });
        }
        if offers.gives_sources && self.place(false)
            .is_some() { actions.push(TitleAction::new(tr!("Play from the start"), "refresh", 4, TitleAct::PlayFromStart)) }
        actions
    }

    /// What the player says about the title, or about one of its episodes.
    pub fn about(&self, episode: Option<&Episode>) -> FilmAbout {
        let details = self.details();
        let detail = episode.map(|episode| episode.covered().label()).or_else(|| details?.release.as_deref().and_then(HomeWords::year).map(str::to_owned));
        FilmAbout { title: self.name().to_owned(), detail, art: self.background().cloned(), poster: self.poster().cloned(),
            logo: details.and_then(|details| details.logo.clone()),
                    source: None }
    }

    /// The same about what Play starts.
    pub fn about_next(&self) -> FilmAbout { self.about(self.next.as_ref().and_then(|next| next.episode.as_ref())) }

    fn background(&self) -> Option<&Url> { self.details().and_then(|details| details.background.as_ref()).or(self.title.background.as_ref()) }

    /// A way to the title, or to one of its episodes.
    pub fn title_at(&self, video: Option<&str>) -> TitleRef {
        TitleRef { r#type: self.title.r#type.clone(), id: self.title.id.clone(), name: self.name().to_owned(), poster: self.poster().cloned(),
                   background: self.background().cloned(), video: video.map(str::to_owned) }
    }

    /// The source that Play starts at once. `None` where the core looks for one, or the title is on the device.
    pub fn starts(sources: &TitleSources, is_here: bool) -> Option<SourceChoice> { if is_here { None } else { sources.ready() } }
}

/// What a page has waited for.
#[derive(Default)]
pub struct PageWaits {
    /// An add-on that comes first in the viewer's order had its time to answer.
    pub has_waited: Signal<bool>,
    /// The details take long, and a word about it stands where a placeholder was.
    pub is_slow: Signal<bool>,
    first: TaskSlot,
    long: TaskSlot,
    last: RefCell<Option<(bool, i64)>>,
}

impl PageWaits {
    /// The page is there.
    pub fn begin(&self) {
        let has_waited = self.has_waited.state();
        self.first.start(async move { exec::sleep(TitlePage::FIRST_WAIT).await; if has_waited.is_alive() { has_waited.set(true) } });
    }

    /// - `is_blank`: the page is on screen, and nothing is there yet.
    /// - `round`: how often the viewer asked for the details again.
    pub fn wait_long(&self, is_blank: bool, round: i64) {
        if self.last.borrow_mut().replace((is_blank, round)) == Some((is_blank, round)) { return }
        self.is_slow.set(false);
        self.long.cancel();
        if !is_blank { return }
        let is_slow = self.is_slow.state();
        self.long.start(async move { exec::sleep(TitlePage::LONG_WAIT).await; if is_slow.is_alive() { is_slow.set(true) } });
    }
}

