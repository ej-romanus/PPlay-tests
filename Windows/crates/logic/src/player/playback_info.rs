//! What the player is doing right now, in words. For checking speed on a real device.

use super::battery_use::Heat;
use pplay_base::{dates, tr};

#[derive(Clone, Debug, PartialEq)]
pub struct InfoRow { pub name: String, pub value: String }

impl InfoRow { pub fn new(name: String, value: impl Into<String>) -> InfoRow { InfoRow { name, value: value.into() } } }

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackInfo { pub rows: Vec<InfoRow> }

/// What the engine says about the film, as `MPVStatsSnapshot` in the Swift app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EngineStats {
    pub video_codec: String,
    pub video_width: i64,
    pub video_height: i64,
    pub fps: f64,
    /// Empty for ordinary films.
    pub source_hdr: String,
    pub hwdec: String,
    pub active_vo: String,
    pub audio_codec: String,
    pub audio_channels: i64,
    pub dropped_frames: i64,
    pub total_gpu_pass_ms: f64,
    pub cache_seconds: f64,
}

/// What is the same for both players.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InfoOfAll {
    /// Until the first picture, and for the last skip, in seconds.
    pub opened: Option<f64>,
    pub skipped: Option<f64>,
    /// What the app takes, in bytes.
    pub memory: Option<u64>,
    pub battery: Option<String>,
    pub heat: Heat,
}

impl PlaybackInfo {
    /// What the player knows, and then what is the same for both players.
    pub fn new(mut rows: Vec<InfoRow>, all: InfoOfAll) -> PlaybackInfo {
        if let Some(opened) = all.opened { rows.push(InfoRow::new(tr!("First picture"), PlaybackInfo::time(opened))) }
        if let Some(skipped) = all.skipped { rows.push(InfoRow::new(tr!("Last skip"), PlaybackInfo::time(skipped))) }
        if let Some(memory) = all.memory { rows.push(InfoRow::new(tr!("Memory"), tr!("%@ MB", memory / 1_048_576))) }
        if let Some(battery) = all.battery { rows.push(InfoRow::new(tr!("Battery"), battery)) }
        rows.push(InfoRow::new(tr!("Device"), PlaybackInfo::heat(all.heat)));
        PlaybackInfo { rows }
    }

    pub fn rows(stats: &EngineStats) -> Vec<InfoRow> {
        let codec = first_word(&stats.video_codec);
        let range = if stats.source_hdr.is_empty() { "SDR" } else { &stats.source_hdr };
        let mut rows = vec![InfoRow::new(tr!("Player"), "mpv")];
        rows.extend(PlaybackInfo::picture(&codec, stats.video_width, stats.video_height, stats.fps, range));
        rows.extend([
            InfoRow::new(tr!("Decoding"), PlaybackInfo::decoder(&stats.hwdec)),
            InfoRow::new(tr!("Picture"), PlaybackInfo::output(&stats.active_vo)),
            InfoRow::new(tr!("Sound"), PlaybackInfo::sound(&stats.audio_codec, stats.audio_channels)),
            InfoRow::new(tr!("Dropped frames"), stats.dropped_frames.to_string()),
        ]);
        if stats.total_gpu_pass_ms > 0.0 && stats.fps > 0.0 {
            rows.push(InfoRow::new(tr!("Drawing"), tr!("%@ of %@ ms per frame", number(stats.total_gpu_pass_ms, 1), number(1000.0 / stats.fps, 1))));
        }
        rows.push(InfoRow::new(tr!("Downloaded ahead"), PlaybackInfo::time(stats.cache_seconds)));
        rows
    }

    pub fn picture(codec: &str, width: i64, height: i64, fps: f64, range: &str) -> [InfoRow; 3] {
        let of = |value: String| if width > 0 { value } else { tr!("Not started") };
        [
            InfoRow::new(tr!("Video"), of(format!("{codec} {width}×{height}"))),
            InfoRow::new(tr!("Frame rate"), of(tr!("%@ fps", number(fps, 3)))),
            InfoRow::new(tr!("Range"), of(range.to_owned())),
        ]
    }

    /// mpv's name for the decoder in use. "d3d11va" and "nvdec" are the hardware's on Windows, as "videotoolbox" is on a Mac.
    pub fn decoder(name: &str) -> String {
        match name {
            "" | "—" => tr!("Not started"),
            "no" => tr!("Software"),
            _ => match name.strip_suffix("-copy") {
                Some(hardware) if is_hardware(hardware) => tr!("Hardware, with a copy"),
                None if is_hardware(name) => tr!("Hardware"),
                _ => tr!("Software"),
            },
        }
    }

    /// mpv's name for the output in use.
    pub fn output(name: &str) -> String {
        match name {
            "avfoundation" => tr!("Straight from the decoder"),
            "" | "—" => tr!("Not started"),
            _ => tr!("Drawn by mpv"),
        }
    }

    /// "TRUEHD 7.1". mpv plays the height of Dolby Atmos and DTS:X as ordinary surround, so it doesn't say those.
    pub fn sound(codec: &str, channels: i64) -> String {
        let name = first_word(codec);
        if name.is_empty() || name == "—" { return tr!("None") }
        let shape = match channels {
            1 => tr!("Mono"),
            2 => tr!("Stereo"),
            6 => "5.1".into(),
            7 => "6.1".into(),
            8 => "7.1".into(),
            _ => return name,
        };
        format!("{name} {shape}")
    }

    pub fn heat(heat: Heat) -> String {
        match heat {
            Heat::Nominal => tr!("Cool"),
            Heat::Fair => tr!("Warm"),
            Heat::Serious => tr!("Hot"),
            Heat::Critical => tr!("Too hot"),
        }
    }

    pub fn time(seconds: f64) -> String { format!("{} s", number(seconds, 1)) }
}

fn is_hardware(name: &str) -> bool { ["videotoolbox", "d3d11va", "dxva2", "nvdec", "cuda", "vulkan"].contains(&name) }
fn first_word(text: &str) -> String { text.split(' ').find(|word| !word.is_empty()).unwrap_or("").to_uppercase() }
fn number(value: f64, digits: usize) -> String { dates::decimals(value, 0, digits) }
