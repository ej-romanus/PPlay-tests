//! Windows' own ways out: everybody's mixer (`shared.rs`), spatial sound (`spatial.rs`) and a receiver (`exclusive.rs`). [`Device`] chooses among them for
//! each track and each device, and hears when Windows has something else to offer.

mod devices;
mod exclusive;
mod fed;
mod shared;
mod spatial;

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pplay_reel::{Fault, Place};
use windows::Win32::Foundation::{E_NOTIMPL, E_OUTOFMEMORY};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW};
use windows::core::{HRESULT, PCWSTR, w};

use crate::output::{Format, Kind, Output, OutputWish, Way};
use devices::{Chosen, Signals, Watcher};

pub use devices::{KindWatch, current_kind, watch_kind};

/// The sound device that the viewer chose in Windows. Everything happens on the thread that fills it, and nothing else uses COM's objects.
pub struct Device { open: Option<Open>, signals: Arc<Signals>, watcher: Option<Watcher>, chosen: Option<Chosen>, wish: Option<OutputWish>, volume: f32,
    /// For tests where Windows has none of the better ways: take them anyway.
    forced: Option<Way> }
enum Open { Shared(shared::Shared), Fed(fed::Fed) }
// SAFETY: the objects behind it live in the apartment that all threads of ours share (`join_apartment`), where any of them may use them.
unsafe impl Send for Device {}

impl Default for Device { fn default() -> Device { Device::new() } }
impl Device {
    pub fn new() -> Device { Device { open: None, signals: Arc::default(), watcher: None, chosen: None, wish: None, volume: 1.0, forced: None } }
    #[doc(hidden)]
    pub fn forced(way: Way) -> Device { Device { forced: Some(way), ..Device::new() } }

    /// Which way is the best for that wish on that device.
    fn way(&self, wish: &OutputWish, chosen: &Chosen) -> Way {
        if let Some(way) = self.forced { return way }
        if wish.bits.is_some() { return Way::Bits }
        if !chosen.is_spatial { return Way::Shared }
        let (count, is_high) = (wish.places.len(), wish.places.iter().any(|place| place.is_high()));
        // What is overhead only gets there this way. Surround does without it where Windows takes as many channels for its own mix, and two are only spread
        // around the viewer if that is wanted.
        if is_high || (if count <= 2 { wish.spreads } else { chosen.places.len() < count.min(6) }) { Way::Spatial } else { Way::Shared }
    }
}

impl Output for Device {
    fn open(&mut self, wish: &OutputWish) -> Result<Format, Fault> {
        join_apartment();
        prefer_this_thread(w!("Playback"));
        self.close();
        if self.watcher.is_none() {
            self.watcher = Watcher::new(&self.signals).inspect_err(|error| log::info!("sound: nobody tells of new devices: {error}")).ok()
        }
        self.signals.forget();
        let (chosen, device) = Chosen::now().map_err(|error| fault(&error))?;
        self.signals.uses(Some(&chosen.id));
        let way = self.way(wish, &chosen);
        let opened = match way {
            Way::Bits => match wish.bits { Some(bits) => exclusive::open(&device, bits).map(Open::Fed), None => return Err(Fault::Other("no bits".into())) },
            Way::Spatial => spatial::open(&device, &wish.places).map(Open::Fed).or_else(|error| {
                // Windows said that it can, and now it can't. Its mixer always does.
                log::info!("sound: no spatial sound: {error}");
                shared::Shared::open(&device).map(Open::Shared)
            }),
            _ => shared::Shared::open(&device).map(Open::Shared),
        };
        let mut open = opened.map_err(|error| fault(&error))?;
        let mut format = match &open { Open::Shared(shared) => shared.format(), Open::Fed(fed) => fed.format() };
        (format.kind, format.name) = (chosen.kind, chosen.name.clone());
        match &mut open { Open::Shared(shared) => shared.set_volume(self.volume), Open::Fed(fed) => fed.set_volume(self.volume) }
        log::info!("sound: {:?} to {:?}, {} Hz, {} places, holds {:.0} ms", format.way, format.kind, format.rate, format.places.len(), format.most * 1000.0);
        (self.open, self.chosen, self.wish) = (Some(open), Some(chosen), Some(wish.clone()));
        Ok(format)
    }
    fn suits(&mut self, wish: &OutputWish) -> bool {
        let (Some(chosen), Some(now), Some(open)) = (&self.chosen, &self.wish, &self.open) else { return false };
        if wish.bits != now.bits { return false }
        let way = self.way(wish, chosen);
        let is_way = match open { Open::Shared(_) => way == Way::Shared, Open::Fed(fed) => way == fed.way() };
        // Spatial sound has as many places open as the film had.
        is_way && (way != Way::Spatial || spatial::places(&wish.places) == spatial::places(&now.places))
    }
    fn start(&mut self) -> Result<(), Fault> {
        self.with(|open| match open {
            Open::Shared(it) => it.start(),
            Open::Fed(it) => it.start(),
        })
    }
    fn pause(&mut self) -> Result<(), Fault> {
        self.with(|open| match open {
            Open::Shared(it) => it.pause(),
            Open::Fed(it) => it.pause(),
        })
    }
    fn clear(&mut self) -> Result<(), Fault> {
        self.with(|open| match open {
            Open::Shared(it) => it.clear(),
            Open::Fed(it) => it.clear(),
        })
    }
    fn close(&mut self) {
        self.open = None
    }
    fn write(&mut self, samples: &[f32]) -> Result<(), Fault> {
        self.with(|open| match open {
            Open::Shared(it) => it.write(samples),
            Open::Fed(it) => it.write(samples),
        })
    }
    fn queued(&mut self) -> Result<usize, Fault> {
        self.with(|open| match open {
            Open::Shared(it) => it.queued(),
            Open::Fed(it) => it.queued(),
        })
    }
    fn heard(&mut self) -> Result<(f64, Instant), Fault> {
        self.with(|open| match open {
            Open::Shared(it) => it.heard(),
            Open::Fed(it) => it.heard(),
        })
    }
    fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
        match &mut self.open { Some(Open::Shared(shared)) => shared.set_volume(volume), Some(Open::Fed(fed)) => fed.set_volume(volume), None => {} }
    }
    fn has_changed(&mut self) -> bool {
        if !self.signals.take() { return false }
        // Windows tells of many things, and says some of them three times. Only what matters here is worth a new beginning.
        match (Chosen::now(), &self.chosen) {
            // A receiver gets its bits whatever Windows' mix is like.
            (Ok((now, _)), Some(before)) => {
                if self.wish.as_ref().is_some_and(|wish| wish.bits.is_some()) {
                    now.id != before.id
                } else {
                    now.differs_from(before)
                }
            }
            // None is left. What is open says so itself, if it was that one.
            (Err(_), Some(_)) => false,
            (Ok(_), None) => true,
            (Err(_), None) => false,
        }
    }
    fn watch(&mut self, ring: Arc<dyn Fn() + Send + Sync>) { self.signals.set_ring(ring) }
}
impl Device {
    fn with<R>(&mut self, work: impl FnOnce(&mut Open) -> windows::core::Result<R>) -> Result<R, Fault> {
        let Some(open) = &mut self.open else { return Err(Fault::Lost) };
        work(open).map_err(|error| fault(&error))
    }
}

// Helpers for all of them

/// COM for this thread, in the apartment that needs nobody to handle messages. Ends with the thread.
pub(crate) fn join_apartment() {
    struct Joined(Cell<bool>);
    // SAFETY: undoes what `join_apartment` did on this same thread.
    impl Drop for Joined { fn drop(&mut self) { if self.0.get() { unsafe { CoUninitialize() } } } }
    thread_local! { static JOINED: Joined = const { Joined(Cell::new(false)) } }
    // SAFETY: may be called on any thread. Where somebody chose another apartment before, it fails and changes nothing.
    JOINED.with(|joined| if !joined.0.get() { joined.0.set(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()) })
}
/// Windows lets sound go before everything else on this thread, even while the processor is busy with other programs.
pub(crate) fn prefer_this_thread(task: PCWSTR) {
    struct Preferred(Cell<Option<windows::Win32::Foundation::HANDLE>>);
    // SAFETY: the handle is this thread's own, and is given back once.
    impl Drop for Preferred { fn drop(&mut self) { if let Some(handle) = self.0.take() { _ = unsafe { AvRevertMmThreadCharacteristics(handle) } } } }
    thread_local! { static PREFERRED: Preferred = const { Preferred(Cell::new(None)) } }
    PREFERRED.with(|preferred| if preferred.0.get().is_none() {
        let mut index = 0;
        // SAFETY: the name lives for ever. Without the service it fails, and the thread stays an ordinary one.
        preferred.0.set(unsafe { AvSetMmThreadCharacteristicsW(task, &mut index) }.ok())
    })
}
/// The moment that Windows' counter means, in units of a ten millionth of a second.
pub(crate) fn moment(counter: u64) -> Instant {
    let (now, instant) = (counter_now(), Instant::now());
    let off = (now as i64).wrapping_sub(counter as i64);
    // Some drivers say 0, or something of their own.
    if counter == 0 || !(-10_000_000..100_000_000).contains(&off) { return instant }
    if off >= 0 { instant.checked_sub(Duration::from_nanos(off as u64 * 100)).unwrap_or(instant) } else { instant + Duration::from_nanos(-off as u64 * 100) }
}
pub(crate) fn counter_now() -> u64 {
    thread_local! { static PER_SECOND: i64 = { let mut per = 0; _ = unsafe { QueryPerformanceFrequency(&mut per) }; per.max(1) } }
    let mut now = 0;
    // SAFETY: it only writes the number.
    _ = unsafe { QueryPerformanceCounter(&mut now) };
    (now as i128 * 10_000_000 / PER_SECOND.with(|per| *per) as i128) as u64
}
/// `ERROR_NOT_FOUND`: there is no device at all.
const NONE: HRESULT = HRESULT(0x80070490u32 as i32);
fn fault(error: &windows::core::Error) -> Fault {
    match error.code() {
        AUDCLNT_E_DEVICE_INVALIDATED
        | AUDCLNT_E_RESOURCES_INVALIDATED
        | AUDCLNT_E_SERVICE_NOT_RUNNING
        | SPTLAUDCLNT_E_DESTROYED
        | SPTLAUDCLNT_E_RESOURCES_INVALIDATED
        | SPTLAUDCLNT_E_INTERNAL => Fault::Lost,
        NONE => Fault::Offline,
        E_OUTOFMEMORY => Fault::Other("no memory".into()),
        code => Fault::Other(format!("{:#010x}", code.0)),
    }
}
/// Windows' order, which is that of the bits in a mask, and ours too.
const ORDER: [Place; 18] = [
    Place::Left,
    Place::Right,
    Place::Centre,
    Place::Low,
    Place::BackLeft,
    Place::BackRight,
    Place::LeftOfCentre,
    Place::RightOfCentre,
    Place::BackCentre,
    Place::SideLeft,
    Place::SideRight,
    Place::TopCentre,
    Place::TopFrontLeft,
    Place::TopFrontCentre,
    Place::TopFrontRight,
    Place::TopBackLeft,
    Place::TopBackCentre,
    Place::TopBackRight,
];
/// Who stands where in a mix of so many channels. Some devices for studios say nothing about it.
fn places_of(mask: u32, channels: usize) -> Arc<[Place]> {
    let usual = match channels { 1 => 0x4, 2 => 0x3, 4 => 0x33, 6 => 0x3F, 8 => 0x63F, _ => 0x3 };
    let mask = if mask & 0x3FFFF == 0 { usual } else { mask };
    let mut places: Vec<Place> = ORDER.iter().enumerate().filter(|(bit, _)| mask >> bit & 1 == 1).map(|(_, place)| *place).take(channels).collect();
    places.resize(channels, Place::Other);
    places.into()
}
/// A device that can't do something, such as Wine's, for which there is another way.
fn is_missing(error: &windows::core::Error) -> bool { error.code() == E_NOTIMPL }
fn activate<T: windows::core::Interface>(device: &IMMDevice) -> windows::core::Result<T> {
    // SAFETY: `device` is alive, and no parameters are given.
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

/// For `kind` of a device: [`Kind::Wired`] is what the viewer plugs in and wears, or an amplifier on a cable of its own.
fn kind_of(form: u32, bus: &str) -> Kind {
    let bus = bus.to_ascii_uppercase();
    if bus.starts_with("BTH") { return Kind::Bluetooth }
    match form {
        // HDMI and DisplayPort.
        9 => Kind::Screen,
        _ if bus.starts_with("USB") => Kind::Wired,
        // Line, headphones, headset, and the two digital ones.
        2 | 3 | 5 | 6 | 7 | 8 => Kind::Wired,
        _ => Kind::Speakers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_come_from_the_mask() {
        assert_eq!(*places_of(0x3, 2), [Place::Left, Place::Right]);
        assert_eq!(*places_of(0x60F, 6), [Place::Left, Place::Right, Place::Centre, Place::Low, Place::SideLeft, Place::SideRight]);
        assert_eq!(places_of(0, 8).len(), 8);
        assert_eq!(*places_of(0, 3), [Place::Left, Place::Right, Place::Other]);
    }
    #[test]
    fn each_output_has_its_kind() {
        assert_eq!(
            [kind_of(1, "HDAUDIO"), kind_of(3, "BTHENUM"), kind_of(3, "HDAUDIO"), kind_of(9, "HDAUDIO"), kind_of(1, "USB")],
            [Kind::Speakers, Kind::Bluetooth, Kind::Wired, Kind::Screen, Kind::Wired]
        );
    }
}
