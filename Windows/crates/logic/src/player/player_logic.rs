//! Small answers that the player and the pages before it need.

use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Instant;

use pplay_base::tr;

use crate::core::{Url, address};
use crate::player::PlayerLog;

pub struct LinkParser;

impl LinkParser {
    /// A playable web address from what someone typed or pasted, or nothing.
    pub fn url(text: &str) -> Option<Url> {
        let trimmed = text.trim();
        if trimmed.is_empty() || trimmed.contains(char::is_whitespace) { return None }
        let is_whole = trimmed.contains("://");
        let url = if is_whole { address(trimmed) } else { address(&format!("https://{trimmed}")) }?;
        let host = url.host_str().filter(|host| !host.is_empty())?;
        // A server at home can have a name without a dot, or only an IPv6 address. A bare word is no link, though.
        (["http", "https"].contains(&url.scheme()) && (is_whole || host.contains('.') || host == "localhost")).then_some(url)
    }

    /// "Big Buck Bunny" from ".../Big.Buck.Bunny.mkv", or the host when the link has no file name.
    pub fn title(url: &Url) -> String {
        let last = url.path_segments().and_then(|parts| parts.rev().find(|part| !part.is_empty())).unwrap_or_default();
        let name = LinkParser::decoded(last);
        let name = LinkParser::without_ending(&name);
        if name.is_empty() { return url.host_str().map_or_else(|| url.to_string(), str::to_owned) }
        LinkParser::tidy(name)
    }

    pub fn title_of_file(name: &str) -> String { LinkParser::tidy(LinkParser::without_ending(name)) }

    /// Many names have dots where the spaces should be.
    pub fn tidy(name: &str) -> String {
        let words = name.split(['.', '_']).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
        let words = words.trim_matches(|letter: char| letter.is_whitespace() && letter != '\n');
        if words.is_empty() { name.to_owned() } else { words.to_owned() }
    }

    /// "Film.mkv" is "Film". What stands behind the last dot only counts as an ending when it could be one.
    fn without_ending(name: &str) -> &str {
        match name.rsplit_once('.') {
            Some((before, ending)) if !before.is_empty() && !ending.is_empty() && !ending.contains([' ', '/']) => before,
            _ => name,
        }
    }

    /// With every %20 and the like as the letter it stands for.
    pub(crate) fn decoded(text: &str) -> String {
        let (bytes, mut result, mut at) = (text.as_bytes(), Vec::with_capacity(text.len()), 0);
        while at < bytes.len() {
            let digit = |place: usize| bytes.get(place).and_then(|byte| (*byte as char).to_digit(16));
            match (bytes[at], digit(at + 1), digit(at + 2)) {
                (b'%', Some(high), Some(low)) => { result.push((high * 16 + low) as u8); at += 3 }
                (byte, ..) => { result.push(byte); at += 1 }
            }
        }
        String::from_utf8(result).unwrap_or_else(|_| text.to_owned())
    }
}

pub struct Resume;

impl Resume {
    /// Where to start again. The first seconds and the credits both start from the beginning.
    pub fn start(position: f64, duration: f64) -> f64 {
        if !(position.is_finite() && duration.is_finite() && position >= 10.0 && duration > 0.0) { return 0.0 }
        if position >= duration * 0.95 { 0.0 } else { position }
    }

    /// A few seconds back, to find the way into the story again.
    pub fn earlier(start: f64, seconds: i64) -> f64 { (start - seconds as f64).max(0.0) }

    /// A player takes a lost connection for the end of the film. The real one is near the length it was said to have.
    pub fn is_end(position: f64, duration: f64) -> bool { duration <= 0.0 || position >= duration * 0.95 || duration - position < 5.0 }

    /// A player goes to the end of a film when its link is dead by the time of a skip. The film can't have played that far.
    pub fn leaps_to_end(place: f64, position: f64, duration: f64) -> bool { duration > 0.0 && duration - position < 5.0 && position - place > 60.0 }
}

/// A length or a place in a film as words.
pub struct Clock;

impl Clock {
    pub fn text(seconds: f64) -> String {
        if !(seconds.is_finite() && seconds < 1e9) { return "0:00".to_owned() }
        let whole = seconds.max(0.0) as i64;
        let (hours, minutes, rest) = (whole / 3600, whole / 60 % 60, whole % 60);
        if hours > 0 { format!("{hours}:{minutes:02}:{rest:02}") } else { format!("{minutes}:{rest:02}") }
    }
}

pub struct Dragging;

impl Dragging {
    /// On a short video a keyframe can be far from where the finger let go. On a film the finger is less precise than that, unless it only
    /// goes a little way, for something that was just said.
    pub fn needs_exact_place(duration: f64, way: f64) -> bool { duration < 20.0 * 60.0 || way.abs() < 180.0 }
}

/// Times one thing from start to stop, and keeps the answer. All times here are of a clock that never jumps, such as `uptime()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stopwatch { started: Option<f64>, seconds: Option<f64> }

impl Stopwatch {
    pub fn start(&mut self, now: f64) { *self = Stopwatch { started: Some(now), seconds: None } }
    pub fn stop(&mut self, now: f64) { if let Some(started) = self.started.take() { self.seconds = Some(now - started) } }
    pub fn seconds(&self) -> Option<f64> { self.seconds }
}

/// Seconds of a clock that never jumps, from the first time that someone asked.
pub fn uptime() -> f64 {
    static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
    BEGAN.elapsed().as_secs_f64()
}

/// When each step of something was done, counted from its start.
#[derive(Clone, Debug, Default)]
pub struct StepWatch { started: Option<f64>, steps: Vec<(&'static str, f64)> }

impl StepWatch {
    pub fn start(&mut self, now: f64) { *self = StepWatch { started: Some(now), steps: Vec::new() } }
    pub fn note(&mut self, name: &'static str, now: f64) { if let Some(started) = self.started { self.steps.push((name, now - started)) } }

    /// As in "given 0.4 s, ready 1.1 s".
    pub fn words(&self) -> String {
        if self.steps.is_empty() { return "nothing done".to_owned() }
        self.steps.iter().map(|(name, at)| format!("{name} {at:.1} s")).collect::<Vec<_>>().join(", ")
    }
}

/// How many seconds of the film were in hand a while after it began, or was moved. For PlayerLog: a film that stands still soon after may have
/// begun with too little.
#[derive(Clone, Debug, Default)]
pub struct InHand { began: Option<f64>, seconds: Vec<f64>, at_stop: Option<f64> }

impl InHand {
    pub const LOOKS: [f64; 3] = [5.0, 10.0, 20.0];

    pub fn starts(&mut self, now: f64) { *self = InHand { began: Some(now), ..InHand::default() } }

    /// Whether the next look is due.
    pub fn looks(&self, now: f64) -> bool { self.began.zip(InHand::LOOKS.get(self.seconds.len())).is_some_and(|(began, look)| now - began >= *look) }

    /// - `left`: from where the film is until where it can play on.
    pub fn has(&mut self, left: f64, now: f64) { while self.looks(now) { self.seconds.push(left.max(0.0)) } }

    pub fn stops(&mut self, left: f64) { self.at_stop = Some(left.max(0.0)) }

    /// As in "in hand 6, 4 s after 5, 10 s and 0 s when it stopped".
    pub fn words(&self) -> Option<String> {
        let list = |numbers: &[f64]| numbers.iter().map(|number| (number.round() as i64).to_string()).collect::<Vec<_>>().join(", ");
        let after = (!self.seconds.is_empty()).then(|| format!("{} s after {} s", list(&self.seconds), list(&InHand::LOOKS[..self.seconds.len()])));
        let stop = self.at_stop.map(|left| format!("{} s when it stopped", list(&[left])));
        let found: Vec<String> = after.into_iter().chain(stop).collect();
        if found.is_empty() { None } else { Some(format!("in hand {}", found.join(" and "))) }
    }
}

/// Who has the device's sound and its media keys between two films. If they were given back there, the music from before the film would
/// start for a moment.
#[derive(Debug, Default)]
pub struct SoundHold {
    /// Another film or source takes over in a moment.
    pub expects_more: bool,
    is_held: bool,
    /// The one that opened last. It can come before the one before it is gone.
    last: Option<*const ()>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundLeft { NextHasIt, Held, Free }

impl SoundHold {
    pub fn opens<T: ?Sized>(&mut self, film: &Rc<T>) { *self = SoundHold { last: Some(Rc::as_ptr(film).cast()), ..SoundHold::default() } }

    pub fn closes<T: ?Sized>(&mut self, film: &Rc<T>) -> SoundLeft {
        if self.last != Some(Rc::as_ptr(film).cast()) { return SoundLeft::NextHasIt }
        self.last = None;
        self.is_held = self.expects_more;
        if self.is_held { SoundLeft::Held } else { SoundLeft::Free }
    }

    /// Nothing comes after all. True if it has to be given back now. An open film does that when it closes.
    pub fn let_go(&mut self) -> bool {
        self.expects_more = false;
        std::mem::take(&mut self.is_held)
    }
}

/// Something else stops playback, such as a call. It starts again only if that was what stopped it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Interruption { was_playing: bool, waiting_since: Option<f64> }

impl Interruption {
    /// Whoever comes back later than this doesn't expect a film to start by itself any more.
    const PATIENCE: f64 = 30.0;

    pub fn began(&mut self, playing: bool) { *self = Interruption { was_playing: self.was_playing || playing, waiting_since: None } }

    /// True to play now. Out of sight, it waits a while for the app to come back.
    /// - `now`: the time of day, because the clocks that only count up stand still while the device sleeps.
    pub fn ended(&mut self, should_resume: bool, out_of_sight: bool, now: f64) -> bool {
        let play = self.was_playing && should_resume;
        *self = Interruption { was_playing: false, waiting_since: (play && out_of_sight).then_some(now) };
        play && !out_of_sight
    }

    pub fn returned(&mut self, now: f64) -> bool { self.waiting_since.take().is_some_and(|since| now - since < Interruption::PATIENCE) }

    /// The viewer has since chosen for themselves.
    pub fn cancel(&mut self) { *self = Interruption::default() }
}

pub struct PlaybackFailure;

impl PlaybackFailure {
    pub fn unknown_server() -> String { tr!("This server couldn’t prove who it is. Play from it only if you know whose it is.") }
    pub fn cut_off() -> String { tr!("Playback stopped before the end. The connection may be down, or the file may not be complete.") }

    pub fn silent() -> String { tr!("The link didn’t answer. It may have expired, or its server may be down.") }
    /// It waits for the connection and not for the viewer.
    pub fn offline() -> String { tr!("Playback goes on by itself once you’re connected.") }
    /// There is a network, and still nothing gets through.
    pub fn no_internet() -> String { tr!("Nothing is coming from the internet right now. Playback goes on by itself as soon as something does.") }
    pub fn not_opened() -> String { tr!("The link couldn’t be opened. It may have expired, or the connection may be down.") }

    pub fn message(reason: &str) -> String {
        let text = reason.to_lowercase();
        if text.contains("format") { return tr!("This file isn’t a video PPlay can read.") }
        if text.contains("no audio or video") { return tr!("There is no video or sound at this link.") }
        if text.contains("loading") { return PlaybackFailure::not_opened() }
        PlayerLog::note(&format!("Playback stopped: {reason}"));
        if text.contains("audio output") { return tr!("The sound couldn’t start. Try again, or close other apps that play sound.") }
        tr!("Something went wrong while playing. Try again, or pick another source.")
    }
}
