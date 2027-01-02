//! What a sound track is made of, as far as its player knows.

use pplay_base::tr;

use crate::look::FormatBadge;
use crate::player::{Codec, Height, SoundFormat};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackSound {
    /// As the file or the engine says it, such as "eac3", "A_AAC/MPEG4/LC" or "ec-3".
    pub codec: String,
    /// What the engine found out about it, such as "DTS-HD MA".
    pub profile: String,
    pub channels: i64,
    /// It has Dolby Atmos or DTS:X.
    pub has_height: bool,
    /// It comes from a file beside the film.
    pub is_separate: bool,
}

impl TrackSound {
    /// "Dolby TrueHD with Atmos, 7.1"
    pub fn words(&self) -> String {
        let sound = self.sound();
        if !self.is_separate { return sound }
        if sound.is_empty() { tr!("separate file") } else { format!("{sound}, {}", tr!("separate file")) }
    }

    /// The same with the mark of its makers. What comes from a file beside the film isn't in it.
    pub fn badge(&self) -> Option<FormatBadge> {
        let sound = self.sound();
        if self.is_unknown() { Some(FormatBadge::new(&sound)) } else if sound.is_empty() { None } else { Some(FormatBadge::of_sound(&self.format())) }
    }

    /// What the height in it is called.
    pub fn height(&self) -> &'static str { if self.is_dts() { "DTS:X" } else { "Dolby Atmos" } }

    pub fn format(&self) -> SoundFormat {
        let (is_dts, profile) = (self.is_dts(), self.profile.to_lowercase());
        let is_dts_x = is_dts && (self.has_height || profile.contains("dts:x"));
        let is_atmos = !is_dts && (self.has_height || profile.contains("atmos"));
        let height = if is_dts_x { Some(Height::DtsX) } else if is_atmos { Some(Height::Atmos) } else { None };
        SoundFormat { codec: self.kind(), height, speakers: self.channels }
    }

    fn sound(&self) -> String {
        if !self.is_unknown() { return self.format().words() }
        let (short, shape) = (self.short().to_uppercase(), self.format().shape());
        if shape.is_empty() { short } else { format!("{short}, {shape}") }
    }

    fn is_unknown(&self) -> bool { !self.short().is_empty() && self.kind().is_none() }

    fn short(&self) -> String {
        let short = self.codec.trim().to_lowercase();
        match short.strip_prefix("a_") { Some(short) => short.to_owned(), None => short }
    }

    fn is_dts(&self) -> bool { let short = self.short(); short.starts_with("dts") || short == "dca" }

    fn kind(&self) -> Option<Codec> {
        let (short, profile) = (self.short(), self.profile.to_uppercase());
        if short.starts_with("dts") || short == "dca" {
            if profile.contains("HRA") { return Some(Codec::DtsHDHRA) }
            return Some(if profile.contains("HD MA") || short.contains("lossless") { Codec::DtsHDMA } else { Codec::Dts });
        }
        if short.starts_with("pcm") || ["lpcm", "sowt", "twos", "in24", "in32"].contains(&short.as_str()) { return Some(Codec::Pcm) }
        if short.starts_with("aac") || short.starts_with("mp4a") { return Some(Codec::Aac) }
        Some(match short.as_str() {
            "eac3" | "ec-3" => Codec::DolbyDigitalPlus,
            "ac3" | "ac-3" => Codec::DolbyDigital,
            "ac4" | "ac-4" => Codec::DolbyAC4,
            "truehd" | "mlpa" | "mlp" => Codec::TrueHD,
            "flac" => Codec::Flac,
            "alac" => Codec::Alac,
            "opus" => Codec::Opus,
            "vorbis" => Codec::Vorbis,
            "mp3" | ".mp3" | "mpeg/l3" => Codec::Mp3,
            "mp2" | "mpeg/l2" => Codec::Mp2,
            _ => return None,
        })
    }
}
