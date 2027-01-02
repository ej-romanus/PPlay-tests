//! The film's own bits to a receiver, past Windows' mixer: see `bursts.rs`. Other programs are silent meanwhile, so the viewer has to want it, and the device
//! is
//! given back when a pause gets long.

use windows::Win32::Foundation::{E_OUTOFMEMORY, HANDLE, S_OK};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::core::{GUID, Result};

use super::fed::{Drive, Event, Fed, Source};
use super::shared::call_it_a_film;
use super::activate;
use crate::bursts::{Bits, Coding, FULL, pause_into};
use crate::output::{Format, Way};

/// The crate doesn't have it. It says what is in there besides what the cable has to do.
#[repr(C, packed(1))]
#[derive(Clone, Copy)]
struct Wave { cable: WAVEFORMATEXTENSIBLE, rate: u32, channels: u32, bytes_a_second: u32 }
const _: () = assert!(size_of::<Wave>() == 52);

/// Each way to say it that some driver wants, best first.
fn waves(bits: Bits) -> Vec<Wave> {
    const FIVE: u32 = 0x3F;
    const SEVEN: u32 = 0x63F;
    let (link, count) = bits.link();
    let (kinds, mask, channels): (&[GUID], u32, u32) = match bits.coding {
        Coding::Ac3 => (&[KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_DIGITAL], 0x3, 6),
        Coding::Dts => (&[KSDATAFORMAT_SUBTYPE_IEC61937_DTS], FIVE, 6),
        Coding::Eac3 => (&[KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_DIGITAL_PLUS, KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_DIGITAL_PLUS_ATMOS], FIVE, 6),
        Coding::DtsHigh => (&[KSDATAFORMAT_SUBTYPE_IEC61937_DTS_HD], FIVE, 8),
        Coding::DtsMaster => (&[KSDATAFORMAT_SUBTYPE_IEC61937_DTS_HD, KSDATAFORMAT_SUBTYPE_IEC61937_DTSX_E1, KSDATAFORMAT_SUBTYPE_IEC61937_DTSX_E2], SEVEN, 8),
        Coding::TrueHd => (&[KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_MLP], SEVEN, 8),
    };
    let wave = |kind: GUID, size: u16, mask: u32| Wave {
        cable: WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: 0xFFFE,
                nChannels: count as u16,
                nSamplesPerSec: link,
                nAvgBytesPerSec: link * count as u32 * 2,
                nBlockAlign: count as u16 * 2,
                wBitsPerSample: 16,
                cbSize: size,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 16 },
            dwChannelMask: mask,
            SubFormat: kind,
        },
        rate: bits.rate, channels, bytes_a_second: 0,
    };
    let mut all = vec![];
    // Older drivers stumble over the long form, and some over a mask that isn't the cable's own.
    for kind in kinds { for size in [34, 22] { all.push(wave(*kind, size, mask)) } }
    // For two channels many drivers only look at whether they can carry it, and the receiver finds out by itself what it is.
    if count == 2 { all.push(wave(KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_DIGITAL, 22, 0x3)) }
    all
}

struct Exclusive {
    client: IAudioClient,
    render: IAudioRenderClient,
    clock: IAudioClock,
    per_second: f64,
    event: Event,
    frames: u32,
    channels: usize,
    phase: usize,
    turns: u32,
    words: Vec<i16>,
}
// SAFETY: made by a thread of the shared apartment and used by one other of it at a time.
unsafe impl Send for Exclusive {}

pub(super) fn open(device: &IMMDevice, bits: Bits) -> Result<Fed> {
    // SAFETY: every format lives for as long as the calls that get it, and begins with what its type says.
    unsafe {
        let asked: IAudioClient = activate(device)?;
        // Every kind of no is a no: drivers have many.
        let wave = waves(bits)
            .into_iter()
            .find(|wave| asked.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, (&raw const *wave).cast(), None) == S_OK)
            .ok_or(windows::core::Error::from(AUDCLNT_E_UNSUPPORTED_FORMAT))?;
        let format: *const WAVEFORMATEX = (&raw const wave).cast();
        let (mut usual, mut least) = (0, 0);
        asked.GetDevicePeriod(Some(&mut usual), Some(&mut least))?;
        let usual = usual.max(10_000);
        // As long as the other players take for it: twenty wakeups a second, and no receiver runs dry.
        let mut period = (500_000 + usual - 1) / usual * usual;
        let mut client = asked;
        for _ in 0..8 {
            call_it_a_film(&client);
            let Err(error) =
                client.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_NOPERSIST, period, period, format, None)
            else {
                return ready(client, bits);
            };
            match error.code() {
                // Windows says how many frames would be right, and wants to be asked again by a new one.
                AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => period = (1e7 / bits.link().0 as f64 * client.GetBufferSize()? as f64 + 0.5) as i64,
                AUDCLNT_E_BUFFER_SIZE_ERROR | AUDCLNT_E_INVALID_DEVICE_PERIOD | E_OUTOFMEMORY if period > usual => period -= usual,
                _ => return Err(error),
            }
            client = activate(device)?;
        }
        Err(AUDCLNT_E_UNSUPPORTED_FORMAT.into())
    }
}
unsafe fn ready(client: IAudioClient, bits: Bits) -> Result<Fed> {
    let (event, (rate, channels)) = (Event::new()?, bits.link());
    // SAFETY: the client is initialised, and the event lives as long as it does.
    unsafe {
        client.SetEventHandle(event.handle())?;
        let (frames, clock) = (client.GetBufferSize()?, client.GetService::<IAudioClock>()?);
        let period = frames as f64 / rate as f64;
        let drive = Exclusive { render: client.GetService()?, per_second: clock.GetFrequency()?.max(1) as f64, clock, client, event, frames, channels, phase: 0,
                                turns: (30.0 / period) as u32, words: vec![0; frames as usize * channels] };
        Fed::new(drive, Format { rate, places: bits.places(), least: 2.0 * period + 0.03, most: 2.0 * period + 0.15, way: Way::Bits, ..Format::default() })
    }
}
impl Exclusive {
    fn give(&mut self) -> Result<()> {
        // SAFETY: room for as many frames as the whole buffer has, each of `channels` words.
        unsafe {
            let room = self.render.GetBuffer(self.frames)?;
            std::ptr::copy_nonoverlapping(self.words.as_ptr(), room.cast::<i16>(), self.words.len());
            self.render.ReleaseBuffer(self.frames, 0)
        }
    }
}
impl Drive for Exclusive {
    fn start(&mut self) -> Result<usize> {
        // It wants to have something before it begins.
        pause_into(&mut self.words, self.channels, &mut self.phase);
        let count = if self.give().is_ok() { self.frames as usize } else { 0 };
        unsafe { self.client.Start()? };
        Ok(count)
    }
    fn stop(&mut self) -> Result<()> { unsafe { self.client.Stop() } }
    fn turns_in_pause(&self) -> Option<u32> { Some(self.turns) }
    fn clock(&self) -> Option<(&IAudioClock, f64)> { Some((&self.clock, self.per_second)) }
    fn event(&self) -> HANDLE { self.event.handle() }
    fn turn(&mut self, source: &mut Source) -> Result<usize> {
        let (channels, words) = (self.channels, &mut self.words);
        let (count, is_loud) = source.bits(self.frames as usize, |i, frame| {
            for (to, v) in words[i * channels..][..channels].iter_mut().zip(frame) {
                *to = (v * FULL) as i16
            }
        });
        // A burst that breaks off is no harm, but one that begins in the middle is none for the receiver. It finds the next by its first words.
        let from = if is_loud { count * channels } else { 0 };
        if from < self.words.len() { pause_into(&mut self.words[from..], channels, &mut self.phase) } else { self.phase = 0 }
        self.give()?;
        Ok(self.frames as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_says_what_microsofts_list_says() {
        for (coding, link, align) in [
            (Coding::Ac3, 48000, 4),
            (Coding::Eac3, 192000, 4),
            (Coding::Dts, 48000, 4),
            (Coding::DtsHigh, 192000, 4),
            (Coding::DtsMaster, 192000, 16),
            (Coding::TrueHd, 192000, 16),
        ] {
            for wave in waves(Bits { coding, rate: 48000 }) {
                let format = wave.cable.Format;
                assert_eq!(
                    ({ format.nSamplesPerSec }, { format.nBlockAlign }, { format.nAvgBytesPerSec }, { wave.rate }),
                    (link, align, link * align as u32, 48000)
                );
            }
        }
    }
}
