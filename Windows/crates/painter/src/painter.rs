//! Draws the film. What is asked of it, and which passes that takes.

use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use pplay_d3d::Graphics;
use pplay_draw::Picture;
use pplay_reel::{Fields, Frame, Transfer};
use pplay_words::Sheet;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use crate::bars::{self, Bars, Judge};
use crate::card::*;
use crate::chain::{Chains, Tools};
use crate::ease::Ease;
use crate::fine::Waves;
use crate::finer::Lie;
use crate::film::{Loader, Stage, Uploads, Views};
use crate::look::{Detail, Lift, Look, Recipe, Screen};
use crate::place::{Place, Placing, Turn, Way};
use crate::sizing::{self, Line};
use crate::whole::{Layers, Wholes};
use crate::work::{Ask, Work, way};

/// Where a picture goes.
pub struct Target<'a> {
    /// Of a swap chain with 8 or 10 bits, or with half floats, which are light then.
    pub view: &'a ID3D11RenderTargetView,
    pub size: (u32, u32),
    pub film: Placing,
    pub screen: Screen,
    pub words: Option<&'a Sheet>,
    /// How bright the film is, for its first and last moments: from 0 to 1. Words have it too.
    pub fade: f32,
}

/// What came of it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Drawn {
    /// Where the film is now: x, y, wide and high on the screen.
    pub film: [u32; 4],
    /// Something that was asked for isn't ready yet, or shows only with the next picture. While a film is paused it is worth drawing again a moment later.
    pub wants_again: bool,
}

/// How things are (PictureState and PictureLoad).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct State {
    /// Which of `Look::sets` is used, and how many there are. `None` while none is.
    pub set: Option<usize>, pub sets: usize,
    /// The network that is at work.
    pub network: Option<&'static str>,
    /// Colour gets light's finest detail (`Look::finer`).
    pub is_finer: bool,
    /// One is still being made ready.
    pub is_preparing: bool,
    /// What the card needs for a picture, in thousandths of a second, and how much of the picture's own time that is.
    pub millis: f64, pub usage: f64,
    /// Textures for the work, in bytes.
    pub memory: u64,
    /// A lighter set than the best, because there is no time for that one.
    pub is_eased: bool,
    /// Why something that was asked for isn't done.
    pub problem: Option<String>,
    /// HDR is made to fit a screen that shows less. An ordinary film shines like one in HDR.
    pub is_toned: bool, pub is_lifted: bool,
    /// Both layers of Dolby Vision are used. The picture was combed and made whole.
    pub has_layer: bool, pub is_made_whole: bool,
    /// Black at the edges that is left out.
    pub bars: Bars,
}

/// As the shaders take it: where things are, in rows of four. See `Place` in film.hlsl.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct Placed {
    lie: [f32; 4], shift: [f32; 2], seen: [f32; 2], tint_way: [f32; 4], tint_within: [f32; 4], tint_one: [f32; 4],
    from: [i32; 2], tint_from: [i32; 2], held: [f32; 2], tint_held: [f32; 2],
    taps: u32, tint_taps: u32, how: u32, picture: u32, fade: f32, step: f32, grain: f32, detail: f32, own_code: [f32; 2], scale: [f32; 2],
}
mod how { pub const SIZED: u32 = 1; pub const TINT_SIZED: u32 = 2; pub const TINT_SAME: u32 = 4; pub const LIT: u32 = 8; pub const TO_LIGHT: u32 = 16; pub const LIT_HDR: u32 = 32; pub const LIT_HLG: u32 = 64; pub const LED: u32 = 128; pub const SIG: u32 = 256; }

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct Scene { film_part: [f32; 4], tint_part: [f32; 4], pace: [f32; 2], none: [f32; 2] }
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct Lettered { screen: [f32; 2], page: [f32; 2], white: f32, way: f32, fade: f32, none: f32 }

/// The sums for sizing in one direction, here and on the card.
pub(crate) struct Sizes { pub line: Line, pub list: List, key: Option<(Way, sizing::Way)> }
impl Sizes {
    pub fn new() -> Sizes { Sizes { line: Line::default(), list: List::new(DXGI_FORMAT_R32_FLOAT), key: None } }
    pub fn set(&mut self, device: &ID3D11Device, context: &Context, way: &Way, how: sizing::Way) -> Result<()> {
        if self.key == Some((*way, how)) { return Ok(()) }
        self.key = None;
        self.line.set(way.length as usize, way.count as usize, way.step, way.begin, how);
        self.list.set(device, context, &self.line.numbers)?;
        self.key = Some((*way, how));
        Ok(())
    }
}

struct Shaders {
    whole: [ID3D11PixelShader; 3], finished: [ID3D11PixelShader; 3], packed: ID3D11PixelShader, across_light: ID3D11PixelShader, across_tint: ID3D11PixelShader, fill: ID3D11ComputeShader, undone: ID3D11PixelShader,
    measure: ID3D11PixelShader, settle: ID3D11PixelShader, bars: ID3D11ComputeShader, words: (ID3D11VertexShader, ID3D11PixelShader),
}
macro_rules! code { ($name:literal) => { include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/", $name, ".cso")) } }
pub(crate) use code;

/// All colours, and what becomes of them.
struct Table { to: ID3D11UnorderedAccessView, view: View, of: Option<(Work, usize)> }
/// In blue and red, which have grey in the middle and more steps near it, and in light.
const COLOURS: u32 = 65;
const LIGHTS: u32 = 129;

/// How much of a scene is bright, for this picture and the one before.
struct Bright { seen: [Image; 2], settled: [Image; 2], turn: usize, of: Option<Key>, has_started: bool }
/// Looks for black bars.
struct Watch { found: Found, reading: Reading, size: (u32, u32), judge: Judge, /// Of the pictures whose numbers are on their way.
    times: std::collections::VecDeque<f64>, last: f64 }
struct Lettering { id: u64, view: View, size: (u32, u32), used: u64 }

/// Which picture something belongs to. Its place in memory isn't used again for as long as somebody has one of these, so no other picture can be taken for it.
#[derive(Clone)]
struct Key { who: Weak<Frame>, at: f64, serial: u32 }
impl Key {
    fn of(frame: &Arc<Frame>) -> Key { Key { who: Arc::downgrade(frame), at: frame.at, serial: frame.serial } }
    fn is(&self, frame: &Arc<Frame>) -> bool { std::ptr::eq(self.who.as_ptr(), Arc::as_ptr(frame)) }
}

/// What was worked out for one picture before it is sized.
struct Ready { of: Key, /// As the film has it, and after all that was done to it.
    own: Stage, stage: Stage, has_layer: bool, is_made_whole: bool, set: Option<usize>, look: u64, /// The place that it is good for, where its work depends on that.
    there: Option<Place> }

pub struct Painter {
    graphics: Graphics,
    ways: Ways, shaders: Shaders, pool: Pool, loader: Loader, wholes: Wholes, layers: Layers, chains: Chains, tools: Tools,
    look: Look, looks: u64,
    work: Given<Work>, placed: Given<Placed>, scene: Given<Scene>, lettered: Given<Lettered>,
    table: Option<Table>, tints: Option<(Arc<[i8]>, View)>, lights: [Option<View>; 2],
    across: Sizes, down: Sizes, tint_across: Sizes, tint_down: Sizes,
    bright: Option<Bright>, watch: Option<Watch>,
    ready: Vec<Ready>,
    places: List, pages: Vec<Lettering>, quads: Vec<[f32; 4]>, drawn: u64,
    /// For drawing, and for what is done before that.
    timers: [Option<Timer>; 2], spent: [(f64, u32); 2],
    /// How much is done: see `Painter::plan`.
    ease: Ease, level: usize, weighed: Instant, drops: i32, is_hot: bool,
    state: State,
    /// Where the last picture went, as the next ones will go there too.
    last: Option<(Placing, (u32, u32))>,
}

impl Painter {
    pub fn new(graphics: &Graphics) -> Result<Painter> {
        let device = graphics.device();
        let shaders = Shaders {
            whole: [pixel(device, code!("whole-straight"))?, pixel(device, code!("whole-table"))?, pixel(device, code!("whole-all"))?],
            finished: [pixel(device, code!("finished-straight"))?, pixel(device, code!("finished-table"))?, pixel(device, code!("finished-all"))?],
            packed: pixel(device, code!("packed"))?, across_light: pixel(device, code!("across-light"))?, across_tint: pixel(device, code!("across-tint"))?, fill: worker(device, code!("table"))?, undone: pixel(device, code!("undone"))?,
            measure: pixel(device, code!("measure"))?, settle: pixel(device, code!("settle"))?, bars: worker(device, code!("bars"))?, words: (corner(device, code!("words-corner"))?, pixel(device, code!("words"))?),
        };
        let timers = [(); 2].map(|()| Timer::new(device).map_err(|problem| log::info!("The card can't say how long it takes: {problem}")).ok());
        Ok(Painter {
            graphics: graphics.clone(), ways: Ways::new(device)?, shaders, pool: Pool::default(),
            loader: Loader { uploads: Uploads::default(), views: Views::default(), paired: pixel(device, code!("paired"))? }, wholes: Wholes::new(device)?, layers: Layers::new(device)?, chains: Chains::new(graphics),
            tools: Tools::new(device)?, look: Look::default(), looks: 0, work: Given::new(device)?, placed: Given::new(device)?, scene: Given::new(device)?, lettered: Given::new(device)?, table: None, tints: None,
            lights: [None, None], across: Sizes::new(), down: Sizes::new(), tint_across: Sizes::new(), tint_down: Sizes::new(), bright: None, watch: None, ready: Vec::new(),
            places: List::new(DXGI_FORMAT_R32G32B32A32_FLOAT), pages: Vec::new(), quads: Vec::new(), drawn: 0, timers, spent: [(0.0, 0); 2], ease: Ease::default(), level: 0, weighed: Instant::now(), drops: 0, is_hot: false, state: State::default(), last: None,
        })
    }

    /// At any time. What has to be compiled is compiled beside, and the picture stays as it is until then.
    pub fn set(&mut self, look: &Look) {
        if *look == self.look { return }
        let is_other = look.sets != self.look.sets;
        if is_other { self.chains.want(&look.sets) }
        if is_other || look.finer.is_some() != self.look.finer.is_some() { self.level = Painter::top(look); self.ease.is_new() }
        if !look.cuts_bars { self.watch = None }
        self.look = look.clone();
        self.looks += 1;
    }
    /// The most that can be done: the last set, and colour that follows light. What goes first when there is no time is the heavier sets, and then that.
    fn top(look: &Look) -> usize { look.sets.len().saturating_sub(1) + usize::from(look.finer.is_some()) }
    /// Which set that is now, and how much finer colour gets.
    fn plan(&self) -> (usize, Option<f32>) {
        let extra = usize::from(self.look.finer.is_some());
        (self.level.saturating_sub(extra), self.look.finer.filter(|_| self.level > 0))
    }
    /// The device gets too hot, or the battery is low: a lighter set is taken, and none is taken that is heavier. `drops` are pictures that came too late since the last time.
    pub fn ease(&mut self, is_hot: bool, drops: u32) { self.is_hot = is_hot; self.drops = self.drops.saturating_add(drops.min(1000) as i32) }
    /// Another film begins, or none. Nothing of the last one is kept.
    pub fn forget(&mut self) {
        self.ready.clear();
        self.loader.clear();
        self.pool.clear();
        self.pages.clear();
        self.wholes.forget();
        (self.watch, self.bright) = (None, None);
        self.state = State::default();
    }

    /// Works ahead on a picture that comes later: brings it to the card, and does what takes longest. Returns at once where there is nothing to gain.
    pub fn prepare(&mut self, frame: &Arc<Frame>, size: (u32, u32)) {
        let is_light = matches!(frame.pixels, pplay_reel::Pixels::Card(_)) && self.look.sets.is_empty() && frame.layer.is_none();
        if is_light || frame.fields != Fields::None || self.ready.len() > 4 { return }
        let placing = self.last.filter(|last| last.1 == size).map_or(Placing::whole(size), |last| last.0);
        let crop = if self.look.cuts_bars { self.known_bars(frame) } else { Bars::NOTHING }.film(frame.size);
        let turn = Turn { turns: frame.turns, is_mirrored: frame.is_mirrored };
        let Some(place) = Place::new(crop, placing.of((crop[2], crop[3]), frame.dot, turn), size, turn) else { return };
        if self.ready.iter().any(|one| one.of.is(frame) && one.look == self.looks && one.there.as_ref().is_none_or(|there| there.is_for(&place))) { return }
        let graphics = self.graphics.clone();
        let _lock = graphics.lock();
        let context = graphics.context();
        let is_timed = self.timers[1].as_mut().is_some_and(|timer| timer.begin(context));
        self.ways.begin(context);
        if let Err(problem) = self.made_ready(context, frame, &place) { log::warn!("A picture could not be made ready: {problem}") }
        if is_timed && let Some(timer) = &mut self.timers[1] { timer.end(context) }
        // SAFETY: sends what was asked for to the card, so that it can begin.
        unsafe { context.ClearState(); context.Flush() };
    }

    pub fn draw(&mut self, frame: &Arc<Frame>, target: &Target) -> Result<Drawn> {
        let graphics = self.graphics.clone();
        let _lock = graphics.lock();
        let context = graphics.context();
        self.weigh(context, frame.length);
        let is_timed = self.timers[0].as_mut().is_some_and(|timer| timer.begin(context));
        self.ways.begin(context);
        let drawn = self.paint(context, frame, target);
        if is_timed && let Some(timer) = &mut self.timers[0] { timer.end(context) }
        // SAFETY: nothing of ours stays with whoever draws next.
        unsafe { context.ClearState() };
        self.pool.tidy();
        self.state.memory = self.pool.weight();
        drawn
    }

    /// Lighter or heavier work, by what the last pictures took.
    fn weigh(&mut self, context: &Context, length: f64) {
        let time = if length > 0.001 && length < 1.0 { length * 1000.0 } else { 1000.0 / 24.0 };
        let mut is_hopeless = false;
        for (timer, spent) in self.timers.iter_mut().zip(&mut self.spent) {
            if let Some(timer) = timer { timer.read(context, |millis| { *spent = (spent.0 + millis, spent.1 + 1); is_hopeless |= self.ease.is_hopeless(millis / time) }) }
        }
        let top = Painter::top(&self.look);
        if is_hopeless && self.level > 0 && self.look.eases_off { self.level -= 1; self.ease.is_new() }
        if self.weighed.elapsed() < Duration::from_secs(1) { return }
        self.weighed = Instant::now();
        let [drawing, ahead] = std::mem::take(&mut self.spent).map(|(millis, count)| if count > 0 { millis / f64::from(count) } else { 0.0 });
        let is_known = drawing > 0.0;
        if is_known { self.state.millis = drawing + ahead; self.state.usage = self.state.millis / time }
        let usage = if is_known { self.state.usage } else { 0.0 };
        let drops = std::mem::take(&mut self.drops);
        if is_known { self.chains.look(self.state.set, time, self.state.millis, drops.max(0) as u32) }
        // One that isn't there yet can't be too heavy.
        if top > 0 && (self.look.sets.is_empty() || self.state.set.is_some()) {
            let (usage, drops) = if self.look.eases_off { (usage, drops) } else { (usage.min(Ease::MOST), 0) };
            let next = self.ease.choose(self.level as i32, top as i32, usage, drops, self.is_hot).max(0) as usize;
            if next != self.level { self.level = next; self.ease.is_new() }
        }
    }

    /// Everything that is done to a picture before it is sized.
    fn made_ready(&mut self, context: &Context, frame: &Arc<Frame>, place: &Place) -> Result<usize> {
        let set = self.chains.best(self.plan().0, frame);
        let there = self.chains.kept(set).map(|kept| place.for_work(kept));
        if let Some(at) = self.ready.iter().position(|one| one.of.is(frame) && one.look == self.looks && one.set == set && one.there == there) { return Ok(at) }
        // The same picture in another look. A picture of before the one that shows isn't needed any more.
        self.ready.retain(|one| !one.of.is(frame) && one.of.serial == frame.serial && one.of.at >= frame.at);
        let device = &self.graphics.device().clone();
        let mut stage = self.loader.load(&self.graphics, context, &self.ways, &mut self.pool, frame)?;
        let (mut has_layer, mut is_made_whole) = (false, false);
        if self.look.adds_layer && let (Some(layer), Some(dolby)) = (&frame.layer, &frame.dolby) {
            let second = self.loader.load(&self.graphics, context, &self.ways, &mut self.pool, layer)?;
            if let Some(both) = self.layers.add(device, context, &self.ways, &mut self.pool, dolby, &stage, &second)? { stage = both; has_layer = true }
        }
        if self.look.makes_whole && frame.fields != Fields::None && frame.size.1 >= 32 {
            stage = self.wholes.make(context, device, &self.ways, &mut self.pool, &stage, frame.fields == Fields::TopFirst)?;
            is_made_whole = true;
        }
        let own = stage.clone();
        if let Some(set) = set {
            if stage.is_dolby && self.chains.wants_colours(set) { stage = self.undone(context, frame, &stage)? }
            match self.chains.run(set, &mut self.tools, device, context, &self.ways, &mut self.pool, &stage, frame, place) {
                Ok(after) => stage = after,
                Err(problem) => { log::warn!("The film is shown without its shaders: {problem}"); // A file that asks for a picture of an impossible size.
                    self.chains.fail(set, if problem.code() == E_INVALIDARG { crate::files::WRONG.why.into() } else { problem.message() })
                }
            }
            self.ways.begin(context);
        }
        self.ready.push(Ready { of: Key::of(frame), own, stage, has_layer, is_made_whole, set, look: self.looks, there });
        Ok(self.ready.len() - 1)
    }

    /// Files were written for red, green and blue, or for light and colour as other films have them. Dolby Vision's own numbers mean something else, so its pictures become ones like
    /// any other in HDR first.
    fn undone(&mut self, context: &Context, frame: &Arc<Frame>, stage: &Stage) -> Result<Stage> {
        let Some(dolby) = &frame.dolby else { return Ok(stage.clone()) };
        let device = self.graphics.device();
        let mut work = Work::new(Ask { frame, look: &self.look, screen: &Screen::default(), is_undone: false }, stage.code);
        if stage.is_bent { work.flags &= !way::CURVES }
        self.work.set(context, &work)?;
        let way = |at: usize| (stage.tint_grid[at].scale, stage.tint_grid[at].shift);
        let (x, y) = (way(0), way(1));
        let (from, size) = ((stage.tint_from.0 as f32, stage.tint_from.1 as f32), (stage.tint_size.0 as f32, stage.tint_size.1 as f32));
        self.placed.set(context, &Placed { tint_way: [x.0 as f32, y.0 as f32, x.1 as f32 + from.0, y.1 as f32 + from.1], tint_within: [from.0 + 0.5, from.1 + 0.5, from.0 + size.0 - 0.5, from.1 + size.1 - 0.5],
            tint_one: [1.0 / stage.tint_all.0 as f32, 1.0 / stage.tint_all.1 as f32, 0.0, 0.0], from: [stage.from.0 as i32, stage.from.1 as i32], ..Placed::default() })?;
        let curves = if work.has(way::CURVES) { Some(self.layers.curves(device, context, &dolby.mapping)?) } else { None };
        let to = self.pool.take(device, stage.size, DXGI_FORMAT_R16G16B16A16_FLOAT, false)?;
        let mut views = nothing();
        (views[0], views[1]) = (Some(stage.light.clone()), Some(stage.tint.clone()));
        if let Some((_, table, pieces)) = &curves { (views[8], views[9]) = (Some(table.clone()), Some(pieces.clone())) }
        self.ways.draw(context, &self.shaders.undone, &to.target, [0, 0, stage.size.0, stage.size.1], &[self.work.buffer(), self.placed.buffer(), curves.map(|curves| curves.0)], &views);
        let as_others = Stage { is_dolby: false, is_bent: false, mix: crate::light::unmixed(pplay_reel::Matrix::Bt2020, false), ..stage.clone() };
        self.tools.parted(device, context, &self.ways, &mut self.pool, &as_others, &to.flat, stage.size, stage.grid)
    }

    fn paint(&mut self, context: &Context, frame: &Arc<Frame>, target: &Target) -> Result<Drawn> {
        let device = self.graphics.device().clone();
        self.drawn += 1;
        let mut desc = D3D11_RENDER_TARGET_VIEW_DESC::default();
        // SAFETY: a question to a view that lives.
        unsafe { target.view.GetDesc(&mut desc) };
        let is_light = desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
        let step = match desc.Format { DXGI_FORMAT_R10G10B10A2_UNORM => 1.0 / 1023.0, DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_UNORM => 0.0, _ => 1.0 / 255.0 };
        // Half floats are light whatever the screen does, and then one that isn't in HDR shows as much as an ordinary one.
        let white = crate::light::WHITE;
        let screen = if is_light && !target.screen.is_hdr { Screen { is_hdr: true, peak: white, full: white, least: 0.0, white } } else { target.screen };
        let unit = if target.screen.is_hdr { 80.0 } else { white };

        let black = if self.look.cuts_bars { self.known_bars(frame) } else { Bars::NOTHING };
        let turn = Turn { turns: frame.turns, is_mirrored: frame.is_mirrored };
        let crop = black.film(frame.size);
        let place = Place::new(crop, target.film.of((crop[2], crop[3]), frame.dot, turn), target.size, turn);
        self.last = Some((target.film, target.size));
        let covers = place.as_ref().is_some_and(|place| place.seen == [0, 0, target.size.0, target.size.1]);
        // SAFETY: a target that lives. What the film covers needn't be cleared.
        if !covers { unsafe { context.ClearRenderTargetView(target.view, &[0.0, 0.0, 0.0, 1.0]) } }
        self.state.bars = black;
        let Some(place) = place else { self.letter(&device, context, target, is_light, unit)?; return Ok(Drawn { film: [0; 4], wants_again: false }) };

        let at = self.made_ready(context, frame, &place)?;
        let (own, stage, set) = (self.ready[at].own.clone(), self.ready[at].stage.clone(), self.ready[at].set);
        (self.state.set, self.state.sets, self.state.has_layer, self.state.is_made_whole) = (set, self.look.sets.len(), self.ready[at].has_layer, self.ready[at].is_made_whole);
        self.state.is_preparing = self.chains.is_busy();
        self.state.is_eased = self.level < Painter::top(&self.look);
        self.state.network = self.chains.network(set);
        self.state.problem = self.chains.problem().map(str::to_string);
        let mut wants_again = self.state.is_preparing;

        let mut work = Work::new(Ask { frame, look: &self.look, screen: &screen, is_undone: frame.dolby.is_some() && !stage.is_dolby }, stage.code);
        if stage.is_bent { work.flags &= !way::CURVES }
        self.state.is_toned = work.has(way::TONE);
        self.state.is_lifted = work.has(way::LIGHTS | way::RECIPE);
        self.passes(&device, context, frame, (&own, &stage), &place, work, target.view, &Ending { step, is_light, unit, fade: target.fade.clamp(0.0, 1.0), is_ordinary: !frame.colour.transfer.is_hdr() && frame.dolby.is_none() })?;
        self.letter(&device, context, target, is_light, unit)?;
        self.look_for_bars(&device, context, frame);
        wants_again |= self.look.cuts_bars && black == Bars::NOTHING && self.watch.as_ref().is_some_and(|watch| !watch.times.is_empty());
        Ok(Drawn { film: place.seen, wants_again })
    }

    /// From what was made ready to the screen, in as few passes as it takes.
    #[allow(clippy::too_many_arguments)]
    fn passes(&mut self, device: &ID3D11Device, context: &Context, frame: &Arc<Frame>, (own, stage): (&Stage, &Stage), place: &Place, work: Work, view: &ID3D11RenderTargetView, end: &Ending) -> Result<()> {
        let (light_x, light_y) = (place.across.on(stage.grid[0]), place.down.on(stage.grid[1]));
        let (tint_x, tint_y) = (place.across.on(stage.tint_grid[0]), place.down.on(stage.tint_grid[1]));
        let is_same = light_x.is_same() && light_y.is_same();
        let is_smaller = light_x.step > 1.0 + 1e-9 || light_y.step > 1.0 + 1e-9;
        let is_hdr = work.has(way::PQ | way::HLG);
        let is_hlg = is_hdr && frame.colour.transfer == Transfer::Hlg;
        // Where colour is red and blue themselves, all three have to be sized alike.
        // Live-action 2x networks shrink in power/gamma light (without full-PQ collapse on HDR); drawn anime stays in gamma-space anti-ringed Crisp.
        // Meaningful SDR enlargements (>= 1.25x) run in sigmoidized light for sharper edges and text without halos.
        let is_live_crisp = stage.way == sizing::Way::Crisp && !self.look.is_drawn && stage.led.is_none();
        let is_lit = !stage.is_rgb && is_smaller && (stage.way == sizing::Way::Lit || is_live_crisp);
        let is_sig = !stage.is_rgb && !is_hdr && light_x.step <= 0.8 + 1e-9 && light_y.step <= 0.8 + 1e-9;
        let size_way = if stage.is_rgb { sizing::Way::Whole } else if is_lit { sizing::Way::Lit } else if stage.way == sizing::Way::Lit { sizing::Way::Whole } else { stage.way };
        // Colour uses anti-ringed Lanczos 3 / fitted-Kaiser strips whenever resizing (and not paired with anime's Catmull-Rom led path).
        let has_all_colour = stage.tint_grid.iter().zip(&stage.grid).all(|(tint, light)| tint.scale == light.scale);
        let sizes_tint = stage.led.is_none() && stage.tint_grid[0].scale > 0.0 && !(tint_x.is_same() && tint_y.is_same()) && (!is_same || has_all_colour);
        let tint_way = if stage.is_rgb { sizing::Way::Whole } else { sizing::Way::Colour };
        let mut placed = Placed {
            lie: place.turn, shift: place.shift, seen: [place.seen[0] as f32, place.seen[1] as f32],
            tint_way: [tint_x.step as f32, tint_y.step as f32, (tint_x.begin + f64::from(tint_x.from + stage.tint_from.0)) as f32, (tint_y.begin + f64::from(tint_y.from + stage.tint_from.1)) as f32],
            tint_within: [(stage.tint_from.0 + tint_x.from) as f32 + 0.5, (stage.tint_from.1 + tint_y.from) as f32 + 0.5, (stage.tint_from.0 + tint_x.from + tint_x.length) as f32 - 0.5, (stage.tint_from.1 + tint_y.from + tint_y.length) as f32 - 0.5],
            tint_one: [1.0 / stage.tint_all.0 as f32, 1.0 / stage.tint_all.1 as f32, 1.0 / stage.tint_size.0.div_ceil(2) as f32, 1.0 / stage.tint_size.1.div_ceil(2) as f32],
            from: [(stage.from.0 + light_x.from) as i32, (stage.from.1 + light_y.from) as i32], tint_from: [(stage.tint_from.0 + tint_x.from) as i32, (stage.tint_from.1 + tint_y.from) as i32],
            fade: end.fade, step: end.step, own_code: [2.0, -0.5], scale: [10000.0 / end.unit, 0.0], ..Placed::default()
        };
        if stage.led.is_some() { placed.how |= how::LED }
        let is_lit_hdr = is_lit && is_hdr && stage.way == sizing::Way::Lit;
        if is_lit { placed.how |= how::LIT | if is_lit_hdr && is_hlg { how::LIT_HDR | how::LIT_HLG } else if is_lit_hdr { how::LIT_HDR } else { 0 } }
        else if is_sig { placed.how |= how::SIG }
        if is_same {
            placed.from = [placed.from[0] + light_x.begin.round() as i32, placed.from[1] + light_y.begin.round() as i32];
        } else {
            self.across.set(device, context, &light_x, size_way)?;
            self.down.set(device, context, &light_y, size_way)?;
        }
        if sizes_tint { self.tint_across.set(device, context, &tint_x, tint_way)?; self.tint_down.set(device, context, &tint_y, tint_way)? }
        else if tint_x.is_same() && tint_y.is_same() && stage.tint_grid[0].scale > 0.0 {
            placed.how |= how::TINT_SAME;
            placed.tint_from = [placed.tint_from[0] + tint_x.begin.round() as i32, placed.tint_from[1] + tint_y.begin.round() as i32];
        }
        let lights = if is_lit_hdr { Some(self.lights(device, is_hlg)?) } else { None };

        // First across, and then down together with everything else.
        let work_changed = self.work.set(context, &work)?;
        let given = [self.work.buffer(), self.placed.buffer()];
        let mut light = stage.light.clone();
        let mut tint = stage.tint.clone();
        let mut held: Vec<Arc<Image>> = Vec::new();
        if !is_same {
            (placed.taps, placed.held) = (self.across.line.taps as u32, [self.across.line.held, self.across.line.under]);
            (placed.tint_taps, placed.tint_held) = (self.tint_across.line.taps as u32, [self.tint_across.line.held, self.tint_across.line.under]);
            self.placed.set(context, &placed)?;
            let to = self.pool.take(device, (light_x.count, light_y.length), if is_lit || is_sig { DXGI_FORMAT_R16_FLOAT } else { DXGI_FORMAT_R16_UNORM }, false)?;
            let mut views = nothing();
            (views[0], views[4], views[10]) = (Some(light), self.across.list.view(), lights.clone());
            self.ways.draw(context, &self.shaders.across_light, &to.target, [0, 0, to.size.0, to.size.1], &given, &views);
            light = to.view.clone();
            held.push(to);
            placed.how |= how::SIZED;
            (placed.taps, placed.held) = (self.down.line.taps as u32, [self.down.line.held, self.down.line.under]);
        }
        if sizes_tint {
            (placed.tint_taps, placed.tint_held) = (self.tint_across.line.taps as u32, [self.tint_across.line.held, self.tint_across.line.under]);
            self.placed.set(context, &placed)?;
            let to = self.pool.take(device, (tint_x.count, tint_y.length), DXGI_FORMAT_R16G16_UNORM, false)?;
            let mut views = nothing();
            (views[1], views[5]) = (Some(tint), self.tint_across.list.view());
            self.ways.draw(context, &self.shaders.across_tint, &to.target, [0, 0, to.size.0, to.size.1], &given, &views);
            tint = to.view.clone();
            held.push(to);
            placed.how |= how::TINT_SIZED;
            (placed.tint_taps, placed.tint_held) = (self.tint_down.line.taps as u32, [self.tint_down.line.held, self.tint_down.line.under]);
        }

        // Colour that follows light: where a film has less of it, and where no network leads it or made it (up to 2.5x in SDR, matching fine::Soft::LARGER).
        // Compression cleanup runs at any resized scale below 5K in SDR and any resized scale in HDR.
        let film = (place.across.step, place.down.step);
        let film_same = (film.0 - 1.0).abs() < 1e-9 && (film.1 - 1.0).abs() < 1e-9;
        let finer_can = self.plan().1.filter(|_| stage.led.is_none() && !stage.is_rgb && stage.tint_grid == own.tint_grid && own.tint_grid.iter().all(|grid| grid.scale == 0.5) && own.tint_size.0 >= 8 && own.tint_size.1 >= 8);
        let follows = finer_can.filter(|_| is_hdr || film.0 > 0.39 && film.1 > 0.39);
        let cleans = finer_can.filter(|_| !self.look.is_drawn && !film_same && (is_hdr || u64::from(place.across.count) * u64::from(place.down.count) < 9_000_000));
        self.state.is_finer = follows.is_some() || cleans.is_some();
        // What depends on more than the dot itself has to be seen around it, at the size of the screen.
        let is_packed = follows.is_some() || cleans.is_some() || self.look.detail != Detail::Stays || work.has(way::NEAR);
        let has_table = work.wants_table();
        if has_table { self.fill_table(device, context, &work, work_changed)? }
        let tints = if work.has(way::TINTS) { self.tints(device)? } else { None };
        let bright = if work.has(way::LIGHTS) { Some(self.measured(device, context, frame, stage)?) } else { None };
        let curves = if work.has(way::CURVES) && let Some(dolby) = &frame.dolby { Some(self.layers.curves(device, context, &dolby.mapping)?) } else { None };
        let kind = if work.has(way::STRAIGHT) { 0 } else if has_table { 1 } else { 2 };
        let full = [self.work.buffer(), self.placed.buffer(), curves.as_ref().map(|curves| curves.0.clone())];
        let mut views = nothing();
        (views[0], views[1], views[4], views[5]) = (Some(light), Some(tint), self.down.list.view(), self.tint_down.list.view());
        if let Some(led) = &stage.led { (views[11], views[12]) = (Some(led.stored.flat.clone()), Some(led.changes.flat.clone())) }
        let finish = Placed { grain: if end.is_ordinary { self.look.grain.clamp(0.0, 0.1) } else { 0.0 }, picture: (frame.at * 1000.0) as i64 as u32, detail: self.look.detail.gain(),
            how: placed.how | if end.is_light { how::TO_LIGHT } else { 0 }, ..placed };
        if is_packed {
            self.placed.set(context, &placed)?;
            let size = (place.across.count, place.down.count);
            let to = self.pool.take(device, size, DXGI_FORMAT_R16G16B16A16_UNORM, false)?;
            self.ways.draw(context, &self.shaders.packed, &to.target, [0, 0, size.0, size.1], &full, &views);
            let mut to = to;
            // Light loses what compression left behind once it has its size. Drawn films don't gain by it, and neither does a film that has as many dots as the screen.
            let grows = film.0 < 1.0 || film.1 < 1.0;
            if let Some(sharper) = cleans {
                to = self.tools.finer.held_back(device, context, &self.ways, &mut self.pool, &to, Waves::strength(sharper, is_hdr, grows), is_hdr)?;
            }
            if let Some(sharper) = follows {
                let lie = Lie { step: [film.0, film.1], begin: [f64::from(place.across.from) + place.across.begin, f64::from(place.down.from) + place.down.begin] };
                to = self.tools.finer.followed(device, context, &self.ways, &mut self.pool, &to, own, lie, sharper, self.look.is_drawn, is_hdr)?;
            }
            views = nothing();
            views[6] = Some(to.flat.clone());
            held.push(to);
        }
        if let Some((_, table, pieces)) = curves { (views[8], views[9]) = (Some(table), Some(pieces)) }
        (views[2], views[3], views[7]) = (if has_table { self.table.as_ref().map(|table| table.view.clone()) } else { None }, tints, bright);
        self.placed.set(context, &finish)?;
        let shaders = if is_packed { &self.shaders.finished } else { &self.shaders.whole };
        self.ways.draw(context, &shaders[kind], view, place.seen, &full, &views);
        Ok(())
    }

    fn fill_table(&mut self, device: &ID3D11Device, context: &Context, work: &Work, _changed: bool) -> Result<()> {
        // What the film's numbers are, and its curves, doesn't matter for it.
        let of = Work { code: [0.0; 4], flags: work.flags & !way::CURVES, ..*work };
        let tints = if work.has(way::TINTS) { self.tints(device)? } else { None };
        let number = self.tints.as_ref().filter(|_| tints.is_some()).map_or(0, |tints| Arc::as_ptr(&tints.0) as *const u8 as usize);
        if self.table.is_none() {
            let desc = D3D11_TEXTURE3D_DESC { Width: COLOURS, Height: COLOURS, Depth: LIGHTS, MipLevels: 1, Format: DXGI_FORMAT_R16G16B16A16_UNORM, Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32, CPUAccessFlags: 0, MiscFlags: 0 };
            let (mut texture, mut to, mut view) = (None, None, None);
            // SAFETY: descriptions and places for the answers live for the calls.
            unsafe {
                device.CreateTexture3D(&desc, None, Some(&mut texture))?;
                let texture = made(texture)?;
                device.CreateUnorderedAccessView(&texture, None, Some(&mut to))?;
                device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            }
            self.table = Some(Table { to: made(to)?, view: made(view)?, of: None });
        }
        let Some(table) = &mut self.table else { return Ok(()) };
        if table.of.as_ref() == Some(&(of, number)) { return Ok(()) }
        let mut views = nothing();
        views[3] = tints;
        self.ways.run(context, &self.shaders.fill, &[Some(table.to.clone())], (COLOURS.div_ceil(8), COLOURS.div_ceil(8), LIGHTS.div_ceil(4)), &[self.work.buffer()], &views);
        table.of = Some((of, number));
        Ok(())
    }

    /// The light that each of 1024 numbers stands for.
    fn lights(&mut self, device: &ID3D11Device, is_hlg: bool) -> Result<View> {
        if let Some(view) = &self.lights[usize::from(is_hlg)] { return Ok(view.clone()) }
        let all: Vec<f32> = (0..1024).map(|at| crate::work::light_of(at as f32 / 1023.0, is_hlg)).collect();
        let desc = D3D11_TEXTURE1D_DESC { Width: 1024, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R32_FLOAT, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0 };
        let data = D3D11_SUBRESOURCE_DATA { pSysMem: all.as_ptr() as *const _, SysMemPitch: 4096, SysMemSlicePitch: 0 };
        let (mut texture, mut view) = (None, None);
        // SAFETY: as many numbers as the texture has, which are copied.
        unsafe { device.CreateTexture1D(&desc, Some(&data), Some(&mut texture))?; device.CreateShaderResourceView(&made(texture)?, None, Some(&mut view))? };
        let view: View = made(view)?;
        self.lights[usize::from(is_hlg)] = Some(view.clone());
        Ok(view)
    }

    /// The colours that a title has of its own.
    fn tints(&mut self, device: &ID3D11Device) -> Result<Option<View>> {
        let Lift::Release(recipe) = &self.look.lift else { return Ok(None) };
        let Some(tints) = recipe.tints() else { return Ok(None) };
        if let Some((known, view)) = &self.tints && Arc::ptr_eq(known, tints) { return Ok(Some(view.clone())) }
        let side = Recipe::SIDE as u32;
        let dots: Vec<[i8; 4]> = tints.as_chunks::<3>().0.iter().map(|[r, g, b]| [*r, *g, *b, 0]).collect();
        let desc = D3D11_TEXTURE3D_DESC { Width: side, Height: side, Depth: side, MipLevels: 1, Format: DXGI_FORMAT_R8G8B8A8_SNORM, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0, MiscFlags: 0 };
        let data = D3D11_SUBRESOURCE_DATA { pSysMem: dots.as_ptr() as *const _, SysMemPitch: side * 4, SysMemSlicePitch: side * side * 4 };
        let (mut texture, mut view) = (None, None);
        // SAFETY: as many numbers as the texture has, which are copied.
        unsafe { device.CreateTexture3D(&desc, Some(&data), Some(&mut texture))?; device.CreateShaderResourceView(&made(texture)?, None, Some(&mut view))? };
        let view: View = made(view)?;
        self.tints = Some((tints.clone(), view.clone()));
        Ok(Some(view))
    }

    /// How much of the scene is bright, once for each picture.
    fn measured(&mut self, device: &ID3D11Device, context: &Context, frame: &Arc<Frame>, stage: &Stage) -> Result<View> {
        if self.bright.is_none() {
            let (large, one) = (|| Image::new(device, (64, 32), DXGI_FORMAT_R16G16_FLOAT, false, 7), || Image::new(device, (1, 1), DXGI_FORMAT_R16G16_FLOAT, false, 1));
            self.bright = Some(Bright { seen: [large()?, large()?], settled: [one()?, one()?], turn: 0, of: None, has_started: false });
        }
        let Some(bright) = &mut self.bright else { return Err(windows::Win32::Foundation::E_POINTER.into()) };
        if bright.of.as_ref().is_some_and(|of| of.is(frame)) { return Ok(bright.settled[bright.turn].flat.clone()) }
        // A jump is a cut as well.
        let goes_on = bright.has_started && bright.of.as_ref().is_some_and(|last| last.serial == frame.serial);
        bright.turn = 1 - bright.turn;
        let (now, before) = (bright.turn, 1 - bright.turn);
        let length = if frame.length > 0.0 && frame.length < 1.0 { frame.length as f32 } else { 1.0 / 24.0 };
        // A second to get used to a picture with fewer lights, and a fifth of that to one with more.
        let pace = if goes_on { [1.0 - (-length).exp(), 1.0 - (-length * 5.0).exp()] } else { [1.0, 1.0] };
        let (mut a, mut b) = (D3D11_SHADER_RESOURCE_VIEW_DESC::default(), D3D11_TEXTURE2D_DESC::default());
        // SAFETY: questions to objects that live; the film's planes are 2D textures.
        unsafe { stage.light.GetDesc(&mut a); let resource = stage.light.GetResource()?; windows::core::Interface::cast::<ID3D11Texture2D>(&resource)?.GetDesc(&mut b) };
        let part = |from: (u32, u32), size: (u32, u32), all: (u32, u32)| [from.0 as f32 / all.0 as f32, from.1 as f32 / all.1 as f32, size.0 as f32 / all.0 as f32, size.1 as f32 / all.1 as f32];
        self.scene.set(context, &Scene { film_part: part(stage.from, stage.size, (b.Width, b.Height)), tint_part: part(stage.tint_from, stage.tint_size, stage.tint_all), pace, none: [0.0; 2] })?;
        let given = [self.work.buffer(), self.scene.buffer()];
        self.ways.draw(context, &self.shaders.measure, &bright.seen[now].target, [0, 0, 64, 32], &given, &[Some(stage.light.clone()), Some(stage.tint.clone())]);
        // SAFETY: made with levels, and not a target any more.
        unsafe { context.OMSetRenderTargets(None, None); context.GenerateMips(&bright.seen[now].flat) };
        self.ways.draw(context, &self.shaders.settle, &bright.settled[now].target, [0, 0, 1, 1], &given,
            &[None, None, Some(bright.seen[now].flat.clone()), Some(bright.seen[before].flat.clone()), Some(bright.settled[before].flat.clone())]);
        (bright.of, bright.has_started) = (Some(Key::of(frame)), true);
        Ok(bright.settled[now].flat.clone())
    }

    /// The black that is known of by now.
    fn known_bars(&self, frame: &Frame) -> Bars {
        // The film may say it itself.
        if let Some(said) = said_bars(frame) { return said }
        self.watch.as_ref().filter(|watch| watch.size == frame.size).map_or(Bars::NOTHING, |watch| watch.judge.bars)
    }
    /// Four times a second of the film, for as long as it isn't decided. What the card found is there some pictures later.
    fn look_for_bars(&mut self, device: &ID3D11Device, context: &Context, frame: &Arc<Frame>) {
        if !self.look.cuts_bars || said_bars(frame).is_some() { return }
        if self.watch.as_ref().is_none_or(|watch| watch.size != frame.size) {
            let count = frame.size.0 + frame.size.1;
            let made = Found::new(device, count, false).and_then(|found| Ok((Reading::new(device, found.size)?, found)));
            let Ok((reading, found)) = made else { return };
            self.watch = Some(Watch { found, reading, size: frame.size, judge: Judge::default(), times: Default::default(), last: f64::NEG_INFINITY });
        }
        let Some(watch) = &mut self.watch else { return };
        if watch.judge.is_done { return }
        let size = (frame.size.0 as usize, frame.size.1 as usize);
        let cut = watch.judge.bars;
        if let Some((holds, seen)) = watch.reading.take(context, size.0 + size.1, |lit| if cut == Bars::NOTHING { (true, Bars::of(lit, size)) } else { (cut.hold(lit, size), None) }) {
            let time = watch.times.pop_front().unwrap_or(frame.at);
            if holds { watch.judge.see(seen, time) } else { watch.judge.give_back() }
        }
        if (frame.at - watch.last).abs() >= 0.25 && watch.reading.can_ask() && !watch.judge.is_done && let Ok(stage) = self.loader.load(&self.graphics, context, &self.ways, &mut self.pool, frame) {
            watch.last = frame.at;
            watch.times.push_back(frame.at);
            // To steps of eight bits, with black at 16.
            let code = stage.code;
            let by = if frame.dolby.is_some() { code[0] * 256.0 } else if frame.colour.is_full { code[0] * 255.0 } else { code[0] * 219.0 };
            let planes = crate::whole::Planes { from: [stage.from.0 as i32, stage.from.1 as i32], size: [frame.size.0 as i32, frame.size.1 as i32], by: [0.0, 0.0, by, 0.0], ..Default::default() };
            if self.wholes.planes.set(context, &planes).is_ok() {
                // SAFETY: a buffer of ours.
                unsafe { context.ClearUnorderedAccessViewUint(&watch.found.access, &[0; 4]) };
                self.ways.run(context, &self.shaders.bars, &[Some(watch.found.access.clone())], (bars::ACROSS.div_ceil(32), (frame.size.0 + frame.size.1).div_ceil(8), 1), &[None, self.wholes.planes.buffer()], &[Some(stage.light.clone())]);
                watch.reading.ask(context, &watch.found);
            }
        }
    }

    /// The words, over everything.
    fn letter(&mut self, device: &ID3D11Device, context: &Context, target: &Target, is_light: bool, unit: f32) -> Result<()> {
        let Some(sheet) = target.words.filter(|sheet| !sheet.patches.is_empty() && sheet.page.width > 0 && sheet.page.height > 0) else { return Ok(()) };
        let page = &sheet.page;
        let size = (page.width, page.height);
        if page.bytes.len() < size.0 as usize * size.1 as usize * 4 || size.0 > 16384 || size.1 > 16384 { return Ok(()) }
        let at = match self.pages.iter().position(|one| one.id == page.id) {
            Some(at) => at,
            None => {
                let now = self.drawn;
                self.pages.retain(|one| now - one.used < 240);
                if self.pages.len() >= 4 && let Some(oldest) = (0..self.pages.len()).min_by_key(|at| self.pages[*at].used) { self.pages.swap_remove(oldest); }
                let desc = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0 };
                let data = D3D11_SUBRESOURCE_DATA { pSysMem: page.bytes.as_ptr() as *const _, SysMemPitch: size.0 * 4, SysMemSlicePitch: 0 };
                let (mut texture, mut view) = (None, None);
                // SAFETY: the page has as many bytes as the texture takes, which was looked at above, and they are copied.
                unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture))?; device.CreateShaderResourceView(&made(texture)?, None, Some(&mut view))? };
                self.pages.push(Lettering { id: page.id, view: made(view)?, size, used: now });
                self.pages.len() - 1
            }
        };
        self.pages[at].used = self.drawn;
        self.quads.clear();
        for patch in &sheet.patches { self.quads.extend([patch.from.map(|v| v as f32), patch.to]) }
        self.places.set(device, context, &self.quads)?;
        let white = if target.screen.is_hdr || is_light { sheet.brightness * if target.screen.is_hdr { target.screen.white() } else { unit } } else { sheet.brightness };
        // What is light is so many times 80 nits, or as bright as ordinary white.
        let white = if is_light { white * 80.0 / unit } else { white };
        self.lettered.set(context, &Lettered { screen: [target.size.0 as f32, target.size.1 as f32], page: [self.pages[at].size.0 as f32, self.pages[at].size.1 as f32], white,
            way: if is_light { 2.0 } else if target.screen.is_hdr { 1.0 } else { 0.0 }, fade: target.fade.clamp(0.0, 1.0), none: 0.0 })?;
        // SAFETY: a target that lives; the film may have been drawn into a part of it only.
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(target.view.clone())]), None);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: target.size.0 as f32, Height: target.size.1 as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
        }
        self.ways.patches(context, (&self.shaders.words.0, &self.shaders.words.1), sheet.patches.len() as u32, self.lettered.buffer(), self.places.view(), &self.pages[at].view);
        Ok(())
    }

    pub fn state(&self) -> State { self.state.clone() }

    /// The picture as it is now, in the film's own size and without words, for an ordinary screen. Waits for the graphics card.
    pub fn take(&mut self, frame: &Arc<Frame>) -> Result<Picture> {
        let turn = Turn { turns: frame.turns, is_mirrored: frame.is_mirrored };
        let [_, _, wide, high] = self.state.bars.film(frame.size);
        let dot = if frame.dot.is_finite() && frame.dot > 0.1 && frame.dot < 10.0 { frame.dot } else { 1.0 };
        // Wider dots make a wider picture, never a lower one.
        let (wide, high) = (f64::from(wide) * dot.max(1.0), f64::from(high) / dot.min(1.0));
        let size = if turn.is_on_side() { (high, wide) } else { (wide, high) };
        let size = ((size.0.round() as u32).clamp(1, 16384), (size.1.round() as u32).clamp(1, 16384));
        let image = Image::new(self.graphics.device(), size, DXGI_FORMAT_B8G8R8A8_UNORM, false, 1)?;
        let state = self.state.clone();
        self.draw(frame, &Target { view: &image.target, size, film: Placing::whole(size), screen: Screen::default(), words: None, fade: 1.0 })?;
        self.state = state;
        pplay_d3d::read_back(&self.graphics, &image.texture)
    }
}

fn said_bars(frame: &Frame) -> Option<Bars> {
    let [left, right, top, bottom] = frame.dolby.as_ref()?.light.bars?;
    let (wide, high) = (f64::from(frame.size.0.max(1)), f64::from(frame.size.1.max(1)));
    let said = Bars { top: f64::from(top) / high, bottom: f64::from(bottom) / high, left: f64::from(left) / wide, right: f64::from(right) / wide };
    (said.top + said.bottom < 0.6 && said.left + said.right < 0.6).then_some(said)
}

/// What the last pass does besides.
struct Ending { step: f32, is_light: bool, unit: f32, fade: f32, is_ordinary: bool }
fn nothing() -> [Option<View>; 13] { [const { None }; 13] }
