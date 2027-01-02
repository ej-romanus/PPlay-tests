//! Sound with that of all other programs. It is written straight into Windows' own buffer, which is large, so that the processor sleeps in between: Windows
//! needs no event for that. Volume is Windows' work too, because what is written already would keep the old one for a fifth of a second.

use std::sync::Arc;
use std::time::{Duration, Instant};

use pplay_reel::Place;
use windows::Win32::Foundation::FALSE;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::core::{Interface, Result};

use super::{activate, devices::mix_of, is_missing, moment};
use crate::output::{Format, Way};

/// In units of a ten millionth of a second.
const HOLDS: i64 = 3_000_000;
/// Windows mixes a hundred times a second. After two of those everybody heard of it.
const TURN: Duration = Duration::from_millis(10);

pub(super) struct Shared {
    client: IAudioClient, render: IAudioRenderClient, clock: IAudioClock, per_second: f64,
    /// For each channel. Without it the loudness is changed before it is written.
    volumes: Option<(IAudioStreamVolume, Vec<f32>)>,
    volume: f32, runs: bool, holds: u32, rate: u32, places: Arc<[Place]>,
}
impl Shared {
    pub fn open(device: &IMMDevice) -> Result<Shared> {
        // SAFETY: all of it is used on threads of the shared apartment, and the formats live for as long as the calls take.
        unsafe {
            let client: IAudioClient = activate(device)?;
            call_it_a_film(&client);
            let (rate, places) = mix_of(&client)?;
            let format = floats(rate, &places);
            let flags = AUDCLNT_STREAMFLAGS_NOPERSIST;
            let client = match client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, HOLDS, 0, &format.Format, None) {
                Ok(()) => client,
                // A driver whose mix isn't what it says. Windows then changes it, which it does well.
                Err(error) if error.code() == AUDCLNT_E_UNSUPPORTED_FORMAT => {
                    let client: IAudioClient = activate(device)?;
                    call_it_a_film(&client);
                    client.Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                        HOLDS,
                        0,
                        &format.Format,
                        None,
                    )?;
                    client
                }
                Err(error) => return Err(error),
            };
            let clock: IAudioClock = client.GetService()?;
            let volumes = client.GetService::<IAudioStreamVolume>().ok().map(|volumes| (volumes, vec![1.0; places.len()]));
            Ok(Shared {
                holds: client.GetBufferSize()?,
                render: client.GetService()?,
                per_second: clock.GetFrequency()?.max(1) as f64,
                clock,
                client,
                volumes,
                volume: 1.0,
                runs: false,
                rate,
                places,
            })
        }
    }
    pub fn format(&self) -> Format {
        // A little room for the fade at the end of it.
        let most = (self.holds as f64 / self.rate as f64 - 0.012).max(0.02);
        Format { rate: self.rate, places: self.places.clone(), least: 0.05f64.min(most), most, way: Way::Shared, ..Format::default() }
    }
    fn tell_volume(&mut self, volume: f32) {
        // SAFETY: as many as the stream has channels.
        if let Some((control, each)) = &mut self.volumes { each.fill(volume); _ = unsafe { control.SetAllVolumes(each) } }
    }
    pub fn set_volume(&mut self, volume: f32) { if volume != self.volume { self.volume = volume; self.tell_volume(volume) } }
    pub fn start(&mut self) -> Result<()> {
        if self.runs { return Ok(()) }
        // It was faded out in the middle of something, and comes back as it went. What begins anew begins with silence anyway.
        let is_middle = self.queued()? > 0 && self.heard()?.0 > 0.0;
        if is_middle { self.tell_volume(0.0) }
        unsafe { self.client.Start()? };
        self.runs = true;
        if is_middle { for part in [0.3, 0.7] { std::thread::sleep(TURN); self.tell_volume(self.volume * part) } std::thread::sleep(TURN) }
        self.tell_volume(self.volume);
        Ok(())
    }
    pub fn pause(&mut self) -> Result<()> {
        if !self.runs { return Ok(()) }
        // Nothing to hear, nothing to fade.
        if self.volume > 0.0 && self.queued().is_ok_and(|queued| queued > 0) {
            self.tell_volume(self.volume * 0.4);
            std::thread::sleep(TURN);
            self.tell_volume(0.0);
            std::thread::sleep(TURN + Duration::from_millis(2))
        }
        self.runs = false;
        unsafe { self.client.Stop() }
    }
    pub fn clear(&mut self) -> Result<()> { self.pause()?; unsafe { self.client.Reset()? }; self.tell_volume(self.volume); Ok(()) }
    pub fn queued(&self) -> Result<usize> { unsafe { Ok(self.client.GetCurrentPadding()? as usize) } }
    pub fn write(&mut self, samples: &[f32]) -> Result<()> {
        let count = samples.len() / self.places.len();
        if count == 0 { return Ok(()) }
        // SAFETY: Windows gives room for so many frames or an error, and it is ours until it is released.
        unsafe {
            let room = self.render.GetBuffer(count as u32)?.cast::<f32>();
            std::ptr::copy_nonoverlapping(samples.as_ptr(), room, count * self.places.len());
            if self.volumes.is_none() && self.volume != 1.0 { for v in std::slice::from_raw_parts_mut(room, count * self.places.len()) { *v *= self.volume } }
            self.render.ReleaseBuffer(count as u32, 0)
        }
    }
    pub fn heard(&self) -> Result<(f64, Instant)> {
        let (mut place, mut counter) = (0, 0);
        // SAFETY: it writes two numbers. What they mean is only known together with the frequency.
        unsafe { self.clock.GetPosition(&mut place, Some(&mut counter))? };
        Ok((place as f64 / self.per_second * self.rate as f64, moment(counter)))
    }
}
impl Drop for Shared { fn drop(&mut self) { _ = self.pause(); } }

/// Windows then doesn't treat it like a call or a game, and may make other sounds softer.
pub(super) fn call_it_a_film(client: &IAudioClient) {
    let about = AudioClientProperties {
        cbSize: size_of::<AudioClientProperties>() as u32,
        bIsOffload: FALSE,
        eCategory: AudioCategory_Movie,
        Options: AUDCLNT_STREAMOPTIONS_NONE,
    };
    // SAFETY: the client isn't used for anything yet, and the size is right.
    if let Err(error) = client.cast::<IAudioClient2>().and_then(|client| unsafe { client.SetClientProperties(&about) })
        && !is_missing(&error)
    {
        log::debug!("sound: no category: {error}")
    }
}
fn floats(rate: u32, places: &[Place]) -> WAVEFORMATEXTENSIBLE {
    let align = places.len() as u16 * 4;
    let mask = places.iter().filter_map(|place| super::ORDER.iter().position(|one| one == place)).fold(0, |mask, bit| mask | 1 << bit);
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xFFFE,
            nChannels: places.len() as u16,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * align as u32,
            nBlockAlign: align,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: mask,
        SubFormat: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
    }
}
