//! What is wanted for one film or series, as it changes while that is open.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use pplay_base::{TaskSlot, exec};

use crate::anime::{AnimeNumber, Site};
use crate::player::{PictureLook, PlaybackSettings};
use crate::player::tracks::{KeptDelay, KeptTracks, Origin, Spoken, TrackLabel, TrackWish};

type News = Rc<dyn Fn()>;

/// What is wanted for one film or series. It lives on the window's thread. What `now` gives can go to any other, such as the player's engine.
#[derive(Default)]
pub struct TrackWishes {
    /// `None` for a link, whose choices nobody can find again.
    title: Option<String>,
    is_series: bool,
    is_anime: Cell<Option<bool>>,
    is_drawn: Cell<Option<bool>>,
    imdb: RefCell<Option<String>>,
    origins: RefCell<Vec<&'static str>>,
    /// What was chosen in the season before, which is a series of its own.
    before: RefCell<Option<KeptTracks>>,
    /// Called when the viewer chose something else.
    on_keep: RefCell<Option<News>>,
    /// Who wants to know when it turns out whether this is anime or drawn at all. More than one, because the next episode's player is
    /// there before this one's is gone.
    listeners: RefCell<Vec<(Weak<dyn std::any::Any>, News)>>,
    /// A picture that is still being chosen. A slider goes through many, and only the last is worth writing into the list of all titles.
    unkept: RefCell<Option<PictureLook>>,
    keeping: TaskSlot,
    /// What that list says of this title, and what it was read from. A panel asks for it with every step of a slider.
    read: RefCell<Option<Read>>,
}

struct Read { data: Option<Vec<u8>>, titles: Vec<String>, kept: KeptTracks }

impl TrackWishes {
    pub fn new(title: Option<&str>, is_series: bool) -> Rc<TrackWishes> {
        let imdb = title.and_then(AnimeNumber::of).filter(|number| number.site == Site::Imdb).map(|number| number.number);
        Rc::new(TrackWishes { title: title.map(str::to_owned), is_series, imdb: RefCell::new(imdb), ..TrackWishes::default() })
    }

    pub fn now(&self) -> TrackWish {
        let (sound, subtitles) = (PlaybackSettings::sound(), PlaybackSettings::subtitles());
        TrackWish {
            sound_variant: sound.as_deref().and_then(|sound| Spoken::own_variant(sound, true)),
            subtitle_variant: Spoken::own_variant(&subtitles, false),
            sound, subtitles,
            shows: PlaybackSettings::shows_subtitles(),
            finds_missing: PlaybackSettings::finds_subtitles(),
            wants_sounds: PlaybackSettings::wants_sounds(),
            wants_japanese_anime: PlaybackSettings::wants_japanese_anime(),
            is_anime: self.is_anime.get(),
            is_drawn: self.is_drawn.get(),
            is_series: self.is_series,
            imdb: self.imdb.borrow().clone(),
            prefers_original: PlaybackSettings::prefers_original(),
            origins: self.origins.borrow().clone(),
            kept: self.kept(),
        }
    }

    /// Sites for anime list each season as a series of its own, but IMDb has one number for all of them.
    fn titles(&self) -> Vec<String> {
        let Some(title) = &self.title else { return Vec::new() };
        std::iter::once(title.clone()).chain(self.imdb.borrow().clone().filter(|imdb| imdb != title)).collect()
    }

    fn kept(&self) -> KeptTracks {
        let stored = self.stored();
        let mut kept = if stored == KeptTracks::default() { self.before.borrow().clone().unwrap_or(stored) } else { stored };
        if let Some(unkept) = &*self.unkept.borrow() { kept.picture = if unkept.is_plain() { None } else { Some(unkept.clone()) } }
        kept
    }

    fn stored(&self) -> KeptTracks {
        let titles = self.titles();
        if let Some(read) = &*self.read.borrow() && read.titles == titles && KeptTracks::is_still(read.data.as_deref()) { return read.kept.clone() }
        let (data, kept) = (KeptTracks::data(), KeptTracks::of_any(&titles).unwrap_or_default());
        *self.read.borrow_mut() = Some(Read { data, titles, kept: kept.clone() });
        kept
    }

    pub fn set_on_keep(&self, tell: impl Fn() + 'static) { *self.on_keep.borrow_mut() = Some(Rc::new(tell)) }

    /// Calls it for every such news, for as long as that object is there.
    pub fn tell<T: 'static>(&self, who: &Rc<T>, news: impl Fn() + 'static) {
        let weak = Rc::downgrade(who);
        let mut listeners = self.listeners.borrow_mut();
        listeners.retain(|(other, _)| other.strong_count() > 0 && !std::ptr::addr_eq(other.as_ptr(), weak.as_ptr()));
        listeners.push((weak, Rc::new(news)));
    }

    fn spread(&self) {
        let all: Vec<News> = self.listeners.borrow().iter().filter(|(who, _)| who.strong_count() > 0).map(|(_, news)| news.clone()).collect();
        all.iter().for_each(|news| news());
    }

    /// - `is_anime`: `None` leaves what was known.
    pub fn learn(&self, is_anime: Option<bool>, is_drawn: Option<bool>) {
        let before = (self.is_anime.get(), self.is_drawn.get());
        let now = (is_anime.or(before.0), is_drawn.or(before.1));
        self.is_anime.set(now.0);
        self.is_drawn.set(now.1);
        if now != before { self.spread() }
    }

    /// For titles that opened under another site's number.
    pub fn learn_imdb(&self, imdb: &str) {
        let is_news = self.imdb.borrow().is_none();
        if is_news { *self.imdb.borrow_mut() = Some(imdb.to_owned()); self.spread() }
    }

    /// - `countries`: where it was made.
    pub fn learn_countries(&self, countries: &[impl AsRef<str>]) { *self.origins.borrow_mut() = Origin::languages(countries) }

    /// The same for the season after this one, which some sites list as a series of its own. What was chosen there before stays.
    pub fn handed(&self, next: &str) -> Rc<TrackWishes> {
        let (wishes, kept) = (TrackWishes::new(Some(next), self.is_series), self.kept());
        wishes.learn(self.is_anime.get(), self.is_drawn.get());
        wishes.origins.borrow_mut().clone_from(&self.origins.borrow());
        if kept != KeptTracks::default() && KeptTracks::of(next) == KeptTracks::default() { *wishes.before.borrow_mut() = Some(kept) }
        wishes
    }

    /// The next season really began, so what goes along to it stays there. Until then the viewer may choose something else in this one.
    pub fn keep_what_was_handed(&self) {
        let kept = self.kept();
        if self.before.borrow().as_ref() != Some(&kept) { return }
        KeptTracks::keep_for_all(&kept, &self.titles());
        *self.before.borrow_mut() = None;
    }

    // MARK: Chosen by hand

    pub fn keep_sound(&self, sound: TrackLabel) { self.change(|kept| kept.sound = Some(sound)) }

    /// - `subtitles`: `None` for none.
    pub fn keep_subtitles(&self, subtitles: Option<TrackLabel>) {
        self.change(|kept| (kept.hides_subtitles, kept.subtitles) = (subtitles.is_none(), subtitles))
    }

    /// - `second`: `None` for none.
    pub fn keep_second(&self, second: Option<TrackLabel>) { self.change(|kept| kept.second = second) }

    /// - `delay`: 0 for as the file has them.
    pub fn keep_delay(&self, delay: f64, subtitles: TrackLabel) {
        let new = if delay == 0.0 { None } else { Some(KeptDelay { seconds: delay, subtitles }) };
        if new != self.kept().delay { self.change(|kept| kept.delay = new) }
    }

    /// What nothing is done to isn't worth keeping.
    pub fn keep_picture(&self, picture: PictureLook) { self.change(|kept| kept.picture = if picture.is_plain() { None } else { Some(picture) }) }

    /// The same for one that may change again in a moment. It counts at once, and is written down when that is over.
    pub fn keep_soon(self: &Rc<Self>, picture: PictureLook) {
        if self.title.is_none() { return }
        *self.unkept.borrow_mut() = Some(picture);
        let this = Rc::downgrade(self);
        self.keeping.start(async move {
            exec::millis(400).await;
            if let Some(this) = this.upgrade() { this.keep_now() }
        });
    }

    /// Writes down what still waits for that.
    pub fn keep_now(&self) {
        let waits = self.unkept.borrow().is_some();
        if waits { self.change(|_| {}) }
    }

    pub fn forget(&self, what: impl FnOnce(&mut KeptTracks)) { self.change(what) }

    fn change(&self, change: impl FnOnce(&mut KeptTracks)) {
        if self.title.is_none() { return }
        let mut kept = self.kept();
        change(&mut kept);
        KeptTracks::keep_for_all(&kept, &self.titles());
        // Or what they forget would come back.
        *self.before.borrow_mut() = None;
        *self.unkept.borrow_mut() = None;
        self.keeping.cancel();
        let tell = self.on_keep.borrow().clone();
        if let Some(tell) = tell { tell() }
    }
}
