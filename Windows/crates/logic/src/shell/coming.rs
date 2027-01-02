//! What comes after what plays: the next episode, the next season, a film of the queue, and how it is made ready.

use super::showing::{Followed, Left, new_id};
use super::{FilmAbout, Showing, TitleRef};
use crate::anime::{AnimeAdvice, AnimeSequel};
use crate::core::{Core, CoreCommand, Episode, FoundSubtitles, LoadState, Resolved, Source, Watching};
use crate::downloads::{Download, DownloadGroup, Downloads};
use crate::player::next::NextWishes;
use crate::player::skips::{SkipFinder, VideoNumber};
use crate::player::tracks::TrackWishes;
use crate::player::{PlaybackSettings, PlayerItem, PlayerLog, PlayerModel, PlayerSubtitle, Resume, SystemPlayback};
use crate::title::{SourceAim, SourceChoice, SourceChooser, SourceTaste};
use pplay_base::{clock, exec, tr, untracked};
use rustc_hash::FxHashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What is ready for the next episode.
#[derive(Clone)]
pub struct Coming {
    pub video: String,
    /// The best source and how to play it. `None` for one that is on the device.
    pub source: Option<(SourceChoice, Arc<Resolved>)>,
    /// It has opened the source, and waits.
    pub model: Option<Rc<PlayerModel>>,
    made: Instant,
}

impl Coming {
    pub fn new(video: &str, source: Option<(SourceChoice, Arc<Resolved>)>, model: Option<Rc<PlayerModel>>) -> Coming {
        Coming { video: video.to_owned(), source, model, made: clock::now() }
    }

    /// Servers close what nobody reads, and links run out. Such a source would count as one that doesn't work. What is on the device stays good.
    pub fn is_old(&self, now: Instant) -> bool { self.source.is_some() && now.saturating_duration_since(self.made) > Duration::from_secs(600) }
}

/// What asking for the best source came to.
pub enum Found {
    Best(Box<SourceChoice>),
    /// Every add-on has answered, and there is nothing to play.
    None,
    /// Not all of them did, so there may be something.
    Unknown,
}

impl Found { pub fn choice(self) -> Option<SourceChoice> { if let Found::Best(choice) = self { Some(*choice) } else { None } } }

#[derive(Clone, Copy, PartialEq)]
enum Problem { NoSource, Silent, Refused }

impl Problem {
    fn words(self) -> &'static str { match self { Problem::NoSource => "no source", Problem::Silent => "no answer", Problem::Refused => "link refused" } }
}

impl Showing {
    /// Reads the episodes from the core. Call it whenever the core's title changes.
    pub fn learn(&self) { untracked(|| self.learn_now()) }

    fn learn_now(&self) {
        let (Some(core), Some(title)) = (self.core, self.title.peek()) else { return };
        let Some(open) = core.open_title(&title) else { return };
        let Some(details) = &open.details else { return };
        // The place in the episode that plays moves all the time, and isn't worth drawing the player again.
        if self.details.peek_with(|before| before.as_ref().is_none_or(|before| before.videos != details.videos)) { self.details.put(Some(Arc::new(details.clone()))) }
        self.find_next();
        self.wishes().learn_countries(&details.countries);
        Downloads::shared().learn(&details.countries, &details.genres, &title);
        if !details.genres.is_empty() { self.learn_language(&details.genres) }
    }

    /// Reads what the add-ons found from the core. Call it whenever what plays there changes.
    pub fn learn_subtitles(&self) {
        let Some(playback) = self.core.and_then(|core| core.playback.peek()) else { return };
        if self.watching.borrow().as_ref().is_none_or(|watching| watching.source != playback.source) { return }
        self.found.set(FoundSubtitles::of(&playback));
    }

    /// A download plays without the core having its series open.
    pub fn get_to_know(&self) {
        let (Some(core), Some(title)) = (self.core, self.title.peek().filter(|title| title.is_series() && title.video.is_some())) else { return };
        if untracked(|| core.is_at(&title)) { return self.learn() }
        Showing::open_in_core(core, &title);
        self.find_next();
    }

    /// Call it whenever the queue of films changes.
    pub fn find_next(&self) { untracked(|| self.find_next_now()) }

    fn find_next_now(&self) {
        if self.core.is_none() { return }
        let (title, details) = (self.title.peek(), self.details.peek());
        let mut next = None;
        if let Some(queue) = self.queue.peek() { next = queue.into_iter().next() } else if let Some(title) = &title && let Some(video) = &title.video {
            next = match &details { Some(details) => details.episode_after(video), None => Showing::downloaded_after(title) };
            if next.is_none() && details.as_ref().is_some_and(|details| details.is_last(video)) {
                next = self.sequel.borrow().as_ref().and_then(|sequel| sequel.details.as_ref()?.opening());
                if next.is_none() { self.seek_sequel(title) }
            }
        }
        // Not before it is known which episodes there are.
        if next.is_none() && let Some(title) = &title && (!title.is_series() || details.is_some()) {
            next = self.lacks_source.peek_with(|lost| self.waiting.first(Some(&title.id), lost)).as_ref().map(Episode::from);
        }
        let before = self.next.peek();
        if next == before { return }
        // What was being looked for is about the one before.
        if next.as_ref().map(|next| &next.id) != before.as_ref().map(|before| &before.id) { self.stop_preparing() }
        self.next.set(next);
    }

    // The next season, as a series of its own

    fn seek_sequel(&self, title: &TitleRef) {
        let Some(core) = self.core else { return };
        if self.followed.borrow().as_ref().is_some_and(|followed| followed.title == title.id) || !AnimeSequel::can_follow(&title.id) { return }
        self.followed.replace(Some(Followed { title: title.id.clone(), by: None }));
        let (me, title) = (self.me.clone(), title.clone());
        exec::spawn(async move {
            let Some(id) = AnimeSequel::shared().after(&title.id).await else { return };
            let Some(showing) = me.upgrade() else { return };
            match &mut *showing.followed.borrow_mut() {
                Some(followed) if followed.title == title.id => followed.by = Some(id.clone()),
                _ => return,
            }
            core.send(CoreCommand::Follow { r#type: title.r#type.clone(), id: Some(id) });
            // The core may have had it already.
            showing.learn_sequel();
        });
    }

    /// Call it whenever what follows changes in the core.
    pub fn learn_sequel(&self) {
        let Some(found) = self.core.and_then(|core| core.following.peek()) else { return };
        if self.followed.borrow().as_ref().and_then(|followed| followed.by.as_ref()) != Some(&found.id) { return }
        if self.title.peek_with(|title| title.as_ref().is_some_and(|title| title.id == found.id)) { return }
        if found.details.as_ref().and_then(|details| details.opening()).is_none() { return }
        self.sequel.replace(Some(found));
        self.find_next();
    }

    /// The name of the series that an episode is from, if that is another one than now.
    pub fn series_of(&self, episode: &Episode) -> Option<String> {
        if !self.is_of_sequel(episode) { return None }
        self.sequel.borrow().as_ref().and_then(|sequel| Some(sequel.details.as_ref()?.name.clone()))
    }

    fn is_of_sequel(&self, episode: &Episode) -> bool {
        self.sequel.borrow().as_ref().and_then(|sequel| sequel.details.as_ref()).is_some_and(|details| details.videos.iter().any(|one| one.id == episode.id))
    }

    /// The film that stands in the place of an episode, or `None` for a real one.
    pub fn film_of(&self, episode: &Episode) -> Option<TitleRef> { self.waiting.films().iter().find(|film| film.played_id() == episode.id).cloned() }

    /// What comes next is a film of the queue.
    pub fn goes_to_film(&self) -> bool { self.next.get().is_some_and(|next| self.film_of(&next).is_some()) }
    /// What plays, with the best picture there is of it. `None` for a file that is no title.
    pub fn pictured(&self) -> Option<TitleRef> {
        let mut title = self.title.get()?;
        self.about.with(|about| {
            title.poster = title.poster.take().or_else(|| about.poster.clone());
            title.background = title.background.take().or_else(|| about.art.clone());
        });
        Some(self.details.with(|details| details.as_ref().map(|details| details.pictured(&title))).unwrap_or(title))
    }

    pub fn next_name(&self) -> String {
        if self.goes_to_film() { tr!("Next film") } else if self.begins_season() { tr!("Next season") } else { tr!("Next episode") }
    }

    fn begins_season(&self) -> bool {
        let Some(next) = self.next.get() else { return false };
        if self.is_of_sequel(&next) {
            return self.sequel.borrow().as_ref().and_then(|sequel| sequel.details.as_ref()?.opening()).is_some_and(|opening| opening.id == next.id)
        }
        let video = self.title.get().and_then(|title| title.video);
        let now = self.details.get().and_then(|details| details.videos.iter().find(|one| Some(&one.id) == video.as_ref())?.season);
        matches!((next.season, now), (Some(season), Some(now)) if now > 0 && season > now)
    }

    /// The title with this episode, which can be the next season, or a film.
    fn ref_to(&self, episode: &Episode) -> Option<TitleRef> {
        if let Some(film) = untracked(|| self.film_of(episode)) { return Some(film) }
        if self.is_of_sequel(episode) && let Some(sequel) = &*self.sequel.borrow() && let Some(details) = &sequel.details {
            return Some(TitleRef {
                r#type: sequel.r#type.clone(), id: sequel.id.clone(), name: details.name.clone(), poster: details.poster.clone(),
                background: details.background.clone(), video: Some(episode.id.clone()),
            });
        }
        self.title.peek().map(|title| TitleRef { video: Some(episode.id.clone()), ..title })
    }

    fn is_sequel(&self, title: &TitleRef) -> bool { self.sequel.borrow().as_ref().is_some_and(|sequel| sequel.id == title.id) }

    /// What was chosen by hand goes along to the next season, but not to another film.
    fn tracks_for(&self, title: &TitleRef) -> Rc<TrackWishes> {
        if self.title.peek_with(|now| now.as_ref().is_some_and(|now| now.id == title.id)) { return self.wishes() }
        if let Some((_, wishes)) = self.later_wishes.borrow().as_ref().filter(|later| later.0 == title.id) { return wishes.clone() }
        let next = if self.is_sequel(title) { self.wishes().handed(&title.id) } else { TrackWishes::new(Some(&title.id), title.is_series()) };
        self.later_wishes.replace(Some((title.id.clone(), next.clone())));
        next
    }

    /// From here on it is about the next season, or about another film.
    fn move_to(&self, title: &TitleRef) {
        self.wishes().set_on_keep(|| {});
        let wishes = self.tracks_for(title);
        self.wishes.replace(wishes.clone());
        wishes.keep_what_was_handed();
        self.listen_to_wishes();
        if self.is_sequel(title) {
            let details = self.sequel.borrow().as_ref().and_then(|sequel| sequel.details.clone());
            self.details.put(details.map(Arc::new));
            self.about.update(|about| {
                about.title = title.name.clone();
                if title.poster.is_some() { about.poster = title.poster.clone() }
                if title.background.is_some() { about.art = title.background.clone() }
            });
        } else {
            self.details.put(None);
            self.about.set(FilmAbout { title: title.name.clone(), art: title.background.clone(), poster: title.poster.clone(), ..FilmAbout::default() });
            if self.followed.borrow().as_ref().is_some_and(|followed| followed.by.is_some()) && let Some(core) = self.core {
                core.send(CoreCommand::Follow { r#type: String::new(), id: None })
            }
        }
        self.sequel.replace(None);
        self.later_wishes.replace(None);
        self.followed.replace(None);
        self.queue.set(None);
        self.has_genres.set(false);
    }

    // An order of the viewer's own

    /// The episodes that come after this one, as far as it is worth showing. The queue's films come after them.
    pub fn upcoming(&self) -> Vec<Episode> {
        if let Some(queue) = self.queue.get() { return queue }
        let (details, video) = (self.details.get(), self.title.get().and_then(|title| title.video));
        let (Some(details), Some(video)) = (details, video) else { return self.next.get().filter(|next| self.film_of(next).is_none()).into_iter().collect() };
        let mut list = details.episodes_after(&video, 30);
        if list.len() < 30 && details.is_last(list.last().map_or(&video, |last| &last.id))
            && let Some(first) = self.sequel.borrow().as_ref().and_then(|sequel| sequel.details.as_ref()?.opening()) { list.push(first) }
        list
    }

    /// `None` goes back to one after the other.
    pub fn set_queue(&self, queue: Option<Vec<Episode>>) {
        self.queue.set(queue);
        self.lacks_source.set(FxHashSet::default());
        self.find_next();
    }

    /// Before everything else that was coming.
    pub fn play_next(&self, episode: &Episode) {
        let rest = untracked(|| self.upcoming()).into_iter().filter(|one| one.id != episode.id);
        self.set_queue(Some(std::iter::once(episode.clone()).chain(rest).collect()))
    }

    /// What Settings says, unless the viewer wants something else now.
    /// - `needs_time`: see `NextWishes::saved`.
    pub fn next_wishes(&self, needs_time: bool) -> NextWishes {
        let mut wishes = NextWishes::saved(needs_time);
        if self.stays_here.get() || self.lacks_next() { wishes.plays_next = false }
        wishes
    }

    /// Every add-on was asked, and none has what comes next.
    pub fn lacks_next(&self) -> bool { self.next.with(|next| next.as_ref().is_some_and(|next| self.lacks_source.with(|lost| lost.contains(&next.id)))) }

    /// The viewer brought subtitles along.
    pub fn keeps(&self, subtitles: PlayerSubtitle) {
        if !self.added.peek_with(|added| added.iter().any(|one| one.url == subtitles.url)) { self.added.update(|added| added.push(subtitles)) }
    }

    // Keeping it

    /// What plays, as the add-on offered it, and the add-on's name. `None` for a download, and once the core has let go of the list.
    fn source(&self) -> Option<(Source, String)> {
        let title = self.title.get()?;
        let id = self.watching.borrow().as_ref()?.source.clone();
        let sources = self.core?.sources_of(&title, title.video.as_deref())?;
        sources.groups.iter().find_map(|group| Some((group.items.iter().find(|one| one.id == id)?.clone(), group.addon.clone())))
    }

    /// The download of what plays, or `None` if there is none.
    pub fn download(&self) -> Option<Download> { self.title.get().and_then(|title| Downloads::shared().find(&title.id, title.video.as_deref())) }
    pub fn can_download(&self) -> bool { self.source().is_some() }

    /// Returns what went wrong.
    pub async fn start_download(self: Rc<Self>) -> Option<String> {
        let found = untracked(|| Some((self.core?, self.title.peek()?, self.source()?)));
        let Some((core, title, (source, addon))) = found else { return Some(tr!("This source isn’t there any more.")) };
        Downloads::shared().add(&source, &title, self.about.peek(), Some(&addon), true, core).await.err().map(|problem| problem.to_string())
    }

    /// Without a connection, what is on the device says which episodes there are.
    fn downloaded_after(title: &TitleRef) -> Option<Episode> {
        let all = Downloads::shared().items();
        let here = DownloadGroup::all(all.iter().filter(|one| one.is_playable() && one.title.id == title.id)).into_iter().next()?.items;
        let at = here.iter().position(|one| one.title.video == title.video)?;
        let (last, next) = (here[at].episode()?, here.get(at + 1)?);
        let name = next.episode()?;
        let goes_on = if name.season == last.season { name.episode == last.episode + 1 } else { name.season == last.season + 1 && name.episode == 1 };
        if !goes_on { return None }
        Some(Episode {
            id: next.title.video.clone()?, title: name.name.clone().unwrap_or_default(), season: Some(name.season), episode: Some(name.episode),
            thumbnail: next.about.art.clone(), overall: name.overall, ..Episode::default()
        })
    }

    /// Finds the best source of what comes next and opens it, so that it starts at once. Call it a while before this one ends, as
    /// often as you like.
    pub fn prepare_next(&self) { untracked(|| self.prepare_next_now()) }

    fn prepare_next_now(&self) {
        // Too old to start with, so another one has to be ready by then.
        if self.coming.peek().is_some_and(|coming| coming.is_old(clock::now())) { self.stop_preparing() }
        if self.preparing.get().is_some() || self.coming.peek_with(Option::is_some) || self.is_starting() || self.lists_sources() || self.failures.get() >= 4
            || self.tries_again.get().is_some_and(|at| clock::now() < at) || self.lacks_next() { return }
        let (Some(core), Some(next)) = (self.core, self.next.peek()) else { return };
        let Some(title) = self.ref_to(&next) else { return };
        let (wishes, downloads) = (self.tracks_for(&title), Downloads::shared());
        if let Some(download) = downloads.finished(&title) {
            let model = downloads.item(&download).map(|item| Showing::opened(item, wishes));
            return self.coming.put(Some(Rc::new(Coming::new(&next.id, None, model))));
        }
        // The core keeps the answers it has for as long as the title is open, and silent add-ons stay silent.
        if self.failures.get() > 0 { core.send(CoreCommand::CloseTitle {}) }
        Showing::open_in_core(core, &title);
        let details = self.details.peek();
        if let Some(number) = VideoNumber::among(&title, Some(&next.id), details.as_ref().map_or(&[], |details| &details.videos)) {
            exec::spawn(async move { SkipFinder::default().learn(&number).await });
        }
        let (me, round) = (self.me.clone(), new_id());
        self.preparing.set(Some(round));
        exec::spawn(async move {
            let counts = || me.upgrade().filter(|showing| showing.preparing.get() == Some(round));
            let result = Showing::ready(&title, wishes, core, || counts().is_some()).await;
            let Some(showing) = counts() else {
                if let Ok(Coming { model: Some(model), .. }) = result { model.close() }
                return;
            };
            showing.preparing.set(None);
            let problem = match result { Ok(coming) => return showing.coming.put(Some(Rc::new(coming))), Err(problem) => problem };
            PlayerLog::note(&format!("Next episode not ready: {}", problem.words()));
            if problem == Problem::NoSource {
                showing.lacks_source.update(|lost| lost.insert(next.id.clone()));
                return showing.find_next();
            }
            // It is called again all the time.
            let failures = showing.failures.get();
            showing.tries_again.set(Some(clock::now() + Duration::from_secs([10, 20, 40][failures.min(2)])));
            showing.failures.set(failures + 1);
        });
    }

    async fn ready(title: &TitleRef, wishes: Rc<TrackWishes>, core: &'static Core, is_wanted: impl Fn() -> bool) -> Result<Coming, Problem> {
        let mut refused = FxHashSet::default();
        while refused.len() < 3 {
            match Showing::best_while(title, core, &refused, 15.0, &is_wanted).await {
                Found::Best(best) => {
                    if let Ok(resolved) = core.resolve(best.id()).await && let Some(item) = PlayerItem::of(&resolved.playback) {
                        // Two torrents at once would take from each other.
                        let model = item.magnet.is_none().then(|| Showing::opened(item, wishes));
                        return Ok(Coming::new(title.played_id(), Some((*best, resolved)), model));
                    }
                    refused.insert(best.id().to_owned());
                }
                Found::None => return Err(if refused.is_empty() { Problem::NoSource } else { Problem::Refused }),
                Found::Unknown => return Err(Problem::Silent),
            }
            if !is_wanted() { break }
        }
        Err(Problem::Refused)
    }

    fn opened(mut item: PlayerItem, wishes: Rc<TrackWishes>) -> Rc<PlayerModel> {
        item.start = Resume::earlier(item.start, PlaybackSettings::goes_back());
        let model = PlayerModel::usual(item, wishes);
        model.prepare();
        model
    }

    /// There is time, so every add-on may answer first.
    /// - `tried`: the ids of sources that can't be opened.
    /// - `patience`: after so many seconds one that is easy to play will do.
    pub async fn best(title: &TitleRef, core: &'static Core, tried: &FxHashSet<String>, patience: f64) -> Found {
        Showing::best_while(title, core, tried, patience, &|| true).await
    }

    async fn best_while(title: &TitleRef, core: &'static Core, tried: &FxHashSet<String>, patience: f64, is_wanted: &impl Fn() -> bool) -> Found {
        let began = clock::now();
        let mut has_advice = false;
        while is_wanted() {
            exec::millis(400).await;
            let waited = clock::now().saturating_duration_since(began).as_secs_f64();
            if waited >= 60.0 { return Found::Unknown }
            let Some(sources) = core.sources_of(title, title.video.as_deref()) else { continue };
            if !has_advice {
                has_advice = true;
                AnimeAdvice::shared().ask(title.played_id(), &core.genres_of(title)).await;
            }
            let open = core.open_title(title);
            let taste = SourceTaste::saved(title, None, SourceAim::saved(), open.as_ref().and_then(|open| open.details.as_ref()));
            let best = SourceChooser::ranked_away(sources.clone(), taste.clone(), tried.clone()).await.into_iter().next();
            match best {
                Some(best) => {
                    if SourceChooser::is_settled(&sources, &best, &taste) || waited > patience && SourceChooser::is_easy(&best) { return Found::Best(best.into()) }
                }
                None if SourceChooser::has_answered(&sources) => {
                    // Without a connection they all fail at once.
                    let is_lost = core.is_offline.peek() || sources.groups.is_empty() || sources.groups.iter().any(|group| group.state == LoadState::Failed);
                    return if is_lost { Found::Unknown } else { Found::None };
                }
                None => {}
            }
        }
        Found::Unknown
    }

    pub(super) fn stop_preparing(&self) {
        self.preparing.set(None);
        let coming = self.coming.peek();
        if let Some(coming) = coming {
            self.coming.put(None);
            if let Some(model) = &coming.model { model.close() }
        }
        self.failures.set(0);
        self.tries_again.set(None);
    }

    /// Someone is there.
    pub fn touched(&self) {
        self.alone.set(0);
        self.last_touch.set(clock::now());
    }

    /// The new one has a picture.
    pub fn has_picture(&self) {
        if let Some(left_at) = self.left_at.take() {
            PlayerLog::note(&format!("Next episode after {:.1} s", clock::now().saturating_duration_since(left_at).as_secs_f64()))
        }
        self.change.set(None);
    }

    /// Takes back the step to this episode.
    pub fn go_back(&self) {
        let Some(left) = self.left.peek() else { return };
        self.go_on(&left.episode, false, Some(Resume::earlier(left.place, PlaybackSettings::goes_back())), None);
        self.set_queue(left.queue);
    }

    /// Another episode takes over. The one before has to be closed first, or the two would share the sound.
    /// - `start`: where it starts, in place of what the core has kept.
    /// - `from`: how far the one before was and how long it is, for one that was left by hand.
    pub fn go_on(&self, episode: &Episode, by_itself: bool, start: Option<f64>, from: Option<(f64, f64)>) {
        // Closed while one was fading into the next. The player before this has kept the sound for it.
        if self.is_over.get() { return SystemPlayback::let_go() }
        let (Some(core), Some(mut title)) = (self.core, self.ref_to(episode)) else { return };
        let now = self.title.peek();
        let is_same = now.as_ref().is_some_and(|now| now.id == title.id);
        // Only within a series, where the next one is a slip away and the account keeps one place for all of them.
        let video = now.as_ref().and_then(|now| now.video.clone());
        let before = self.details.peek().and_then(|details| details.videos.iter().find(|one| Some(&one.id) == video.as_ref()).cloned());
        self.left.set(match (before, from) {
            (Some(episode), Some((place, length))) if !by_itself && is_same && Left::is_worth(place, length) => Some(Left { episode, place, queue: self.queue.peek() }),
            _ => None,
        });
        let ready = self.coming.peek().filter(|coming| coming.video == episode.id && !coming.is_old(clock::now())).map(|coming| (*coming).clone());
        if ready.is_some() { self.coming.put(None) }
        self.stop_preparing();
        self.looking.cancel();
        let watching = self.watching.take();
        if let Some(watching) = watching { watching.close() }
        let is_film = untracked(|| self.film_of(episode)).is_some();
        if !is_same { self.move_to(&title) }
        self.title.set(Some(title.clone()));
        if is_film { self.learn_language(&[]) }
        // The end of the list goes back to one after the other.
        if let Some(mut queue) = self.queue.peek() {
            self.queue.set(queue.iter().position(|one| one.id == episode.id).filter(|at| at + 1 < queue.len()).map(|at| queue.split_off(at + 1)))
        }
        self.alone.set(if by_itself { self.alone.get() + 1 } else { 0 });
        self.about.update(|about| {
            about.detail = if is_film { None } else { Some(episode.covered().label()) };
            about.source = ready.as_ref().and_then(|ready| ready.source.as_ref()).map(|source| source.0.summary());
        });
        // Whoever starts it all the same wants the add-ons to look again.
        if self.lacks_source.peek_with(|lost| lost.contains(&episode.id)) { core.send(CoreCommand::CloseTitle {}) }
        self.lacks_source.set(FxHashSet::default());
        self.forget();
        self.follows.set(true);
        self.place.set(start);
        self.added.set(vec![]);
        self.manner.set(super::Manner { repeats: false, part: None, ..self.manner.get() });
        self.find_next();
        if self.plays_download(ready.as_ref()) { return }
        let Some((ready, (choice, resolved))) = ready.clone().and_then(|ready| { let source = ready.source.clone()?; Some((ready, source)) }) else {
            if let Some(model) = ready.and_then(|ready| ready.model) { model.close() }
            return self.ask();
        };
        self.tried.borrow_mut().insert(resolved.playback.source.clone());
        self.size.set(choice.facts.size);
        self.current.replace(Some(choice));
        if is_film && untracked(|| core.is_at(&title)) {
            // Its page was opened to find the source, so what is known of it is here already.
            if title.video.is_none() {
                title.video = core.sources.peek_with(|sources| sources.as_ref().map(|sources| sources.video.clone()));
                self.title.set(Some(title.clone()));
            }
            self.learn();
            if let Some(open) = core.title.peek() && let Some(details) = &open.details { self.dress(details) }
        }
        self.begin(Some(ready), move || { let resolved = resolved.clone(); async move { Watching::start_resolved(&resolved, start, core).await } });
    }
}
