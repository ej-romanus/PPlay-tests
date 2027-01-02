//! What a scene comes to in pixels: where each thing lies, what cuts it, and what colour it has there. This knows views' shared values, which
//! stay on their thread; what comes out of it is drawn by several.

use std::collections::hash_map::Entry;
use std::sync::{Arc, OnceLock};

use pplay_draw::text::GlyphRun;
use pplay_draw::{Color, Fill, Picture, Point, Rect, Scene, Stop, What, Xf, point};
use pplay_text::glyph;
use rustc_hash::FxHashMap;

use crate::Film;
use crate::blur;
use crate::cover::{Bounds, Cover, settled};
use crate::levels::{self, Levels};

pub(crate) enum Node {
    Draw { cover: Cover, bounds: Bounds, clips: Clips, paint: Paint },
    Letters { letters: Vec<Letter>, bounds: Bounds, clips: Clips, color: [f32; 4] },
    Group(Together),
}

/// Several things that are drawn by themselves first.
pub(crate) struct Together {
    pub items: Vec<Node>,
    pub mask: Option<Vec<Node>>,
    /// Where its things are drawn.
    pub inner: Bounds,
    /// Where it is seen, blurred.
    pub bounds: Bounds,
    pub clips: Clips,
    pub opacity: f32,
    pub colorfulness: f32,
    pub sigma: f64,
    /// For a blurred one, which needs to be whole before any band can show it: the pixels within its bounds.
    pub done: Option<Vec<u8>>,
}

pub(crate) struct Letter { pub mask: Arc<glyph::Mask>, pub x: i32, pub y: i32 }

/// Places in [`Plan::clips`] of the ones that cut through pixels. Those that only cut whole pixels are in the bounds already.
pub(crate) type Clips = Arc<[u32]>;

pub(crate) enum Paint {
    /// From 0 to 255, multiplied with its opacity.
    Solid([f32; 4]),
    Gradient(Gradient),
    Picture { picture: Picture, levels: Arc<Levels>, level: usize, map: Xf, opacity: f32, tint: Option<[f32; 4]> },
    /// A coloured letter that is turned.
    Letter { mask: Arc<glyph::Mask>, map: Xf, opacity: f32 },
    /// Nothing is left where it is.
    Hole,
}

pub(crate) struct Gradient { pub stops: Vec<Stop>, pub kind: Kind, pub map: Xf, pub opacity: f32 }

pub(crate) enum Kind {
    /// How far along a place is: `x · across + y · down + from`.
    Linear { across: f64, down: f64, from: f64 },
    Radial { center: Point, from: f64, to: f64 },
    Angular { center: Point },
}

#[derive(Default)]
pub(crate) struct Plan { pub clips: Vec<Option<Cover>> }

/// The font, the letter, its size, where between two pixels it stands, how much bolder it is and how much it leans.
type LetterKey = (u64, u32, u32, u8, u32, u32);

/// What is worth keeping from one picture of the window to the next.
#[derive(Default)]
pub(crate) struct Kept {
    letters: FxHashMap<LetterKey, Option<Arc<glyph::Mask>>>,
    letter_bytes: usize,
    levels: FxHashMap<u64, (std::sync::Weak<pplay_draw::scene::PictureInner>, Arc<Levels>)>,
}

impl Kept {
    /// Lets go of what nobody can ask for any more, and of letters when there are very many.
    pub fn tidy(&mut self) {
        self.levels.retain(|_, (picture, _)| picture.strong_count() > 0);
        if self.letter_bytes > 64 << 20 { self.letters.clear(); self.letter_bytes = 0; }
    }

    fn letter(&mut self, run: &GlyphRun, id: u32, size: f32, shift: u8, bolder: f32) -> Option<Arc<glyph::Mask>> {
        match self.letters.entry((run.font.id, id, size.to_bits(), shift, bolder.to_bits(), run.leans.to_bits())) {
            Entry::Occupied(one) => one.get().clone(),
            Entry::Vacant(place) => {
                let mask = glyph::raster(&run.font, id, size, shift, bolder, run.leans).map(Arc::new);
                self.letter_bytes += mask.as_ref().map_or(0, |mask| mask.data.len());
                place.insert(mask).clone()
            }
        }
    }

    fn levels(&mut self, picture: &Picture) -> Arc<Levels> {
        self.levels.entry(picture.id).or_insert_with(|| (picture.downgrade(), Arc::default())).1.clone()
    }
}

pub(crate) struct Maker<'a> {
    pub scene: &'a Scene,
    pub film: &'a Film,
    pub kept: &'a mut Kept,
    pub plan: Plan,
    /// The pixels that each clip leaves, without the ones it lies in.
    bounds: Vec<Bounds>,
    device: Xf,
    at: usize,
    last: Option<((u32, u32), (Bounds, Clips))>,
    none: Clips,
}

#[derive(PartialEq)]
enum Ending { Mask, End, Out }

/// A letter as large as this is drawn as an outline.
const LARGEST: f32 = 160.0;

impl<'a> Maker<'a> {
    pub fn new(scene: &'a Scene, film: &'a Film, kept: &'a mut Kept) -> Maker<'a> {
        let device = Xf::scaled(scene.scale, scene.scale);
        let mut plan = Plan::default();
        let mut bounds = Vec::with_capacity(scene.clips.len());
        for clip in &scene.clips {
            let way = device.then_in(clip.xf);
            let cover = match &clip.path {
                Some(path) => Cover::path(path, None, way),
                None => Some(Cover::shape(clip.area, clip.corners, None, way)),
            };
            bounds.push(cover.as_ref().map_or(Bounds::NONE, Cover::bounds));
            plan.clips.push(cover.filter(|cover| !cover.is_full()));
        }
        Maker { scene, film, kept, plan, bounds, device, at: 0, last: None, none: Arc::new([]) }
    }

    pub fn everything(mut self, seen: Bounds) -> (Vec<Node>, Plan) {
        let mut all = Vec::with_capacity(self.scene.items.len());
        // An end without a beginning says nothing.
        while self.some(seen, 0, &mut all) != Ending::Out {}
        (all, self.plan)
    }

    /// What is left by a clip and all it lies in, up to the one that cuts the whole group already.
    fn clipping(&mut self, clip: u32, outer: u32) -> (Bounds, Clips) {
        if let Some((key, found)) = &self.last && *key == (clip, outer) { return found.clone() }
        let scene = self.scene;
        let parent = |clip: u32| scene.clips.get(clip as usize).map_or(0, |clip| clip.parent);
        let holds = |clip: u32| {
            let mut one = outer;
            // No chain is longer than there are clips, unless it goes round in a circle.
            for _ in 0..=scene.clips.len() {
                if one == clip { return true }
                if one == 0 { break }
                one = parent(one);
            }
            false
        };
        let mut bounds = Bounds::new(i32::MIN / 2, i32::MIN / 2, i32::MAX / 2, i32::MAX / 2);
        let mut cuts = Vec::new();
        let mut one = clip;
        for _ in 0..=scene.clips.len() {
            if one == 0 || one as usize >= scene.clips.len() || holds(one) { break }
            bounds = bounds.and(self.bounds[one as usize]);
            if self.plan.clips[one as usize].is_some() { cuts.push(one) }
            one = parent(one);
        }
        let found = (bounds, if cuts.is_empty() { self.none.clone() } else { cuts.into() });
        self.last = Some(((clip, outer), found.clone()));
        found
    }

    /// Things up to the end of their group.
    /// - `seen`: pixels outside of these are never needed.
    /// - `outer`: the clip of the group they are in.
    fn some(&mut self, seen: Bounds, outer: u32, to: &mut Vec<Node>) -> Ending {
        let scene = self.scene;
        while let Some(item) = scene.items.get(self.at) {
            self.at += 1;
            match &item.what {
                What::Mask => return Ending::Mask,
                What::End => return Ending::End,
                What::Begin(group) => {
                    let (left, clips) = self.clipping(item.clip, outer);
                    let left = left.and(seen);
                    let sigma = group.blur.max(0.0) / 2.0 * scene.scale;
                    let reach = if sigma < 0.05 { 0 } else { blur::reach(sigma) };
                    let edges = settled(group.area, self.device).1.map_or(group.area, |edges| edges.rect());
                    let area = if group.area.is_empty() { Bounds::NONE } else { Bounds::around(edges) };
                    let inner = area.and(left.grow(reach));
                    let bounds = inner.grow(reach).and(left);
                    if inner.is_empty() || bounds.is_empty() || group.opacity <= 0.0 { self.pass_group(); continue }
                    let mut items = Vec::new();
                    let mut mask = None;
                    let mut ending = self.some(inner, item.clip, &mut items);
                    while ending == Ending::Mask { ending = self.some(inner, item.clip, mask.get_or_insert_with(Vec::new)) }
                    let (opacity, colorfulness) = (group.opacity.min(1.0), group.colorfulness.max(0.0));
                    let sigma = if reach == 0 { 0.0 } else { sigma };
                    to.push(Node::Group(Together { items, mask, inner, bounds, clips, opacity, colorfulness, sigma, done: None }));
                }
                what => if item.opacity > 0.0 { self.one(what, self.device.then_in(item.xf), item.clip, item.opacity, seen, outer, to) },
            }
        }
        Ending::Out
    }

    fn pass_group(&mut self) {
        let mut deep = 1;
        while deep > 0 && let Some(item) = self.scene.items.get(self.at) {
            self.at += 1;
            match item.what { What::Begin(_) => deep += 1, What::End => deep -= 1, _ => {} }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn one(&mut self, what: &What, device: Xf, clip: u32, opacity: f32, seen: Bounds, outer: u32, to: &mut Vec<Node>) {
        let (left, clips) = self.clipping(clip, outer);
        let seen = seen.and(left);
        if seen.is_empty() || device.inverse().is_none() { return }
        let mut add = |cover: Cover, paint: Paint| {
            let bounds = cover.bounds().and(seen);
            if !bounds.is_empty() { to.push(Node::Draw { cover, bounds, clips: clips.clone(), paint }) }
        };
        match what {
            What::Shape { area, corners, fill, line } => {
                if area.is_empty() || line.is_some_and(|line| line <= 0.0) { return }
                if let Some(paint) = paint(fill, *area, device, opacity) { add(Cover::shape(*area, *corners, *line, device), paint) }
            }
            What::Path { path, fill, line } => {
                let Some(cover) = Cover::path(path, line.as_ref(), device) else { return };
                let area = if matches!(fill, Fill::Solid(_)) { Rect::ZERO } else { path.bounds() };
                if let Some(paint) = paint(fill, area, device, opacity) { add(cover, paint) }
            }
            What::Shadow { area, corners, color, radius } => {
                if area.is_empty() || color.a <= 0.0 { return }
                add(Cover::shadow(*area, *corners, radius.max(0.0) / 2.0 * device.scale(), device, seen), Paint::Solid(strong(*color, opacity)));
            }
            What::Picture { picture, area, part, corners, tint } => {
                if let Some(paint) = self.picture(picture, *area, *part, *tint, device, opacity) { add(Cover::shape(*area, *corners, None, device), paint) }
            }
            What::Film { area, corners } => {
                if area.is_empty() { return }
                let paint = match self.film {
                    Film::Black => Some(Paint::Solid(strong(Color::BLACK, opacity))),
                    Film::Hole => Some(Paint::Hole),
                    Film::Picture(picture) => self.picture(picture, *area, pplay_draw::rect(0.0, 0.0, 1.0, 1.0), None, device, opacity),
                };
                if let Some(paint) = paint { add(Cover::shape(*area, *corners, None, device), paint) }
            }
            What::Glyphs { run, at, color } => self.letters(run, *at, run.color.unwrap_or(*color), opacity, device, seen, clips, to),
            What::Begin(_) | What::Mask | What::End => {}
        }
    }

    fn picture(&mut self, picture: &Picture, area: Rect, part: Rect, tint: Option<Color>, device: Xf, opacity: f32) -> Option<Paint> {
        if area.is_empty() || part.is_empty() || picture.width == 0 || picture.height == 0 { return None }
        let (device, _) = settled(area, device);
        // From the screen's pixels to the picture's.
        let size = picture.size();
        let place = Xf::moved(part.x * size.w, part.y * size.h).then_in(Xf::scaled(part.w * size.w / area.w, part.h * size.h / area.h)).then_in(Xf::moved(-area.x, -area.y));
        let map = place.then_in(device.inverse()?);
        let level = levels::number(map.a.hypot(map.b).max(map.c.hypot(map.d)));
        Some(Paint::Picture { picture: picture.clone(), levels: self.kept.levels(picture), level, map, opacity, tint: tint.map(|color| strong(color, opacity)) })
    }

    #[allow(clippy::too_many_arguments)]
    fn letters(&mut self, run: &GlyphRun, at: Point, color: Color, opacity: f32, device: Xf, seen: Bounds, clips: Clips, to: &mut Vec<Node>) {
        let size = run.size * device.scale() as f32;
        if size.is_nan() || size <= 0.0 { return }
        let color = strong(color, opacity);
        let by = size / run.size;
        let bolder = run.bolder * by;
        let little = 1e-6 * device.scale();
        let is_upright = device.b.abs() < little && device.c.abs() < little && device.a > 0.0 && (device.a - device.d).abs() < 1e-3 * device.a;
        if is_upright && (size <= LARGEST || run.is_colored) {
            let mut letters = Vec::with_capacity(run.glyphs.len());
            let mut all: Option<Bounds> = None;
            for one in &run.glyphs {
                let foot = device.point(at + point(one.x as f64, one.y as f64));
                let quarters = if run.is_colored { foot.x.round() * 4.0 } else { (foot.x * 4.0).round() };
                let (x, shift) = ((quarters / 4.0).floor(), quarters.rem_euclid(4.0) as u8);
                // Long before it is drawn: whether it can be seen at all.
                if foot.y + (size as f64) * 2.0 < seen.top as f64 || foot.y - (size as f64) * 2.0 > seen.bottom as f64 { continue }
                let Some(mask) = self.kept.letter(run, one.id, size, shift, bolder) else { continue };
                let (x, y) = (x as i32 + mask.left, foot.y.round() as i32 - mask.top);
                let bounds = Bounds::new(x, y, x + mask.width as i32, y + mask.height as i32).and(seen);
                if bounds.is_empty() { continue }
                all = Some(all.map_or(bounds, |all| Bounds::new(all.left.min(bounds.left), all.top.min(bounds.top), all.right.max(bounds.right), all.bottom.max(bounds.bottom))));
                letters.push(Letter { mask, x, y });
            }
            if let Some(bounds) = all { to.push(Node::Letters { letters, bounds, clips, color }) }
            return;
        }
        for one in &run.glyphs {
            // The letter is as large as on the screen, so that its curves are as fine, and then goes to its place through the item's points.
            let way = device.then_in(Xf::moved(at.x + one.x as f64, at.y + one.y as f64)).then_in(Xf::scaled(1.0 / by as f64, 1.0 / by as f64));
            if run.is_colored && let Some(mask) = self.kept.letter(run, one.id, size, 0, bolder).filter(|mask| mask.is_colored) {
                let area = pplay_draw::rect(mask.left as f64, -mask.top as f64, mask.width as f64, mask.height as f64);
                let cover = Cover::shape(area, pplay_draw::Corners::NONE, None, way);
                let bounds = cover.bounds().and(seen);
                let Some(back) = way.inverse() else { continue };
                let map = Xf::moved(-area.x, -area.y).then_in(back);
                if !bounds.is_empty() { to.push(Node::Draw { cover, bounds, clips: clips.clone(), paint: Paint::Letter { mask, map, opacity } }) }
                continue;
            }
            let Some(cover) = glyph::outline(&run.font, one.id, size, bolder, run.leans).and_then(|path| Cover::path(&path, None, way)) else { continue };
            let bounds = cover.bounds().and(seen);
            if !bounds.is_empty() { to.push(Node::Draw { cover, bounds, clips: clips.clone(), paint: Paint::Solid(color) }) }
        }
    }
}

/// From 0 to 255 and multiplied with its opacity.
pub(crate) fn strong(color: Color, opacity: f32) -> [f32; 4] {
    let all = color.a.clamp(0.0, 1.0) * opacity.min(1.0) * 255.0;
    [color.r.clamp(0.0, 1.0) * all, color.g.clamp(0.0, 1.0) * all, color.b.clamp(0.0, 1.0) * all, all]
}

fn paint(fill: &Fill, area: Rect, device: Xf, opacity: f32) -> Option<Paint> {
    let (stops, kind) = match fill {
        Fill::Solid(color) => return (color.a > 0.0).then(|| Paint::Solid(strong(*color, opacity))),
        Fill::Linear { stops, from, to } => {
            let (from, to) = (area.at(*from), area.at(*to));
            let way = to - from;
            let long = way.x * way.x + way.y * way.y;
            // Between a place and itself there is only the last colour.
            let kind = if long <= 0.0 { Kind::Linear { across: 0.0, down: 0.0, from: 1.0 } } else {
                Kind::Linear { across: way.x / long, down: way.y / long, from: -(from.x * way.x + from.y * way.y) / long }
            };
            (stops, kind)
        }
        Fill::Radial { stops, center, from, to } => (stops, Kind::Radial { center: area.at(*center), from: *from, to: *to }),
        Fill::Angular { stops, center } => (stops, Kind::Angular { center: area.at(*center) }),
    };
    match &stops[..] {
        [] => None,
        [one] => Some(Paint::Solid(strong(one.color, opacity))),
        _ => {
            // A place never lies before the one of the colour before it.
            let mut least = f32::NEG_INFINITY;
            let stops = stops.iter().map(|stop| { least = least.max(stop.at); Stop { at: least, ..*stop } }).collect();
            Some(Paint::Gradient(Gradient { stops, kind, map: device.inverse()?, opacity: opacity.min(1.0) }))
        }
    }
}

const _: () = { const fn across_threads<T: Send + Sync>() {} across_threads::<Node>(); across_threads::<Plan>(); across_threads::<OnceLock<Vec<u8>>>(); };
