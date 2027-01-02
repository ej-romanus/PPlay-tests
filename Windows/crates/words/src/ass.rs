//! libass through its C interface, as `ass/ass.h` of 0.17 has it, and small owners for what it gives.
//!
//! libass is a DLL that anybody may replace, and it has its own heap on Windows. So nothing is freed here that it made, and it never frees what was made here:
//! names that it gets from us are lent, and its own are put back before it cleans up. Structures are only read and changed in place, never copied whole, except
//! for events, whose size is fixed by the array they are in.

use std::ffi::{CStr, CString, c_char, c_int, c_longlong, c_uchar, c_void};
use std::ptr::{NonNull, null, null_mut};
use std::rc::Rc;

#[repr(C)]
pub(crate) struct Style {
    pub name: *mut c_char, pub font: *mut c_char, pub size: f64,
    /// Red, green, blue, and how much shows through.
    pub colour: u32, pub second_colour: u32, pub edge_colour: u32, pub back_colour: u32,
    pub bold: c_int, pub italic: c_int, pub underline: c_int, pub strike_out: c_int,
    /// 1 is as it was made.
    pub scale_x: f64, pub scale_y: f64, pub spacing: f64, pub angle: f64,
    pub border_style: c_int, pub edge: f64, pub shadow: f64,
    /// 1 to 3 from the left, and 4 more at the top or 8 more in the middle.
    pub alignment: c_int, pub margin_left: c_int, pub margin_right: c_int, pub margin_down: c_int,
    pub encoding: c_int, pub treat_fontname_as_pattern: c_int, pub blur: f64, pub justify: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Event {
    /// Milliseconds.
    pub start: c_longlong, pub duration: c_longlong,
    pub read_order: c_int, pub layer: c_int, pub style: c_int,
    pub name: *mut c_char, pub margin_left: c_int, pub margin_right: c_int, pub margin_down: c_int,
    pub effect: *mut c_char, pub text: *mut c_char,
    /// What libass keeps of where it stands.
    pub render_priv: *mut c_void,
}

#[repr(C)]
pub(crate) struct RawTrack {
    pub style_count: c_int, max_styles: c_int, pub event_count: c_int, max_events: c_int,
    styles: *mut Style, events: *mut Event, style_format: *mut c_char, event_format: *mut c_char,
    pub kind: c_int,
    pub across: c_int, pub down: c_int, timer: f64, pub wrap_style: c_int, scaled_border_and_shadow: c_int, kerning: c_int, language: *mut c_char,
    pub matrix: c_int, pub default_style: c_int,
    // More follows, which nobody needs here.
}
const KIND_ASS: c_int = 1;
/// The header says nothing of colours, or that they were made for standard definition.
pub(crate) const MATRIX_DEFAULT: c_int = 0;
pub(crate) const MATRIX_BT601_TV: c_int = 3;

#[repr(C)]
struct RawImage { w: c_int, h: c_int, stride: c_int, bitmap: *mut c_uchar, color: u32, dst_x: c_int, dst_y: c_int, next: *mut RawImage, kind: c_int }

pub(crate) mod force {
    use std::ffi::c_int;
    pub const SELECTIVE_FONT_SCALE: c_int = 1 << 1;
    pub const FONT_SIZE_FIELDS: c_int = 1 << 2;
    pub const FONT_NAME: c_int = 1 << 3;
    pub const COLOURS: c_int = 1 << 4;
    pub const BORDER: c_int = 1 << 6;
    pub const ALIGNMENT: c_int = 1 << 7;
    pub const BLUR: c_int = 1 << 11;
}
const SHAPING_COMPLEX: c_int = 1;
const FONTS_AUTODETECT: c_int = 1;
const FEATURES: [c_int; 3] = [1, 2, 3];        // brackets by the direction of the text, whole lines shaped at once, and breaks where Unicode has them

enum RawLibrary {}
enum RawRenderer {}
type Says = unsafe extern "C" fn(c_int, *const c_char, *mut c_void, *mut c_void);

unsafe extern "C" {
    fn ass_library_version() -> c_int;
    fn ass_library_init() -> *mut RawLibrary;
    fn ass_library_done(library: *mut RawLibrary);
    fn ass_set_extract_fonts(library: *mut RawLibrary, extract: c_int);
    fn ass_set_message_cb(library: *mut RawLibrary, says: Says, data: *mut c_void);
    fn ass_add_font(library: *mut RawLibrary, name: *const c_char, data: *const c_char, size: c_int);
    fn ass_renderer_init(library: *mut RawLibrary) -> *mut RawRenderer;
    fn ass_renderer_done(renderer: *mut RawRenderer);
    fn ass_set_frame_size(renderer: *mut RawRenderer, w: c_int, h: c_int);
    fn ass_set_storage_size(renderer: *mut RawRenderer, w: c_int, h: c_int);
    fn ass_set_shaper(renderer: *mut RawRenderer, level: c_int);
    fn ass_set_margins(renderer: *mut RawRenderer, top: c_int, bottom: c_int, left: c_int, right: c_int);
    fn ass_set_use_margins(renderer: *mut RawRenderer, uses: c_int);
    fn ass_set_font_scale(renderer: *mut RawRenderer, scale: f64);
    fn ass_set_hinting(renderer: *mut RawRenderer, hinting: c_int);
    fn ass_set_line_position(renderer: *mut RawRenderer, position: f64);
    fn ass_set_fonts(renderer: *mut RawRenderer, default_font: *const c_char, default_family: *const c_char, provider: c_int, config: *const c_char,
        update: c_int);
    fn ass_set_selective_style_override_enabled(renderer: *mut RawRenderer, bits: c_int);
    fn ass_set_selective_style_override(renderer: *mut RawRenderer, style: *mut Style);
    fn ass_render_frame(renderer: *mut RawRenderer, track: *mut RawTrack, now: c_longlong, change: *mut c_int) -> *mut RawImage;
    fn ass_new_track(library: *mut RawLibrary) -> *mut RawTrack;
    fn ass_track_set_feature(track: *mut RawTrack, feature: c_int, is_on: c_int) -> c_int;
    fn ass_free_track(track: *mut RawTrack);
    fn ass_alloc_style(track: *mut RawTrack) -> c_int;
    fn ass_free_event(track: *mut RawTrack, event: c_int);
    fn ass_process_codec_private(track: *mut RawTrack, data: *const c_char, size: c_int);
    fn ass_process_chunk(track: *mut RawTrack, data: *const c_char, size: c_int, start: c_longlong, duration: c_longlong);
    fn ass_flush_events(track: *mut RawTrack);
}

/// It takes words for a log as `printf` does. What they say of fonts that are missing helps nobody, so nothing looks at them.
unsafe extern "C" fn quiet(_: c_int, _: *const c_char, _: *mut c_void, _: *mut c_void) {}

/// 0x01705000 for 0.17.5.
pub fn version() -> i32 { unsafe { ass_library_version() } }

/// A text that C can read. Nothing comes after a zero.
pub(crate) fn text(from: &[u8]) -> CString { CString::new(from.split(|letter| *letter == 0).next().unwrap_or_default()).unwrap_or_default() }
/// # Safety
/// It has to be null, or to end with a zero and to live as long as what is made of it.
unsafe fn bytes<'a>(from: *const c_char) -> &'a [u8] { if from.is_null() { &[] } else { unsafe { CStr::from_ptr(from) }.to_bytes() } }

/// The fonts, for all that is drawn with them.
pub(crate) struct Library(NonNull<RawLibrary>);
impl Library {
    pub fn new() -> Option<Rc<Library>> {
        // SAFETY: nobody else has it yet, and `quiet` keeps to what the callback gets: `va_list` is one pointer wide as an argument on both systems.
        unsafe {
            let library = Library(NonNull::new(ass_library_init())?);
            ass_set_message_cb(library.0.as_ptr(), quiet, null_mut());
            ass_set_extract_fonts(library.0.as_ptr(), 1);
            Some(Rc::new(library))
        }
    }
    /// Copies it. Whoever draws already has to `use_fonts` again to find it.
    pub fn add_font(&self, name: &str, data: &[u8]) {
        let Ok(size) = c_int::try_from(data.len()) else { return };
        if size > 0 { unsafe { ass_add_font(self.0.as_ptr(), text(name.as_bytes()).as_ptr(), data.as_ptr().cast(), size) } }
    }
}
impl Drop for Library { fn drop(&mut self) { unsafe { ass_library_done(self.0.as_ptr()) } } }

/// One colour of some letters, or of what is around them.
pub(crate) struct Image<'a> {
    pub x: i32, pub y: i32, pub w: usize, pub h: usize, pub stride: usize,
    /// Red, green, blue, and how much shows through.
    pub colour: u32,
    /// How much each dot is covered. The last row may be shorter than the others.
    pub dots: &'a [u8],
}

pub(crate) struct Renderer { raw: NonNull<RawRenderer>, _library: Rc<Library> }
impl Renderer {
    pub fn new(library: &Rc<Library>) -> Option<Renderer> {
        unsafe {
            let raw = NonNull::new(ass_renderer_init(library.0.as_ptr()))?;
            ass_set_shaper(raw.as_ptr(), SHAPING_COMPLEX);
            ass_set_hinting(raw.as_ptr(), 0);
            Some(Renderer { raw, _library: library.clone() })
        }
    }
    /// Looks through every font there is, so once for all of them.
    /// - `family`: for what no other font has been named for.
    pub fn use_fonts(&mut self, family: &str) { unsafe { ass_set_fonts(self.raw.as_ptr(), null(), text(family.as_bytes()).as_ptr(), FONTS_AUTODETECT, null(),
        1) } }
    pub fn set_frame(&mut self, size: (i32, i32), film: (i32, i32), bars: [i32; 4], uses_bars: bool) {
        unsafe {
            ass_set_frame_size(self.raw.as_ptr(), size.0, size.1);
            ass_set_storage_size(self.raw.as_ptr(), film.0, film.1);
            ass_set_margins(self.raw.as_ptr(), bars[0], bars[1], bars[2], bars[3]);
            ass_set_use_margins(self.raw.as_ptr(), uses_bars as c_int);
        }
    }
    /// In hundredths of the height, from below.
    pub fn set_line_position(&mut self, position: f64) { unsafe { ass_set_line_position(self.raw.as_ptr(), position) } }
    pub fn set_font_scale(&mut self, scale: f64) { unsafe { ass_set_font_scale(self.raw.as_ptr(), scale) } }
    /// What of this style counts, whatever the lines themselves say.
    pub fn force(&mut self, bits: c_int, style: &mut Style) {
        // SAFETY: it copies the style and its names.
        unsafe { ass_set_selective_style_override_enabled(self.raw.as_ptr(), bits); ass_set_selective_style_override(self.raw.as_ptr(), style) }
    }

    /// Draws some events, which are not always the track's own. Those that are get back what libass keeps with them.
    /// - `wraps`: lines are broken where there is no room, whatever the file says.
    pub fn render(&mut self, track: &mut Track, events: &mut [Event], now: i64, wraps: bool) -> Vec<Image<'_>> {
        let mut all = Vec::new();
        if events.is_empty() { return all }
        // SAFETY: the track shows our events for the length of this call, and has its own again before anybody can look. libass makes or frees none while it
        // draws, and sizes of arrays are what they are. Its images live until it draws again, which needs this renderer as `&mut`.
        unsafe {
            let raw = track.raw.as_mut();
            let own = (raw.events, raw.event_count, raw.max_events, raw.wrap_style);
            (raw.events, raw.event_count, raw.max_events) = (events.as_mut_ptr(), events.len() as c_int, events.len() as c_int);
            if wraps { raw.wrap_style = 0 }
            let mut next: *const RawImage = ass_render_frame(self.raw.as_ptr(), raw, now, null_mut());
            (raw.events, raw.event_count, raw.max_events, raw.wrap_style) = own;
            while let Some(one) = next.as_ref() {
                next = one.next;
                if one.w <= 0 || one.h <= 0 || one.bitmap.is_null() || one.color & 0xFF == 0xFF { continue }
                let (w, h, stride) = (one.w as usize, one.h as usize, one.stride.max(one.w) as usize);
                all.push(Image { x: one.dst_x, y: one.dst_y, w, h, stride, colour: one.color,
                    dots: std::slice::from_raw_parts(one.bitmap, stride * (h - 1) + w) });
            }
        }
        all
    }
}
impl Drop for Renderer { fn drop(&mut self) { unsafe { ass_renderer_done(self.raw.as_ptr()) } } }

/// Styles and lines.
pub(crate) struct Track {
    raw: NonNull<RawTrack>, _library: Rc<Library>,
    /// What is lent to styles, each with what stood there before.
    lent: Vec<Lent>,
}
struct Lent { style: usize, is_font: bool, before: *mut c_char, now: CString }

impl Track {
    /// - `header`: what the file says before its first line.
    pub fn new(library: &Rc<Library>, header: &[u8]) -> Option<Track> {
        let mut track = Track { raw: NonNull::new(unsafe { ass_new_track(library.0.as_ptr()) })?, _library: library.clone(), lent: Vec::new() };
        unsafe { track.raw.as_mut().kind = KIND_ASS }
        track.read_header(header);
        Some(track)
    }
    pub fn read_header(&mut self, header: &[u8]) {
        // Some have zeros at their end, and libass wants to find one.
        let header = text(header);
        let size = header.as_bytes().len().min(c_int::MAX as usize) as c_int;
        if size > 0 { unsafe { ass_process_codec_private(self.raw.as_ptr(), header.as_ptr(), size) } }
    }
    pub fn raw(&self) -> &RawTrack { unsafe { self.raw.as_ref() } }
    pub fn raw_mut(&mut self) -> &mut RawTrack { unsafe { self.raw.as_mut() } }
    pub fn styles(&self) -> &[Style] { let raw = self.raw(); unsafe { slice(raw.styles, raw.style_count) } }
    pub fn style_mut(&mut self, place: usize) -> Option<&mut Style> {
        let raw = self.raw();
        if place < raw.style_count.max(0) as usize { unsafe { raw.styles.add(place).as_mut() } } else { None }
    }
    pub fn events(&self) -> &[Event] { let raw = self.raw(); unsafe { slice(raw.events, raw.event_count) } }
    pub fn event_mut(&mut self, place: usize) -> Option<&mut Event> {
        let raw = self.raw();
        if place < raw.event_count.max(0) as usize { unsafe { raw.events.add(place).as_mut() } } else { None }
    }
    pub fn name(&self, style: &Style) -> &[u8] { unsafe { bytes(style.name) } }
    pub fn font(&self, style: &Style) -> &[u8] { unsafe { bytes(style.font) } }
    pub fn text(&self, event: &Event) -> &[u8] { unsafe { bytes(event.text) } }
    pub fn effect(&self, event: &Event) -> &[u8] { unsafe { bytes(event.effect) } }

    /// "order,layer,style,name,left,right,vertical,effect,text". Says whether it was taken, which it isn't if there is one of that order already.
    pub fn add(&mut self, line: &[u8], start: i64, duration: i64) -> bool {
        let before = self.raw().event_count;
        let Ok(size) = c_int::try_from(line.len()) else { return false };
        // SAFETY: it copies so many letters.
        unsafe { ass_process_chunk(self.raw.as_ptr(), line.as_ptr().cast(), size, start, duration) }
        self.raw().event_count > before
    }
    pub fn clear(&mut self) { unsafe { ass_flush_events(self.raw.as_ptr()) } }
    /// Gives back what libass keeps with a line, so that it finds a new place for it.
    pub fn forget_place(&mut self, event: usize) {
        let Some(event) = self.event_mut(event) else { return };
        if event.render_priv.is_null() { return }
        let mut one = Event { start: 0, duration: 0, read_order: 0, layer: 0, style: 0, name: null_mut(), margin_left: 0, margin_right: 0, margin_down: 0,
            effect: null_mut(), text: null_mut(),
            render_priv: std::mem::replace(&mut event.render_priv, null_mut()) };
        // SAFETY: it frees what is in the event at that place of the track, which for a moment is one with nothing else in it.
        unsafe {
            let own = std::mem::replace(&mut self.raw.as_mut().events, &mut one);
            ass_free_event(self.raw.as_ptr(), 0);
            self.raw.as_mut().events = own;
        }
    }

    /// Another style, which moves all others to another place in memory. Lines ask for styles by name.
    pub fn add_style(&mut self, name: &[u8]) -> Option<usize> {
        // SAFETY: a new one is empty, without names.
        let place = usize::try_from(unsafe { ass_alloc_style(self.raw.as_ptr()) }).ok()?;
        self.lend(place, false, name);
        self.lend(place, true, b"");
        Some(place)
    }
    pub fn set_font(&mut self, style: usize, font: &[u8]) { self.lend(style, true, font) }
    fn lend(&mut self, style: usize, is_font: bool, what: &[u8]) {
        let now = text(what);
        let at = self.lent.iter().position(|one| one.style == style && one.is_font == is_font);
        if at.is_some_and(|at| self.lent[at].now == now) { return }
        let Some(to) = self.style_mut(style) else { return };
        let to = if is_font { &mut to.font } else { &mut to.name };
        let before = std::mem::replace(to, now.as_ptr().cast_mut());
        // The letters stay where they are when their owner moves into the list.
        match at { Some(at) => self.lent[at].now = now, None => self.lent.push(Lent { style, is_font, before, now }) }
    }
    /// As text from everywhere needs it.
    pub fn use_unicode(&mut self) { for feature in FEATURES { unsafe { ass_track_set_feature(self.raw.as_ptr(), feature, 1) }; } }
}
impl Drop for Track {
    fn drop(&mut self) {
        for one in std::mem::take(&mut self.lent) {
            if let Some(style) = self.style_mut(one.style) { if one.is_font { style.font = one.before } else { style.name = one.before } }
        }
        unsafe { ass_free_track(self.raw.as_ptr()) }
    }
}

/// # Safety
/// So many have to be there.
unsafe fn slice<'a, T>(from: *const T, count: c_int) -> &'a [T] {
    if from.is_null() || count <= 0 { &[] } else { unsafe { std::slice::from_raw_parts(from, count as usize) } }
}

/// A style of our own, for [`Renderer::force`]. The name has to outlive it.
pub(crate) fn empty_style(font: &CStr) -> Style {
    Style { name: null_mut(), font: font.as_ptr().cast_mut(), size: 0.0, colour: 0, second_colour: 0, edge_colour: 0, back_colour: 0, bold: 0, italic: 0,
        underline: 0, strike_out: 0, scale_x: 1.0,
        scale_y: 1.0, spacing: 0.0, angle: 0.0, border_style: 0, edge: 0.0, shadow: 0.0, alignment: 0, margin_left: 0, margin_right: 0, margin_down: 0,
            encoding: 0, treat_fontname_as_pattern: 0,
        blur: 0.0, justify: 0 }
}
