//! What is done to the film before it is sized: networks, the viewer's shaders, less noise, no steps. Everything that takes long to make ready is made on a thread of its own, and
//! until then the film is shown without it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use pplay_d3d::Graphics;
use pplay_reel::Frame;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use crate::card::*;
use crate::drawn::Drawn;
use crate::film::Stage;
use crate::files::{Files, Kept, Parts};
use crate::finer::Finer;
use crate::look::{Effect, Steps};
use crate::nets::{About, Input, Line, Meant, Net, Output};
use crate::painter::code;
use crate::place::{Grid, Place};
use crate::quiet::Quiet;
use crate::sizing;
use crate::whole::Planes;

/// What a set is made for. Another film or another size needs new ones. `millis` is how long a picture may take, which makes none of them wrong.
#[derive(Clone, Copy, Debug)]
struct For { film: (u32, u32), millis: f64, /// What is done for drawings is only for those that aren't in HDR.
    is_ordinary: bool }

/// A network, which is a smaller one of its family where the card is slow, and what it made last, where it makes only anew what has changed since.
struct Enlarger { line: Line, about: About, own: Option<(Image, Image)>, /// For a network that is meant for drawings. `bold` is how bold it draws lines, for the one that draws them crisp.
    drawn: Option<Box<Drawn>>, bold: Option<i32>, millis: f64 }

enum Ready { Net(Box<Enlarger>), Quiet(Box<Quiet>), Steps(Steps), /// Some of the set's files, which are in `Work`.
    Files(Parts) }
/// One set, ready to be used. Files step in at places that are the same for all of them, so they are kept together.
struct Work { all: Vec<Ready>, files: Option<Box<Files>> }
enum Set { Waits, Ready(Work), Failed }

/// The sets that are wanted, and how far they are.
pub struct Chains { graphics: Graphics, wanted: Vec<Vec<Effect>>, sets: Vec<Set>, of: Option<For>, news: Option<Receiver<(usize, std::result::Result<Work, String>)>>, /// Off as soon as nobody waits for them any more.
    is_wanted: Arc<AtomicBool>, problem: Option<String> }

fn open(graphics: &Graphics, effects: &[Effect], of: For, is_wanted: &AtomicBool) -> std::result::Result<Work, String> {
    let mut all = Vec::with_capacity(effects.len() + 1);
    let mut paths = Vec::new();
    for effect in effects {
        let one = match effect {
            Effect::Steps(steps) => Ready::Steps(*steps),
            Effect::Net(which) => {
                let (name, bold) = crate::kept::named(which);
                let about = crate::nets::all().into_iter().find(|about| about.name == name).ok_or_else(|| format!("There is no network called {which}."))?;
                let line = Line::new(graphics, name, of.film, of.millis).ok_or_else(|| format!("There is no network called {which}."))?;
                let is_drawn = about.meant == Meant::Drawings && !about.sees_picture && (bold.is_some() || of.is_ordinary);
                let drawn = if is_drawn { Some(Box::new(Drawn::new(graphics.device(), of.film).map_err(|problem| problem.to_string())?)) } else { None };
                Ready::Net(Box::new(Enlarger { line, about, own: None, drawn, bold, millis: 0.0 }))
            }
            Effect::Quiet => Ready::Quiet(Box::new(Quiet::new(graphics.device()).map_err(|problem| problem.to_string())?)),
            Effect::File(path) => {
                paths.push(path.clone());
                if let Some(Ready::Files(parts)) = all.last_mut() { parts.files.end = paths.len(); continue }
                Ready::Files(Parts { files: paths.len() - 1..paths.len(), is_last: false })
            }
        };
        all.push(one);
    }
    let files = if paths.is_empty() { None } else { Some(Box::new(Files::open(graphics, &paths, is_wanted)?)) };
    // What is done at the size of the screen comes after everything else.
    match all.last_mut() {
        Some(Ready::Files(parts)) => parts.is_last = true,
        _ => if files.as_ref().is_some_and(|files| files.is_late()) { all.push(Ready::Files(Parts { files: paths.len()..paths.len(), is_last: true })) }
    }
    Ok(Work { all, files })
}

impl Chains {
    pub fn new(graphics: &Graphics) -> Chains { Chains { graphics: graphics.clone(), wanted: Vec::new(), sets: Vec::new(), of: None, news: None, is_wanted: Arc::default(), problem: None } }
    pub fn want(&mut self, sets: &[Vec<Effect>]) { self.is_wanted.store(false, Ordering::Relaxed); (self.wanted, self.sets, self.of, self.news, self.problem) = (sets.to_vec(), Vec::new(), None, None, None) }
    pub fn is_busy(&self) -> bool { self.sets.iter().any(|set| matches!(set, Set::Waits)) }
    pub fn problem(&self) -> Option<&str> { self.problem.as_deref() }
    pub fn fail(&mut self, set: usize, why: String) { if let Some(set) = self.sets.get_mut(set) { *set = Set::Failed } self.problem = Some(why) }

    /// The heaviest that is ready and no heavier than that, for this film. Begins to make them ready where nobody did.
    pub fn best(&mut self, most: usize, frame: &Arc<Frame>) -> Option<usize> {
        if self.wanted.is_empty() { return None }
        let of = For { film: frame.size, millis: if frame.length > 0.001 && frame.length < 1.0 { frame.length * 1000.0 } else { 1000.0 / 24.0 }, is_ordinary: !frame.colour.transfer.is_hdr() && frame.dolby.is_none() };
        if self.of.is_none_or(|known| (known.film, known.is_ordinary) != (of.film, of.is_ordinary)) { self.begin(of) }
        loop {
            match self.news.as_ref().map(|news| news.try_recv()) {
                Some(Ok((at, Ok(ready)))) => if let Some(set) = self.sets.get_mut(at) { *set = Set::Ready(ready) },
                Some(Ok((at, Err(why)))) => { log::warn!("A set of work on the picture can't be used: {why}"); self.fail(at, why) }
                Some(Err(TryRecvError::Disconnected)) => {
                    self.news = None;
                    for set in &mut self.sets { if matches!(set, Set::Waits) { *set = Set::Failed } }
                }
                _ => break,
            }
        }
        (0..self.sets.len().min(most + 1)).rev().find(|at| matches!(self.sets[*at], Set::Ready(_)))
    }
    fn begin(&mut self, of: For) {
        (self.of, self.problem) = (Some(of), None);
        self.sets = self.wanted.iter().map(|_| Set::Waits).collect();
        let (tell, news) = channel();
        self.news = Some(news);
        self.is_wanted.store(false, Ordering::Relaxed);
        self.is_wanted = Arc::new(AtomicBool::new(true));
        let (graphics, wanted, is_wanted) = (self.graphics.clone(), self.wanted.clone(), self.is_wanted.clone());
        let work = move || {
            // The lightest first: something is there soon. Nobody listens any more once the viewer wants something else.
            for (at, effects) in wanted.iter().enumerate() { if tell.send((at, open(&graphics, effects, of, &is_wanted))).is_err() || !is_wanted.load(Ordering::Relaxed) { return } }
        };
        if let Err(problem) = std::thread::Builder::new().name("shaders".into()).spawn(work) { self.problem = Some(problem.to_string()); self.news = None; self.sets.fill_with(|| Set::Failed) }
    }

    /// Once a second: what each network needs, and what everything else does, decides how large the next one may be.
    pub fn look(&mut self, set: Option<usize>, time: f64, all: f64, late: u32) {
        let Some(Set::Ready(ready)) = set.and_then(|set| self.sets.get_mut(set)) else { return };
        for one in &mut ready.all { if let Ready::Net(one) = one { let beside = (all - one.millis).max(0.0); one.line.look(time, beside, 0, late) } }
    }
    /// The network that is at work.
    pub fn network(&self, set: Option<usize>) -> Option<&'static str> {
        let Set::Ready(ready) = self.sets.get(set?)? else { return None };
        ready.all.iter().find_map(|one| match one { Ready::Net(one) => one.line.name(), _ => None })
    }

    /// What of the place on the screen its work depends on, if any does.
    pub fn kept(&self, set: Option<usize>) -> Option<Kept> {
        let Set::Ready(ready) = self.sets.get(set?)? else { return None };
        ready.files.as_ref().map(|files| files.kept()).filter(|kept| *kept != Kept::Anywhere)
    }
    /// It takes the film's numbers for those that other films have.
    pub fn wants_colours(&self, set: usize) -> bool { matches!(self.sets.get(set), Some(Set::Ready(ready)) if ready.files.is_some()) }

    /// Does all of a set to a picture. What it bound it takes away again.
    #[allow(clippy::too_many_arguments)]
    pub fn run(&mut self, set: usize, tools: &mut Tools, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage, frame: &Arc<Frame>, place: &Place) -> Result<Stage> {
        let Some(Set::Ready(Work { all, files })) = self.sets.get_mut(set) else { return Ok(stage.clone()) };
        let is_ordinary = !frame.colour.transfer.is_hdr() && frame.dolby.is_none();
        let mut stage = stage.clone();
        for one in all {
            ways.begin(context);
            let before = stage.clone();
            stage = match one {
                Ready::Quiet(quiet) => quiet.run(device, context, ways, pool, &before)?,
                Ready::Files(parts) => match files { Some(files) => files.run(&mut crate::files::Card { device, context, ways, pool }, tools, parts, &before, frame, place)?, None => before },
                Ready::Steps(steps) => tools.smoothed(device, context, ways, pool, &before, *steps, frame)?,
                // A network wants both apart, and colour half as large.
                Ready::Net(_) if before.is_rgb || before.size != frame.size => before,
                Ready::Net(one) => {
                    let Enlarger { line, about, own, drawn, bold, millis } = one.as_mut();
                    // None as long as the first isn't ready.
                    let Some((net, is_new)) = line.net() else { continue };
                    *millis = net.milliseconds();
                    match tools.enlarged(device, context, ways, pool, &before, net, is_new, about, own, drawn.as_deref_mut().map(|drawn| (drawn, *bold, is_ordinary))) {
                        Ok(after) => after,
                        Err(problem) => { log::warn!("A network broke: {problem}"); one.line.lost(); before }
                    }
                }
            }
        }
        Ok(stage)
    }
}

/// Passes that more than one set may need.
pub struct Tools { planes: Given<Planes>, join: Given<Join>, parts: [ID3D11PixelShader; 3], smooth: (ID3D11PixelShader, ID3D11PixelShader), plain: (ID3D11PixelShader, ID3D11PixelShader), pub finer: Finer }
impl Tools {
    pub fn new(device: &ID3D11Device) -> Result<Tools> {
        Ok(Tools { planes: Given::new(device)?, join: Given::new(device)?, parts: [pixel(device, code!("joined"))?, pixel(device, code!("parted-light"))?, pixel(device, code!("parted-tint"))?], smooth: (pixel(device, code!("smooth-light"))?, pixel(device, code!("smooth-tint"))?), plain: (pixel(device, code!("plain-light"))?, pixel(device, code!("plain-tint"))?), finer: Finer::new(device)? })
    }
    #[allow(clippy::too_many_arguments)]
    fn smoothed(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage, steps: Steps, frame: &Arc<Frame>) -> Result<Stage> {
        let [rounds, alike, reach] = steps.numbers();
        if rounds == 0.0 { return Ok(stage.clone()) }
        // So that the pattern is another one in every picture.
        let number = (frame.at * 1000.0).round().rem_euclid(1009.0) as f32;
        self.planes.set(context, &Planes { smooth: [rounds, alike, reach, number], by: [stage.code[0], stage.code[2].max(stage.code[0] * 0.5), 0.0, 0.0], ..Planes::of(stage) })?;
        self.both(device, context, ways, pool, stage, |tools| &tools.smooth, false)
    }
    /// A pass over light, and one over colour.
    #[allow(clippy::too_many_arguments)]
    fn both(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage, which: impl Fn(&Tools) -> &(ID3D11PixelShader, ID3D11PixelShader), is_float: bool) -> Result<Stage> {
        let (given, views) = ([None, self.planes.buffer()], [Some(stage.light.clone()), Some(stage.tint.clone())]);
        let (one, two) = if is_float { (DXGI_FORMAT_R16_FLOAT, DXGI_FORMAT_R16G16_FLOAT) } else { (DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM) };
        let (light, tint) = (pool.take(device, stage.size, one, false)?, pool.take(device, stage.tint_size, two, false)?);
        ways.draw(context, &which(self).0, &light.target, [0, 0, stage.size.0, stage.size.1], &given, &views);
        ways.draw(context, &which(self).1, &tint.target, [0, 0, stage.tint_size.0, stage.tint_size.1], &given, &views);
        Ok(stage.after(light, tint))
    }
    /// Light from 0 to 1, and colour around a half, in textures as large as the picture.
    pub fn plain(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage) -> Result<Stage> {
        // Dolby's own numbers are from 0 to 1 already.
        let half = if stage.is_rgb || stage.is_dolby { 0.0 } else { 0.5 };
        self.planes.set(context, &Planes { smooth: [stage.code[0], stage.code[1], stage.code[2], stage.code[3] + half], ..Planes::of(stage) })?;
        let after = self.both(device, context, ways, pool, stage, |tools| &tools.plain, true)?;
        Ok(Stage { code: [1.0, 0.0, 1.0, -half], ..after })
    }
    /// One of the two, for what asks for no more.
    #[allow(clippy::too_many_arguments)]
    pub fn plain_one(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage, is_tint: bool) -> Result<Arc<Image>> {
        let half = if stage.is_rgb || stage.is_dolby { 0.0 } else { 0.5 };
        self.planes.set(context, &Planes { smooth: [stage.code[0], stage.code[1], stage.code[2], stage.code[3] + half], ..Planes::of(stage) })?;
        let (shader, size, format) = if is_tint { (&self.plain.1, stage.tint_size, DXGI_FORMAT_R16G16_FLOAT) } else { (&self.plain.0, stage.size, DXGI_FORMAT_R16_FLOAT) };
        let to = pool.take(device, size, format, false)?;
        ways.draw(context, shader, &to.target, [0, 0, size.0, size.1], &[None, self.planes.buffer()], &[Some(stage.light.clone()), Some(stage.tint.clone())]);
        Ok(to)
    }
    /// The whole picture in one texture: red, green and blue, or light and both colours around a half.
    #[allow(clippy::too_many_arguments)]
    pub fn joined(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage, as_colours: bool) -> Result<Arc<Image>> {
        self.join.set(context, &Join::of(stage, as_colours))?;
        let to = pool.take(device, stage.size, DXGI_FORMAT_R16G16B16A16_FLOAT, false)?;
        ways.draw(context, &self.parts[0], &to.target, [0, 0, stage.size.0, stage.size.1], &[None, self.join.buffer()], &[Some(stage.light.clone()), Some(stage.tint.clone())]);
        Ok(to)
    }
    /// Back into light and colour, which has as many dots then.
    #[allow(clippy::too_many_arguments)]
    pub fn parted(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, before: &Stage, picture: &View, size: (u32, u32), grid: [Grid; 2]) -> Result<Stage> {
        self.join.set(context, &Join::of(before, true))?;
        let (light, tint) = (pool.take(device, size, DXGI_FORMAT_R16_FLOAT, false)?, pool.take(device, size, DXGI_FORMAT_R16G16_FLOAT, false)?);
        let (given, views) = ([None, self.join.buffer()], [None, None, Some(picture.clone())]);
        ways.draw(context, &self.parts[1], &light.target, [0, 0, size.0, size.1], &given, &views);
        ways.draw(context, &self.parts[2], &tint.target, [0, 0, size.0, size.1], &given, &views);
        let half = if before.is_rgb || before.is_dolby { 0.0 } else { 0.5 };
        Ok(Stage { size, tint_size: size, grid, tint_grid: grid, code: [1.0, 0.0, 1.0, -half], ..before.after(light, tint) })
    }
    /// Larger, or with better colours, by a network.
    #[allow(clippy::too_many_arguments)]
    fn enlarged(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage, net: &mut Net, is_new: bool, about: &About, own: &mut Option<(Image, Image)>, mut drawn: Option<(&mut Drawn, Option<i32>, bool)>) -> Result<Stage> {
        let is_for_colour = about.sees_picture && about.has_colour;
        // Red, green and blue can't be had from Dolby Vision's own numbers.
        if about.sees_picture && stage.is_dolby { return Ok(stage.clone()) }
        let mut from = self.plain(device, context, ways, pool, stage)?;
        // A studio that moved red and blue beside green did that to ordinary films.
        if let Some((drawn, _, true)) = &mut drawn && stage.tint_size.0 * 2 == stage.size.0 + stage.size.0 % 2 && stage.tint_size.1 * 2 == stage.size.1 + stage.size.1 % 2 { from = drawn.righted(device, context, ways, pool, &from)? }
        let whole = if about.sees_picture { Some(self.joined(device, context, ways, pool, stage, !is_for_colour)?) } else { None };
        let (scale, has_colour) = (net.scale().max(1), net.has_colour());
        let sizes = (if is_for_colour { (1, 1) } else { (stage.size.0 * scale, stage.size.1 * scale) }, if has_colour { stage.size } else { (1, 1) });
        let format = if about.sees_picture && !is_for_colour { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_R16_FLOAT };
        let (light, tint) = (pool.take(device, sizes.0, format, true)?, pool.take(device, sizes.1, DXGI_FORMAT_R16G16_FLOAT, true)?);
        let input = Input { light: whole.as_ref().map_or(&from.keeps[0].flat, |whole| &whole.flat), colour: &from.keeps[1].flat };
        if net.finds_changes() {
            // It needs what it made before, and a picture that was made ready ahead must stay as it is.
            if own.as_ref().is_none_or(|(a, b)| (a.size, b.size, a.format) != (light.size, tint.size, format)) {
                *own = Some((Image::new(device, light.size, format, true, 1)?, Image::new(device, tint.size, DXGI_FORMAT_R16G16_FLOAT, true, 1)?));
                net.forget();
            } else if is_new { net.forget() }
            let Some((a, b)) = own else { return Ok(stage.clone()) };
            net.run_changes(context, &input, &Output { light: made(a.access.as_ref())?, colour: made(b.access.as_ref())? })?;
            // SAFETY: each pair is alike.
            unsafe { context.CopyResource(&light.texture, &a.texture); if has_colour { context.CopyResource(&tint.texture, &b.texture) } };
        } else {
            *own = None;
            net.run(context, &input, &Output { light: made(light.access.as_ref())?, colour: made(tint.access.as_ref())? })?;
        }
        ways.begin(context);
        if format == DXGI_FORMAT_R16G16B16A16_FLOAT { return Ok(Stage { way: sizing::Way::Crisp, ..self.parted(device, context, ways, pool, &from, &light.flat, light.size, [Grid::larger(f64::from(scale)); 2])? }) }
        if let Some((drawn, Some(bold), is_ordinary)) = drawn && light.size == (from.size.0 * 2, from.size.1 * 2) && from.tint_size == (from.size.0.div_ceil(2), from.size.1.div_ceil(2)) {
            let (light, tint, led) = drawn.finished(device, context, ways, pool, &mut self.finer, &from, light, bold)?;
            ways.begin(context);
            let keeps = vec![light.clone(), if is_ordinary { tint } else { from.keeps[1].clone() }];
            // Colour is left to the film, and goes after the lines at any size.
            return Ok(Stage { light: light.view.clone(), light_all: light.size, size: light.size, grid: [Grid::larger(2.0); 2], way: sizing::Way::Crisp, tint: keeps[1].view.clone(), led: is_ordinary.then_some(led), keeps, ..from })
        }
        let mut after = from;
        if !is_for_colour {
            // The ones that sharpen as well (DS) are closer with the softer way of sizing.
            (after.light, after.light_all, after.size, after.grid, after.way) = (light.view.clone(), light.size, light.size, [Grid::larger(f64::from(scale)); 2], if about.name.ends_with("DS") { sizing::Way::Soft } else { sizing::Way::Crisp });
            after.keeps.push(light);
        }
        if has_colour {
            // The network was taught with colour on the left dot and between two rows. Where the film has it elsewhere, what comes out lies a quarter of a dot aside.
            let tint_grid = [
                if (after.tint_grid[0].scale - 0.5).abs() < 1e-6 { Grid { scale: 1.0, shift: after.tint_grid[0].shift } } else { Grid::SAME },
                if (after.tint_grid[1].scale - 0.5).abs() < 1e-6 { Grid { scale: 1.0, shift: after.tint_grid[1].shift + 0.25 } } else { Grid::SAME },
            ];
            (after.tint, after.tint_all, after.tint_size, after.tint_grid) = (tint.view.clone(), tint.size, tint.size, tint_grid);
            after.keeps.push(tint);
        }
        Ok(after)
    }
}

/// As parts.hlsl takes it.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct Join { code: [f32; 4], rows: [[f32; 4]; 3], back: [[f32; 4]; 3], from: [i32; 2], tint_from: [i32; 2], tint_way: [f32; 4], tint_within: [f32; 4], tint_one: [f32; 2], half: f32, stored_half: f32 }
impl Join {
    fn of(stage: &Stage, as_colours: bool) -> Join {
        let half = if stage.is_rgb || stage.is_dolby || as_colours { 0.0 } else { 0.5 };
        let m = if as_colours { stage.mix } else { crate::light::ONE };
        let row = |m: &crate::light::Three| -> [[f32; 4]; 3] { std::array::from_fn(|i| [m[i][0] as f32, m[i][1] as f32, m[i][2] as f32, 0.0]) };
        let end = |k: (u32, u32), size: (u32, u32)| [k.0 as f32 + 0.5, k.1 as f32 + 0.5, (k.0 + size.0) as f32 - 0.5, (k.1 + size.1) as f32 - 0.5];
        // From a dot of this picture, by way of the film's own, to one of colour.
        let way = |i: usize, from: u32| { let (scale, shift) = (stage.tint_grid[i].scale / stage.grid[i].scale, stage.tint_grid[i].shift - stage.grid[i].shift * stage.tint_grid[i].scale / stage.grid[i].scale); (scale as f32, shift as f32 + from as f32) };
        let (x, y) = (way(0, stage.tint_from.0), way(1, stage.tint_from.1));
        Join { code: stage.code, rows: row(&m), back: row(&crate::light::inverse(&m)), from: [stage.from.0 as i32, stage.from.1 as i32], tint_from: [stage.tint_from.0 as i32, stage.tint_from.1 as i32], tint_way: [x.0, y.0, x.1, y.1],
            tint_within: end(stage.tint_from, stage.tint_size), tint_one: [1.0 / stage.tint_all.0 as f32, 1.0 / stage.tint_all.1 as f32], half, stored_half: if stage.is_rgb || stage.is_dolby { 0.0 } else { 0.5 } }
    }
}
