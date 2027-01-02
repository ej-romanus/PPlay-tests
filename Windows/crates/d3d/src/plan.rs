//! From a scene to what a graphics card gets: one long list of boxes of whole pixels, each with the numbers its pixels are worked out from.
//! Nothing here knows Direct3D.
//!
//! Groups are drawn first, those of one depth beside each other into one texture, so that a page with many of them still needs few draws. The
//! innermost come first. Groups that are only pale, and whose things don't lie over each other, need no texture at all.

use std::hash::Hasher;
use std::rc::Rc;
use std::sync::Arc;

use pplay_draw::text::GlyphRun;
use pplay_draw::{Color, Corners, Fill, Group, Path, Picture, Point, Rect, Round, Scene, Step, Stop, What, Xf};
use rustc_hash::{FxHashMap, FxHasher};

use crate::atlas::{Atlases, Found, Name, Place};
use crate::bend::half;
use crate::masks::{Crew, Job, Strike, outline};
use crate::shelves::Shelves;

/// A box of whole pixels: left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cut { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

impl Cut {
    pub const NONE: Cut = Cut { left: 0, top: 0, right: 0, bottom: 0 };
    const ALL: Cut = Cut { left: -32000, top: -32000, right: 32000, bottom: 32000 };
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Cut { Cut { left, top, right, bottom } }
    /// Every pixel that a box touches, unless by less than can be seen.
    #[inline]
    fn around(area: Rect) -> Cut {
        // All above nothing, so that leaving out the rest of a number is always the same way.
        let down = |value: f64| (value + 32768.02).clamp(768.0, 64768.0) as i32 - 32768;
        let up = |value: f64| 32768 - (32768.02 - value).clamp(768.0, 64768.0) as i32;
        Cut { left: down(area.x), top: down(area.y), right: up(area.max_x()), bottom: up(area.max_y()) }
    }
    #[inline]
    pub fn and(self, other: Cut) -> Cut {
        Cut { left: self.left.max(other.left), top: self.top.max(other.top), right: self.right.min(other.right), bottom: self.bottom.min(other.bottom) }
    }
    /// An empty one counts for nothing.
    pub fn or(self, other: Cut) -> Cut {
        if self.is_empty() { return other }
        if other.is_empty() { return self }
        Cut { left: self.left.min(other.left), top: self.top.min(other.top), right: self.right.max(other.right), bottom: self.bottom.max(other.bottom) }
    }
    pub fn grow(self, by: i32) -> Cut { Cut { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by } }
    #[inline]
    pub fn is_empty(self) -> bool { self.right <= self.left || self.bottom <= self.top }
    pub fn width(self) -> u32 { (self.right - self.left).max(0) as u32 }
    pub fn height(self) -> u32 { (self.bottom - self.top).max(0) as u32 }
    #[inline]
    fn holds(self, other: Cut) -> bool { other.left >= self.left && other.top >= self.top && other.right <= self.right && other.bottom <= self.bottom }
    #[inline]
    fn packed(self) -> [u32; 2] { [self.left as u16 as u32 | (self.top as u16 as u32) << 16, self.right as u16 as u32 | (self.bottom as u16 as u32) << 16] }
    fn unpacked(quad: [u32; 2]) -> Cut {
        let (low, high) = (|value: u32| value as i16 as i32, |value: u32| (value >> 16) as i16 as i32);
        Cut::new(low(quad[0]), high(quad[0]), low(quad[1]), high(quad[1]))
    }
}

/// As in `scene.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Thing {
    pub way: [f32; 4],
    pub from: [f32; 2],
    pub quad: [u32; 2],
    pub area: [f32; 4],
    pub corners: [f32; 4],
    pub color: [u32; 2],
    pub small: u32,
    pub kind: u32,
    pub extra: [f32; 4],
}

impl Thing {
    /// One colour everywhere, already multiplied with its opacity.
    pub fn ground(size: (u32, u32), color: [f32; 4]) -> Thing {
        Thing {
            way: [1.0, 0.0, 0.0, 1.0], quad: [0, size.0 | size.1 << 16], area: [0.0, 0.0, size.0 as f32, size.1 as f32],
            color: [share(color[0]) | share(color[1]) << 16, share(color[2]) | share(color[3]) << 16], ..Thing::default()
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuClip { pub way: [f32; 4], pub from: [f32; 2], pub kind: u32, pub parent: u32, pub area: [f32; 4], pub corners: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuStop { pub color: [f32; 4], pub at: f32, pub room: [f32; 3] }

const BOX: u32 = 0;
const SHADOW: u32 = 1;
const MASK: u32 = 2;
const PICTURE: u32 = 3;
const GROUP: u32 = 4;
const UNEVEN: u32 = 8;
const CIRCULAR: u32 = 64;
const TINTED: u32 = 128;
const CLIP_ROUND: u32 = 1;
const CLIP_CIRCULAR: u32 = 2;
const CLIP_MASK: u32 = 4;
const CLIP_UNEVEN: u32 = 8;

/// What a pixel shader can look at while it draws one thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Texture { Picture(u64), /// The groups of one depth, and which of its textures.
    Groups(u16, u16), Blurred(u16), Film }

pub const TEXTURES: usize = 16;

/// Things that are drawn together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draw { pub first: u32, pub count: u32, /// They take away what is there.
    pub is_hole: bool, /// In [`Pass::textures`].
    pub textures: (u32, u32) }

/// Everything that is drawn into one texture.
#[derive(Default)]
pub struct Pass {
    pub things: Vec<Thing>,
    /// For each of them how far the texture's pixels are from the screen's.
    pub origins: Vec<[i16; 2]>,
    pub draws: Vec<Draw>,
    pub textures: Vec<Texture>,
    shelves: Option<Shelves>,
    /// How large the texture is.
    pub size: (u32, u32),
}

impl Pass {
    fn clear(&mut self) { self.things.clear(); self.origins.clear(); self.draws.clear(); self.textures.clear(); self.shelves = None; self.size = (0, 0) }
    fn is_same(&self, other: &Pass) -> bool {
        self.size == other.size
            && self.draws == other.draws
            && self.textures == other.textures
            && self.origins == other.origins
            && bytes(&self.things) == bytes(&other.things)
    }
}

/// A group that becomes soft after its texture was drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blur {
    pub depth: u16, pub page: u16,
    /// The group in its texture, and how far its mask is from it.
    pub inside: Cut, pub mask: Option<(i32, i32)>,
    /// How far the blur reaches out of it, in pixels.
    pub reach: i32,
    pub deviation: f64,
    /// How many pixels side by side become one.
    pub smaller: u32,
    /// How large the texture for it is.
    pub canvas: (u32, u32),
}

impl Blur {
    /// Of what comes out of it.
    pub fn size(&self) -> (u32, u32) {
        let all = self.inside.grow(self.reach);
        (all.width().div_ceil(self.smaller), all.height().div_ceil(self.smaller))
    }
}

/// What lies where the film is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FilmIs { /// In a plane of its own behind the window's, so there is a hole here.
    #[default] Behind, /// A texture of this size in pixels.
    Texture(u32, u32), Missing }

/// Which edges are moved onto whole pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Snap {
    /// All of upright boxes that are as large as in the page's points. They are sharp on displays whose scale is no whole number too.
    #[default] All,
    /// Only those that are nearly there.
    Near,
}

pub trait Pictures {
    /// Whether a picture's texture is there. If not, it will be later.
    fn is_ready(&mut self, picture: &Picture) -> bool;
}

/// What is different from the picture before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// `None` when everything has to be drawn.
    pub part: Option<Cut>,
    pub groups: bool,
}

/// All of one picture of the window.
#[derive(Default)]
pub struct Plan {
    /// By depth. The first is the window.
    pub depths: Vec<Vec<Pass>>,
    pub blurs: Vec<Blur>,
    pub clips: Vec<GpuClip>,
    pub stops: Vec<GpuStop>,
    /// What covers all of the window, with nothing behind it.
    pub background: [f32; 4],
    /// Something of the window's own is seen, and not only the film.
    pub shows: bool,
    size: (u32, u32),
    age: u32,
}

impl Plan {
    fn clear(&mut self) {
        for depth in &mut self.depths { for pass in depth { pass.clear() } }
        self.blurs.clear();
        self.clips.clear();
        self.clips.push(GpuClip::default());
        self.stops.clear();
        self.background = [0.0; 4];
        self.shows = false;
    }

    fn pass(&mut self, depth: usize, page: usize) -> &mut Pass {
        if self.depths.len() <= depth { self.depths.resize_with(depth + 1, Vec::new) }
        let pages = &mut self.depths[depth];
        if pages.len() <= page { pages.resize_with(page + 1, Pass::default) }
        &mut pages[page]
    }

    pub fn change(&self, before: &Plan) -> Change {
        let whole = Cut::new(0, 0, self.size.0 as i32, self.size.1 as i32);
        let all = Change { part: None, groups: true };
        if self.size != before.size || self.age != before.age || bytes(&self.clips) != bytes(&before.clips) || bytes(&self.stops) != bytes(&before.stops) {
            return all;
        }
        let (Some(new), Some(old)) = (self.depths.first().and_then(|depth| depth.first()), before.depths.first().and_then(|depth| depth.first())) else {
            return all;
        };
        let used = |plan: &Plan| plan.depths.iter().skip(1).map(|depth| depth.iter().filter(|pass| !pass.things.is_empty()).count()).sum::<usize>();
        let groups = used(self) != used(before) || self.blurs != before.blurs
            || self.depths.iter().skip(1).zip(before.depths.iter().skip(1)).any(|(new, old)| new.iter().zip(old).any(|(new, old)| !new.is_same(old)));
        let all = Change { part: None, groups };
        if self.background != before.background || new.textures != old.textures || new.draws.len() != old.draws.len() { return all }
        if new.draws.iter().zip(&old.draws).any(|(new, old)| new.is_hole != old.is_hole || new.textures != old.textures) { return all }
        let same = |new: &&Thing, old: &&Thing| bytes(std::slice::from_ref(*new)) == bytes(std::slice::from_ref(*old));
        let (ahead, behind) = if bytes(&new.things) == bytes(&old.things) { (new.things.len(), 0) } else {
            let ahead = new.things.iter().zip(&old.things).take_while(|(new, old)| same(new, old)).count();
            (ahead, new.things[ahead..].iter().rev().zip(old.things[ahead..].iter().rev()).take_while(|(new, old)| same(new, old)).count())
        };
        let mut part = Cut::NONE;
        for pass in [new, old] {
            for thing in &pass.things[ahead..pass.things.len() - behind] { part = part.or(Cut::unpacked(thing.quad)) }
            if groups { for thing in pass.things.iter().filter(|thing| thing.kind & 7 == GROUP) { part = part.or(Cut::unpacked(thing.quad)) } }
        }
        Change { part: Some(part.and(whole)), groups }
    }

    pub fn thing_count(&self) -> usize { self.depths.iter().flatten().map(|pass| pass.things.len()).sum() }
    pub fn draw_count(&self) -> usize { self.depths.iter().flatten().map(|pass| pass.draws.len()).sum() }
}

/// What lies in memory, for the graphics card and for comparing.
pub fn bytes<T: Copy>(of: &[T]) -> &[u8] {
    // SAFETY: the types used here are `repr(C)` and made of numbers of 32 or 16 bits without gaps, so every byte is a value.
    unsafe { std::slice::from_raw_parts(of.as_ptr() as *const u8, std::mem::size_of_val(of)) }
}

/// What is known of a clip and all it lies in.
#[derive(Clone, Copy)]
struct Known {
    /// What they leave at most.
    cut: Cut,
    /// The first of them that cuts through pixels, 0 for none.
    soft: u32,
    /// For such a one: what it leaves whole.
    inner: Cut,
    /// The number in the list for the graphics card, and for which outer clip that is.
    made: (u32, u32),
}

/// Where a group begins: where it ends, where what masks it begins (0 without), and how many things are right in it.
#[derive(Clone, Copy, Default)]
struct Span { end: u32, mask: u32, count: u32 }

/// Where things are drawn at the moment.
#[derive(Clone, Copy)]
struct Here {
    depth: usize, page: usize, origin: [i16; 2],
    /// Nothing outside of this is needed.
    seen: Cut,
    /// The clip that cuts all of the group already, and the first of those it lies in that cuts through pixels.
    outer: u32, outer_soft: u32,
    /// How opaque everything is, for groups that need no texture.
    opacity: f32,
}

/// The way from a thing's points to the screen, and back.
#[derive(Clone, Copy)]
struct Way {
    of: Xf,
    is_straight: bool,
    /// From points to the thing's own pixels. For a straight one these are the screen's.
    own: Xf,
    /// From there to the screen.
    on: Xf,
    way: [f32; 4],
    from: [f32; 2],
    /// Pixels for each point.
    scale: f64,
    /// It is as large as in the page's points.
    is_plain: bool,
    /// Something upright that is stretched more to one side than to the other.
    is_stretched: bool,
    /// The thing's own pixels aren't as large as the screen's everywhere.
    is_uneven: bool,
}

impl Way {
    /// From points to the thing's own pixels, which never turns anything.
    #[inline(always)]
    fn rect(&self, area: Rect) -> Rect {
        let Xf { a, d, e, f, .. } = self.own;
        Rect { x: area.x * a + e, y: area.y * d + f, w: area.w * a, h: area.h * d }
    }

    /// The pixels of the screen that something touches.
    #[inline(always)]
    fn cut(&self, area: Rect) -> Cut { Cut::around(if self.is_straight { area } else { self.on.rect(area) }) }

    /// - `all`: from points to the screen.
    fn turned(of: Xf, all: Xf, scale: f64) -> Option<Way> {
        let own = Xf::scaled(scale, scale);
        let on = all.then_in(Xf::scaled(1.0 / scale, 1.0 / scale));
        let back = on.inverse()?;
        let is_uneven = (on.a.hypot(on.b) - 1.0).abs() > 2e-3 || (on.c.hypot(on.d) - 1.0).abs() > 2e-3;
        Some(Way {
            of,
            is_straight: false,
            own,
            on,
            way: [back.a as f32, back.b as f32, back.c as f32, back.d as f32],
            from: [back.e as f32, back.f as f32],
            scale,
            is_plain: false,
            is_stretched: false,
            is_uneven,
        })
    }

    /// The same as if it were turned, for what has to keep its shape while it is stretched: letters, and round corners, which aren't round then.
    fn even(self) -> Way { if self.is_stretched { Way::turned(self.of, self.own, self.scale).unwrap_or(self) } else { self } }
}

/// Something that gets its place once its mask was made.
struct Waiting { job: u32, to: To, foot: [f32; 2], by: f32, seen: Cut, on: Option<Xf> }
enum To { Thing { depth: u32, page: u32, at: u32 }, Clip(u32) }

pub struct Planner {
    pub atlases: Atlases,
    pub snap: Snap,
    /// Something was drawn from a mask of another size, because its size changes at the moment. Once it stays, it should be drawn once more.
    pub is_unfinished: bool,
    crew: Crew,
    now: u32,
    known: Vec<Known>,
    spans: Vec<Span>,
    strikes: FxHashMap<(u64, u32, u32, u32), (u32, Arc<Strike>)>,
    /// Sizes that things were drawn in lately: in which picture last, and whether in the one before that too.
    sizes: FxHashMap<u32, (u32, bool)>,
    jobs: Vec<Job>,
    names: Vec<Name>,
    waiting: Vec<Waiting>,
    /// Where the stops of a gradient are that was there before.
    gradients: Vec<(*const Stop, u32, u32)>,
    way: Option<Way>,
    size: (u32, u32),
    /// Groups that are seen as one picture: where that lies, and from which texture it comes.
    together: Vec<(usize, usize, usize, Texture)>,
    /// How large the textures of groups and of blurred ones were the last time, by depth and number.
    canvases: FxHashMap<(u16, u16), (u32, u32)>,
}

/// As large as the last time, if that fits and is not far too much. Otherwise a little larger than needed, because most things that change
/// their size do so step by step.
fn canvas(before: &mut (u32, u32), size: (u32, u32)) -> (u32, u32) {
    let (width, height) = (size.0.max(1).next_multiple_of(64), size.1.max(1).next_multiple_of(64));
    let fits = before.0 >= width && before.1 >= height && before.0 as u64 * before.1 as u64 <= width as u64 * height as u64 * 4 + 65536;
    if !fits { *before = (width, height) }
    *before
}

/// A letter as large as this is drawn as an outline.
const LARGEST: f64 = 160.0;
/// Pictures up to this size go into an atlas.
const SMALL: u32 = 160;

/// Without asking a library, as the one of the language does where a processor might be very old. A half goes up, also below nothing.
#[inline(always)]
fn floor(value: f64) -> f64 { let whole = value as i64 as f64; if whole > value { whole - 1.0 } else { whole } }
#[inline(always)]
fn round(value: f64) -> f64 { floor(value + 0.5) }
#[inline(always)]
fn snapped(value: f64) -> f64 { let whole = round(value); if (value - whole).abs() < 0.02 { whole } else { value } }
fn floats(area: Rect) -> [f32; 4] { [area.x as f32, area.y as f32, area.max_x() as f32, area.max_y() as f32] }
fn reach(deviation: f64) -> i32 { (deviation * 3.0).ceil() as i32 + 1 }
fn share(value: f32) -> u32 { (value.clamp(0.0, 1.0) * 65535.0 + 0.5) as u32 }

fn packed(color: Color, opacity: f32) -> [u32; 2] {
    let a = color.a.clamp(0.0, 1.0) * opacity.min(1.0);
    let part = |value: f32| share(value.clamp(0.0, 1.0) * a);
    [part(color.r) | part(color.g) << 16, part(color.b) | share(a) << 16]
}

impl Planner {
    pub fn new() -> Planner {
        Planner {
            atlases: Atlases::new(),
            snap: Snap::All,
            is_unfinished: false,
            crew: Crew::default(),
            now: 0,
            known: Vec::new(),
            spans: Vec::new(),
            strikes: FxHashMap::default(),
            sizes: FxHashMap::default(), jobs: Vec::new(), names: Vec::new(), waiting: Vec::new(), gradients: Vec::new(), way: None, size: (0, 0),
            together: Vec::new(), canvases: FxHashMap::default(),
        }
    }

    /// The atlases are empty again, because their textures are gone.
    pub fn renew(&mut self) {
        let age = self.atlases.age + 1;
        self.atlases = Atlases::new();
        self.atlases.age = age;
    }

    /// Works out everything for a target of this size in pixels.
    pub fn make(&mut self, scene: &Scene, size: (u32, u32), film: FilmIs, pictures: &mut dyn Pictures, plan: &mut Plan) {
        plan.clear();
        plan.pass(0, 0).size = size;
        plan.size = size;
        self.size = size;
        self.now = self.now.wrapping_add(1);
        self.atlases.begin();
        self.is_unfinished = false;
        self.gradients.clear();
        self.way = None;
        if self.now.is_multiple_of(256) { let now = self.now; self.sizes.retain(|_, (seen, _)| now.wrapping_sub(*seen) < 2) }
        self.find_spans(scene);
        self.find_clips(scene, plan);
        let whole = Cut::new(0, 0, size.0.min(16384) as i32, size.1.min(16384) as i32);
        let here = Here { depth: 0, page: 0, origin: [0, 0], seen: whole, outer: 0, outer_soft: 0, opacity: 1.0 };
        Maker { planner: self, scene, film, pictures, plan }.some(0, scene.items.len(), here);
        self.finish(plan);
        self.place_groups(plan);
        plan.age = self.atlases.age;
        plan.shows = plan.background[3] > 0.0 || plan.depths[0][0].draws.iter().any(|draw| !draw.is_hole && draw.count > 0);
    }

    /// Now that all groups have their places, it is known how large the textures are.
    fn place_groups(&mut self, plan: &mut Plan) {
        for (depth, passes) in plan.depths.iter_mut().enumerate().skip(1) {
            for (page, pass) in passes.iter_mut().enumerate().filter(|(_, pass)| pass.size != (0, 0)) {
                pass.size = canvas(self.canvases.entry((depth as u16, page as u16)).or_default(), pass.size)
            }
        }
        for (number, blur) in plan.blurs.iter_mut().enumerate() { blur.canvas = canvas(self.canvases.entry((0, number as u16)).or_default(), blur.size()) }
        for (depth, page, at, texture) in self.together.drain(..) {
            let size = match texture {
                Texture::Blurred(number) => plan.blurs[number as usize].canvas,
                Texture::Groups(depth, page) => plan.depths[depth as usize][page as usize].size,
                _ => continue,
            };
            let thing = &mut plan.depths[depth][page].things[at];
            let (across, down) = (1.0 / size.0 as f32, 1.0 / size.1 as f32);
            thing.extra = [thing.extra[0] * across, thing.extra[1] * down, thing.extra[2] * across, thing.extra[2] * down];
            (thing.corners[0], thing.corners[1]) = (thing.corners[0] * across, thing.corners[1] * down);
        }
    }

    fn find_spans(&mut self, scene: &Scene) {
        self.spans.clear();
        self.spans.resize(scene.items.len(), Span::default());
        let mut open: Vec<usize> = Vec::new();
        for (at, item) in scene.items.iter().enumerate() {
            match item.what {
                What::Begin(_) => { if let Some(outer) = open.last() { self.spans[*outer].count += 1 } open.push(at) }
                What::Mask => if let Some(outer) = open.last() { let span = &mut self.spans[*outer]; if span.mask == 0 { span.mask = at as u32 } },
                What::End => if let Some(begin) = open.pop() { self.spans[begin].end = at as u32 },
                _ => if let Some(outer) = open.last() { self.spans[*outer].count += 1 },
            }
        }
        // One without an end goes on to the last thing.
        for begin in open { self.spans[begin].end = scene.items.len() as u32 }
    }

    fn find_clips(&mut self, scene: &Scene, plan: &mut Plan) {
        self.known.clear();
        for (at, clip) in scene.clips.iter().enumerate() {
            if at == 0 { self.known.push(Known { cut: Cut::ALL, soft: 0, inner: Cut::ALL, made: (0, 0) }); continue }
            // What it lies in comes before it.
            let outer = self.known.get(clip.parent as usize).copied().unwrap_or(self.known[0]);
            let way = self.way(scene, clip.xf);
            let nothing = Known { cut: Cut::NONE, soft: 0, inner: Cut::NONE, made: (0, 0) };
            let Some(way) = way else { self.known.push(nothing); continue };
            let area = clip.path.as_ref().map_or(clip.area, |path| path.bounds());
            if area.is_empty() { self.known.push(nothing); continue }
            let corners = clip.corners.within(area.size());
            let edges = self.edges(&way, area);
            let bounds = way.cut(edges);
            let is_whole = [edges.x, edges.y, edges.max_x(), edges.max_y()].iter().all(|edge| edge.fract() == 0.0);
            let is_soft = clip.path.is_some() || !corners.is_none() || !way.is_straight || !is_whole;
            let inner = if clip.path.is_some() || !way.is_straight { Cut::NONE } else {
                // Without the corners, as if they were square.
                let most = corners.top_leading.max(corners.top_trailing).max(corners.bottom_trailing).max(corners.bottom_leading) * way.scale;
                let whole =
                    Cut { left: edges.x.ceil() as i32, top: edges.y.ceil() as i32, right: edges.max_x().floor() as i32, bottom: edges.max_y().floor() as i32 };
                let bend = (most * 0.47).ceil() as i32;
                Cut { left: whole.left + bend, top: whole.top + bend, right: whole.right - bend, bottom: whole.bottom - bend }
            };
            self.known.push(Known { cut: bounds.and(outer.cut), soft: if is_soft { at as u32 } else { outer.soft }, inner, made: (0, 0) });
        }
        if self.known.is_empty() { self.known.push(Known { cut: Cut::ALL, soft: 0, inner: Cut::ALL, made: (0, 0) }) }
        plan.clips.reserve(scene.clips.len());
    }

    fn way(&mut self, scene: &Scene, xf: Xf) -> Option<Way> {
        if let Some(way) = self.way && way.of == xf { return Some(way) }
        let all = Xf::scaled(scene.scale, scene.scale).then_in(xf);
        let scale = all.scale();
        if !scale.is_finite() || scale < 1e-6 || !all.e.is_finite() || !all.f.is_finite() { return None }
        let little = 1e-9 * scale;
        let is_straight = all.b.abs() < little && all.c.abs() < little && all.a > 0.0 && all.d > 0.0;
        let way = if is_straight {
            let all = Xf { b: 0.0, c: 0.0, ..all };
            Way {
                of: xf,
                is_straight,
                own: all,
                on: Xf::ID,
                way: [1.0, 0.0, 0.0, 1.0],
                from: [0.0; 2],
                scale,
                is_plain: (xf.a - 1.0).abs() < 1e-9 && (xf.d - 1.0).abs() < 1e-9,
                  is_stretched: (all.a - all.d).abs() > 2e-3 * scale, is_uneven: false }
        } else {
            Way::turned(xf, all, scale)?
        };
        self.way = Some(way);
        Some(way)
    }

    /// Where a box's edges are, in the thing's own pixels.
    #[inline]
    fn edges(&self, way: &Way, area: Rect) -> Rect {
        let area = way.rect(area);
        if !way.is_straight { return area }
        let (left, top, right, bottom) = (area.x, area.y, area.max_x(), area.max_y());
        let (left, top, right, bottom) = if self.snap == Snap::All && way.is_plain {
            // One that is thinner than a pixel stays as thin, which makes it pale, and lies in one pixel rather than in two.
            let pair = |from: f64, to: f64| if to - from >= 0.98 { (round(from), round(to)) } else {
                let first = floor(from + 0.02);
                let first = if to > first + 1.02 { round(to) - (to - from) } else { snapped(from) };
                (first, first + (to - from))
            };
            let ((left, right), (top, bottom)) = (pair(left, right), pair(top, bottom));
            (left, top, right, bottom)
        } else { (snapped(left), snapped(top), snapped(right), snapped(bottom)) };
        Rect { x: left, y: top, w: right - left, h: bottom - top }
    }

    /// How large masks for something of this size are made: in the size it has, if it stays. While it grows or shrinks they are made once and
    /// then stretched, because a new one for every picture of the movement would be far too much.
    fn mask_scale(&mut self, scene: &Scene, way: &Way) -> f64 {
        if way.is_plain { return scene.scale }
        let by = way.scale / scene.scale;
        let key = ((by * 2048.0).round()).min(4e9) as u32;
        let rounded = key as f64 / 2048.0 * scene.scale;
        if key == 2048 { return scene.scale }
        let now = self.now;
        let (seen, stays) = self.sizes.entry(key).or_insert((now, false));
        if *seen != now { (*seen, *stays) = (now, now.wrapping_sub(*seen) == 1) }
        if *stays && key > 0 { return rounded }
        self.is_unfinished = true;
        if (0.5..=1.3).contains(&by) { scene.scale } else { scene.scale * 2f64.powf(by.log2().ceil()) }
    }

    fn strike(&mut self, run: &GlyphRun, size: f32, bolder: f32) -> (u32, Arc<Strike>) {
        let count = self.strikes.len() as u32;
        self.strikes
            .entry((run.font.id, size.to_bits(), bolder.to_bits(), run.leans.to_bits()))
            .or_insert_with(|| (count, Arc::new(Strike::new(&run.font, size, bolder, run.leans))))
            .clone()
    }

    /// A mask that is there, or is made at the end of this picture.
    fn mask(&mut self, name: Name, job: impl FnOnce() -> Option<Job>) -> Found {
        if let Some(found) = self.atlases.find(name) { return found }
        let Some(job) = job() else { return self.atlases.put(name, None) };
        let number = self.jobs.len() as u32;
        self.jobs.push(job);
        self.names.push(name);
        self.atlases.is_coming(name, number);
        Found::Coming(number)
    }

    /// Makes all masks that are missing, and gives those that waited for them their places.
    fn finish(&mut self, plan: &mut Plan) {
        if self.jobs.is_empty() { return }
        let masks = self.crew.make(std::mem::take(&mut self.jobs));
        let found: Vec<Found> = self.names.drain(..).zip(masks).map(|(name, mask)| self.atlases.put(name, mask)).collect();
        for waiting in self.waiting.drain(..) {
            let place = match found[waiting.job as usize] { Found::At(place) => Some(place), _ => None };
            match waiting.to {
                To::Thing { depth, page, at } => {
                    let thing = &mut plan.depths[depth as usize][page as usize].things[at as usize];
                    match place {
                        Some(place) if thing.kind & 7 == PICTURE => set_small_picture(thing, place),
                        Some(place) => set_mask(thing, place, waiting.foot, waiting.by, waiting.seen, waiting.on.as_ref()),
                        None => thing.quad = [0, 0],
                    }
                }
                To::Clip(at) => set_clip_mask(&mut plan.clips[at as usize], place, waiting.foot, waiting.by),
            }
        }
    }
}

/// Puts a thing where its mask is seen.
/// - `foot`: of the letter or the outline, in the thing's own pixels.
/// - `by`: how much larger it is drawn than it was made.
/// - `on`: to the screen, for turned ones.
#[inline]
fn set_mask(thing: &mut Thing, place: Place, foot: [f32; 2], by: f32, seen: Cut, on: Option<&Xf>) {
    let (left, top, width, height) = (place.left as f32, -(place.top as f32), place.width as f32, place.height as f32);
    let quad = if by == 1.0 && on.is_none() && foot[0].fract() == 0.0 && foot[1].fract() == 0.0 {
        // Pixel on pixel.
        let (x, y) = (foot[0] + left, foot[1] + top);
        thing.area = [x, y, x + width, y + height];
        thing.corners = [place.x as f32, place.y as f32, 1.0, 1.0];
        Cut { left: x as i32, top: y as i32, right: (x + width) as i32, bottom: (y + height) as i32 }
    } else {
        // With the empty pixels around it, so that its edges are as soft as the rest.
        let (x, y) = (foot[0] + (left - 1.0) * by, foot[1] + (top - 1.0) * by);
        thing.area = [x, y, x + (width + 2.0) * by, y + (height + 2.0) * by];
        thing.corners = [place.x as f32 - 1.0, place.y as f32 - 1.0, 1.0 / by, 1.0 / by];
        let area = pplay_draw::rect(x as f64, y as f64, (width as f64 + 2.0) * by as f64, (height as f64 + 2.0) * by as f64);
        Cut::around(on.map_or(area, |on| on.rect(area)))
    }.and(seen);
    thing.quad = if quad.is_empty() { [0, 0] } else { quad.packed() };
    thing.kind = thing.kind & !0xff80 | (place.page as u32) << 8 | if place.is_colored { TINTED } else { 0 };
}

/// - `thing`: its `extra` says which part is shown, from 0 to 1.
fn set_small_picture(thing: &mut Thing, place: Place) {
    let (x, y, width, height) = (place.x as f32, place.y as f32, place.width as f32, place.height as f32);
    let [left, top, right, bottom] = thing.extra;
    thing.extra = [x + left * width, y + top * height, x + right * width, y + bottom * height];
    thing.kind |= (place.page as u32 + if place.is_colored { 16 } else { 128 }) << 8;
}

fn set_clip_mask(clip: &mut GpuClip, place: Option<Place>, foot: [f32; 2], by: f32) {
    let Some(place) = place else { (clip.kind, clip.area) = (0, [0.0; 4]); return };
    let (x, y) = (foot[0] + (place.left as f32 - 1.0) * by, foot[1] - (place.top as f32 + 1.0) * by);
    clip.area = [x, y, x + (place.width as f32 + 2.0) * by, y + (place.height as f32 + 2.0) * by];
    clip.corners = [place.x as f32 - 1.0, place.y as f32 - 1.0, 1.0 / by, 1.0 / by];
    clip.kind = CLIP_MASK | (place.page as u32) << 8;
}

fn round_bits(corners: &Corners) -> u32 { if corners.round == Round::Circular { CIRCULAR } else { 0 } }

fn uneven(way: &Way) -> u32 { if way.is_uneven { UNEVEN } else { 0 } }

struct Maker<'a> { planner: &'a mut Planner, scene: &'a Scene, film: FilmIs, pictures: &'a mut dyn Pictures, plan: &'a mut Plan }

impl Maker<'_> {
    /// Things from one place of the scene to another.
    fn some(&mut self, mut at: usize, end: usize, here: Here) {
        let scene = self.scene;
        while at < end {
            let item = &scene.items[at];
            match &item.what {
                What::Begin(group) => {
                    self.group(at, group, item.clip, here);
                    at = self.planner.spans[at].end as usize + 1;
                    continue;
                }
                What::Mask | What::End => {}
                what => {
                    let opacity = item.opacity * here.opacity;
                    if opacity > 0.0 { self.one(what, item.xf, item.clip, opacity, here) }
                }
            }
            at += 1;
        }
    }

    fn holds(&self, clip: u32, outer: u32) -> bool {
        let mut clip = clip;
        loop {
            if clip == outer { return true }
            let Some(parent) = self.scene.clips.get(clip as usize).map(|clip| clip.parent).filter(|parent| *parent < clip) else { return false };
            clip = parent;
        }
    }

    /// Where a thing is at most, for finding out whether two lie over each other.
    fn rough(&mut self, at: usize) -> Cut {
        let item = &self.scene.items[at];
        let Some(way) = self.planner.way(self.scene, item.xf) else { return Cut::NONE };
        let all = way.on.then_in(way.own);
        let cut = self.planner.known.get(item.clip as usize).map_or(Cut::NONE, |known| known.cut);
        let (area, more) = match &item.what {
            What::Shape { area, .. } | What::Picture { area, .. } | What::Film { area, .. } => (*area, 0.0),
            What::Path { path, line, .. } => (path.bounds(), line.as_ref().map_or(0.0, |line| line.width * 5.0)),
            What::Shadow { area, radius, .. } => (*area, radius * 1.5 + 1.0),
            What::Glyphs { run, at, .. } => {
                let size = run.size as f64;
                let mut area: Option<Rect> = None;
                for glyph in &run.glyphs {
                    let one = pplay_draw::rect(at.x + glyph.x as f64 - size * 0.2, at.y + glyph.y as f64 - size, size * 1.4, size * 1.3);
                    area = Some(area.map_or(one, |area| area.union(one)));
                }
                (area.unwrap_or_default(), 0.0)
            }
            What::Begin(group) => {
                let Some(way) = self.planner.way(self.scene, Xf::ID) else { return Cut::NONE };
                return Cut::around(way.rect(group.area.inset(-group.blur * 1.5, -group.blur * 1.5))).and(cut);
            }
            What::Mask | What::End => return Cut::NONE,
        };
        if area.is_empty() && more == 0.0 { return Cut::NONE }
        Cut::around(all.rect(area.inset(-more, -more))).and(cut)
    }

    /// Whether what is in a group can be drawn without a texture, each thing as pale as the whole.
    fn can_be_flat(&mut self, at: usize, span: Span, clip: u32) -> bool {
        const MOST: usize = 12;
        let (begin, end) = (at + 1, span.end as usize);
        if span.count as usize > MOST { return false }
        let mut all = [Cut::NONE; MOST];
        let mut count = 0;
        let mut at = begin;
        while at < end {
            if !self.holds(self.scene.items[at].clip, clip) { return false }
            let area = self.rough(at);
            if !area.is_empty() {
                if all[..count].iter().any(|other| !other.and(area).is_empty()) { return false }
                all[count] = area;
                count += 1;
            }
            at = if matches!(self.scene.items[at].what, What::Begin(_)) { self.planner.spans[at].end as usize + 1 } else { at + 1 };
        }
        true
    }

    fn group(&mut self, at: usize, group: &Group, clip: u32, here: Here) {
        let span = self.planner.spans[at];
        let opacity = group.opacity.min(1.0) * here.opacity;
        if opacity <= 0.0 || group.opacity.is_nan() || group.area.is_empty() { return }
        let Some(way) = self.planner.way(self.scene, Xf::ID) else { return };
        let deviation = group.blur.max(0.0) / 2.0 * way.scale;
        let deviation = if deviation < 0.05 { 0.0 } else { deviation };
        let reach = if deviation == 0.0 { 0 } else { reach(deviation) };
        let (left, soft) = self.clipping(clip, &here);
        let left = left.and(here.seen);
        let area = Cut::around(way.rect(group.area));
        let inner = area.and(left.grow(reach));
        let bounds = inner.grow(reach).and(left);
        if inner.is_empty() || bounds.is_empty() { return }
        let (begin, end) = (at + 1, span.end as usize);
        if deviation == 0.0
            && group.colorfulness == 1.0
            && group.tint.is_none()
            && span.mask == 0
            && (opacity >= 0.999 || self.can_be_flat(at, span, clip))
            && (begin..end).all(|at| self.holds(self.scene.items[at].clip, clip))
        {
            return self.some(begin, end, Here { opacity, seen: here.seen.and(area), ..here });
        }

        // Beside the others of its depth, with empty pixels in between. What masks it lies beside it, or below it where that is too wide.
        let depth = here.depth + 1;
        let (width, height) = (inner.width() + 2, inner.height() + 2);
        let side = (self.planner.size.0 * 2 + 4).clamp(2048, 16384);
        let is_beside = width * 2 <= side;
        let (wide, tall) = match (span.mask != 0, is_beside) {
            (false, _) => (width, height),
            (true, true) => (width * 2, height),
            (true, false) => (width, height * 2),
        };
        let mut page = 0;
        let (x, y) = loop {
            let pass = self.plan.pass(depth, page);
            let is_empty = pass.things.is_empty() && pass.size == (0, 0);
            let shelves = pass.shelves.get_or_insert_with(|| Shelves::new(side, 8192));
            if is_empty { shelves.grow(wide, tall) }
            if let Some(place) = shelves.place(wide, tall) { pass.size = (shelves.right, shelves.bottom); break place }
            page += 1;
        };
        let (x, y) = (x as i32 + 1, y as i32 + 1);
        let origin = [(x - inner.left) as i16, (y - inner.top) as i16];
        let outer_soft = self.planner.known.get(clip as usize).map_or(0, |known| known.soft);
        let inside = Here { depth, page, origin, seen: inner, outer: clip, outer_soft, opacity: 1.0 };
        let content_end = if span.mask == 0 { end } else { span.mask as usize };
        self.some(begin, content_end, inside);
        let mask = (span.mask != 0).then_some(if is_beside { (width as i32, 0) } else { (0, height as i32) });
        if let Some(mask) = mask { self.some(content_end, end, Here { origin: [origin[0] + mask.0 as i16, origin[1] + mask.1 as i16], ..inside }) }

        let mut thing = Thing {
            way: way.way,
            kind: GROUP | share(opacity) << 16,
            color: [group.colorfulness.max(0.0).to_bits(), 0],
            quad: bounds.packed(),
            ..Thing::default()
        };
        if let Some(tint) = group.tint {
            let a = tint.a.clamp(0.0, 1.0);
            thing.area = [tint.r.clamp(0.0, 1.0) * a, tint.g.clamp(0.0, 1.0) * a, tint.b.clamp(0.0, 1.0) * a, a];
            thing.kind |= CIRCULAR;
        }
        let texture = if deviation == 0.0 {
            thing.extra = [origin[0] as f32, origin[1] as f32, 1.0, 0.0];
            if let Some(mask) = mask {
                thing.kind |= TINTED;
                thing.corners = [(origin[0] as i32 + mask.0) as f32, (origin[1] as i32 + mask.1) as f32, 0.0, 0.0];
            }
            Texture::Groups(depth as u16, page as u16)
        } else {
            // A wide blur is done on a smaller picture, which nobody can tell from the same at full size.
            let mut smaller = 1;
            while deviation / (smaller * 2) as f64 >= 3.0 { smaller *= 2 }
            let inside = Cut::new(x, y, x + inner.width() as i32, y + inner.height() as i32);
            self.plan.blurs.push(Blur { depth: depth as u16, page: page as u16, inside, mask, reach, deviation, smaller, canvas: (0, 0) });
            let by = 1.0 / smaller as f32;
            thing.extra = [-(inner.left - reach) as f32 * by, -(inner.top - reach) as f32 * by, by, 0.0];
            Texture::Blurred(self.plan.blurs.len() as u16 - 1)
        };
        thing.small = self.soft_clip(soft, bounds, &here) << 16;
        let at = self.push(thing, Some(texture), false, &here);
        self.planner.together.push((here.depth, here.page, at as usize, texture));
    }

    /// What a clip leaves at most, and the first that cuts through pixels.
    #[inline]
    fn clipping(&self, clip: u32, here: &Here) -> (Cut, u32) {
        if clip == here.outer && here.outer != 0 { return (Cut::ALL, 0) }
        let known = &self.planner.known;
        let Some(one) = known.get(clip as usize) else { return (Cut::ALL, 0) };
        (one.cut, if one.soft == here.outer_soft { 0 } else { one.soft })
    }

    /// The clip for the graphics card, from the first that touches a thing at all.
    fn soft_clip(&mut self, mut soft: u32, quad: Cut, here: &Here) -> u32 {
        while soft != 0 && soft != here.outer_soft && self.planner.known[soft as usize].inner.holds(quad) { soft = self.soft_parent(soft) }
        self.card_clip(soft, here)
    }

    fn soft_parent(&self, soft: u32) -> u32 {
        let parent = self.scene.clips[soft as usize].parent;
        if parent < soft { self.planner.known[parent as usize].soft } else { 0 }
    }

    fn card_clip(&mut self, soft: u32, here: &Here) -> u32 {
        if soft == 0 || soft == here.outer_soft { return 0 }
        let made = self.planner.known[soft as usize].made;
        if made.0 != 0 && made.1 == here.outer_soft { return made.0 }
        let parent = self.soft_parent(soft);
        let parent = self.card_clip(parent, here);
        let scene = self.scene;
        let clip = &scene.clips[soft as usize];
        let Some(way) = self.planner.way(scene, clip.xf) else { return 0 };
        let number = self.plan.clips.len() as u32;
        if number > 65535 { return parent }
        let mut made = GpuClip { way: way.way, from: way.from, parent, ..GpuClip::default() };
        if let Some(path) = &clip.path {
            self.plan.clips.push(made);
            let (found, foot, by) = self.path_mask(path, None, &way);
            match found {
                Found::Coming(job) => self.planner.waiting.push(Waiting { job, to: To::Clip(number), foot, by, seen: Cut::NONE, on: None }),
                Found::At(place) => set_clip_mask(&mut self.plan.clips[number as usize], Some(place), foot, by),
                Found::Nothing => set_clip_mask(&mut self.plan.clips[number as usize], None, foot, by),
            }
        } else {
            let corners = clip.corners.within(clip.area.size());
            let way = if corners.is_none() { way } else { way.even() };
            (made.way, made.from) = (way.way, way.from);
            made.area = floats(self.planner.edges(&way, clip.area));
            if !corners.is_none() {
                made.corners = self.corners(&corners, way.scale);
                made.kind = CLIP_ROUND | if corners.round == Round::Circular { CLIP_CIRCULAR } else { 0 } | if way.is_uneven { CLIP_UNEVEN } else { 0 };
            }
            self.plan.clips.push(made);
        }
        self.planner.known[soft as usize].made = (number, here.outer_soft);
        number
    }

    #[inline]
    fn corners(&self, corners: &Corners, scale: f64) -> [f32; 4] {
        [
            (corners.top_leading * scale) as f32,
            (corners.top_trailing * scale) as f32,
            (corners.bottom_trailing * scale) as f32,
            (corners.bottom_leading * scale) as f32,
        ]
    }

    /// Adds a thing, in the draw before if that is possible.
    #[inline]
    fn push(&mut self, mut thing: Thing, texture: Option<Texture>, is_hole: bool, here: &Here) -> u32 {
        let pass = &mut self.plan.depths[here.depth][here.page];
        let first = pass.things.len() as u32;
        let end = pass.textures.len() as u32;
        let is_new = pass.draws.last().is_none_or(|draw| draw.is_hole != is_hole);
        if is_new { pass.draws.push(Draw { first, count: 0, is_hole, textures: (end, end) }) }
        if let Some(texture) = texture {
            let last = pass.draws.len() - 1;
            let (begin, end) = pass.draws[last].textures;
            let slot = match pass.textures[begin as usize..end as usize].iter().rposition(|other| *other == texture) {
                Some(slot) => slot as u32,
                None => {
                    if (end - begin) as usize == TEXTURES { pass.draws.push(Draw { first, count: 0, is_hole, textures: (end, end) }) }
                    pass.textures.push(texture);
                    let draw = pass.draws.last_mut().unwrap_or_else(|| unreachable!());
                    draw.textures.1 += 1;
                    draw.textures.1 - draw.textures.0 - 1
                }
            };
            thing.kind |= slot << 8;
        }
        pass.things.push(thing);
        pass.origins.push(here.origin);
        if let Some(draw) = pass.draws.last_mut() { draw.count += 1 }
        first
    }

    /// Something opaque covers the whole window: nothing behind it is needed.
    fn cover(&mut self, color: [f32; 4]) {
        let pass = &mut self.plan.depths[0][0];
        pass.things.clear();
        pass.origins.clear();
        pass.draws.clear();
        pass.textures.clear();
        self.planner.together.retain(|(depth, ..)| *depth > 0);
        self.planner.waiting.retain(|waiting| !matches!(waiting.to, To::Thing { depth: 0, .. }));
        self.plan.background = color;
    }

    fn one(&mut self, what: &What, xf: Xf, clip: u32, opacity: f32, here: Here) {
        let (left, soft) = self.clipping(clip, &here);
        let seen = left.and(here.seen);
        if seen.is_empty() { return }
        let Some(way) = self.planner.way(self.scene, xf) else { return };
        match what {
            What::Shape { area, corners, fill, line } => self.shape(*area, corners, fill, *line, &way, seen, soft, opacity, &here),
            What::Path { path, fill, line } => {
                let mut thing = Thing { way: way.way, from: way.from, kind: MASK, ..Thing::default() };
                let area = if matches!(fill, Fill::Solid(_)) { Rect::ZERO } else { way.rect(path.bounds()) };
                if !self.fill(&mut thing, fill, area, way.scale, opacity) { return }
                let (found, foot, by) = self.path_mask(path, line.as_ref(), &way);
                self.masked(thing, found, foot, by, seen, (!way.is_straight).then_some(way.on), soft, &here);
            }
            What::Shadow { area, corners, color, radius } => {
                if area.is_empty() || color.a <= 0.0 { return }
                let way = way.even();
                let deviation = radius.max(0.0) / 2.0 * way.scale;
                let corners = corners.within(area.size());
                let edges = self.planner.edges(&way, *area);
                let more = if deviation < 0.05 { 0.0 } else { reach(deviation) as f64 };
                let quad = way.cut(edges.inset(-more, -more)).and(seen);
                if quad.is_empty() { return }
                let mut thing =
                    Thing { way: way.way, from: way.from, area: floats(edges), quad: quad.packed(), color: packed(*color, opacity), ..Thing::default() };
                if !corners.is_none() { thing.corners = self.corners(&corners, way.scale) }
                thing.kind = if more == 0.0 { BOX | round_bits(&corners) | uneven(&way) } else { SHADOW };
                thing.small = if more == 0.0 { 0 } else { half(deviation as f32) as u32 } | self.soft_clip(soft, quad, &here) << 16;
                self.push(thing, None, false, &here);
            }
            What::Picture { picture, area, part, corners, tint } => self.picture(picture, *area, *part, corners, *tint, &way, seen, soft, opacity, &here),
            What::Film { area, corners } => {
                if area.is_empty() { return }
                let way = if corners.is_none() { way } else { way.even() };
                let within = corners.within(area.size());
                let edges = self.planner.edges(&way, *area);
                let quad = way.cut(edges).and(seen);
                if quad.is_empty() { return }
                let mut thing =
                    Thing { way: way.way, from: way.from, area: floats(edges), quad: quad.packed(), color: packed(Color::BLACK, opacity), ..Thing::default() };
                if !within.is_none() { thing.corners = self.corners(&within, way.scale) }
                thing.kind = BOX | round_bits(&within) | uneven(&way);
                thing.small = self.soft_clip(soft, quad, &here) << 16;
                match self.film {
                    FilmIs::Missing => { self.push(thing, None, false, &here); }
                    FilmIs::Behind => { self.push(thing, None, true, &here); }
                    FilmIs::Texture(width, height) => {
                        thing.kind = PICTURE | round_bits(&within) | uneven(&way) | share(opacity) << 16;
                        thing.extra = [0.0, 0.0, 1.0, 1.0];
                        thing.small |= half((width as f64 / edges.w).max(height as f64 / edges.h) as f32) as u32;
                        self.push(thing, Some(Texture::Film), false, &here);
                    }
                }
            }
            What::Glyphs { run, at, color } => self.letters(run, *at, run.color.unwrap_or(*color), &way, seen, soft, opacity, &here),
            What::Begin(_) | What::Mask | What::End => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn shape(&mut self, area: Rect, corners: &Corners, fill: &Fill, line: Option<f64>, way: &Way, seen: Cut, soft: u32, opacity: f32, here: &Here) {
        if area.is_empty() || line.is_some_and(|line| line.is_nan() || line <= 0.0) { return }
        let way = &if corners.is_none() && line.is_none() { *way } else { way.even() };
        let edges = self.planner.edges(way, area);
        let quad = way.cut(edges).and(seen);
        if quad.is_empty() { return }
        let mut thing = Thing { way: way.way, from: way.from, area: floats(edges), quad: quad.packed(), kind: BOX | uneven(way), ..Thing::default() };
        if !self.fill(&mut thing, fill, edges, way.scale, opacity) { return }
        let is_sharp = corners.is_none();
        let corners = if is_sharp { Corners::NONE } else { corners.within(area.size()) };
        if !is_sharp { thing.corners = self.corners(&corners, way.scale); thing.kind |= round_bits(&corners) }
        thing.small = self.soft_clip(soft, quad, here) << 16;
        let Some(line) = line else {
            if here.depth == 0
                && is_sharp
                && way.is_straight
                && thing.small == 0
                && quad == Cut::new(0, 0, self.planner.size.0 as i32, self.planner.size.1 as i32)
                && let Fill::Solid(color) = fill && color.a * opacity >= 1.0 {
                return self.cover([color.r.clamp(0.0, 1.0), color.g.clamp(0.0, 1.0), color.b.clamp(0.0, 1.0), 1.0]);
            }
            self.push(thing, None, false, here);
            return;
        };
        let line = line * way.scale;
        let line = if self.planner.snap == Snap::All && way.is_plain && line >= 1.0 { round(line) } else { line };
        thing.small |= half(line as f32) as u32;
        // Nothing in the middle of a large frame has to be looked at.
        let wide = corners.top_leading.max(corners.top_trailing).max(corners.bottom_trailing).max(corners.bottom_leading) * way.scale;
        let wide = (line.max(wide * 0.47 + line)).ceil() as i32 + 1;
        let hollow = if way.is_straight { Cut::around(edges).grow(-wide).and(quad) } else { Cut::NONE };
        if hollow.is_empty() || hollow.width() * hollow.height() < 4096 { self.push(thing, None, false, here); return }
        for part in [
            Cut { bottom: hollow.top, ..quad }, Cut { top: hollow.bottom, ..quad },
            Cut { left: quad.left, right: hollow.left, ..hollow }, Cut { left: hollow.right, right: quad.right, ..hollow },
        ] {
            if !part.is_empty() { self.push(Thing { quad: part.packed(), ..thing }, None, false, here); }
        }
    }

    /// Says what a thing is filled with. Without anything to see it gives `false`.
    /// - `area`: what is filled, in the thing's own pixels.
    fn fill(&mut self, thing: &mut Thing, fill: &Fill, area: Rect, scale: f64, opacity: f32) -> bool {
        let (stops, kind) = match fill {
            Fill::Solid(color) => { thing.color = packed(*color, opacity); return color.a > 0.0 }
            Fill::Linear { stops, from, to } => {
                let (from, to) = (area.at(*from), area.at(*to));
                let way = to - from;
                let long = way.x * way.x + way.y * way.y;
                // Between a place and itself there is only the last colour.
                thing.extra = if long <= 0.0 {
                    [0.0, 0.0, 1.0, 0.0]
                } else {
                    [(way.x / long) as f32, (way.y / long) as f32, (-(from.x * way.x + from.y * way.y) / long) as f32, 0.0]
                };
                (stops, 1)
            }
            Fill::Radial { stops, center, from, to } => {
                let center = area.at(*center);
                let wide = (to - from) * scale;
                thing.extra = [center.x as f32, center.y as f32, (from * scale) as f32, if wide.abs() < 1e-6 { 1e6 } else { (1.0 / wide) as f32 }];
                (stops, 2)
            }
            Fill::Angular { stops, center } => { let center = area.at(*center); thing.extra = [center.x as f32, center.y as f32, 0.0, 0.0]; (stops, 3) }
        };
        match &stops[..] {
            [] => return false,
            [one] => { thing.color = packed(one.color, opacity); return one.color.a > 0.0 }
            _ => {}
        }
        let pointer = stops.as_ptr();
        let known = self.planner.gradients.iter().rev().take(16).find(|(other, _, count)| *other == pointer && *count as usize == stops.len());
        let first = match known {
            Some((_, first, _)) => *first,
            None => {
                let first = self.plan.stops.len() as u32;
                // A place never lies before the one of the colour before it.
                let mut least = f32::NEG_INFINITY;
                self.plan.stops.extend(stops.iter().map(|stop| {
                    least = least.max(stop.at);
                    GpuStop { color: [stop.color.r, stop.color.g, stop.color.b, stop.color.a], at: least, room: [0.0; 3] }
                }));
                self.planner.gradients.push((pointer, first, stops.len() as u32));
                first
            }
        };
        thing.color = [first, stops.len() as u32];
        thing.kind |= kind << 4 | share(opacity) << 16;
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn picture(
        &mut self,
        picture: &Picture,
        area: Rect,
        part: Rect,
        corners: &Corners,
        tint: Option<Color>,
        way: &Way,
        seen: Cut,
        soft: u32,
        opacity: f32,
        here: &Here,
    ) {
        if area.is_empty() || part.is_empty() || picture.width == 0 || picture.height == 0 || tint.is_some_and(|tint| tint.a <= 0.0) { return }
        let way = &if corners.is_none() { *way } else { way.even() };
        let edges = self.planner.edges(way, area);
        let quad = way.cut(edges).and(seen);
        if quad.is_empty() { return }
        let mut thing = Thing { way: way.way, from: way.from, area: floats(edges), quad: quad.packed(), extra: floats(part), ..Thing::default() };
        let corners = corners.within(area.size());
        if !corners.is_none() { thing.corners = self.corners(&corners, way.scale) }
        thing.kind = PICTURE
            | round_bits(&corners)
            | uneven(way)
            | match tint {
                Some(tint) => {
                    thing.color = packed(tint, opacity);
                    TINTED
                }
                None => share(opacity) << 16,
            };
        // Pixels of the picture for each of the screen.
        let smaller = (part.w * picture.width as f64 / edges.w).max(part.h * picture.height as f64 / edges.h);
        let clip = self.soft_clip(soft, quad, here) << 16;
        if picture.width <= SMALL && picture.height <= SMALL {
            let level = (smaller.max(1.0).log2() - 1.0).max(0.0).round().min(8.0) as u32;
            let is_shape = picture.is_shape && tint.is_some();
            thing.small = half((smaller / (1u32 << level) as f64) as f32) as u32 | clip;
            let found = self
                .planner
                .mask((picture.id, 3 << 60 | (is_shape as u64) << 8 | level as u64), || Some(Job::Picture { picture: picture.clone(), level, is_shape }));
            match found {
                Found::Nothing => {}
                Found::At(place) => { set_small_picture(&mut thing, place); self.push(thing, None, false, here); }
                Found::Coming(job) => {
                    let at = self.push(thing, None, false, here);
                    self.planner.waiting.push(Waiting {
                        job,
                        to: To::Thing { depth: here.depth as u32, page: here.page as u32, at },
                        foot: [0.0; 2],
                        by: 1.0,
                        seen: quad,
                        on: None,
                    });
                }
            }
            return;
        }
        if !self.pictures.is_ready(picture) { return }
        thing.small = half(smaller as f32) as u32 | clip;
        self.push(thing, Some(Texture::Picture(picture.id)), false, here);
    }

    /// The mask of an outline, where its origin is in the thing's own pixels, and how much larger it is drawn.
    fn path_mask(&mut self, path: &Rc<Path>, line: Option<&pplay_draw::Line>, way: &Way) -> (Found, [f32; 2], f32) {
        let scale = self.planner.mask_scale(self.scene, way);
        let by = way.scale / scale;
        let is_exact = way.is_straight && (by - 1.0).abs() < 1e-3;
        let own = way.own;
        // Where the upright ones' origin lies between two pixels, in eighths. Made larger by both sides on their own, if they differ.
        let (made, foot) = if is_exact {
            let (x, y) = (round(own.e * 8.0) / 8.0, round(own.f * 8.0) / 8.0);
            (Xf { a: own.a, b: 0.0, c: 0.0, d: own.d, e: x - floor(x), f: y - floor(y) }, [floor(x) as f32, floor(y) as f32])
        } else if way.is_straight {
            (Xf::scaled(own.a / by, own.d / by), [own.e as f32, own.f as f32])
        } else {
            (Xf::scaled(scale, scale), [own.e as f32, own.f as f32])
        };
        let by = if is_exact { 1.0 } else { by };
        // Two sums, so that no two outlines are ever taken for the same.
        let (mut one, mut two) = (FxHasher::default(), FxHasher::default());
        two.write_u64(0x9e37_79b9_7f4a_7c15);
        let mut add = |value: u64| { one.write_u64(value); two.write_u64(value.rotate_left(29) ^ 0x5851_f42d_4c95_7f2d) };
        for value in [made.a as f32, made.d as f32, made.e as f32, made.f as f32] { add(value.to_bits() as u64) }
        let mut point = |tag: u64, at: &Point| { add(at.x.to_bits() ^ tag << 1); add(at.y.to_bits()) };
        for step in &path.steps {
            match step {
                Step::Move(to) => point(1, to),
                Step::Line(to) => point(2, to),
                Step::Quad(bend, to) => { point(3, bend); point(3, to) }
                Step::Cubic(one, two, to) => { point(4, one); point(4, two); point(4, to) }
                Step::Close => point(5, &Point::ZERO),
            }
        }
        add(path.even_odd as u64);
        if let Some(line) = line {
            add(line.width.to_bits());
            add(line.cap as u64 | (line.join as u64) << 8 | 1 << 16);
            if let Some((dash, from)) = &line.dash { add(from.to_bits()); for length in dash.iter() { add(length.to_bits()) } }
        }
        // No letter and no picture has a name with this bit.
        let name = (one.finish() | 1 << 63, two.finish());
        (self.planner.mask(name, || outline(path, line, made).map(|(path, even_odd)| Job::Outline { path, even_odd })), foot, by as f32)
    }

    #[allow(clippy::too_many_arguments)]
    fn masked(&mut self, mut thing: Thing, found: Found, foot: [f32; 2], by: f32, seen: Cut, on: Option<Xf>, soft: u32, here: &Here) {
        let waiting = match found {
            Found::Nothing => return,
            Found::At(place) => { set_mask(&mut thing, place, foot, by, seen, on.as_ref()); if thing.quad == [0, 0] { return } None }
            Found::Coming(job) => Some(job),
        };
        if soft != 0 { let quad = if waiting.is_none() { Cut::unpacked(thing.quad) } else { Cut::ALL }; thing.small |= self.soft_clip(soft, quad, here) << 16 }
        let at = self.push(thing, None, false, here);
        if let Some(job) = waiting {
            self.planner.waiting.push(Waiting { job, to: To::Thing { depth: here.depth as u32, page: here.page as u32, at }, foot, by, seen, on })
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn letters(&mut self, run: &GlyphRun, at: Point, color: Color, way: &Way, seen: Cut, soft: u32, opacity: f32, here: &Here) {
        if run.glyphs.is_empty() || !(run.size > 0.0) || (color.a <= 0.0 && !run.is_colored) { return }
        let way = &way.even();
        let scale = self.planner.mask_scale(self.scene, way);
        let by = way.scale / scale;
        // As large as it was made, and upright: pixel on pixel.
        let is_exact = way.is_straight && (by - 1.0).abs() < 1e-3 && (way.own.a - way.own.d).abs() < 1e-3 * way.own.a;
        let by = if is_exact { 1.0 } else { by as f32 };
        let size = run.size as f64 * scale;
        let is_outline = size > LARGEST && !run.is_colored;
        let (strike, font) = self.planner.strike(run, size as f32, run.bolder * scale as f32);
        let on = (!way.is_straight).then_some(way.on);
        let opaque = share(opacity) << 16;
        let base = Thing { way: way.way, from: way.from, kind: MASK | opaque, color: packed(color, opacity), ..Thing::default() };
        let (ax, ay) = (way.own.a, way.own.d);
        let (x0, y0) = (way.own.e + ax * at.x, way.own.f + ay * at.y);
        // What is further away than this can't be seen, whatever the letter is.
        let far = run.size as f64 * way.scale * 2.0;
        for glyph in &run.glyphs {
            let (x, y) = (x0 + ax * glyph.x as f64, y0 + ay * glyph.y as f64);
            if on.is_none() && (y + far < seen.top as f64 || y - far > seen.bottom as f64 || x + far < seen.left as f64 || x - far > seen.right as f64) {
                continue;
            }
            let (foot, shift) = if !is_exact {
                ([x as f32, y as f32], 0)
            } else if run.is_colored {
                ([round(x) as f32, round(y) as f32], 0)
            } else if is_outline {
                // One so large shows every jump, so it lies on quarters from top to bottom too.
                let (x, y) = (round(x * 4.0), round(y * 4.0));
                let whole = [floor(x / 4.0), floor(y / 4.0)];
                (whole.map(|whole| whole as f32), (x - whole[0] * 4.0) as u8 | ((y - whole[1] * 4.0) as u8) << 2)
            } else {
                let quarters = round(x * 4.0);
                let whole = floor(quarters / 4.0);
                ([whole as f32, round(y) as f32], (quarters - whole * 4.0) as u8)
            };
            let name = (strike as u64, glyph.id as u64 | (shift as u64) << 32);
            let found = match self.planner.atlases.find(name) {
                Some(found) => found,
                None => self.planner.mask(name, || Some(Job::Letter { strike: font.clone(), glyph: glyph.id, shift, is_outline })),
            };
            self.masked(base, found, foot, by, seen, on, soft, here);
        }
    }
}

