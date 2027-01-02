//! What a player is to the rest of the app: whatever reads a film, draws it and lets it be heard. There is one on Windows, and it isn't in here.

use super::look::{PictureLoad, PictureState, SoundLook, SubtitleLook};
use super::tracks::{Heard, SubtitlePlaces, SubtitleTiming, TrackWishes};
use super::{Chapter, Film, InfoRow, PictureLook, PlayerItem, PlayerSubtitle, PlayerTrack};
use std::any::Any;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// What the viewer has chosen. It goes along whenever the film is opened.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerChoices {
    pub playing: bool,
    pub speed: f64,
    /// The film's own, from 0 to 1.
    pub volume: f64,
    pub fills: bool,
    /// `None` leaves it to `TrackWishes`. For subtitles, 0 is off.
    pub audio: Option<i64>,
    pub subtitles: Option<i64>,
    /// A second language below the first. `None` leaves it to `TrackWishes`, and 0 is off.
    pub second_subtitles: Option<i64>,
    pub subtitle_delay: f64,
    /// How much longer than in their file everything takes, for one that was made for another frame rate.
    pub subtitle_rate: f64,
    pub subtitle_look: SubtitleLook,
    /// How much of the player's view the controls lie over, from below and in hundredths. Subtitles stand above that.
    pub covered: i64,
    pub picture: PictureLook,
    pub sound: SoundLook,
    /// At other speeds, voices stay as high as they are.
    pub keeps_voices: bool,
    pub added_subtitles: Vec<PlayerSubtitle>,
    /// Play even though the server can't prove who it is.
    pub trusts_server: bool,
    /// The sound goes to something in the network, so the picture may follow.
    pub air_plays: bool,
}

impl Default for PlayerChoices {
    fn default() -> PlayerChoices {
        PlayerChoices {
            playing: true, speed: 1.0, volume: 1.0, fills: false, audio: None, subtitles: None, second_subtitles: None, subtitle_delay: 0.0, subtitle_rate: 1.0,
            subtitle_look: SubtitleLook::default(), covered: 0, picture: PictureLook::default(), sound: SoundLook::default(), keeps_voices: true,
            added_subtitles: Vec::new(), trusts_server: false, air_plays: false,
        }
    }
}

impl PlayerChoices {
    pub fn subtitle_timing(&self) -> SubtitleTiming { SubtitleTiming { delay: self.subtitle_delay, rate: self.subtitle_rate } }
    pub fn set_subtitle_timing(&mut self, timing: SubtitleTiming) { (self.subtitle_delay, self.subtitle_rate) = (timing.delay, timing.rate) }
}

/// The film in a small window of PPlay's own. It shows the picture as it is, with its subtitles, and is there from the start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SmallWindow { #[default] Ready, Open }

/// What there is to try when nothing is seen or heard on a television.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TelevisionWays {
    /// There is a version that asks less of the television.
    pub simpler: bool,
    /// It has one of those already, so there is the full one to go back to.
    pub full: bool,
}

/// Why a film leaves a television again, or never gets there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelevisionProblem {
    /// It never came for the film.
    Unreachable,
    /// It came, and can't play any version of it.
    Refused,
    /// Only the sound can go there.
    OnlySound,
}

/// Where a player draws. Only whoever made the player knows what it is.
#[derive(Clone)]
pub struct FilmView(pub Rc<dyn Any>);

impl FilmView {
    pub fn new(view: impl Any) -> FilmView { FilmView(Rc::new(view)) }
    pub fn get<T: Any>(&self) -> Option<Rc<T>> { self.0.clone().downcast().ok() }
}

impl PartialEq for FilmView { fn eq(&self, other: &FilmView) -> bool { Rc::ptr_eq(&self.0, &other.0) } }

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    /// The film is open, and can be moved around in.
    Ready,
    Paused(bool),
    /// True while there is nothing to show yet: the download ran dry, or a seek has not landed.
    Waiting(bool),
    /// The first picture after opening or seeking.
    Picture,
    Time { at: f64, duration: f64, buffered: f64 },
    Tracks { audio: Vec<PlayerTrack>, subtitles: Vec<PlayerTrack> },
    /// The subtitles with this number can't be fetched or read. The player shows nothing in their place.
    MissedSubtitles { id: i64, second: bool },
    /// In order. Not every film has some, and they can come a while after `Ready`.
    Chapters(Vec<Chapter>),
    /// How wide the picture is for its height.
    Shape(f64),
    /// Whether the picture is on a television instead.
    Television(bool),
    /// What became of the picture options.
    PictureState(PictureState),
    /// Something to know that the player did by itself.
    Notice(String),
    /// What the viewer can do if they see or hear nothing there.
    TelevisionWays(TelevisionWays),
    /// A television was chosen, but it can't reach the film from here.
    StaysHere,
    /// The film was on its way to one, or there already, and comes back to this device.
    LeavesTelevision(TelevisionProblem),
    /// This device has no hardware for the film's format, so it gets warm and the battery lasts less long.
    DecodesSlowly,
    Info(Vec<InfoRow>),
    Ended,
    Failed { reason: String, unknown_server: bool },
    /// It has shown the film before, and had to open it again. Now the link says nothing any more.
    LostTouch,
    /// The film's server has gone quiet, or is too slow. A new link may lead to another one, see `renew`.
    WantsLink,
}

impl PlayerEvent {
    pub fn failed(reason: impl Into<String>) -> PlayerEvent { PlayerEvent::Failed { reason: reason.into(), unknown_server: false } }
}

/// Hears of everything that a player says.
pub type Delegate = Rc<dyn Fn(PlayerEvent)>;

/// A player. It is called, and reports back, on the window's thread only, also while it is being called.
pub trait PlayerBackend {
    /// `None` when nobody listens any more.
    fn set_delegate(&self, delegate: Option<Delegate>);
    /// Where the picture is. It fits what is in it by itself.
    fn view(&self) -> FilmView;

    /// While true, a film opens without showing or playing any of it, for when nobody has come to it yet. Setting it to false goes on from there.
    fn set_waits(&self, _waits: bool) {}
    /// Says what to start with, for tracks that the viewer hasn't chosen.
    fn set_wishes(&self, _wishes: &Rc<TrackWishes>) {}
    /// The film's tracks are known, so its link has answered.
    fn knows_tracks(&self) -> bool { false }
    /// Anything at all came from the link, so it is slow at most.
    fn has_answered(&self) -> bool { self.knows_tracks() }
    /// Also opens the same film again, or another one.
    fn open(&self, item: &PlayerItem, start: f64, choices: &PlayerChoices);
    fn close(&self);
    /// Whether it asks a silent server again by itself, so that opening the film anew would only throw away what is on its way.
    fn asks_again(&self) -> bool { false }
    /// The same film at an address of now. What plays goes on with it.
    fn renew(&self, _item: &PlayerItem) {}

    fn play(&self);
    fn pause(&self);
    /// Not exact means the nearest place that shows up soonest.
    fn seek(&self, place: f64, exact: bool);
    /// A few seconds on or back. A little too far matters less than for a place that somebody picked.
    fn skip(&self, place: f64) { self.seek(place, true) }
    /// Writes the film's picture to a file, as it is on screen but in the film's own size. Says whether it is there.
    fn take_picture(&self, _file: &Path, done: Box<dyn FnOnce(bool)>) { done(false) }
    /// One picture on, or back with -1. Only while it is paused.
    fn step(&self, way: i64);
    fn set_speed(&self, speed: f64);
    /// Whether voices stay as high as they are at other speeds.
    fn set_keeps_voices(&self, _on: bool) {}
    fn set_volume(&self, volume: f64);
    /// How much of that is left, from 0 to 1. Only until another film opens.
    fn fade(&self, part: f64);
    fn set_fills(&self, fills: bool);
    fn select_audio(&self, id: i64);
    fn select_subtitles(&self, id: i64);
    /// Puts them at the end of the list, without choosing one.
    fn add_subtitles(&self, subtitles: &[PlayerSubtitle]);
    fn set_subtitle_timing(&self, timing: SubtitleTiming);
    /// Where lines of the shown file were put one by one, instead of by its timing. Another timing ends that.
    fn set_subtitle_places(&self, _places: SubtitlePlaces) {}
    /// Whether it can tell when the lines of one of the film's own subtitles begin.
    fn can_learn_lines(&self, _id: i64) -> bool { false }
    /// It knows them before they are said, and without disturbing the film.
    fn knows_lines_ahead(&self) -> bool { false }
    /// Answers once with what it knows so far, in any order. Ask again for more.
    fn learn_lines(&self, _id: i64, tell: Box<dyn FnOnce(Vec<f64>)>) { tell(Vec::new()) }
    /// Nobody asks any more.
    fn stop_learning_lines(&self) {}
    /// Whether it can listen to the film's sound on its way.
    fn can_hear(&self) -> bool { false }
    /// Answers once with how loud voices were so far, as `Speech` takes it. It listens from the first time it is asked, and only goes on while it is asked
    /// every few seconds.
    fn learn_sound(&self, tell: Box<dyn FnOnce(Arc<Heard>)>) { tell(Arc::default()) }
    /// Nobody asks any more. What was heard stays known.
    fn stop_learning_sound(&self) {}
    fn set_subtitle_look(&self, _look: &SubtitleLook) {}
    /// Subtitles go above what the controls take of the view, in hundredths from below.
    fn set_covered(&self, _part: i64) {}
    /// Below the others, as a second language. 0 for none.
    fn select_second_subtitles(&self, _id: i64) {}
    /// While the viewer moves a line of ours to where they shall stand.
    fn hide_subtitles(&self, _hidden: bool) {}
    fn set_picture(&self, _look: &PictureLook) {}
    /// The film without shaders and colours, for as long as someone compares.
    fn show_original(&self, _on: bool) {}
    /// Whether the film without them can be shown beside the film with them.
    fn can_split(&self) -> bool { false }
    /// The film as it was made is left of that part of the view, or nowhere for `None`.
    fn set_split(&self, _place: Option<f64>) {}
    /// How hard the shaders work, where that is known.
    fn picture_load(&self) -> Option<PictureLoad> { None }
    /// What it has of the film in memory, for the log.
    fn held(&self) -> Option<String> { None }
    /// Something on the Picture page of Settings is different now.
    fn picture_settings_changed(&self) {}
    fn set_sound(&self, _look: &SoundLook) {}
    /// What is in the film, once that is known.
    fn film(&self) -> Option<Film> { None }
    /// Whether PPlay's network for anime is what enlarges the film now.
    fn upscales_anime(&self) -> bool { false }
    /// Whether pictures in between are left out for that, because there is no time for both.
    fn leaves_out_betweens(&self) -> bool { false }
    /// Whether it can go on on a television without opening the film again.
    fn reaches_television(&self) -> bool { false }
    /// If it can't, whether opening the film again helps.
    fn reopens_for_television(&self) -> bool { false }
    /// The sound goes to something in the network from now on, or doesn't any more. It only opens the film again for this device, where that has the better
    /// picture.
    fn set_air_plays(&self, _on: bool) {}
    /// It goes to another television than before, without coming home in between.
    fn changed_television(&self) {}
    /// It gives a television the time to come for the film, so nobody else should open it again.
    fn opens_for_television(&self) -> bool { false }
    /// Gives it a version that asks less of it, or the full one again.
    fn try_television(&self, _simpler: bool) {}
    /// Headphones or speakers came or went.
    fn sound_moved(&self) {}
    /// Answers once with `Info`.
    fn request_info(&self);
}
