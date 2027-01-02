//! The second picture layer of Dolby Vision's profile 7, which 4K Blu-rays have: taken out of the film's packets, or from a stream of its own, and decoded beside
//! the first one. Port of `Engine/Apple/Shaders/PPSecondDecoder.mm`; what its `DolbyStore.h` keeps is the packets in `kept.rs`.

use std::collections::VecDeque;
use std::ptr::{NonNull, null_mut};
use std::sync::Arc;

use pplay_reel::ff::{self, Stream, ffi};
use pplay_reel::{Fault, Frame, Seconds};

use crate::card::Card;
use crate::kept::Piece;
use crate::one::{One, Out, Trouble};

/// Pictures in a row that can be broken before it is given up.
const BROKEN: u32 = 48;

/// Takes the second layer out of packets that have both.
struct Splitter(NonNull<ffi::AVBSFContext>);
// SAFETY: one owner at a time uses it, which `&mut` takes care of.
unsafe impl Send for Splitter {}
impl Drop for Splitter { fn drop(&mut self) { let mut raw = self.0.as_ptr(); unsafe { ffi::av_bsf_free(&mut raw) } } }

impl Splitter {
    /// It, and the setup of what comes out.
    fn new(stream: &Stream) -> Result<(Splitter, Stream), Fault> {
        let wrong = |error| ff::fault(error, "the second layer");
        // SAFETY: the filter is kept by this value from the moment it is made. Its setups are its own.
        unsafe {
            let filter = ffi::av_bsf_get_by_name(c"dovi_split".as_ptr());
            if filter.is_null() { return Err(Fault::Unknown("the second layer: FFmpeg has nothing to take it out with".into())) }
            let mut raw = null_mut();
            ff::check(ffi::av_bsf_alloc(filter, &mut raw)).map_err(wrong)?;
            let splitter = Splitter(NonNull::new(raw).ok_or_else(|| wrong(ff::NO_MEMORY))?);
            ff::check(ffi::av_opt_set((*raw).priv_data, c"mode".as_ptr(), c"el".as_ptr(), 0)).map_err(wrong)?;
            ff::check(ffi::avcodec_parameters_copy((*raw).par_in, stream.setup.as_ptr())).map_err(wrong)?;
            (*raw).time_base_in = stream.time_base;
            ff::check(ffi::av_bsf_init(raw)).map_err(wrong)?;
            let setup = ff::Parameters::copied((*raw).par_out);
            Ok((splitter, Stream { setup, ..stream.clone() }))
        }
    }
    /// `None` where a packet has nothing of it, or is broken.
    fn split(&mut self, packet: &ff::Packet) -> Option<ff::Packet> {
        let (mut given, mut made) = (packet.clone(), ff::Packet::new());
        // SAFETY: both packets are whole. The filter takes what is in the first one.
        unsafe {
            if ffi::av_bsf_send_packet(self.0.as_ptr(), given.as_mut_ptr()) < 0 { return None }
            // It gives one packet for one, or none.
            (ffi::av_bsf_receive_packet(self.0.as_ptr(), made.as_mut_ptr()) == 0).then_some(made)
        }
    }
}

pub struct Second {
    pub one: One,
    splitter: Option<Splitter>,
    pub stream: Stream,
    /// By time, as they came.
    there: VecDeque<(Seconds, Arc<Frame>)>,
    /// How far it is, and whether nothing more comes.
    newest: Option<Seconds>, has_ended: bool,
    broken: u32,
}

/// What it has for a picture of the first layer.
pub enum Found { Layer(Arc<Frame>), /// It isn't that far yet.
    NotYet, None }

impl Second {
    /// - `own`: the stream that it has for itself, if the film's packets don't have both.
    pub fn open(stream: &Stream, own: Option<&Stream>, card: Option<&Card>, holds: u32, copies: bool, threads: usize) -> Result<Second, Fault> {
        let (splitter, stream) = match own { Some(own) => (None, own.clone()), None => { let (splitter, stream) = Splitter::new(stream)?; (Some(splitter), stream) } };
        let card = card.filter(|card| card.takes(&stream).is_ok());
        let one = One::open(&stream, card, holds, copies, threads)?;
        Ok(Second { one, splitter, stream, there: VecDeque::new(), newest: None, has_ended: false, broken: 0 })
    }

    /// Any packet of the film. Those that have nothing for it are passed over.
    pub fn give(&mut self, piece: &Piece) {
        match &mut self.splitter {
            Some(_) if piece.is_layer => {}
            Some(splitter) => if let Some(data) = splitter.split(&piece.data) { self.one.give(Some(Piece { data, is_layer: true, ..*piece })) },
            None => if piece.is_layer { self.one.give(Some(piece.another())) },
        }
        self.has_ended = false;
    }
    pub fn end(&mut self) { self.one.give(None) }

    /// Decodes what it was given. `Err`: it has to be made again on the processor, or given up.
    /// - `usual`: how long a picture lasts.
    /// - `frame`: makes a picture of what the decoder gives.
    pub fn work(&mut self, usual: Seconds, mut frame: impl FnMut(&One, &Stream, ff::Frame) -> Option<Frame>) -> Result<(), Trouble> {
        loop {
            match self.one.take()? {
                Out::Picture(raw) => {
                    // As for the first layer, a picture without a time comes after the one before.
                    let at = raw.time().and_then(|time| self.stream.seconds(time)).unwrap_or(self.newest.map_or(0.0, |newest| newest + usual));
                    let Some(frame) = frame(&self.one, &self.stream, raw) else {
                        self.broken += 1;
                        if self.broken >= BROKEN { return Err(Trouble::Broken("no picture of the second layer makes sense".into())) }
                        continue;
                    };
                    self.broken = 0;
                    self.newest = Some(self.newest.map_or(at, |newest| newest.max(at)));
                    self.there.push_back((at, Arc::new(Frame { at, ..frame })));
                }
                Out::Nothing => return Ok(()),
                Out::End => { self.has_ended = true; return Ok(()) }
            }
        }
    }

    /// The one that belongs to a picture of this moment. Files round the times of both, so the nearest within `slack` is meant.
    pub fn find(&mut self, at: Seconds, slack: Seconds) -> Found {
        while self.there.front().is_some_and(|(theirs, _)| *theirs < at - slack) { self.there.pop_front(); }
        let best = self.there.iter().enumerate().take_while(|(_, (theirs, _))| *theirs <= at + slack).min_by(|(_, (a, _)), (_, (b, _))| (a - at).abs().total_cmp(&(b - at).abs())).map(|(place, _)| place);
        if let Some(place) = best { return self.there.remove(place).map_or(Found::None, |(_, frame)| Found::Layer(frame)) }
        if self.has_ended || self.newest.is_some_and(|newest| newest > at + slack) { Found::None } else { Found::NotYet }
    }

    pub fn clear(&mut self) {
        self.one.clear();
        self.there.clear();
        (self.newest, self.has_ended, self.broken) = (None, false, 0);
    }
}
