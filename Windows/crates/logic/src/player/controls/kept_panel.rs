//! What the viewer once picked for this film or series, and starts with every time.

use crate::player::PictureLook;
use crate::player::look::{HDRLift, PictureShape};
use crate::player::tracks::{KeptDelay, TrackLabel, TrackName};
use pplay_base::{InWords, dates, tr};

/// What the viewer once picked for this film or series, and starts with every time. Each can be forgotten.
pub struct KeptPanel;

impl KeptPanel {
    pub fn track(label: &TrackLabel) -> String {
        if label.language.is_empty() && label.title.is_empty() { return tr!("As you picked") }
        TrackName::text(&label.title, if label.variant.as_deref() == Some("yue") { "yue" } else { &label.language }, "", 1)
    }

    pub fn picture(look: &PictureLook) -> String {
        let parts = [
            look.preset.map(|preset| preset.name()),
            (!look.colours.are_plain()).then(|| tr!("Colours")),
            (look.shape != PictureShape::Own).then(|| look.shape.name()),
            look.reduces_noise.then(|| tr!("Less noise")),
            look.upscales.map(|upscales| if upscales { tr!("Upscale cartoon") } else { tr!("Cartoon not upscaled") }),
            look.lift.map(|lift| match lift {
                HDRLift::Off => tr!("Not in HDR"),
                HDRLift::Release => lift.name(),
                _ => tr!("In HDR, %@", lift.name().in_sentence()),
            }),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    pub fn delay(delay: &KeptDelay) -> String {
        let seconds = dates::decimals(delay.seconds.abs(), 1, 1);
        if delay.seconds < 0.0 { tr!("%@ s earlier", seconds) } else { tr!("%@ s later", seconds) }
    }
}
