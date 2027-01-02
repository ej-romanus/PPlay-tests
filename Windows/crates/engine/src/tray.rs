//! What was read of the film and waits for its decoders.
//!
//! The reader fills it a little ahead, and never stops while any decoder has nothing: in some files sound comes long after its pictures. All sound tracks of a film are
//! kept for a few seconds, also behind what is heard, so that another one goes on from where the first one was, and nothing has to be read again.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pplay_reel::{Fault, Packet, Seconds, Serial, Stop, Wakes, held};

/// So much of the film is ready to be decoded. All else that is loaded ahead lies with the reader, as it came.
const AHEAD: Seconds = 0.6;
/// Less than this is as good as nothing.
const LEAST: Seconds = 0.1;
/// Sound that was heard already, or is of a track that nobody hears. The device and the decoder are up to a second ahead of what is heard.
const BEHIND: Seconds = 2.5;
/// Where sound begins a while after the pictures, so many bytes wait for it and no more.
const MOST: usize = 96 << 20;
/// Decoders begin a little before the moment that is wanted, so that its first sound is exact.
const EARLIER: Seconds = 0.2;

/// What comes out of it next.
pub enum Out {
    /// The film goes on from here: whatever was given before is forgotten, and nothing before this moment is handed on.
    Goal(Goal),
    Packet(Packet),
    /// Nothing more until the next goal.
    End,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal { pub at: Seconds, pub serial: Serial,
    /// For sound: which of the film's streams.
    pub stream: usize,
    /// For sound: the pictures don't jump. It is another track, or comes once more.
    pub is_alone: bool }

/// Which sound is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Heard { /// Nobody has said so yet.
    #[default] Unknown, None, Stream(usize) }

pub struct Tray(Arc<Inner>);
impl Clone for Tray { fn clone(&self) -> Tray { Tray(self.0.clone()) } }
struct Inner { state: Mutex<State>, changed: Condvar, stop: Stop }
impl Wakes for Inner { fn wake(&self) { drop(held(&self.state)); self.changed.notify_all() } }

#[derive(Default)]
struct State {
    serial: Option<Serial>, at: Seconds,
    pictures: VecDeque<Packet>,
    sounds: Vec<Row>,
    heard: Heard,
    has_ended: bool,
    /// What the two decoders have to hear of before their next packet.
    picture_goal: bool, sound_goal: Option<Goal>,
    picture_end: bool, sound_end: bool,
    /// Of pictures, and of the sound that is heard, that nobody took yet.
    size: usize,
}
#[derive(Default)]
struct Row { stream: usize, packets: VecDeque<Packet>, next: usize }

fn length(packets: impl DoubleEndedIterator<Item = Seconds> + Clone) -> Seconds {
    let mut all = packets;
    match (all.next(), all.next_back()) { (Some(first), Some(last)) => last - first, _ => 0.0 }
}
impl Row { fn ahead(&self) -> Seconds { length(self.packets.range(self.next.min(self.packets.len())..).map(|packet| packet.at)) } }

impl State {
    fn row(&self) -> Option<&Row> { let Heard::Stream(stream) = self.heard else { return None }; self.sounds.iter().find(|row| row.stream == stream) }
    fn row_mut(&mut self) -> Option<&mut Row> { let Heard::Stream(stream) = self.heard else { return None }; self.sounds.iter_mut().find(|row| row.stream == stream) }
    fn pictures_ahead(&self) -> Seconds { length(self.pictures.iter().map(|packet| packet.decoded_at)) }
    fn is_full(&self) -> bool { self.size >= MOST || self.pictures_ahead() >= AHEAD && (!matches!(self.heard, Heard::Stream(_)) || self.row().is_some_and(|row| row.ahead() >= AHEAD)) }
    fn count(&mut self) {
        let sound: usize = self.row().map_or(0, |row| row.packets.range(row.next.min(row.packets.len())..).map(|packet| packet.data.bytes().len()).sum());
        self.size = sound + self.pictures.iter().map(|packet| packet.data.bytes().len()).sum::<usize>();
    }
    /// What nobody will ask for any more.
    fn trim(&mut self) {
        let heard = self.row().and_then(|row| row.packets.get(row.next.min(row.packets.len().saturating_sub(1)))).map(|packet| packet.at);
        let now = heard.or(self.pictures.front().map(|packet| packet.decoded_at)).unwrap_or(self.at);
        for row in &mut self.sounds {
            let is_heard = self.heard == Heard::Stream(row.stream);
            while row.packets.front().is_some_and(|packet| packet.at + packet.length < now - BEHIND) && (!is_heard || row.next > 0) {
                row.packets.pop_front();
                row.next = row.next.saturating_sub(1);
            }
        }
    }
}

impl Tray {
    /// - `sounds`: the streams that are kept.
    pub fn new(stop: &Stop, sounds: &[usize]) -> Tray {
        let sounds = sounds.iter().map(|stream| Row { stream: *stream, ..Row::default() }).collect();
        let inner = Arc::new(Inner { state: Mutex::new(State { sounds, ..State::default() }), changed: Condvar::new(), stop: stop.clone() });
        stop.wakes(&inner);
        Tray(inner)
    }
    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> { self.0.changed.wait(state).unwrap_or_else(PoisonError::into_inner) }
    fn is_now(&self, state: &State) -> bool { state.serial == Some(self.0.stop.serial()) }

    // The reader's side

    /// The film goes on from `at`. All that is in here is from before.
    pub fn begin(&self, serial: Serial, at: Seconds) {
        let mut state = held(&self.0.state);
        state.pictures.clear();
        for row in &mut state.sounds { (row.packets, row.next) = (VecDeque::new(), 0) }
        (state.serial, state.at, state.size) = (Some(serial), at, 0);
        (state.has_ended, state.picture_end, state.sound_end, state.picture_goal) = (false, false, false, true);
        state.sound_goal = match state.heard { Heard::Stream(stream) => Some(Goal { at, serial, stream, is_alone: false }), _ => None };
        self.0.changed.notify_all();
    }
    /// Waits until there is room. What belongs to another jump is dropped.
    /// - `is_sound`: otherwise it is a picture's.
    pub fn give(&self, packet: Packet, is_sound: bool) -> Result<(), Fault> {
        let mut state = held(&self.0.state);
        loop {
            self.0.stop.check()?;
            if state.serial != Some(packet.serial) || !self.is_now(&state) { return Ok(()) }
            if !state.is_full() { break }
            state = self.wait(state);
        }
        let (size, stream) = (packet.data.bytes().len(), packet.stream);
        if !is_sound { state.pictures.push_back(packet) } else if let Some(row) = state.sounds.iter_mut().find(|row| row.stream == stream) { row.packets.push_back(packet) } else { return Ok(()) }
        if !is_sound || state.heard == Heard::Stream(stream) { state.size += size } else { state.trim() }
        self.0.changed.notify_all();
        Ok(())
    }
    pub fn end(&self, serial: Serial) {
        let mut state = held(&self.0.state);
        if state.serial == Some(serial) { state.has_ended = true; self.0.changed.notify_all() }
    }
    /// Sleeps until somebody jumps, closes the film, or so much time has passed.
    pub fn rest(&self, serial: Serial, most: Option<Duration>) {
        let mut state = held(&self.0.state);
        let begins = std::time::Instant::now();
        while !self.0.stop.is_on() && self.0.stop.serial() == serial {
            match most {
                None => state = self.wait(state),
                Some(most) => {
                    let left = most.saturating_sub(begins.elapsed());
                    if left.is_zero() { return }
                    state = self.0.changed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
                }
            }
        }
    }

    /// For a reader that has to know which sound is heard before it reads any.
    pub fn wait_for_choice(&self, most: Duration) {
        let mut state = held(&self.0.state);
        let begins = std::time::Instant::now();
        while !self.0.stop.is_on() && state.heard == Heard::Unknown {
            let left = most.saturating_sub(begins.elapsed());
            if left.is_zero() { return }
            state = self.0.changed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    // How it stands

    pub fn is_full(&self) -> bool { held(&self.0.state).is_full() }
    /// The pictures have nothing to go on with, and the film isn't over.
    pub fn is_dry(&self) -> bool { let state = held(&self.0.state); !state.has_ended && state.pictures_ahead() < LEAST }
    pub fn has_ended(&self) -> bool { held(&self.0.state).has_ended }

    // What is heard

    /// Another sound, or the same once more, from a moment on that was read already. [`Tray::sound`] says so to whoever decodes.
    pub fn hear(&self, heard: Heard, at: Option<Seconds>) {
        let mut state = held(&self.0.state);
        let before = std::mem::replace(&mut state.heard, heard);
        state.count();
        if let (Some(serial), Heard::Stream(stream)) = (state.serial, heard) {
            let at = at.unwrap_or(state.at);
            // Nothing was heard yet: then it begins with the pictures.
            let is_alone = before != Heard::Unknown;
            if let Some(row) = state.row_mut() { row.next = row.packets.iter().position(|packet| packet.at + packet.length > at - EARLIER).unwrap_or(row.packets.len()) }
            (state.sound_goal, state.sound_end) = (Some(Goal { at, serial, stream, is_alone }), false);
            state.count();
        }
        self.0.changed.notify_all();
    }
    pub fn heard(&self) -> Heard { held(&self.0.state).heard }
    /// Another sound is wanted than the one that is being decoded.
    pub fn has_sound_goal(&self) -> bool { held(&self.0.state).sound_goal.is_some() }

    /// For a decoder that is far behind: lets go of all pictures before the last one that stands by itself and isn't long after `now`. Gives where that is.
    pub fn leap(&self, now: Seconds) -> Option<Seconds> {
        let mut state = held(&self.0.state);
        if !self.is_now(&state) || state.picture_goal { return None }
        let stream = state.pictures.front()?.stream;
        let place = state.pictures.iter().rposition(|packet| packet.is_key && packet.stream == stream && packet.at <= now + AHEAD)?;
        state.pictures.drain(..place);
        state.count();
        self.0.changed.notify_all();
        state.pictures.front().map(|packet| packet.at)
    }

    // The decoders' side. Both wait for as long as it takes

    pub fn picture(&self) -> Result<Out, Fault> {
        let mut state = held(&self.0.state);
        loop {
            self.0.stop.check()?;
            if self.is_now(&state) && let Some(serial) = state.serial {
                if std::mem::take(&mut state.picture_goal) { return Ok(Out::Goal(Goal { at: state.at, serial, stream: 0, is_alone: false })) }
                if let Some(packet) = state.pictures.pop_front() {
                    state.size = state.size.saturating_sub(packet.data.bytes().len());
                    self.0.changed.notify_all();
                    return Ok(Out::Packet(packet));
                }
                if state.has_ended && !state.picture_end { state.picture_end = true; return Ok(Out::End) }
            }
            state = self.wait(state);
        }
    }
    pub fn sound(&self) -> Result<Out, Fault> {
        let mut state = held(&self.0.state);
        loop {
            self.0.stop.check()?;
            if self.is_now(&state) {
                if let Some(goal) = state.sound_goal.take() { return Ok(Out::Goal(goal)) }
                if let Some(row) = state.row_mut() {
                    if let Some(packet) = row.packets.get(row.next).cloned() {
                        row.next += 1;
                        state.size = state.size.saturating_sub(packet.data.bytes().len());
                        state.trim();
                        self.0.changed.notify_all();
                        return Ok(Out::Packet(packet));
                    }
                    if state.has_ended && !state.sound_end { state.sound_end = true; return Ok(Out::End) }
                }
            }
            state = self.wait(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(stream: usize, at: Seconds, serial: Serial) -> Packet {
        Packet { stream, at, decoded_at: at, length: 0.04, is_key: true, serial, data: pplay_reel::ff::Packet::new() }
    }
    fn taken(out: Result<Out, Fault>) -> String {
        match out.unwrap() { Out::Goal(goal) => format!("goal {} {}", goal.at, goal.is_alone), Out::Packet(packet) => format!("{} at {:.2}", packet.stream, packet.at), Out::End => "end".into() }
    }

    #[test]
    fn it_waits_when_both_have_enough_and_not_before() {
        let stop = Stop::new();
        let tray = Tray::new(&stop, &[1]);
        tray.hear(Heard::Stream(1), None);
        tray.begin(0, 0.0);
        for number in 0..100 { tray.give(packet(0, number as f64 * 0.04, 0), false).unwrap() }
        assert!(!tray.is_full());
        for number in 0..16 { tray.give(packet(1, number as f64 * 0.04, 0), true).unwrap() }
        assert!(tray.is_full());
        let giver = std::thread::spawn({ let tray = tray.clone(); move || tray.give(packet(1, 0.64, 0), true) });
        std::thread::sleep(Duration::from_millis(20));
        assert!(!giver.is_finished());
        assert_eq!((taken(tray.sound()), taken(tray.sound())), ("goal 0 false".into(), "1 at 0.00".into()));
        for _ in 0..2 { taken(tray.sound()); }
        giver.join().unwrap().unwrap();
        assert_eq!((taken(tray.picture()), taken(tray.picture())), ("goal 0 false".into(), "0 at 0.00".into()));
    }

    #[test]
    fn another_sound_goes_on_from_where_the_first_was() {
        let stop = Stop::new();
        let tray = Tray::new(&stop, &[1, 2]);
        tray.begin(0, 10.0);
        tray.hear(Heard::Stream(1), None);
        for number in 0..15 { for stream in [1, 2] { tray.give(packet(stream, 10.0 + number as f64 * 0.04, 0), true).unwrap() } }
        for _ in 0..12 { taken(tray.sound()); }
        tray.hear(Heard::Stream(2), Some(10.3));
        assert!(tray.has_sound_goal());
        assert_eq!((taken(tray.sound()), taken(tray.sound())), ("goal 10.3 true".into(), "2 at 10.08".into()));
        // And the first one once more.
        tray.hear(Heard::Stream(1), Some(10.3));
        assert_eq!((taken(tray.sound()), taken(tray.sound())), ("goal 10.3 true".into(), "1 at 10.08".into()));
    }

    #[test]
    fn a_slow_decoder_leaps_to_where_the_film_is() {
        let stop = Stop::new();
        let tray = Tray::new(&stop, &[1]);
        tray.hear(Heard::Stream(1), None);
        tray.begin(0, 0.0);
        for number in 0..100 { tray.give(Packet { is_key: number % 24 == 0, ..packet(0, number as f64 * 0.04, 0) }, false).unwrap() }
        // Not before whoever decodes knows where it is.
        assert_eq!(tray.leap(2.0), None);
        taken(tray.picture());
        assert!((tray.leap(2.0).unwrap() - 1.92).abs() < 1e-9);
        assert_eq!(taken(tray.picture()), "0 at 1.92");
        assert!((tray.leap(20.0).unwrap() - 3.84).abs() < 1e-9 && (tray.leap(20.0).unwrap() - 3.84).abs() < 1e-9);
    }

    #[test]
    fn what_was_heard_long_ago_goes() {
        let stop = Stop::new();
        let tray = Tray::new(&stop, &[1, 2]);
        tray.hear(Heard::Stream(1), None);
        tray.begin(0, 0.0);
        taken(tray.sound());
        for number in 0..250 { for stream in [1, 2] { tray.give(packet(stream, number as f64 * 0.04, 0), true).unwrap() } taken(tray.sound()); }
        let state = held(&tray.0.state);
        for row in &state.sounds { assert!((60..70).contains(&row.packets.len()), "{}", row.packets.len()) }
    }

    #[test]
    fn a_jump_forgets_all_and_ends_every_wait() {
        let stop = Stop::new();
        let tray = Tray::new(&stop, &[1]);
        tray.hear(Heard::None, None);
        tray.begin(0, 0.0);
        for number in 0..16 { tray.give(packet(0, number as f64 * 0.04, 0), false).unwrap() }
        let giver = std::thread::spawn({ let tray = tray.clone(); move || tray.give(packet(0, 1.0, 0), false) });
        std::thread::sleep(Duration::from_millis(20));
        let serial = stop.jumps();
        giver.join().unwrap().unwrap();
        let taker = std::thread::spawn({ let tray = tray.clone(); move || taken(tray.picture()) });
        std::thread::sleep(Duration::from_millis(20));
        assert!(!taker.is_finished());
        tray.begin(serial, 50.0);
        assert_eq!(taker.join().unwrap(), "goal 50 false");
        tray.end(serial);
        assert_eq!(taken(tray.picture()), "end");
        let taker = std::thread::spawn({ let tray = tray.clone(); move || tray.picture().map(|_| ()) });
        std::thread::sleep(Duration::from_millis(20));
        stop.turn_on();
        assert_eq!(taker.join().unwrap(), Err(Fault::Stopped));
    }
}
