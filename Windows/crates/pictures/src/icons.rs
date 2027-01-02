//! The design's icons, from the Swift app's Look.xcassets, in any size.

use std::sync::Mutex;

use pplay_base::kept_enum;
use pplay_draw::Picture;

use crate::fit::{Part, fit};
use crate::memory::{Memory, hash};
use crate::source::Source;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

kept_enum!(
    /// The design's icons. They take the colour of the text around them.
    pub enum Icon {
        Airplay = "airplay", Back = "back", Bell = "bell", Bolt = "bolt", Calendar = "calendar", Calm = "calm", Camera = "camera", Cards = "cards",
        Chapters = "chapters", Check = "check", Clock = "clock", Close = "close", Cloud = "cloud", Code = "code", Contrast = "contrast", Doc = "doc",
        Down = "down", Drop = "drop", Eye = "eye", Eyeoff = "eyeoff", Film = "film", Fill = "fill", Gear = "gear", Globe = "globe", Grain = "grain",
        Grip = "grip", Hold = "hold", Home = "home", Info = "info", Library = "library", Link = "link", List = "list", Lock = "lock", Moon = "moon",
        More = "more", Motion = "motion", Next = "next", Palette = "palette", Pause = "pause", Picture = "picture", Pip = "pip", Play = "play",
        Plus = "plus", Puzzle = "puzzle", Refresh = "refresh", Repeat = "repeat", Right = "right", Rows = "rows", Saved = "saved", Search = "search",
        Send = "send", Skipback = "skipback", Skipforward = "skipforward", Sound = "sound", Soundoff = "soundoff", Speed = "speed", Star = "star",
        Stats = "stats", Subs = "subs", Sun = "sun", Thumbdown = "thumbdown", Thumbdownon = "thumbdownon", Thumbsup = "thumbsup",
        Thumbsupon = "thumbsupon", Thumbup = "thumbup", Thumbupon = "thumbupon", Trophy = "trophy", Turn = "turn", Tv = "tv", Up = "up",
        Updown = "updown", User = "user"
    }
);

impl Icon {
    /// As large as it goes in a square of so many points. Drawn in well under a millisecond the first time, and kept then, so a view may call this whenever
    /// it is drawn.
    pub fn picture(self, size: f64, scale: f64) -> Picture {
        icon(&format!("icon-{}", self.raw()), size, size, scale).expect("every icon is there, as a test makes sure")
    }
}

/// An icon, mark or other small picture by its name in the list, such as "icon-play" or "mark-dolby": as large as it goes in a box of so many points, and
/// never wider or higher than that. One that takes the colour of the text around it is a shape (`Picture::is_shape`).
pub fn icon(name: &str, width: f64, height: f64, scale: f64) -> Option<Picture> { draw(name, width * scale, height * scale, false) }

/// The same, filling the box however it has to be stretched, as PPlay's mark is drawn ("icon-markfront" over "icon-markback").
pub fn stretched(name: &str, width: f64, height: f64, scale: f64) -> Option<Picture> { draw(name, width * scale, height * scale, true) }

/// A few thousand of them have room in this.
static DRAWN: Mutex<Option<Memory<(usize, u32, u32), Picture>>> = Mutex::new(None);
const MOST: usize = 24 << 20;

fn draw(name: &str, width: f64, height: f64, fills: bool) -> Option<Picture> {
    let at = ICONS.binary_search_by_key(&name, |icon| icon.0).ok()?;
    let (_, is_shape, data) = ICONS[at];
    // The same for every box in which it comes out the same.
    let (wide, high) = proportions(at);
    let (width, height) = if fills { (width, height) } else { let fit = (width / wide).min(height / high); (wide * fit, high * fit) };
    if !(width > 0.0 && height > 0.0 && width <= 4096.0 && height <= 4096.0) { return None }
    let key = (at, width.round().max(1.0) as u32, height.round().max(1.0) as u32);
    let hash = hash(&key);
    if let Some(known) = DRAWN.lock().unwrap().as_mut().and_then(|drawn| drawn.get(hash, |other| *other == key)) { return Some(known) }
    let pixels = paint(data, key.1, key.2)?;
    let bytes = pixels.len();
    let picture = if is_shape { Picture::shape(key.1, key.2, pixels) } else { Picture::new(key.1, key.2, pixels) };
    let gone = DRAWN.lock().unwrap().get_or_insert_with(|| Memory::new(MOST)).put(hash, key, picture.clone(), bytes);
    drop(gone);
    Some(picture)
}

fn paint(data: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let source = Source::open(data)?;
    if let Some(pixels) = source.drawn(width, height) { return Some(pixels) }
    let whole = source.decode(1.0)?;
    fit(&whole, Part::all(&whole), width, height, false)
}

/// Each one's own size, read once.
fn proportions(at: usize) -> (f64, f64) {
    static KNOWN: Mutex<Vec<Option<(f64, f64)>>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap();
    if known.is_empty() { known.resize(ICONS.len(), None) }
    *known[at].get_or_insert_with(|| Source::open(ICONS[at].2).map_or((1.0, 1.0), |source| source.size()))
}
