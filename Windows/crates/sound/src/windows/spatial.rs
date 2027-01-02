//! Windows' spatial sound: twelve speakers of ours, four of them overhead, which Dolby Atmos, DTS:X or Windows Sonic puts around the viewer, in whatever there
//! is: a receiver, a television, headphones. Film tracks with height are decoded to just these speakers, so nothing is lost on the way.

use std::mem::ManuallyDrop;
use std::sync::Arc;

use pplay_reel::Place;
use windows::Win32::Foundation::{E_OUTOFMEMORY, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
use windows::Win32::System::Com::{BLOB, CoTaskMemAlloc};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::Result;

use super::fed::{Drive, Event, Fed, Source};
use super::{activate, is_missing};
use crate::output::{Format, Way};

/// The only rate there is for it.
const RATE: u32 = 48000;
const BED: [(Place, AudioObjectType); 12] = [
    (Place::Left, AudioObjectType_FrontLeft),
    (Place::Right, AudioObjectType_FrontRight),
    (Place::Centre, AudioObjectType_FrontCenter),
    (Place::Low, AudioObjectType_LowFrequency),
    (Place::SideLeft, AudioObjectType_SideLeft),
    (Place::SideRight, AudioObjectType_SideRight),
    (Place::BackLeft, AudioObjectType_BackLeft),
    (Place::BackRight, AudioObjectType_BackRight),
    (Place::TopFrontLeft, AudioObjectType_TopFrontLeft),
    (Place::TopFrontRight, AudioObjectType_TopFrontRight),
    (Place::TopBackLeft, AudioObjectType_TopBackLeft),
    (Place::TopBackRight, AudioObjectType_TopBackRight),
];
/// The speakers that are opened for a film with these.
pub(super) fn places(film: &[Place]) -> Arc<[Place]> {
    let count = if film.iter().any(|place| place.is_high()) { 12 } else if film.len() > 2 { 8 } else { 2 };
    BED[..count].iter().map(|(place, _)| *place).collect()
}

struct Spatial { stream: ISpatialAudioObjectRenderStream, objects: Vec<ISpatialAudioObject>, clock: Option<(IAudioClock, f64)>, event: Event }
// SAFETY: made by a thread of the shared apartment and used by one other of it at a time.
unsafe impl Send for Spatial {}

pub(super) fn open(device: &IMMDevice, film: &[Place]) -> Result<Fed> {
    let (places, event) = (places(film), Event::new()?);
    let wave = WAVEFORMATEX { wFormatTag: 3, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };
    let kinds: Vec<AudioObjectType> = BED[..places.len()].iter().map(|(_, kind)| *kind).collect();
    // SAFETY: the format and the event live longer than the calls, and the parameters are in memory of Windows' own, because the `PROPVARIANT` frees them.
    unsafe {
        let client: ISpatialAudioClient = activate(device)?;
        let about = SpatialAudioObjectRenderStreamActivationParams {
            ObjectFormat: &wave,
            StaticObjectTypeMask: kinds.iter().fold(AudioObjectType_None, |all, kind| AudioObjectType(all.0 | kind.0)),
            MinDynamicObjectCount: 0,
            MaxDynamicObjectCount: 0,
            Category: AudioCategory_Movie,
            EventHandle: event.handle(),
            NotifyObject: ManuallyDrop::new(None),
        };
        let size = size_of::<SpatialAudioObjectRenderStreamActivationParams>();
        let memory = CoTaskMemAlloc(size).cast::<SpatialAudioObjectRenderStreamActivationParams>();
        if memory.is_null() { return Err(E_OUTOFMEMORY.into()) }
        memory.write_unaligned(about);
        let wanted = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 { blob: BLOB { cbSize: size as u32, pBlobData: memory.cast() } },
                }),
            },
        };
        let stream: ISpatialAudioObjectRenderStream = client.ActivateSpatialAudioStream(&wanted)?;
        let objects = kinds.iter().map(|kind| stream.ActivateSpatialAudioObject(*kind)).collect::<Result<Vec<_>>>()?;
        // Wine has none.
        let clock = stream.GetService::<IAudioClock>().ok().and_then(|clock| clock.GetFrequency().ok().map(|per| (clock, per.max(1) as f64)));
        let format = Format { rate: RATE, places, least: 0.05, most: 0.25, way: Way::Spatial, ..Format::default() };
        Fed::new(Spatial { stream, objects, clock, event }, format)
    }
}
impl Drive for Spatial {
    fn start(&mut self) -> Result<usize> { unsafe { self.stream.Start()? }; Ok(0) }
    fn stop(&mut self) -> Result<()> { match unsafe { self.stream.Stop() } { Err(error) if is_missing(&error) => Ok(()), done => done } }
    fn clock(&self) -> Option<(&IAudioClock, f64)> { self.clock.as_ref().map(|(clock, per)| (clock, *per)) }
    fn event(&self) -> HANDLE { self.event.handle() }
    fn turn(&mut self, source: &mut Source) -> Result<usize> {
        let (mut others, mut frames) = (0, 0);
        let mut rooms = [std::ptr::null_mut::<f32>(); BED.len()];
        // SAFETY: each object gives room for as many samples as it says, until the turn ends. One that isn't asked would be over after this turn, so all are,
        // and all are filled.
        unsafe {
            self.stream.BeginUpdatingAudioObjects(&mut others, &mut frames)?;
            for (object, room) in self.objects.iter().zip(&mut rooms) {
                let (mut bytes, mut size) = (std::ptr::null_mut(), 0);
                object.GetBuffer(&mut bytes, &mut size)?;
                frames = frames.min(size / 4);
                *room = bytes.cast();
            }
            let count = source.frames(frames as usize, |i, frame, gain| for (room, v) in rooms.iter().zip(frame) { *room.add(i) = v * gain });
            for room in &rooms[..self.objects.len()] { std::ptr::write_bytes(room.add(count), 0, frames as usize - count) }
            self.stream.EndUpdatingAudioObjects()?;
        }
        Ok(frames as usize)
    }
}
