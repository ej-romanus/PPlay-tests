//! Sound that has a place overhead, which FFmpeg leaves out: Dolby Atmos in TrueHD, by `Libraries/Atmos`, and in Dolby Digital Plus, by OpenJOC. Both come out as 7.1
//! speakers and four overhead. What `Engine/Apple/SoundHeight.h` says holds here too: if anything goes wrong there is the 7.1 as before. DTS:X needs nothing of this,
//! as FFmpeg decodes its height itself.

use openjoc_api::{DialnormMode, OpenJocConfig, OpenJocPacket, OpenJocSession};
use pplay_reel::Place;

use crate::atmos;

/// The order of everything that comes out of here, which is that of Windows' own places for such sound.
pub const PLACES: [Place; 12] = [Place::Left, Place::Right, Place::Centre, Place::Low, Place::SideLeft, Place::SideRight, Place::BackLeft, Place::BackRight, Place::TopFrontLeft, Place::TopFrontRight,
    Place::TopBackLeft, Place::TopBackRight];
/// Both only know this rate.
pub const RATE: u32 = 48000;

/// What came of a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fed {
    /// What was added begins so many samples after the packet does, or before it.
    Sound { from: i64 },
    /// It waits for something, or the packet is broken.
    Nothing,
    /// There is nothing in here but ordinary sound.
    Flat,
}

pub enum Height { Atmos(Atmos), Joc(Box<Joc>) }
impl Height {
    /// - `into`: where the samples go, all places of a moment together.
    pub fn feed(&mut self, packet: &[u8], into: &mut Vec<f32>) -> Fed { match self { Height::Atmos(one) => one.feed(packet, into), Height::Joc(one) => one.feed(packet, into) } }
    /// What it still has once the film is over.
    pub fn finish(&mut self, into: &mut Vec<f32>) { if let Height::Joc(one) = self { one.finish(into) } }
    /// Packets until it is known what is in there, at most. Many more than it ever takes.
    pub fn start(&self) -> u32 { match self { Height::Atmos(_) => 600, Height::Joc(_) => 4 } }
    /// Packets in a row without any sound before it is given up: a third of a second and half a one.
    pub fn patience(&self) -> u32 { match self { Height::Atmos(_) => 400, Height::Joc(_) => 16 } }
}

/// `Libraries/Atmos`, through the calls that it has for the Swift app.
pub struct Atmos(*mut atmos::Atmos);
// SAFETY: its README: a decoder may move between threads, but only one may use it at a time, which `&mut` takes care of.
unsafe impl Send for Atmos {}
impl Drop for Atmos { fn drop(&mut self) { unsafe { atmos::smpv_atmos_close(self.0) } } }
impl Atmos {
    pub fn new() -> Option<Atmos> { let raw = atmos::smpv_atmos_open(); (!raw.is_null()).then_some(Atmos(raw)) }
    pub fn feed(&mut self, packet: &[u8], into: &mut Vec<f32>) -> Fed {
        let (Ok(size), mut samples) = (i32::try_from(packet.len()), std::ptr::null()) else { return Fed::Nothing };
        // SAFETY: the decoder lives, and the packet has so many bytes. What it gives is good until the next call.
        let got = unsafe { atmos::smpv_atmos_feed(self.0, packet.as_ptr(), size, &mut samples) };
        if got == -2 { return Fed::Flat }
        if got <= 0 || samples.is_null() { return Fed::Nothing }
        into.extend(unsafe { std::slice::from_raw_parts(samples, got as usize * PLACES.len()) }.iter().map(|v| *v as f32 / 2147483648.0));
        Fed::Sound { from: -i64::from(unsafe { atmos::smpv_atmos_late(self.0) }) }
    }
}

/// Dolby Digital Plus with Atmos. One packet has to be all that belongs to 1536 samples, as files have it.
pub struct Joc { session: OpenJocSession, /// Samples that went in since it began.
    given: i64, /// Where each of its channels goes.
    order: Vec<usize> }
impl Joc {
    pub fn new() -> Option<Box<Joc>> {
        // As loud as FFmpeg makes the same sound: how loud voices are is left to the viewer, and the film's own curve for quiet rooms is on.
        let config = OpenJocConfig { speaker_layout: "7.1.4".into(), dialnorm: DialnormMode::Analog, ..OpenJocConfig::default() };
        let session = guarded(|| OpenJocSession::new(config).ok())??;
        let names = session.output_info().channel_labels;
        let order: Option<Vec<usize>> = names.iter().map(|name| place(name).and_then(|place| PLACES.iter().position(|own| *own == place))).collect();
        let order = order.filter(|order| order.len() == PLACES.len()).or_else(|| { log::warn!("the height's speakers have other names: {names:?}"); None })?;
        Some(Box::new(Joc { session, given: 0, order }))
    }
    pub fn feed(&mut self, packet: &[u8], into: &mut Vec<f32>) -> Fed {
        let pts = self.given;
        let pushed = guarded(|| self.session.push_packet(OpenJocPacket { data: packet, pts_samples: Some(pts), discontinuity: false, preroll: false }));
        if !matches!(pushed, Some(Ok(_))) {
            if let Some(Err(error)) = pushed { log::debug!("a packet with height: {error}") }
            // It begins anew with the next one. A mistake in there can have left it in any state.
            match Joc::new() { Some(fresh) => *self = *fresh, None => return Fed::Flat }
            return Fed::Nothing;
        }
        let mut from = None;
        let mut count = 0;
        while let Some(frame) = self.session.receive_frame() {
            if frame.sample_rate != RATE || frame.channel_count != PLACES.len() { return Fed::Flat }
            from.get_or_insert(frame.pts_samples.unwrap_or(pts) - pts);
            self.put(&frame.interleaved_f32, into);
            count += frame.sample_count;
        }
        self.given += 1536;
        from.filter(|_| count > 0).map_or(Fed::Nothing, |from| Fed::Sound { from })
    }
    fn finish(&mut self, into: &mut Vec<f32>) {
        if !matches!(guarded(|| self.session.drain()), Some(Ok(_))) { return }
        while let Some(frame) = self.session.receive_frame() { if frame.channel_count == PLACES.len() { self.put(&frame.interleaved_f32, into) } }
    }
    fn put(&self, samples: &[f32], into: &mut Vec<f32>) {
        let start = into.len();
        into.resize(start + samples.len(), 0.0);
        for (to, from) in into[start..].as_chunks_mut::<12>().0.iter_mut().zip(samples.as_chunks::<12>().0) { for (place, v) in self.order.iter().zip(from) { to[*place] = *v } }
    }
}

fn place(name: &str) -> Option<Place> {
    Some(match name {
        "L" | "FL" => Place::Left, "R" | "FR" => Place::Right, "C" | "FC" => Place::Centre, "LFE" => Place::Low, "Ls" | "SL" | "Lss" => Place::SideLeft, "Rs" | "SR" | "Rss" => Place::SideRight,
        "Lb" | "BL" | "Lrs" | "Lsr" => Place::BackLeft, "Rb" | "BR" | "Rrs" | "Rsr" => Place::BackRight, "Ltf" | "TFL" | "Tfl" => Place::TopFrontLeft, "Rtf" | "TFR" | "Tfr" => Place::TopFrontRight,
        "Ltr" | "TBL" | "Ltb" | "Tbl" => Place::TopBackLeft, "Rtr" | "TBR" | "Rtb" | "Tbr" => Place::TopBackRight, _ => return None,
    })
}

/// A mistake in the decoder ends the decoder, not the film.
fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> { std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok() }
