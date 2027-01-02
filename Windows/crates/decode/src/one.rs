//! One decoder of FFmpeg's for pictures, on the card or on the processor, with what goes wrong in it.

use std::collections::VecDeque;
use std::ffi::c_int;

use pplay_reel::ff::{self, CodecContext, Given, Stream, ffi};
use pplay_reel::{Fault, Seconds};
use ffi::{AVCodecID as Id, AVDiscard as Discard};

use crate::card::{Card, Hooks};
use crate::kept::Piece;

/// What comes out of it.
pub enum Out { Picture(ff::Frame), /// It has to be given more first.
    Nothing, /// The film is over for it.
    End }

/// Why it can't go on.
#[derive(Debug)]
pub enum Trouble { /// The card won't, and the processor may.
    Card(String), /// So many packets in a row were broken that there is nothing to wait for.
    Broken(String) }

/// Packets in a row that the card may get wrong. What is broken in the film itself gets a little longer, as the processor would do no better.
const CARD_WRONG: u32 = 3;
const CARD_BROKEN: u32 = 24;
/// The same for the processor. That is ten seconds of most films.
const BROKEN: u32 = 240;
/// Until this long before the goal of a jump, pictures that no other one needs are left out.
const NEAR: Seconds = 0.5;

pub struct One {
    /// Before `hooks`, which it calls.
    context: CodecContext,
    hooks: Option<Box<Hooks>>,
    card: Option<Card>,
    pub threads: usize,
    todo: VecDeque<Option<Piece>>,
    raw: ff::Frame,
    wrong: u32,
    has_ended: bool,
    /// Nothing makes sense before the next picture that stands by itself.
    pub waits_for_key: bool,
    /// Where the film goes on. Before it only what others need is decoded.
    pub goal: Option<Seconds>,
    /// It is too slow for the film, so what no other picture needs is left out.
    pub hurries: bool,
    layers: Layers,
    /// For tests: a card that fails after so many pictures.
    #[cfg(test)]
    pub pretends: Option<u32>,
}

impl One {
    /// - `threads`: how many at most.
    pub fn open(stream: &Stream, card: Option<&Card>, holds: u32, copies: bool, threads: usize) -> Result<One, Fault> {
        ff::is_ready()?;
        // FFmpeg has one for AV1 that only cards can use, and dav1d for the processor.
        let mut context = match (stream.codec(), card.is_some()) {
            (Id::AV_CODEC_ID_AV1, true) => CodecContext::named(stream, "av1"),
            (Id::AV_CODEC_ID_AV1, false) => CodecContext::named(stream, "libdav1d").or_else(|_| CodecContext::new(stream)),
            _ => CodecContext::new(stream),
        }.map_err(|error| ff::fault(error, stream.codec_name()))?;
        let hooks = card.map(|card| Hooks::new(card, holds, copies, &mut context));
        if hooks.is_none() {
            let raw = context.raw_mut();
            raw.thread_count = threads as c_int;
            raw.thread_type = (ffi::FF_THREAD_FRAME | ffi::FF_THREAD_SLICE) as c_int;
        }
        context.open(None).map_err(|error| ff::fault(error, stream.codec_name()))?;
        Ok(One { context, hooks, card: card.cloned(), threads, todo: VecDeque::new(), raw: ff::Frame::new(), wrong: 0, has_ended: false, waits_for_key: false, goal: None, hurries: false, layers: Layers::of(stream),
            #[cfg(test)] pretends: None })
    }

    pub fn is_on_card(&self) -> bool { #[cfg(test)] if self.pretends.is_some() { return true } self.hooks.is_some() }
    pub fn copies(&self) -> bool { self.hooks.as_ref().is_some_and(|hooks| hooks.copies()) }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn hooks(&self) -> Option<&Hooks> { self.hooks.as_deref() }

    /// `None`: nothing more comes, and it gives what it still has.
    pub fn give(&mut self, piece: Option<Piece>) { self.todo.push_back(piece) }

    pub fn clear(&mut self) {
        self.todo.clear();
        self.context.clear();
        (self.wrong, self.has_ended, self.waits_for_key) = (0, false, false);
    }

    pub fn take(&mut self) -> Result<Out, Trouble> {
        loop {
            match self.context.take(&mut self.raw) {
                Ok(Given::Done) => {
                    if self.card.as_ref().is_some_and(Card::is_lost) { return Err(Trouble::Card("it is gone".into())) }
                    #[cfg(test)]
                    if let Some(left) = &mut self.pretends { if *left == 0 { return Err(Trouble::Card("a test wants it so".into())) } *left -= 1 }
                    self.wrong = 0;
                    return Ok(Out::Picture(self.raw.take()));
                }
                Ok(Given::End) => self.has_ended = true,
                Ok(Given::Again) => {}
                Err(error) => self.went_wrong(error)?,
            }
            let Some(next) = self.todo.pop_front() else { return Ok(if self.has_ended { Out::End } else { Out::Nothing }) };
            if self.has_ended { self.context.clear(); self.has_ended = false }
            if let Some(piece) = &next {
                if self.waits_for_key && !piece.is_key { continue }
                self.waits_for_key = false;
                let is_far = self.goal.is_some_and(|goal| piece.at + piece.length.max(0.0) < goal - NEAR);
                self.context.raw_mut().skip_frame = if (is_far || self.hurries) && self.layers.nobody_needs(piece.data.bytes()) { Discard::AVDISCARD_NONREF } else { Discard::AVDISCARD_DEFAULT };
            }
            // It was emptied just before, so there always is room.
            if let Err(error) = self.context.give(next.as_ref().map(|piece| &piece.data)) { self.went_wrong(error)? }
        }
    }

    /// A broken piece of a film is nothing to stop for.
    fn went_wrong(&mut self, error: c_int) -> Result<(), Trouble> {
        self.wrong += 1;
        let Some(hooks) = &self.hooks else { return if self.wrong >= BROKEN { self.wrong = 0; Err(Trouble::Broken(ff::words(error))) } else { Ok(()) } };
        if let Some(why) = hooks.refused() { return Err(Trouble::Card(why)) }
        if self.card.as_ref().is_some_and(Card::is_lost) { return Err(Trouble::Card("it is gone".into())) }
        if self.wrong >= if error == ff::BROKEN_DATA { CARD_BROKEN } else { CARD_WRONG } { Err(Trouble::Card(ff::words(error))) } else { Ok(()) }
    }
}

/// HEVC can have pictures that none of their own layer need but those of a higher one. FFmpeg would leave them out too.
enum Layers { /// Another codec, or a film with one layer.
    Simple, /// So many, and how long the numbers before its units are.
    Several(u8, usize), /// Nobody says it, as in a broadcast. Whether a higher one was seen.
    Unknown { is_high: bool } }

impl Layers {
    fn of(stream: &Stream) -> Layers {
        if stream.codec() != Id::AV_CODEC_ID_HEVC { return Layers::Simple }
        let setup = stream.extra();
        if setup.len() < 23 || setup[0] != 1 { return Layers::Unknown { is_high: false } }
        // 0 means that the film may have any number.
        match setup[21] >> 3 & 7 { 1 => Layers::Simple, count => Layers::Several(if count == 0 { 7 } else { count }, (setup[21] & 3) as usize + 1) }
    }
    /// Whether FFmpeg may leave this one out if it says itself that it isn't needed.
    fn nobody_needs(&mut self, packet: &[u8]) -> bool {
        match self {
            Layers::Simple => true,
            Layers::Several(count, size) => layer_in(packet, *size).is_some_and(|layer| layer + 1 == *count),
            Layers::Unknown { is_high } => { if !*is_high { *is_high = layer_after_start(packet).is_none_or(|layer| layer > 0) } !*is_high }
        }
    }
}
/// The layer of the first picture unit in a packet whose units have their sizes before them.
fn layer_in(packet: &[u8], size: usize) -> Option<u8> {
    let mut rest = packet;
    loop {
        let count = rest.get(..size)?.iter().fold(0usize, |sum, byte| sum << 8 | usize::from(*byte));
        let unit = rest.get(size..)?;
        if let [first, second, ..] = unit && first >> 1 < 32 { return (second & 7).checked_sub(1) }
        rest = unit.get(count..)?;
    }
}
/// The same where units begin with 0, 0, 1.
fn layer_after_start(packet: &[u8]) -> Option<u8> {
    packet.windows(5).find(|five| five[..3] == [0, 0, 1] && five[3] >> 1 < 32).and_then(|five| (five[4] & 7).checked_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_are_read() {
        // Something else, and then a picture in the second layer.
        let sized = [0, 0, 0, 3, 35 << 1, 1, 80, 0, 0, 0, 4, 0, 2, 1, 1];
        assert_eq!(layer_in(&sized, 4), Some(1));
        assert_eq!(layer_in(&sized[..7], 4), None);
        assert_eq!(layer_in(&[], 4), None);
        assert_eq!(layer_after_start(&[0, 0, 0, 1, 35 << 1, 1, 80, 0, 0, 1, 2, 1, 9]), Some(0));
        assert!(Layers::Several(2, 4).nobody_needs(&sized));
        assert!(!Layers::Several(3, 4).nobody_needs(&sized));
        let mut unknown = Layers::Unknown { is_high: false };
        assert!(unknown.nobody_needs(&[0, 0, 1, 2, 1]));
        assert!(!unknown.nobody_needs(&[0, 0, 1, 2, 2]));
        assert!(!unknown.nobody_needs(&[0, 0, 1, 2, 1]));
    }
}
