//! A film with its sources, or a series with its episodes.
//!
//! A window for PPlay always has the bar at its top, so there is no strip with a smaller Play, and nothing for a phone on its side.

use std::cell::{Cell, RefCell};

use pplay_base::tidy::Today;
use pplay_logic::anime::AnimeCounts;
use pplay_logic::core::{Episode, listed};
use pplay_logic::downloads::{Download, DownloadGetter, DownloadGroup, DownloadWords, Downloads};
use pplay_logic::home::Opinions;
use pplay_logic::letterboxd::Letterboxd;
use pplay_logic::library::Keeping;
use pplay_logic::pictures::WantedStill;
use pplay_logic::queue::FilmQueue;
use pplay_logic::title::{
    AsksForSources, CalloutFacts, PageOffers, PageParts, PageRatings, PageStand, PageWaits, PlayButton, Rating, Ratings, RatingsLibrary, Season, SourcesReader, TitleAct, TitlePage as Known, TitleSources, TitleWords,
};
use pplay_pictures::EpisodeStills;

use crate::downloads::DownloadFace;
use crate::letterboxd::LetterboxdLine;
use crate::people::FilmOrderRow;
use crate::prelude::*;
use crate::shell::AheadOfPlay;
use crate::title::{
    AsksAboutDownloads, CalloutLine, ComingLine, EpisodeBlanks, EpisodeList, MoreLikeThis, OpinionLine, PageActions, SeasonDownloadButton, ShowsSources, SourceSheet, Synopsis, TitleAbout, TitleActionRow,
    TitleDownload, TitlePlaceLine, TitlePlayButton, TitleRatings, TitleSourceLine, WholeArtwork, blank_text, downloaded, ends_line, slow_line, title_action_buttons,
};

pub struct TitlePage {
    pub title: TitleRef,
    /// This page is the one that can be seen, and not one below it or in another tab.
    pub is_on_screen: bool,
    /// What the page grew out of. Only the first one counts.
    pub origin: Option<Rc<PageOrigin>>,
    pub open_addons: Act,
}

/// The sources that the viewer looks at.
#[derive(Clone, PartialEq)]
struct Choosing {
    video: Option<String>,
    about: FilmAbout,
    /// "Comes out on March 14", for what nobody can have yet.
    coming: Option<String>,
}

/// What the page keeps, and what its buttons do.
struct Page {
    title: TitleRef,
    open_addons: Act,
    /// What is known of the title. It stays when the core opens another one.
    known: RefCell<Rc<Known>>,
    sources: Rc<TitleSources>,
    waits: PageWaits,
    ratings: PageRatings,
    artwork: CardPlace,
    /// Where the artwork is in the window while the page is at its top.
    art: Cell<Rect>,
    /// How high the words in the artwork are.
    words: Cell<f64>,
    /// The page opened before its details were here, so they come in softly.
    was_blank: Cell<bool>,
    is_on_screen: Signal<bool>,
    video: Signal<Option<String>>,
    /// The episode that comes next isn't known yet.
    is_unknown: Signal<bool>,
    fetched_tint: Signal<Option<Tone>>,
    /// Its colour is known now, or that it has none.
    has_tint: Signal<bool>,
    /// The words nearly fill the artwork.
    is_crowded: Signal<bool>,
    /// How often the viewer asked for the details again.
    round: Signal<i64>,
    /// Whether to ask what the viewer thought. Only looked at anew after a film, so that nothing moves under a finger. `None` without details.
    has_seen: Signal<Option<bool>>,
    /// All of the artwork lies over the page.
    shows_artwork: Signal<bool>,
    /// Someone looks for an episode, and types.
    has_field: Signal<bool>,
    choosing: Signal<Option<Choosing>>,
    /// From the tap until the sheet has gone all the way down.
    is_choosing: Signal<bool>,
    asks_about_all: Signal<bool>,
    /// The download that the viewer is asked about.
    asked_download: Signal<Option<Download>>,
    /// Keep the core at this title, and read its sources.
    follows: RefCell<Option<(AsksForSources, SourcesReader)>>,
}

impl Page {
    fn new(title: TitleRef, open_addons: Act) -> Rc<Page> {
        let (video, known) = (title.video.clone(), Known::of(title.clone(), None, None));
        let page = Rc::new(Page {
            title, open_addons, known: RefCell::new(Rc::new(known)), sources: Rc::default(), waits: PageWaits::default(), ratings: PageRatings::default(), artwork: CardPlace::default(), art: Cell::default(),
            words: Cell::default(), was_blank: Cell::default(), is_on_screen: Signal::default(), video: Signal::new(video), is_unknown: Signal::new(true), fetched_tint: Signal::default(), has_tint: Signal::default(),
            is_crowded: Signal::default(), round: Signal::default(), has_seen: Signal::default(), shows_artwork: Signal::default(), has_field: Signal::default(), choosing: Signal::default(), is_choosing: Signal::default(),
            asks_about_all: Signal::default(), asked_download: Signal::default(), follows: RefCell::default(),
        });
        let core = Core::shared();
        let (on_screen, video, is_unknown, is_choosing, id) = (page.is_on_screen.state(), page.video.state(), page.is_unknown.state(), page.is_choosing.state(), page.title.id.clone());
        let stand = PageStand {
            is_on_screen: Box::new(move || on_screen.get()),
            // Asked there, so that a row of downloads doesn't draw the page again.
            is_busy: Box::new(move || is_choosing.get() || DownloadGetter::shared().current.with(|current| current.as_ref().is_some_and(|one| one.title.id == id))),
            is_covered: Box::new(|| Stage::shared().covers()),
        };
        let asks = AsksForSources::new(core, page.title.clone(), move || video.get(), stand);
        let reads = SourcesReader::new(core, page.title.clone(), move || video.get(), move || is_unknown.get(), page.sources.clone());
        *page.follows.borrow_mut() = Some((asks, reads));
        page.waits.begin();
        page
    }

    fn known(&self) -> Rc<Known> { self.known.borrow().clone() }

    /// What is known now. The same as before for as long as nothing came in.
    fn look(&self) -> Rc<Known> {
        let before = self.known();
        let now = Known::now(Core::shared(), &self.title, &before, self.waits.has_waited.get());
        if now.is_same(&before) { return before }
        let now = Rc::new(now);
        *self.known.borrow_mut() = now.clone();
        now
    }

    fn at(&self, video: Option<&str>) -> TitleRef { self.known().title_at(video) }

    /// What Play starts.
    fn next(&self) -> TitleRef { let known = self.known(); known.title_at(known.video()) }

    // MARK: What the buttons do

    fn act(self: &Rc<Self>, act: &TitleAct) {
        let known = self.known();
        match act {
            TitleAct::Keep(is_kept) => self.keep(*is_kept),
            TitleAct::Watch(page) => open_url(page),
            TitleAct::AskAboutAll => self.asks_about_all.set(true),
            TitleAct::SetWatched(watched) => self.tell(CoreCommand::SetWatched { watched: *watched, video: None, season: None }),
            TitleAct::ToggleQueue => FilmQueue::shared().toggle(self.next()),
            TitleAct::PlayFromStart => Stage::shared().play(&self.next(), PlayWishes { about: Some(known.about_next()), from_start: true }, Core::shared()),
            TitleAct::Download => if let Some(download) = self.film_download(&known) { download.act() },
        }
    }

    fn play(&self) {
        let (known, title) = (self.known(), self.next());
        match Known::starts(&self.sources, downloaded(&title)) {
            Some(best) => Stage::shared().play_choice(&best, &title, ChoiceWishes { about: known.about_next(), is_picked: false, keeps: true }, Core::shared()),
            None => Stage::shared().play(&title, PlayWishes { about: Some(known.about_next()), from_start: false }, Core::shared()),
        }
    }

    fn play_episode(&self, episode: &Episode) {
        let known = self.known();
        if known.video() == Some(episode.id.as_str()) { return self.play() }
        Stage::shared().play(&self.at(Some(&episode.id)), PlayWishes { about: Some(known.about(Some(episode))), from_start: false }, Core::shared())
    }

    fn choose(&self) {
        let known = self.known();
        let coming = known.coming().or_else(|| TitleWords::coming_now(known.next.as_ref()?.episode.as_ref()?.released));
        self.choose_from(Choosing { video: known.video().map(str::to_owned), about: known.about_next(), coming })
    }

    fn choose_episode(&self, episode: &Episode) {
        self.choose_from(Choosing { video: Some(episode.id.clone()), about: self.known().about(Some(episode)), coming: TitleWords::coming_now(episode.released) })
    }

    fn choose_from(&self, choosing: Choosing) {
        // Downloads that still need a source wait until the list is gone.
        DownloadGetter::shared().set_holder(Some(self.title.id.clone()));
        self.is_choosing.set(true);
        self.choosing.set(Some(choosing));
    }

    fn let_go(&self) {
        self.is_choosing.set(false);
        let getter = DownloadGetter::shared();
        if pplay_base::untracked(|| getter.holder()).as_ref() == Some(&self.title.id) { getter.set_holder(None) }
    }

    fn keep(&self, is_kept: bool) {
        let (core, known) = (Core::shared(), self.known());
        let command = if is_kept { CoreCommand::AddToLibrary { id: None } } else { CoreCommand::RemoveFromLibrary { id: None } };
        if !core.is_at(&self.title) { return self.tell(command) }
        let listed = listed(&self.at(None), known.details().map(|details| details.shape).unwrap_or_default());
        if is_kept { Keeping::shared().keep(listed, Some(self.art.get()), Duration::ZERO, Some(command), core) } else { Keeping::shared().remove(listed, Some(command), core) }
    }

    /// These commands are about the title that is open, so they wait until that is this one.
    fn tell(&self, command: CoreCommand) {
        let core = Core::shared();
        if core.is_at(&self.title) { core.send(command) } else { core.ask_for_title(&self.title, self.known().video()) }
    }

    fn ask_again(&self) { Core::shared().ask_again_for_title(&self.title, self.known().video()) }
    fn ask_once_more(&self) { self.ask_again(); self.round.update(|round| *round += 1) }

    // MARK: Downloads

    /// A series has one for each of its episodes instead.
    fn film_download(self: &Rc<Self>, known: &Known) -> Option<TitleDownload> {
        if known.details().is_none() || known.has_episodes() { return None }
        Some(self.download(known.video().unwrap_or(&self.title.id), known.about(None)))
    }

    fn download_episode(self: &Rc<Self>, episode: &Episode) -> Option<TitleDownload> {
        if episode.upcoming { return None }
        Some(self.download(&episode.id, self.about_download(&episode.id, self.known().about(Some(episode)))))
    }

    fn download_many(&self, episodes: &[Episode]) {
        let known = self.known();
        DownloadGetter::shared().get_many(episodes.iter().map(|one| (known.title_at(Some(&one.id)), self.about_download(&one.id, known.about(Some(one))))).collect(), Core::shared())
    }

    /// What is on the way and what is here are told apart by their pictures.
    fn about_download(&self, video: &str, about: FilmAbout) -> FilmAbout {
        let known = self.known();
        let Some(details) = known.details().filter(|_| known.has_episodes()) else { return about };
        let still = details.videos.iter().find(|one| one.id == video).and_then(|episode| EpisodeStills::shared().known(&WantedStill::of(episode, &details.genres)));
        FilmAbout { art: still.or(about.art.clone()), ..about }
    }

    fn download(self: &Rc<Self>, video: &str, about: FilmAbout) -> TitleDownload {
        let asked = self.asked_download.state();
        TitleDownload { title: self.at(Some(video)), about, ask: Rc::new(move |download| asked.set(Some(download))) }
    }

    // MARK: What is measured

    fn measure_words(&self, parts: PageParts, hero: f64) {
        let is_crowded = self.is_crowded.peek();
        let is = self.known().is_crowded(parts, hero, self.words.get(), is_crowded);
        if is != is_crowded { self.is_crowded.set(is) }
    }

    fn sees_it_seen(&self) -> bool {
        let known = self.known();
        pplay_base::untracked(|| {
            let is_listed = known.details().is_some_and(|details| Letterboxd::shared().films().film(known.name(), details.release.as_deref()).is_some());
            known.sees_it_seen(Opinions::shared().of(&self.title.id), is_listed)
        })
    }
}

impl View for TitlePage {
    fn body(&self, cx: &mut Cx) -> El {
        let page = (*cx.keep(|| Page::new(self.title.clone(), self.open_addons.clone()))).clone();
        let origin = (*cx.keep(|| self.origin.clone())).clone();
        let (is_on_screen, is_still, known) = (self.is_on_screen, cx.reduces_motion(), page.look());
        let (poster, pictures) = (known.poster().cloned(), Pictures::shared());
        let known_tint = page.fetched_tint.get().or_else(|| pictures.known_tint(poster.as_ref()));
        // It goes over from the colour it opened in, and not by way of black.
        let tint = known_tint.or_else(|| if page.has_tint.get() || pictures.is_tinted(poster.as_ref()) { None } else { origin.as_ref()?.tint });
        let (video, is_unknown, has_known) = (known.video().map(str::to_owned), known.waits(), known_tint.is_some());
        let (told, asked) = (page.clone(), page.clone());
        TitleBody { page: page.clone(), known, is_on_screen, origin }.el().themed(tint)
            .on_change_initial((is_on_screen, tint), |_, (is_on_screen, tint)| if *is_on_screen { Look::shared().tint.set(*tint) })
            .on_change_initial((is_on_screen, video, is_unknown), move |_, (is_on_screen, video, is_unknown)| {
                if told.video.peek() != *video { told.video.set(video.clone()) }
                if told.is_unknown.peek() != *is_unknown { told.is_unknown.set(*is_unknown) }
                if told.is_on_screen.peek() != *is_on_screen { told.is_on_screen.set(*is_on_screen) }
                if !is_on_screen { told.shows_artwork.set(false) }
            })
            .task_id(poster.clone(), move || {
                let (page, poster) = (asked.clone(), poster.clone());
                async move {
                    let Some(poster) = poster.filter(|_| !has_known) else { return };
                    let found = Pictures::shared().tint(&poster).await;
                    with_animation(Motion::page(is_still), || { page.fetched_tint.set(found); page.has_tint.set(true) });
                }
            })
    }
}

struct TitleBody { page: Rc<Page>, known: Rc<Known>, is_on_screen: bool, origin: Option<Rc<PageOrigin>> }

/// What the page is laid out with.
struct Parts<'a> {
    page: &'a Rc<Page>,
    known: &'a Rc<Known>,
    theme: Rc<Theme>,
    measures: Measures,
    parts: PageParts,
    text_size: TextSize,
    was_blank: bool,
    has_callout: bool,
    ratings: Vec<Rating>,
    /// There is a key for them, and no answer yet.
    waits_for_ratings: bool,
    has_seen: Option<bool>,
    is_slow: bool,
    expects_thumbs: bool,
    can_rate: bool,
    coming_below: Option<String>,
}

impl View for TitleBody {
    fn body(&self, cx: &mut Cx) -> El {
        let (page, known, is_on_screen) = (&self.page, &self.known, self.is_on_screen);
        let (core, measures, text_size, is_under_film) = (Core::shared(), cx.measures(), cx.text_size(), cx.is_under_film());
        let (is_lost, is_blank, has_details) = (known.is_lost(), known.is_blank(), known.details().is_some());
        // "New episode tomorrow" is wrong once that day has come.
        Today::shared().start();
        if is_blank { page.was_blank.set(true) }
        page.art.set(measures.title_art());
        let (parts, said) = (PageParts::of(&measures, text_size > TextSize::XX_LARGE), Opinions::shared().of(&page.title.id));
        let has_callout = has_details && !page.is_crowded.get();
        let all = Parts {
            page, known, theme: cx.theme(), measures, parts, text_size, was_blank: page.was_blank.get(), has_callout, ratings: page.ratings.ratings.get(), waits_for_ratings: page.ratings.waits.get(),
            has_seen: page.has_seen.get(), is_slow: page.waits.is_slow.get(), expects_thumbs: known.expects_thumbs(core, said), can_rate: known.can_rate(Letterboxd::shared().profile().is_some()),
            coming_below: known.coming_below(has_callout),
        };
        let hero = measures.title_hero();
        let below = if is_lost { els![all.lost()] } else { els![if !parts.is_wide { Some(all.column()) } else if parts.has_story_below || all.has_ratings_below() { Some(all.row()) } else { None }, all.rest()] };
        let (shows_artwork, has_field) = (page.shows_artwork.get(), page.has_field.get());
        let has_keys = is_on_screen && !shows_artwork && !has_field && page.choosing.with(Option::is_none) && !page.asks_about_all.get() && page.asked_download.with(Option::is_none) && Glances::shared().now().is_none();
        let whole = shows_artwork.then(|| {
            let closes = page.shows_artwork.state();
            WholeArtwork {
                title: known.details().map_or_else(|| page.title.clone(), |details| details.pictured(&page.title)), name: known.name().to_owned(), is_decided: has_details || is_lost, place: page.artwork.clone(),
                anchor: measures.title_anchor(), on_end: Rc::new(move || closes.set(false)),
            }
        });
        let (measured, rated, early, waited, seen, dialog, sheet, closed, left) = (page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone(), page.clone());
        let (choosing, round) = (page.choosing.state(), page.round.get());
        HeroPage {
            is_on_screen, go_back: Some(Rc::new(|| Places::shared().go_back())), keeps_keys: shows_artwork || has_field,
            ..HeroPage::new(hero, vstack(0.0, els![all.hero(self.origin.as_deref()), below]).align(H::Leading))
        }.el().accessibility_hidden(shows_artwork)
            .background(has_keys.then(|| PlayKey { page: page.clone() }.el()).unwrap_or_else(empty))
            .background(AheadOfPlay { title: page.next(), sources: page.sources.clone(), is_on_screen: is_on_screen && !known.next.as_ref().is_some_and(|next| next.is_again) }.el())
            .overlay(vstack(0.0, els![whole]))
            // Its height can change too, and with it how much room the words have.
            .on_change_initial((parts, hero, has_details), move |_, (parts, hero, _)| measured.measure_words(*parts, *hero))
            .on_change_initial(!has_details || is_under_film, move |_, is_unseen| if !is_unseen { seen.has_seen.set(Some(seen.sees_it_seen())) })
            .on_change_initial((is_blank && is_on_screen, round), move |_, (is_blank, round)| waited.waits.wait_long(*is_blank, *round))
            .task_id(is_on_screen, move || { let page = rated.clone(); async move { if is_on_screen { page.ratings.ask(RatingsLibrary::shared(), &page.title).await } } })
            .task_id(is_on_screen, move || {
                let page = early.clone();
                async move {
                    if !is_on_screen { return }
                    CalloutFacts::shared().ask(&page.title, || pplay_base::untracked(|| page.known().details().is_none() && !core.open_title(&page.title).is_some_and(|open| open.details.is_some()))).await
                }
            })
            .source_sheet(Bind::new(move || choosing.with(Option::is_some), move |is| if !is { choosing.set(None) }), move || sheet_of(&sheet))
            .on_change(page.choosing.with(Option::is_some), move |_, is| if !is {
                // Once the sheet has gone all the way down.
                let page = closed.clone();
                spawn(async move { pplay_base::sleep(Duration::from_millis(300)).await; if page.choosing.peek_with(Option::is_none) { page.let_go() } });
            })
            .dialog(page.asks_about_all.bind(), move || {
                let (known, page) = (dialog.known(), dialog.clone());
                let ([question, button, message], watched) = (known.question_about_all(), !known.is_watched());
                Dialog::new(question).message(message).button(button, ButtonRole::Usual, move || page.tell(CoreCommand::SetWatched { watched, video: None, season: None })).button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
            .asks_about(page.asked_download.bind())
            .on_disappear(move || left.let_go())
    }
}

fn sheet_of(page: &Rc<Page>) -> SourceSheet {
    let Some(choosing) = page.choosing.peek() else { return SourceSheet::new(page.title.clone(), None, FilmAbout::default()) };
    let (video, about, getting) = (choosing.video.clone().unwrap_or_else(|| page.title.id.clone()), choosing.about.clone(), page.clone());
    let open_addons: Act = if pplay_base::untracked(|| Core::shared().gives_sources()) { page.open_addons.clone() } else { Rc::new(|| Places::shared().find_addons()) };
    SourceSheet {
        open_addons: Some(open_addons), coming: choosing.coming,
        download: Some(Rc::new(move |choice| DownloadGetter::shared().get(getting.at(Some(&video)), getting.about_download(&video, about.clone()), Some(choice), Core::shared()))),
        ..SourceSheet::new(page.title.clone(), choosing.video, choosing.about)
    }
}

impl Parts<'_> {
    fn act(&self, act: impl Fn(&Rc<Page>) + 'static) -> Act { let page = self.page.clone(); Rc::new(move || act(&page)) }

    // MARK: The artwork

    fn hero(&self, origin: Option<&PageOrigin>) -> El {
        let (page, known, measures, parts) = (self.page, self.known, &self.measures, self.parts);
        let (is_lost, details) = (known.is_lost(), known.details());
        // Until the details are here nobody knows whether there is better artwork than the poster.
        let shown = details.map_or_else(|| page.title.clone(), |details| details.pictured(&page.title));
        let (shows, opens) = (page.shows_artwork.state(), page.shows_artwork.state());
        let facts = match (details, known.facts()) {
            (Some(details), Some(facts)) => Some(Facts { facts, imdb: Rating::imdb(details.rating.as_deref()).map(|rating| rating.value), metacritic: self.ratings.metacritic().map(str::to_owned) }.el().fades_in(self.was_blank)),
            _ if !is_lost => Some(title_blank(Some(190.0), 18.0)),
            _ => None,
        };
        let callout = self.has_callout.then(|| CalloutLine { page: Some(known.clone()), ..CalloutLine::new(page.title.clone()) });
        let beside = (parts.is_wide && !is_lost).then(|| self.beside_artwork());
        let (measured, hero) = (page.clone(), measures.title_hero());
        let name = TitleName::new(known.name(), details.and_then(|details| details.logo.clone()), parts.name(measures), measures.hero_words()).el()
            .says(Says { actions: Rc::new([(tr!("Show the whole artwork").into(), Rc::new(move || shows.set(true)) as Act)]), ..Says::default() });
        let words = vstack(if parts.is_wide { 15.0 } else { 12.0 }, els![name, facts, callout, beside]).align(H::Leading).pad_x(measures.margin()).pad_bottom(parts.below())
            .on_geometry_change(|geo| geo.size.h, move |high| { measured.words.set(*high); measured.measure_words(parts, hero) });
        Hero {
            is_decided: details.is_some() || is_lost, anchor: measures.title_anchor(), before: origin.filter(|origin| origin.stands_in(measures)).cloned(), on_tap: Some(Rc::new(move || opens.set(true))),
            spread: measures.title_spread(), ..Hero::new(shown, hero, words)
        }.el().env(&CARD_PLACE, Some(page.artwork.clone()))
    }

    fn beside_artwork(&self) -> Vec<El> {
        let (known, measures, theme, details) = (self.known, &self.measures, &self.theme, self.known.details());
        let widest = 420.0 * measures.letters();
        let story = if self.parts.has_story_below { None }
            else if let Some(about) = details.and_then(|details| details.description.as_deref()).filter(|about| !about.is_empty()) {
                let lines = PageParts::story_lines(measures, self.text_size > TextSize::LARGE);
                Some(Synopsis { text: about.into(), size: 17.0, lines, opens_aside: true }.el().max_width_at(widest, H::Leading).fades_in(self.was_blank))
            } else if details.is_none() { Some(blank_text().max_width_at(widest, H::Leading)) } else { None };
        let ends_in = known.ends_in();
        let (place, ends) = (self.place_line(true), ends_in.map(|seconds| ends_line(seconds).fg(theme.hero_muted)));
        // On one line, as the artwork has no room for two.
        let time = (place.is_some() || ends.is_some()).then(|| hstack(14.0, els![place.map(|place| if ends_in.is_some() { place.fixed(true, false) } else { place }), ends]));
        let buttons = if details.is_none() {
            // Without the ⋯, which would be pushed aside by what comes.
            hstack(10.0, els![self.play_button(), hstack(10.0, els![title_blank(None, 54.0).width(150.0), title_blank(None, 54.0).width(118.0)]).breathes(0)])
        } else {
            let actions = self.actions();
            let line = |has_names: bool| hstack(10.0, els![self.play_button(), hstack(10.0, title_action_buttons(&actions, has_names, self.measures.has_top_bar())).fades_in(self.was_blank)]);
            fits(Some(Axis::Across), els![line(true), line(false)])
        };
        els![story, time, buttons.pad_top(4.0), self.source_line()]
    }

    fn place_line(&self, is_over_hero: bool) -> Option<El> {
        let (part, words) = self.known.place(false)?;
        let spoken = self.known.place(true).map_or_else(|| words.clone(), |place| place.1);
        Some(TitlePlaceLine { id: format!("page/{}/{}", self.page.title.id, self.known.video().unwrap_or_default()), part, words, spoken, is_over_hero }.el())
    }

    // MARK: Below the artwork

    /// How far one is, and when it ends if it goes on now.
    fn time_line(&self) -> Option<El> {
        let ends = || self.known.ends_in().map(|seconds| ends_line(seconds).fg(self.theme.muted));
        let Some(place) = self.place_line(false) else { return ends() };
        let Some(ends) = ends() else { return Some(place) };
        let below = vstack(8.0, els![place.clone(), ends.clone()]).align(H::Leading);
        Some(fits(Some(Axis::Across), els![(!self.text_size.is_accessibility()).then(|| hstack(14.0, els![place, ends.fixed_size()])), below]))
    }

    /// Under the artwork, where the page is narrow or the text is large.
    fn column(&self) -> El {
        let (measures, parts) = (&self.measures, self.parts);
        let column = if parts.is_in_two {
            let side = |parts: Vec<El>| vstack(14.0, parts).align(H::Leading).fill_width(H::Leading);
            els![hstack(32.0, els![side(self.playing()), side(self.telling())]).align(V::Top), self.has_ratings_below().then(|| custom(Wrap { gap: 28.0, line_gap: 10.0 }, self.ratings_below()))]
        } else { els![self.playing(), self.telling(), self.ratings_below()] };
        vstack(14.0, column).align(H::Leading).max_width_at(parts.column(measures), H::Leading).pad_x(measures.margin()).pad_top(18.0)
    }

    fn playing(&self) -> Vec<El> { els![self.time_line(), self.play_button(), self.source_line()] }

    fn telling(&self) -> Vec<El> {
        let is_in_two = self.parts.is_in_two;
        let Some(details) = self.known.details() else {
            // Most stories are longer, and then have a line of their own for "More".
            let blank = blank_text().pad_top(4.0).pad_bottom(if is_in_two { 0.0 } else { 36.0 });
            return els![blank, if self.is_slow && !self.known.has_episodes() { slow_line(58.0, self.act(|page| page.ask_once_more())) } else { title_blank(None, 58.0) }];
        };
        let story = details.description.as_deref().filter(|about| !about.is_empty()).map(|about| {
            Synopsis { text: about.into(), size: 16.0, lines: if is_in_two { 3 } else { 4 }, opens_aside: is_in_two }.el().pad_top(if is_in_two { 0.0 } else { 4.0 }).fades_in(self.was_blank)
        });
        els![story, TitleActionRow(self.actions()).el().pad_x(-8.0).fades_in(self.was_blank)]
    }

    fn has_ratings_below(&self) -> bool {
        self.ratings.below().next().is_some() || self.waits_for_ratings || self.expects_thumbs || self.known.details().is_some() && self.has_seen == Some(true) || self.can_rate || self.coming_below.is_some()
    }

    /// Below wide artwork all of it stands beside each other, so that the episodes are in view.
    fn row(&self) -> El {
        let (measures, has_ratings) = (&self.measures, self.has_ratings_below());
        let story = self.parts.has_story_below.then(|| {
            let about = self.known.details().map(|details| details.description.as_deref().unwrap_or_default());
            let story = match about {
                Some("") => empty(),
                Some(about) => Synopsis { text: about.into(), size: 16.0, lines: 2, opens_aside: true }.el().fades_in(self.was_blank),
                None => blank_text(),
            };
            story.max_width_at(if has_ratings { 560.0 } else { 760.0 }, H::Leading)
        });
        let ratings = has_ratings.then(|| {
            let coming = self.coming_line(false);
            let all = custom(Wrap { gap: 28.0, line_gap: 10.0 }, els![self.ratings_below(), coming]);
            if self.parts.has_story_below { all.fill_width(H::Leading) } else { all }
        });
        hstack(36.0, els![story, ratings]).align(V::Top).pad_x(measures.margin()).pad_top(16.0)
    }

    fn coming_line(&self, has_margin: bool) -> Option<El> {
        // New episodes are told of what is in the library. A film has none.
        let keep: Option<Act> = self.known.has_episodes().then(|| self.act(|page| if page.known().is_kept_for_notices() { page.keep(true) }));
        Some(ComingLine { text: self.coming_below.clone()?, has_margin, keep }.el())
    }

    fn ratings_below(&self) -> Vec<El> {
        let below: Vec<Rating> = self.ratings.below().cloned().collect();
        let sites = if !below.is_empty() { Some(TitleRatings { ratings: below.into() }.el().transition(Transition::Opacity)) }
            else { self.waits_for_ratings.then(|| title_blank(Some(200.0), 38.0).breathes(0).transition(Transition::Opacity)) };
        let opinion = if self.has_seen == Some(true) && self.known.details().is_some() { self.opinion(tr!("What did you think?")) }
            else { self.expects_thumbs.then(|| color(Tone::BLACK.opacity(0.0)).frame(44.0, 44.0).accessibility_hidden(true)) };
        let (known, id) = (self.known, &self.page.title.id);
        let letterboxd = self.can_rate.then(|| LetterboxdLine { id: id.clone(), name: known.name().to_owned(), release: known.details().and_then(|details| details.release.clone()) });
        els![sites, opinion, letterboxd]
    }

    fn opinion(&self, prompt: String) -> Option<El> { Some(OpinionLine { title: self.known.as_poster()?, is_film: !self.known.has_episodes(), prompt }.el()) }

    fn rest(&self) -> Vec<El> {
        let (known, is_wide, margin) = (self.known, self.parts.is_wide, self.measures.margin());
        let Some(open) = known.open().filter(|open| open.details.is_some()) else {
            let again = || self.act(|page| page.ask_once_more());
            return els![if known.has_episodes() { Some(EpisodeBlanks { is_wide, ask_again: self.is_slow.then(again) }.el().pad_top(if is_wide { 18.0 } else { 28.0 })) }
                else { (is_wide && self.is_slow).then(|| slow_line(44.0, again()).pad_x(margin).pad_top(20.0)) }]
        };
        let fades = |part: El| part.fades_in(self.was_blank);
        let coming = (!is_wide).then(|| self.coming_line(true)).flatten().map(|line| fades(line.pad_top(26.0)));
        let episodes = known.has_episodes().then(|| {
            let page = || self.page.clone();
            let (plays, chooses, tells, downloads, season, many) = (page(), page(), page(), page(), page(), page());
            let many: Rc<dyn Fn(Vec<Episode>)> = Rc::new(move |episodes| many.download_many(&episodes));
            fades(EpisodeList {
                title: self.page.title.clone(), open: open.clone(), next: known.opens_at.clone(), is_wide,
                play: Rc::new(move |episode| plays.play_episode(episode)), choose: Rc::new(move |episode| chooses.choose_episode(episode)), tell: Rc::new(move |command| tells.tell(command)),
                download: Rc::new(move |episode| downloads.download_episode(episode)),
                season_download: Rc::new(move |of: &Season| SeasonDownloadButton { season: of.clone(), next: season.known().opens_at.clone(), title: season.title.id.clone(), download: many.clone(), outset: 0.0 }),
                has_field: self.page.has_field.bind(),
            }.el().pad_top(if is_wide { 18.0 } else { 28.0 }))
        });
        // Up there it would read as if they had.
        let asks = (self.has_seen == Some(false) && known.is_out()).then(|| self.opinion(tr!("Seen it before?"))).flatten().map(|line| fades(line.pad_x(margin).pad_top(26.0)));
        els![
            coming, episodes,
            FilmOrderRow { title: self.page.title.clone() },
            MoreLikeThis { page: known.clone() },
            fades(TitleAbout { page: known.clone() }.el().pad_top(30.0)),
            asks,
        ]
    }

    // MARK: A page that didn't load

    fn lost(&self) -> El {
        if self.known.has_episodes() { HereAnyway { page: self.page.clone(), known: self.known.clone() }.el() } else {
            let play = vstack(14.0, els![self.button(false), self.line(false)]);
            vstack(28.0, els![LostPlay { page: self.page.clone(), content: play }, lost_notice(self.page, self.known, false)])
        }.fill_width(H::Center).pad_top(28.0)
    }

    // MARK: The parts that are in two places

    fn play_button(&self) -> El { self.button(self.parts.is_wide) }
    fn source_line(&self) -> El { self.line(self.parts.is_wide) }

    fn button(&self, is_over_hero: bool) -> El {
        TitlePlayButton {
            title: self.page.next(), sources: self.page.sources.clone(), label: self.known.play_label(false), spoken: self.known.play_label(true), is_over_hero, play: self.act(|page| page.play()),
            find_addon: Rc::new(|| Places::shared().find_addons()),
        }.el()
    }

    fn line(&self, is_over_hero: bool) -> El {
        let next = self.known.next.as_ref();
        TitleSourceLine {
            title: self.page.next(), sources: self.page.sources.clone(), episode: next.and_then(|next| next.short()), spoken: next.and_then(|next| next.spoken()), is_coming: self.known.coming().is_some(), is_over_hero,
            choose: self.act(|page| page.choose()), ask_again: self.act(|page| page.ask_again()),
        }.el()
    }

    fn actions(&self) -> PageActions {
        let (known, page) = (self.known, self.page.clone());
        let offers = PageOffers { gives_sources: Core::shared().gives_sources(), is_queued: FilmQueue::shared().holds(&page.title.id) };
        PageActions {
            actions: known.actions(offers).into(), download: page.film_download(known), share: TitleRef { name: known.name().to_owned(), ..page.title.clone() }, act: Rc::new(move |act| page.act(act)),
        }
    }
}

/// Return plays, as long as nothing else could be meant by it. Only this follows the sources and the downloads for that.
struct PlayKey { page: Rc<Page> }

impl View for PlayKey {
    fn body(&self, _: &mut Cx) -> El {
        let is_here = downloaded(&self.page.next());
        let button = self.page.sources.step.with(|step| PlayButton::new(step, is_here, String::new(), String::new()));
        if button.is_off { return empty() }
        let (page, finds_addon) = (self.page.clone(), button.finds_addon);
        empty().on_shortcut(Shortcut::new(Key::Enter), move || if finds_addon { Places::shared().find_addons() } else { page.play() })
    }
}

/// - `has_others`: some episodes are on the device.
fn lost_notice(page: &Rc<Page>, known: &Known, has_others: bool) -> El {
    let (core, again, adds) = (Core::shared(), page.clone(), page.clone());
    let words = known.notice(core.is_offline.get(), has_others);
    let is_unknown = known.state == Some(LoadState::Empty);
    let style = |look: ButtonLook| ThemeButton::new(look).height(50.0).fills();
    let adds = is_unknown.then(|| {
        if core.gives_sources() { style(ButtonLook::Main).button(move || (adds.open_addons)(), text(tr!("Add an add-on"))) }
        else { style(ButtonLook::Main).button(|| Places::shared().find_addons(), text(tr!("Find an add-on"))) }
    });
    let again = style(if is_unknown || has_others { ButtonLook::Quiet } else { ButtonLook::Main }).button(move || again.ask_again(), text(tr!("Try again")));
    notice(icon_of(words.icon), words.title, words.text, els![adds, again]).in_margins()
}

/// An add-on can have sources for a film that none can describe, and it can be on the device.
struct LostPlay { page: Rc<Page>, content: El }

impl View for LostPlay {
    fn body(&self, _: &mut Cx) -> El { if self.page.sources.best().is_some() || downloaded(&self.page.next()) { self.content.clone().in_margins() } else { empty() } }
}

/// The episodes of a series that are on the device, while its page has nothing else to show.
struct HereAnyway { page: Rc<Page>, known: Rc<Known> }

const MOST: usize = 6;

impl View for HereAnyway {
    fn body(&self, _: &mut Cx) -> El {
        let (title, items) = (&self.page.title, Downloads::shared().items());
        let group = DownloadGroup::all(items.iter().filter(|one| one.is_playable() && one.is_episode() && one.title.id == title.id && one.title.r#type == title.r#type)).into_iter().next();
        let last = title.video.clone().or_else(|| Core::shared().continue_watching.with(|all| all.iter().find(|one| one.id == title.id).and_then(|one| one.video.clone())));
        let here = group.as_ref().and_then(|group| {
            let next = group.next(last.as_deref())?;
            let name = next.episode().map_or_else(|| next.title.name.clone(), |episode| AnimeCounts::named(episode.season, episode.episode, episode.overall));
            let main = ThemeButton::new(ButtonLook::Main).height(54.0).fills().button(plays(next), caption(tr!("Play %@", name), Icon::Play, 21.0)).max_width_at(320.0, H::Leading);
            let rows = for_each(group.items.iter().take(MOST), |item| item.id, |item| {
                let face = DownloadFace {
                    title: Some(item.pictured()), name: item.episode().map_or_else(|| item.title.name.clone(), |episode| episode.line()), notes: vec![DownloadWords::size(item.bytes)], ..DownloadFace::default()
                };
                face.el().press_button(plays(item)).accessibility_hint(tr!("Plays it"))
            });
            let more = (group.items.len() > MOST).then(|| word_button(tr!("All %lld downloads", count = group.items.len()), 16.0, || Places::shared().open(SettingsStep::Downloads)));
            Some(vstack(14.0, els![row_head(tr!("On this device")), vstack(14.0, els![main, rows, more]).align(H::Leading).in_margins()]).align(H::Leading))
        });
        vstack(28.0, els![here, lost_notice(&self.page, &self.known, group.is_some())]).align(H::Leading)
    }
}

fn plays(item: &Download) -> impl Fn() + 'static {
    let (title, about) = (item.title.clone(), item.about.clone());
    move || Stage::shared().play(&title, PlayWishes { about: Some(about.clone()), from_start: false }, Core::shared())
}
