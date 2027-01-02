//! What kind of file a saved frame is.

use pplay_base::{Settings, kept_enum, tr};
use std::path::Path;

kept_enum!(
    pub enum PictureFormat { Png = "png", Jpeg = "jpeg", Heic = "heic", Tiff = "tiff" }
);

impl PictureFormat {
    /// Those that this device can write.
    pub fn known() -> &'static [PictureFormat] { super::device().picture_formats() }

    pub const KEY: &'static str = "FrameFormat";

    /// - `known`: those that this device can write, in the order of `ALL`.
    pub fn chosen(known: &[PictureFormat]) -> PictureFormat {
        Settings::text(PictureFormat::KEY).and_then(|raw| PictureFormat::from_raw(&raw)).filter(|format| known.contains(format)).unwrap_or(PictureFormat::Png)
    }
    pub fn choose(self) { Settings::set(PictureFormat::KEY, self.raw()) }

    /// The name of the file says which format it gets.
    pub fn of(file: &Path) -> Option<PictureFormat> {
        let ending = file.extension()?.to_str()?;
        PictureFormat::ALL.iter().copied().find(|format| format.ending().eq_ignore_ascii_case(ending))
    }

    pub fn name(self) -> String { self.raw().to_uppercase() }
    pub fn ending(self) -> &'static str { if self == PictureFormat::Jpeg { "jpg" } else { self.raw() } }

    /// What it is good for, for the menu.
    pub fn note(self, of_hdr: bool) -> String {
        match self {
            PictureFormat::Heic if of_hdr => tr!("Keeps the film’s HDR"),
            PictureFormat::Png => tr!("Exactly the frame"),
            PictureFormat::Jpeg => tr!("Opens everywhere"),
            PictureFormat::Heic => tr!("The smallest file"),
            PictureFormat::Tiff => tr!("For editing"),
        }
    }

    /// Nobody sees the difference at this one. `None` where every dot stays as it is. TIFF does too, and yet gets smaller with LZW.
    pub fn quality(self) -> Option<f64> { matches!(self, PictureFormat::Jpeg | PictureFormat::Heic).then_some(0.95) }
}
