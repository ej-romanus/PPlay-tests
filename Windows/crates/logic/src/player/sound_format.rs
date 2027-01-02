//! How sound is stored, and what it has beside its ordinary speakers.

use pplay_base::{kept_enum, tr};
use serde::{Deserialize, Serialize};

kept_enum!(
    /// From nothing lost to the most. Kept under its name, because its place in the list can change.
    pub enum Codec {
        TrueHD = "trueHD", DtsHDMA = "dtsHDMA", Flac = "flac", Alac = "alac", Pcm = "pcm",
        DtsHDHRA = "dtsHDHRA", Dts = "dts", DolbyDigitalPlus = "dolbyDigitalPlus", DolbyAC4 = "dolbyAC4", DolbyDigital = "dolbyDigital",
        Aac = "aac", Opus = "opus", Vorbis = "vorbis", Mp3 = "mp3", Mp2 = "mp2",
    }
);

impl Codec {
    pub fn name(self) -> &'static str {
        match self {
            Codec::TrueHD => "Dolby TrueHD",
            Codec::DtsHDMA => "DTS-HD MA",
            Codec::Flac => "FLAC",
            Codec::Alac => "Apple Lossless",
            Codec::Pcm => "PCM",
            Codec::DtsHDHRA => "DTS-HD HRA",
            Codec::Dts => "DTS",
            Codec::DolbyDigitalPlus => "Dolby Digital Plus",
            Codec::DolbyAC4 => "Dolby AC-4",
            Codec::DolbyDigital => "Dolby Digital",
            Codec::Aac => "AAC",
            Codec::Opus => "Opus",
            Codec::Vorbis => "Vorbis",
            Codec::Mp3 => "MP3",
            Codec::Mp2 => "MP2",
        }
    }

    pub fn is_lossless(self) -> bool { self <= Codec::Pcm }

    /// 0 for all that lose nothing: unpacked they are the same, however small they are stored.
    pub fn loss(self) -> i64 { if self.is_lossless() { 0 } else { self as i64 - Codec::Pcm as i64 } }
}

kept_enum!(pub enum Height { Atmos = "atmos", DtsX = "dtsX" });

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct SoundFormat {
    /// `None` when it isn't said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<Codec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<Height>,
    /// How many channels it has. 0 when it isn't said.
    pub speakers: i64,
}

impl SoundFormat {
    /// "Dolby TrueHD with Atmos, 7.1"
    pub fn words(&self) -> String {
        let (name, shape) = (self.name(), self.shape());
        if name.is_empty() { shape } else if shape.is_empty() { name } else { format!("{name}, {shape}") }
    }

    fn name(&self) -> String {
        match (self.height, self.codec) {
            (Some(Height::Atmos), Some(codec)) => tr!("%@ with Atmos", codec.name()),
            (Some(Height::Atmos), None) => "Dolby Atmos".to_owned(),
            (Some(Height::DtsX), _) => "DTS:X".to_owned(),
            (None, codec) => codec.map_or("", Codec::name).to_owned(),
        }
    }

    pub fn is_lossless(&self) -> bool { self.codec.is_some_and(Codec::is_lossless) }

    /// "7.1"
    pub fn shape(&self) -> String {
        match self.speakers {
            ..=0 => String::new(),
            1 => tr!("mono"),
            2 => tr!("stereo"),
            6 => "5.1".to_owned(),
            7 => "6.1".to_owned(),
            8 => "7.1".to_owned(),
            speakers => tr!("%@ channels", speakers),
        }
    }
}
