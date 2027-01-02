//! Which device Windows plays to, what it can do, and when that changes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use pplay_reel::{Place, held};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Variant::{VT_LPWSTR, VT_UI4};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{GUID, PCWSTR, Result, implement};

use super::{activate, kind_of, places_of};
use crate::output::Kind;

const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
/// What it is connected with: `HDAUDIO`, `USB`, `BTHENUM`.
const BUS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 24 };
const FORM: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e), pid: 0 };

/// The device that the viewer chose in Windows, and what it says of itself.
#[derive(Clone, Debug)]
pub(super) struct Chosen { pub id: Vec<u16>, pub rate: u32, pub places: Arc<[Place]>, /// Dolby Atmos, DTS:X or Windows Sonic is switched on for it.
    pub is_spatial: bool, pub kind: Kind, pub name: String }

/// Windows' list of them, for the calling thread.
fn list() -> Result<IMMDeviceEnumerator> {
    super::join_apartment();
    // SAFETY: the thread is in an apartment.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
impl Chosen {
    pub fn now() -> Result<(Chosen, IMMDevice)> {
        // SAFETY: each pointer that Windows gives is read before it is given back, once.
        unsafe {
            let device = list()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let raw = device.GetId()?;
            let id = raw.as_wide().to_vec();
            CoTaskMemFree(Some(raw.as_ptr().cast()));
            let client: IAudioClient = activate(&device)?;
            let (rate, places) = mix_of(&client)?;
            // Without it there is none of them.
            let is_spatial = activate::<ISpatialAudioClient>(&device).and_then(|client| client.GetMaxDynamicObjectCount()).is_ok_and(|count| count > 0);
            let (kind, name) = describe(&device);
            Ok((Chosen { id, rate, places, is_spatial, kind, name }, device))
        }
    }
    pub fn differs_from(&self, o: &Chosen) -> bool { self.id != o.id || self.rate != o.rate || self.places != o.places || self.is_spatial != o.is_spatial }
}
/// The rate and the speakers of everybody's mix.
pub(super) fn mix_of(client: &IAudioClient) -> Result<(u32, Arc<[Place]>)> {
    // SAFETY: what comes is a format, with more behind it where it says so, and ours to give back.
    unsafe {
        let mix = client.GetMixFormat()?;
        let plain = mix.read_unaligned();
        let mask = if plain.wFormatTag == 0xFFFE && plain.cbSize >= 22 { mix.cast::<WAVEFORMATEXTENSIBLE>().read_unaligned().dwChannelMask } else { 0 };
        CoTaskMemFree(Some(mix.cast()));
        Ok((plain.nSamplesPerSec, places_of(mask, plain.nChannels as usize)))
    }
}
fn describe(device: &IMMDevice) -> (Kind, String) {
    // SAFETY: the store is alive, and its values free themselves.
    unsafe {
        let Ok(store): Result<IPropertyStore> = device.OpenPropertyStore(STGM_READ) else { return (Kind::Speakers, String::new()) };
        // Read as they are stored: what Windows has to change them into others is missing in Wine.
        let text = |key: &PROPERTYKEY| {
            store
                .GetValue(key)
                .ok()
                .filter(|value| value.Anonymous.Anonymous.vt == VT_LPWSTR && !value.Anonymous.Anonymous.Anonymous.pwszVal.is_null())
                .and_then(|value| value.Anonymous.Anonymous.Anonymous.pwszVal.to_string().ok())
                .unwrap_or_default()
        };
        let form =
            store.GetValue(&FORM).ok().filter(|value| value.Anonymous.Anonymous.vt == VT_UI4).map_or(1, |value| value.Anonymous.Anonymous.Anonymous.ulVal);
        (kind_of(form, &text(&BUS)), text(&NAME))
    }
}
/// What the sound would come out of now.
pub fn current_kind() -> Kind {
    list().and_then(|list| unsafe { list.GetDefaultAudioEndpoint(eRender, eMultimedia) }).map_or(Kind::Speakers, |device| describe(&device).0)
}
/// Calls back, on a thread of Windows', when the sound goes somewhere else, for as long as what it returns is kept. Nothing there may ask Windows for sound:
/// hand it on to another thread.
pub fn watch_kind(changed: impl Fn() + Send + Sync + 'static) -> Option<KindWatch> {
    let signals = Arc::new(Signals::default());
    signals.set_ring(Arc::new(changed));
    Watcher::new(&signals).ok().map(KindWatch)
}
pub struct KindWatch(#[allow(dead_code)] Watcher);
// SAFETY: the two objects in there may be used and let go of by any thread of the shared apartment, which letting go joins.
unsafe impl Send for KindWatch {}

type Ring = Arc<dyn Fn() + Send + Sync>;
/// What Windows said since somebody looked.
#[derive(Default)]
pub(super) struct Signals { is_new: AtomicBool, ring: Mutex<Option<Ring>>, uses: Mutex<Option<Vec<u16>>> }
impl Signals {
    pub fn take(&self) -> bool { self.is_new.load(Ordering::Relaxed) && self.is_new.swap(false, Ordering::AcqRel) }
    pub fn forget(&self) { self.is_new.store(false, Ordering::Release) }
    pub fn set_ring(&self, ring: Ring) { *held(&self.ring) = Some(ring) }
    pub fn uses(&self, id: Option<&[u16]>) { *held(&self.uses) = id.map(|id| id.to_vec()) }
    fn say(&self) {
        self.is_new.store(true, Ordering::Release);
        let ring = held(&self.ring).clone();
        if let Some(ring) = ring { ring() }
    }
    /// Whether that one is used now. If none is, every one may be the next.
    fn concerns(&self, id: &PCWSTR) -> bool {
        // SAFETY: Windows gives a name that ends, or nothing.
        held(&self.uses).as_ref().is_none_or(|uses| id.is_null() || unsafe { id.as_wide() } == uses.as_slice())
    }
}

/// Windows calls it on a thread of its own, where it may neither wait nor use sound: it only leaves a word.
#[implement(IMMNotificationClient)]
struct Told(Arc<Signals>);
impl IMMNotificationClient_Impl for Told_Impl {
    fn OnDeviceStateChanged(&self, id: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        if self.0.concerns(id) {
            self.0.say()
        }
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            self.0.say()
        }
        Ok(())
    }
    // Another format, or spatial sound switched on and off.
    fn OnPropertyValueChanged(&self, id: &PCWSTR, _: &PROPERTYKEY) -> Result<()> { if self.0.concerns(id) { self.0.say() } Ok(()) }
}
pub(super) struct Watcher { list: IMMDeviceEnumerator, told: IMMNotificationClient }
impl Watcher {
    pub fn new(signals: &Arc<Signals>) -> Result<Watcher> {
        let (list, told) = (list()?, IMMNotificationClient::from(Told(signals.clone())));
        // SAFETY: both are kept until it is undone.
        unsafe { list.RegisterEndpointNotificationCallback(&told)? };
        Ok(Watcher { list, told })
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        super::join_apartment();
        // SAFETY: the same two.
        _ = unsafe { self.list.UnregisterEndpointNotificationCallback(&self.told) };
    }
}
