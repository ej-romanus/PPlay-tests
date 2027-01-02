//! Packets of a film's picture stream to pictures.
//!
//! The card decodes what it can. Where it can't, or stops in the middle, the processor goes on from the last picture that stands by itself, and nothing is missing.

use std::collections::VecDeque;
use std::sync::Arc;

use pplay_reel::dolby::Dolby;
use pplay_reel::ff::{self, Stream, ffi, number};
use pplay_reel::{Fault, Frame, Matrix, Packet, Primaries, Seconds, Serial, StaticLight, Transfer};

use crate::card::Card;
use crate::dolby;
use crate::kept::{Kept, Piece};
use crate::one::{One, Out, Trouble};
use crate::pixels::{self, PlusReader, Turner};
use crate::second::{Found, Second};

/// How the viewer wants it decoded.
#[derive(Clone)]
pub struct PictureWish {
    /// Without it the processor does everything.
    pub uses_card: bool,
    /// Every picture is copied once on the card, for drivers that say shaders may read what their decoders made, and then show nonsense.
    pub copies: bool,
    /// How many pictures whoever shows them has at a time. Those beyond that are copied, so that the decoder never runs out of its own.
    pub holds: u32,
    /// Dolby Vision's second layer, where it adds something.
    pub adds_layer: bool,
    /// Its stream, if it has one for itself ([`Stream::second_layer_of`]). Its packets go to [`Pictures::give`] too.
    pub layer: Option<Stream>,
    /// How many of the processor's threads may decode. `None`: as many as make sense.
    pub threads: Option<usize>,
}
impl Default for PictureWish { fn default() -> PictureWish { PictureWish { uses_card: true, copies: false, holds: 8, adds_layer: true, layer: None, threads: None } } }

/// Who decodes at the moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way { Card { copies: bool }, Processor { threads: usize } }

/// Pictures of the first layer that wait for their second one. It is never that far behind, unless it has none for them.
const WAITING: usize = 24;
/// A time of the file's is rounded to this, mostly.
const ROUNDED: Seconds = 0.0006;

/// One film's picture stream.
pub struct Pictures {
    stream: Stream,
    wish: PictureWish,
    card: Option<Card>,
    pub(crate) main: One,
    second: Option<Second>,
    /// The film may have a second layer, which nobody has given up on.
    may_add: bool,
    kept: Kept,
    /// Somebody gave a new card, and it begins with the next picture that stands by itself.
    is_changing: bool,
    has_ended: bool,
    /// Nothing was given since it was cleared, and what somebody aimed at in the meantime, without saying that there was a jump.
    is_fresh: bool, next_goal: Option<Seconds>,
    serial: Serial,
    /// The last picture that was made, and when what came out of here last was. A new decoder makes some of them once more.
    last: Option<Seconds>, out: Option<Seconds>,
    goal: Option<Seconds>,
    /// The newest one from before the goal, which may be the one that shows there.
    before: Option<Frame>,
    /// And those before that one, for going back picture by picture.
    skipped: VecDeque<Frame>, keeps: usize,
    /// Waiting for their second layer.
    held: VecDeque<Frame>,
    ready: VecDeque<Frame>,
    conf: Option<ffi::AVDOVIDecoderConfigurationRecord>,
    dolby: dolby::Reader, plus: PlusReader, turner: Turner,
    news: Option<String>,
}

/// The goal for [`Pictures::skip_until`] that gives the picture before this one.
pub fn before(at: Seconds) -> Seconds { at - 2.0 * ROUNDED }

/// As many as the machine has. More of them than pictures that wait for each other are no use, and small films are done before all are awake.
fn threads(stream: &Stream, wish: &PictureWish) -> usize {
    let there = std::thread::available_parallelism().map_or(4, usize::from);
    let setup = stream.setup.raw();
    wish.threads.unwrap_or(if (1..=720 * 576).contains(&(setup.width as i64 * setup.height as i64)) { there.min(4) } else { there }).clamp(1, 16)
}

impl Pictures {
    /// Never fails for a card: then it is the processor, and [`Pictures::news`] says why.
    pub fn open(stream: &Stream, card: Option<&Card>, wish: PictureWish) -> Result<Pictures, Fault> {
        let conf = dolby::setup(stream);
        let may_add = wish.adds_layer && stream.codec() == ffi::AVCodecID::AV_CODEC_ID_HEVC && (wish.layer.is_some() || conf.is_some_and(|conf| conf.dv_profile == 7 && conf.el_present_flag != 0));
        let card = card.filter(|_| wish.uses_card).cloned();
        let (main, news) = Pictures::decoder(stream, card.as_ref(), &wish)?;
        Ok(Pictures { stream: stream.clone(), card, main, second: None, may_add, kept: Kept::default(), is_changing: false, has_ended: false, is_fresh: true, next_goal: None, serial: 0, last: None, out: None, goal: None, before: None,
            skipped: VecDeque::new(), keeps: 0, held: VecDeque::new(), ready: VecDeque::new(), conf, dolby: dolby::Reader::default(), plus: PlusReader::default(), turner: Turner::default(), news, wish })
    }

    fn decoder(stream: &Stream, card: Option<&Card>, wish: &PictureWish) -> Result<(One, Option<String>), Fault> {
        let mut news = None;
        if let Some(card) = card {
            let why = if card.is_lost() { "it is gone".to_string() } else {
                match card.takes(stream) {
                    Ok(()) => match One::open(stream, Some(card), wish.holds, wish.copies, 1) { Ok(one) => return Ok((one, None)), Err(fault) => fault.to_string() },
                    Err(why) => why.into(),
                }
            };
            log::info!("the processor decodes this {} instead of the card: {why}", stream.codec_name());
            news = Some(why);
        }
        Ok((One::open(stream, None, 0, false, threads(stream, wish))?, news))
    }

    /// Packets of the film's picture stream, and of its second layer if that has one of its own, in the file's order. `None` at the end. Nothing waits in here:
    /// take what came of it until there is nothing more, and then give the next one.
    pub fn give(&mut self, packet: Option<Packet>) -> Result<(), Fault> {
        let Some(packet) = packet else {
            self.main.give(None);
            if let Some(second) = &mut self.second { second.end() }
            self.has_ended = true;
            return Ok(());
        };
        // Somebody jumped and didn't say so.
        if !self.is_fresh && (packet.serial != self.serial || self.has_ended) { let goal = self.next_goal; self.clear(); self.aim(goal) }
        (self.serial, self.is_fresh, self.next_goal) = (packet.serial, false, None);
        let is_layer = packet.stream != self.stream.index && self.wish.layer.as_ref().is_some_and(|layer| layer.index == packet.stream);
        let piece = Piece { at: packet.at, length: packet.length, is_key: packet.is_key, is_layer, data: packet.data };
        if self.is_changing && piece.is_key && !is_layer { self.change()? }
        if self.main.is_on_card() || self.may_add { self.kept.add(&piece) }
        if let Some(second) = &mut self.second { second.give(&piece) }
        if !is_layer { self.main.give(Some(piece)) }
        Ok(())
    }

    /// The next picture, in the order they are shown. `None`: it needs more, or the film is over.
    pub fn take(&mut self) -> Result<Option<Frame>, Fault> {
        loop {
            if let Some(frame) = self.ready.pop_front() { return Ok(Some(frame)) }
            match self.main.take() {
                Ok(Out::Picture(raw)) => self.came(raw)?,
                Ok(Out::Nothing) => { self.pair(false); if self.ready.is_empty() { return Ok(None) } }
                Ok(Out::End) => {
                    self.pair(true);
                    // The goal was after the last picture, which is what shows there.
                    if let Some(last) = self.before.take() { self.ready.push_back(last) }
                    if self.ready.is_empty() { return Ok(None) }
                }
                Err(Trouble::Card(why)) => self.leave_card(&why)?,
                Err(Trouble::Broken(why)) => return Err(Fault::Unreadable(format!("{}: {why}", self.stream.codec_name()))),
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn expects_layer(&mut self) { self.may_add = true }

    /// For a jump: forgets all that it was given. Also the goal of the jump before.
    pub fn clear(&mut self) {
        self.main.clear();
        if let Some(second) = &mut self.second { second.clear() }
        self.kept.clear();
        self.held.clear();
        self.ready.clear();
        self.skipped.clear();
        self.before = None;
        (self.last, self.out, self.has_ended, self.is_fresh, self.next_goal) = (None, None, false, true, None);
        self.aim(None);
    }

    /// Pictures before the one that shows at this moment are decoded as fast as possible and not handed out. Called after [`Pictures::clear`], before the first
    /// packet. With [`before`] it is the picture before one that shows now.
    pub fn skip_until(&mut self, at: Option<Seconds>) { if self.is_fresh { self.aim(at) } else { self.next_goal = at } }
    fn aim(&mut self, goal: Option<Seconds>) {
        self.goal = goal;
        self.main.goal = goal;
        if let Some(second) = &mut self.second { second.one.goal = goal }
    }
    /// Leaves out what no other picture needs, for a film that is more than this computer can do. Any time.
    pub fn hurry(&mut self, hurries: bool) { self.main.hurries = hurries; if let Some(second) = &mut self.second { second.one.hurries = hurries } }
    /// So many pictures from before the goal stay for [`Pictures::skipped`]. Usually none, as each has up to 25 MB.
    pub fn keep_skipped(&mut self, most: usize) { self.keeps = most; while self.skipped.len() > most { self.skipped.pop_front(); } }
    /// The picture before the first that was handed out after a jump, then the one before that, and so on. For whoever goes back picture by picture.
    pub fn skipped(&mut self) -> Option<Frame> { self.skipped.pop_back() }

    pub fn is_on_card(&self) -> bool { self.main.is_on_card() }
    pub fn way(&self) -> Way { if self.main.is_on_card() { Way::Card { copies: self.main.copies() } } else { Way::Processor { threads: self.main.threads } } }
    /// The name of FFmpeg's decoder can't be seen from outside, but whether both layers are put together can.
    pub fn adds_layer(&self) -> bool { self.second.is_some() }
    /// Once after each change of who decodes, and why.
    pub fn news(&mut self) -> Option<String> { self.news.take() }

    /// Another card, such as after the old one was lost or the window went to another screen, or `None` for the processor. Pictures go on without a gap.
    pub fn set_card(&mut self, card: Option<&Card>) -> Result<(), Fault> {
        self.card = card.filter(|_| self.wish.uses_card).cloned();
        if let Some(card) = &self.card && !card.is_lost() && card.takes(&self.stream).is_err() && !self.main.is_on_card() { return Ok(()) }
        if self.card.is_none() && !self.main.is_on_card() { return Ok(()) }
        // What is on the old one can't be shown any more.
        if self.main.is_on_card() { self.again() } else { self.is_changing = true; Ok(()) }
    }
    /// The old decoder gives what it still has, and the new one begins.
    fn change(&mut self) -> Result<(), Fault> {
        self.is_changing = false;
        self.main.give(None);
        if let Some(second) = &mut self.second { second.end() }
        loop {
            match self.main.take() {
                Ok(Out::Picture(raw)) => self.came(raw)?,
                _ => break,
            }
        }
        self.pair(true);
        self.kept.clear();
        // It begins again with the first picture that needs it, on the same card as the rest.
        self.second = None;
        self.main = Pictures::decoder(&self.stream, self.card.as_ref(), &self.wish).map(|(main, news)| { self.news = news; main })?;
        self.main.goal = self.goal;
        Ok(())
    }

    fn leave_card(&mut self, why: &str) -> Result<(), Fault> {
        log::warn!("the card stopped decoding this {}, and the processor goes on: {why}", self.stream.codec_name());
        self.card = None;
        self.again()?;
        self.news = Some(why.into());
        Ok(())
    }
    /// A new decoder, from the last picture that stands by itself on. What already came out isn't handed out twice.
    fn again(&mut self) -> Result<(), Fault> {
        let (mut main, news) = Pictures::decoder(&self.stream, self.card.as_ref(), &self.wish)?;
        self.news = news;
        main.goal = self.goal;
        main.waits_for_key = true;
        if let Some(pieces) = self.kept.again() { for piece in pieces { if !piece.is_layer { main.give(Some(piece)) } } }
        if self.has_ended { main.give(None) }
        self.main = main;
        self.last = None;
        // Its second layers are on the same card.
        if let Some(second) = &self.second && second.one.is_on_card() { self.start_second() }
        Ok(())
    }

    // Both layers

    fn start_second(&mut self) {
        let threads = threads(&self.stream, &self.wish).min(4);
        match Second::open(&self.stream, self.wish.layer.as_ref(), self.card.as_ref(), self.wish.holds, self.wish.copies, threads) {
            Ok(mut second) => {
                second.one.goal = self.goal;
                if let Some(pieces) = self.kept.again() { for piece in pieces { second.give(&piece) } }
                if self.has_ended { second.end() }
                self.second = Some(second);
            }
            Err(fault) => self.give_up_layer(&fault.to_string()),
        }
    }
    fn give_up_layer(&mut self, why: &str) {
        log::warn!("the film goes on without its second layer: {why}");
        self.news = Some(format!("without the second layer: {why}"));
        (self.second, self.may_add) = (None, false);
    }

    /// Lets pictures go that have their second layer, or won't get one.
    fn pair(&mut self, is_over: bool) {
        let usual = self.usual();
        if let Some(second) = &mut self.second {
            let (serial, turner) = (self.serial, &mut self.turner);
            let worked = second.work(usual, |one, stream, raw| shape(one, stream, turner, raw, StaticLight::default()).ok().map(|frame| Frame { serial, ..frame }));
            match worked {
                Ok(()) => {}
                Err(Trouble::Card(why)) => {
                    log::warn!("the processor goes on with the second layer: {why}");
                    let card = self.card.take();
                    self.start_second();
                    self.card = card;
                    return self.pair(is_over);
                }
                Err(Trouble::Broken(why)) => self.give_up_layer(&why),
            }
        }
        let slack = 0.4 * usual;
        while let Some(frame) = self.held.front_mut() {
            if let Some(second) = &mut self.second && adds(frame) {
                match second.find(frame.at, slack) {
                    Found::Layer(layer) => frame.layer = Some(layer),
                    Found::NotYet if !is_over && self.held.len() < WAITING => return,
                    _ => {}
                }
            }
            if let Some(frame) = self.held.pop_front() { self.sieve(frame) }
        }
    }

    // One picture

    /// How long one lasts where nobody says it.
    fn usual(&self) -> Seconds { if (1.0..=1000.0).contains(&self.stream.fps) { 1.0 / self.stream.fps } else { 1.0 / 24.0 } }

    fn came(&mut self, raw: ff::Frame) -> Result<(), Fault> {
        let one = raw.raw();
        let usual = self.usual();
        let length = match one.duration as f64 * number(self.stream.time_base) { said if said > 0.0 && said < 10.0 => said, _ => usual * (1.0 + f64::from(one.repeat_pict.max(0)) / 2.0) };
        let said = raw.time().and_then(|time| self.stream.seconds(time));
        // Broken files say nothing, or go back a little. Then it comes after the one before.
        let at = match (said, self.last) { (Some(said), Some(last)) if said > last => said, (Some(said), None) => said, (_, Some(last)) => last + usual, (None, None) => 0.0 };
        self.last = Some(at);
        // The decoder before this one had it already.
        if self.out.is_some_and(|out| at <= out + ROUNDED) { return Ok(()) }
        // Nobody will ever see it, so nothing more is done with it.
        if self.keeps == 0 && self.goal.is_some_and(|goal| at + length < goal - FAR) { self.kept.is_out(at); return Ok(()) }
        let dolby = self.dolby.read(&raw, self.conf.as_ref());
        let plus = self.plus.read(&raw);
        let light = pixels::light(&raw, &self.stream.setup);
        let frame = match shape(&self.main, &self.stream, &mut self.turner, raw, light) {
            Ok(frame) => frame,
            Err(Fault::Lost) => return self.leave_card("it is gone"),
            // One picture less.
            Err(fault) => { log::warn!("a picture was lost: {fault}"); return Ok(()) }
        };
        let mut frame = Frame { at, length, serial: self.serial, plus, ..frame };
        if let Some(dolby) = dolby { clothe(&mut frame, dolby) }
        self.out = Some(at);
        self.kept.is_out(self.held.front().map_or(at, |first| first.at));
        if self.may_add && self.second.is_none() && adds(&frame) { self.start_second() }
        self.held.push_back(frame);
        self.pair(false);
        Ok(())
    }

    /// Keeps back what is before the goal of a jump.
    fn sieve(&mut self, frame: Frame) {
        let Some(goal) = self.goal else { return self.ready.push_back(frame) };
        if frame.at < goal - ROUNDED {
            if let Some(older) = self.before.replace(frame) { self.skip(older) }
            return;
        }
        // The one before shows until this one begins, however long it says it is.
        if let Some(older) = self.before.take() { if frame.at > goal + ROUNDED { self.ready.push_back(older) } else { self.skip(older) } }
        self.ready.push_back(frame);
        self.aim(None);
    }
    fn skip(&mut self, frame: Frame) {
        if self.keeps == 0 { return }
        if self.skipped.len() >= self.keeps { self.skipped.pop_front(); }
        self.skipped.push_back(frame);
    }
}
/// Pictures that end this long before the goal can't be the one that shows there, whatever their times are.
const FAR: Seconds = 1.0;

fn adds(frame: &Frame) -> bool { frame.dolby.as_ref().is_some_and(|dolby| dolby.mapping.layer.is_some()) }

/// A picture of the decoder's as whoever shows it wants it, still without its time.
fn shape(one: &One, stream: &Stream, turner: &mut Turner, raw: ff::Frame, light: StaticLight) -> Result<Frame, Fault> {
    let setup = stream.setup.raw();
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cut = pixels::cut(raw.raw());
    let (colour, fields, dot) = (pixels::colour(raw.raw(), setup, pixels::is_rgb(raw.raw().format)), pixels::fields(raw.raw()), pixels::dot(raw.raw(), stream.dot));
    let (turns, is_mirrored) = pixels::turns_of(&raw, &stream.setup);
    let is_key = raw.raw().flags & ffi::AV_FRAME_FLAG_KEY as i32 != 0;
    #[cfg(windows)]
    let pixels = if raw.raw().format == ffi::AVPixelFormat::AV_PIX_FMT_D3D11 as i32 {
        crate::card::on_card(one.hooks().ok_or_else(|| Fault::Other("a picture of a card that isn't there".into()))?, raw, &mut cut)?
    } else { in_memory(turner, raw)? };
    #[cfg(not(windows))]
    let pixels = { let _ = one; in_memory(turner, raw)? };
    Ok(Frame { at: 0.0, length: 0.0, serial: 0, pixels, size: cut.size, from: cut.from, dot, turns, is_mirrored, colour, light, plus: None, dolby: None, layer: None, fields, is_key })
}
fn in_memory(turner: &mut Turner, raw: ff::Frame) -> Result<pplay_reel::Pixels, Fault> {
    let no = |_| Fault::Other("a format that nothing can read".into());
    pixels::in_memory(raw).or_else(|raw| pixels::in_memory(turner.turn(&raw)?).map_err(no))
}

/// What Dolby Vision says about the colours counts more than what the file says.
fn clothe(frame: &mut Frame, dolby: Arc<Dolby>) {
    if dolby.compatibility == 0 && matches!(dolby.profile, 5 | 10) {
        // Only its own values can read such a film, and files often say nothing, or something wrong.
        (frame.colour.matrix, frame.colour.primaries, frame.colour.transfer, frame.colour.is_full) = (Matrix::Dolby, Primaries::Bt2020, Transfer::Pq, dolby.colour.is_full);
    }
    frame.dolby = Some(dolby);
}
