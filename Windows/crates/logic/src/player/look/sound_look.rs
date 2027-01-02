//! What is done to the sound, apart for each thing that it comes out of.

use pplay_base::tidy::Saved;
use pplay_base::{Setting, Settings, kept_enum, tr};
use serde::{Deserialize, Serialize};

/// What is done to the sound.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SoundLook {
    pub clears_voices: bool,
    /// Loud parts softer, quiet ones louder.
    pub night: bool,
    /// Every film about as loud as the last.
    pub evens: bool,
    pub bass: bool,
    /// Surround mixed down here instead of by the system, with clearer voices.
    pub stereo: bool,
    /// The system may spread stereo around someone who wears headphones that can.
    pub spatial: bool,
    /// How many seconds later than the picture. Below 0 for sooner.
    pub delay: f64,
    /// How much louder than full volume, up to 1 for twice as loud. Peaks are held down, so nothing crackles.
    pub boost: f64,
}

impl Default for SoundLook {
    fn default() -> SoundLook {
        SoundLook { clears_voices: false, night: false, evens: false, bass: false, stereo: false, spatial: true, delay: 0.0, boost: 0.0 }
    }
}

pub struct SoundSwitch { pub name: String, pub note: String, pub get: fn(&SoundLook) -> bool, pub set: fn(&mut SoundLook, bool) }

/// The same for the engine, which moves the sound by `delay` itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnSound { pub voices: bool, pub night: bool, pub level: bool, pub bass: bool, pub stereo: bool, pub spatial: bool, pub boost: f32 }

impl SoundLook {
    /// Dolby Atmos and DTS:X play as ordinary surround then, because only that can be changed.
    pub fn changes_sound(&self) -> bool {
        self.clears_voices || self.night || self.evens || self.bass || self.stereo || self.delay != 0.0 || self.boost > 0.0
    }

    pub const FURTHEST: f64 = 1.0;

    pub fn switches() -> [SoundSwitch; 5] {
        let one = |name, note, get, set| SoundSwitch { name, note, get, set };
        [
            one(tr!("Clearer speech"), tr!("Brings voices forward and the rest back a little."), |look| look.clears_voices, |look, on| look.clears_voices = on),
            one(tr!("Night mode"), tr!("Loud scenes softer, quiet ones louder."), |look| look.night, |look, on| look.night = on),
            one(tr!("Even loudness"), tr!("Every film about as loud as the last."), |look| look.evens, |look, on| look.evens = on),
            one(tr!("More bass"), tr!("Deep sounds a little stronger."), |look| look.bass, |look, on| look.bass = on),
            one(tr!("Mix to stereo"), tr!("Surround with clearer voices, for two speakers or headphones."), |look| look.stereo, |look, on| look.stereo = on),
        ]
    }

    /// Steps add up without the crumbs that decimals leave.
    pub fn delay_by(&mut self, step: f64) {
        let next = ((self.delay + step) * 100.0).round() / 100.0;
        self.delay = if next.abs() < 0.001 { 0.0 } else { next.clamp(-SoundLook::FURTHEST, SoundLook::FURTHEST) };
    }

    pub fn boost_by(&mut self, step: f64) { self.boost = (((self.boost + step) * 100.0).round() / 100.0).clamp(0.0, 1.0) }

    pub fn engine(&self) -> DrawnSound {
        DrawnSound {
            voices: self.clears_voices, night: self.night, level: self.evens, bass: self.bass, stereo: self.stereo, spatial: self.spatial, boost: (1.0 + self.boost) as f32,
        }
    }
}

kept_enum!(
    /// What the sound comes out of. Each keeps its own settings.
    pub enum SoundOutput { Speakers = "speakers", Bluetooth = "bluetooth", Wired = "wired", Screen = "screen" }
);

/// How the system says that its sound goes out. Windows tells the form of a device and the bus it hangs on, which is what the Mac tells as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundConnection {
    Bluetooth,
    Usb,
    /// Also DisplayPort, and a screen in the network.
    Hdmi,
    /// In the computer's own socket.
    Headphones,
    Other,
}

impl SoundOutput {
    pub fn name(self) -> String {
        match self {
            SoundOutput::Speakers => tr!("Speakers"),
            SoundOutput::Bluetooth => tr!("Bluetooth"),
            SoundOutput::Wired => tr!("Wired"),
            SoundOutput::Screen => tr!("TV"),
        }
    }

    /// Whoever plays the sound asks the system, and hears when it goes somewhere else.
    pub fn of(connection: SoundConnection) -> SoundOutput {
        match connection {
            SoundConnection::Bluetooth => SoundOutput::Bluetooth,
            SoundConnection::Usb | SoundConnection::Headphones => SoundOutput::Wired,
            SoundConnection::Hdmi => SoundOutput::Screen,
            SoundConnection::Other => SoundOutput::Speakers,
        }
    }
}

/// What the Sound page of Settings keeps.
pub struct SoundSettings;

impl SoundSettings {
    pub const VOICES: Setting<bool> = Setting::new("NaturalVoices", true);
    /// At other speeds, whatever the sound comes out of.
    pub fn keeps_voices() -> bool { SoundSettings::VOICES.get() }
    pub fn set_keeps_voices(on: bool) { SoundSettings::VOICES.set(on) }

    pub fn key(output: SoundOutput) -> String { format!("SoundFor.{}", output.raw()) }

    pub fn look(output: SoundOutput) -> SoundLook {
        Saved::read(Settings::data(&SoundSettings::key(output)).as_deref(), &SoundLook::default(), &[]).unwrap_or_default()
    }

    pub fn keep(look: &SoundLook, output: SoundOutput) { Settings::set_json(&SoundSettings::key(output), look) }
}
