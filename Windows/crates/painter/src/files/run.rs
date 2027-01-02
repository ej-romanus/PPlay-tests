//! Draws with the viewer's shaders: each pass where it steps in, with what it asks for (`planInput` in `SMPVMetalGraph.mm`).

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use pplay_d3d::Graphics;
use pplay_reel::Frame;
use smallvec::SmallVec;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Error, Result};

use super::reader::{self, Hook, Pass, Table, WRONG, program};
use super::{counts, is_crisp, make};
use crate::card::*;
use crate::chain::Tools;
use crate::film::Stage;
use crate::painter::{Sizes, code};
use crate::place::{Grid, Place, Way};
use crate::sizing;

/// What every pass may ask for.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct Dimensions { input: [f32; 2], target: [f32; 2], random: f32, frame: i32, pass: [f32; 2] }
/// As files.hlsl takes it.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct Filed { from: [i32; 2], held: [f32; 2], by: [f32; 2], taps: u32, lit: u32 }

/// What each file keeps for its own later passes.
type Own = Vec<Vec<(String, Seen)>>;
enum Shader { Drawn(ID3D11PixelShader), Worked(ID3D11ComputeShader) }
struct Step { pass: Pass, shader: Shader, numbers: Given<Dimensions>, samplers: SmallVec<[Option<ID3D11SamplerState>; 16]>, changes: bool }
struct Looked { name: String, view: View, size: (u32, u32) }
/// One file.
struct Program { steps: Vec<Step>, tables: Vec<Looked> }

/// A picture on the way, and how large it is, which is all that some want to know.
#[derive(Clone)]
struct Seen { image: Arc<Image> }
impl Seen { fn size(&self) -> (u32, u32) { self.image.size } }

/// The files of a set.
pub struct Files { programs: Vec<Program>, crisp: Option<bool>, sizes_matter: bool, is_late: bool, count: i32, /// From one part of a picture's way to the next.
    between: Own,
    sized: [ID3D11PixelShader; 2], light: [ID3D11PixelShader; 2], sigmoid: [ID3D11PixelShader; 2], moved: ID3D11PixelShader, filed: [Given<Filed>; 2], lines: [Sizes; 2] }

/// Which files step in now, and whether all of them do what comes after sizing.
#[derive(Clone, Debug, PartialEq)]
pub struct Parts { pub files: Range<usize>, pub is_last: bool }
/// What of a place a set's work depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept { Anywhere, AsLarge, There }

/// What is needed for each pass.
pub struct Card<'a> { pub device: &'a ID3D11Device, pub context: &'a Context, pub ways: &'a Ways, pub pool: &'a mut Pool }

fn sampler(device: &ID3D11Device, table: Option<&Table>) -> Result<ID3D11SamplerState> {
    let border = if table.is_some_and(|table| table.repeats) { D3D11_TEXTURE_ADDRESS_WRAP } else { D3D11_TEXTURE_ADDRESS_CLAMP };
    let filter = if table.is_some_and(|table| table.is_nearest) { D3D11_FILTER_MIN_MAG_MIP_POINT } else { D3D11_FILTER_MIN_MAG_MIP_LINEAR };
    let desc = D3D11_SAMPLER_DESC { Filter: filter, AddressU: border, AddressV: border, AddressW: border, MaxLOD: f32::MAX, MaxAnisotropy: 1, ComparisonFunc: D3D11_COMPARISON_NEVER, ..Default::default() };
    let mut made_ = None;
    // SAFETY: the description and the place for the answer live for the call.
    unsafe { device.CreateSamplerState(&desc, Some(&mut made_))? };
    made(made_)
}
fn looked(device: &ID3D11Device, table: &Table) -> Result<Looked> {
    let [wide, high, deep] = table.size;
    let data = D3D11_SUBRESOURCE_DATA { pSysMem: table.halves.as_ptr() as *const _, SysMemPitch: wide * 8, SysMemSlicePitch: wide * high * 8 };
    let (format, usage, bind) = (DXGI_FORMAT_R16G16B16A16_FLOAT, D3D11_USAGE_IMMUTABLE, D3D11_BIND_SHADER_RESOURCE.0 as u32);
    let mut view = None;
    // SAFETY: the table has as many numbers as its size says, which reading it made sure of, and they are copied.
    unsafe {
        let resource: ID3D11Resource = match table.sides {
            1 => { let mut it = None; device.CreateTexture1D(&D3D11_TEXTURE1D_DESC { Width: wide, MipLevels: 1, ArraySize: 1, Format: format, Usage: usage, BindFlags: bind, CPUAccessFlags: 0, MiscFlags: 0 }, Some(&data), Some(&mut it))?; made(it)?.into() }
            2 => { let mut it = None; device.CreateTexture2D(&D3D11_TEXTURE2D_DESC { Width: wide, Height: high, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: usage, BindFlags: bind,
                CPUAccessFlags: 0, MiscFlags: 0 }, Some(&data), Some(&mut it))?; made(it)?.into() }
            _ => { let mut it = None; device.CreateTexture3D(&D3D11_TEXTURE3D_DESC { Width: wide, Height: high, Depth: deep, MipLevels: 1, Format: format, Usage: usage, BindFlags: bind, CPUAccessFlags: 0, MiscFlags: 0 }, Some(&data), Some(&mut it))?;
                made(it)?.into() }
        };
        device.CreateShaderResourceView(&resource, None, Some(&mut view))?;
    }
    Ok(Looked { name: table.name.clone(), view: made(view)?, size: (wide, high) })
}

impl Files {
    /// On a thread of its own: it takes from a moment to a minute.
    pub fn open(graphics: &Graphics, paths: &[PathBuf], is_wanted: &AtomicBool) -> std::result::Result<Files, String> {
        let device = graphics.device();
        let names: Vec<String> = paths.iter().map(|path| path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
        let list: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut files = Vec::with_capacity(paths.len());
        for (at, path) in paths.iter().enumerate() {
            // One that does nothing here keeps its place, as others are counted by theirs.
            if !counts(&list, at) { files.push(reader::File::default()); continue }
            let text = std::fs::read(path).map_err(|problem| { log::warn!("A shader can't be read: {problem}"); "The file is gone.".to_string() })?;
            files.push(reader::read(&String::from_utf8_lossy(&text)).map_err(|problem| problem.why.to_string())?);
        }
        let programs: Vec<(String, bool)> = files.iter().flat_map(|file| file.passes.iter().map(move |pass| (program(file, pass), pass.block.is_some()))).collect();
        let mut codes = make::all(&programs, is_wanted)?.into_iter().zip(&programs);
        let plain = |problem: Error| problem.message();
        let smooth = sampler(device, None).map_err(plain)?;
        let mut all = Vec::with_capacity(files.len());
        for file in files {
            let tables = file.tables.iter().map(|table| looked(device, table)).collect::<Result<Vec<_>>>().map_err(plain)?;
            let samplers = file.tables.iter().map(|table| if table.is_nearest || table.repeats { sampler(device, Some(table)) } else { Ok(smooth.clone()) }).collect::<Result<Vec<_>>>().map_err(plain)?;
            let mut steps = Vec::with_capacity(file.passes.len());
            for pass in file.passes {
                let Some((code, program)) = codes.next() else { return Err(WRONG.why.into()) };
                let shader = if program.1 { worker(device, &code).map(Shader::Worked) } else { pixel(device, &code).map(Shader::Drawn) }.map_err(|problem| { make::forget(program); problem.message() })?;
                let samplers = pass.binds.iter().map(|name| Some(file.tables.iter().position(|table| table.name == *name).map_or(&smooth, |at| &samplers[at]).clone())).collect();
                steps.push(Step { changes: reader::changes(&pass), pass, shader, numbers: Given::new(device).map_err(plain)?, samplers });
            }
            all.push(Program { steps, tables });
        }
        let sums = |pass: &Pass| [&pass.when, &pass.width, &pass.height].into_iter().flatten().any(|sum| sum.names("OUTPUT"));
        let steps = || all.iter().flat_map(|one: &Program| &one.steps);
        let (sizes_matter, is_late) = (steps().any(|step| sums(&step.pass) || reader::uses(&step.pass.body, "target_size").next().is_some()), steps().any(|step| step.pass.hooks.iter().any(|hook| hook.is_late())));
        (|| Ok(Files { programs: all, crisp: list.iter().rev().find_map(|name| is_crisp(name)), sizes_matter, is_late, count: 0, between: Vec::new(),
            sized: [pixel(device, code!("sized-across"))?, pixel(device, code!("sized-down"))?], light: [pixel(device, code!("to-light"))?, pixel(device, code!("from-light"))?],
            sigmoid: [pixel(device, code!("to-sigmoid"))?, pixel(device, code!("from-sigmoid"))?], moved: pixel(device, code!("moved"))?, filed: [Given::new(device)?, Given::new(device)?], lines: [Sizes::new(), Sizes::new()] }))().map_err(plain)
    }
    /// Something is done to the film at the size of the screen.
    pub fn is_late(&self) -> bool { self.is_late }
    /// What a picture that they were used on is good for.
    pub fn kept(&self) -> Kept { if self.is_late { Kept::There } else if self.sizes_matter { Kept::AsLarge } else { Kept::Anywhere } }

    /// What it bound is still there afterwards.
    pub fn run(&mut self, card: &mut Card, tools: &mut Tools, parts: &Parts, stage: &Stage, frame: &Arc<Frame>, place: &Place) -> Result<Stage> {
        let Files { programs, crisp, filed, lines, count, sized, light: to_light, sigmoid, moved, is_late, between, .. } = self;
        if parts.files.start == 0 { *count = count.wrapping_add(1); between.clear() }
        between.resize_with(programs.len(), Vec::new);
        let is_late = parts.is_last && *is_late;
        let [for_moving, for_sizing] = filed;
        let every = 0..programs.len();
        // How large the whole film would be on the screen, before anything is cut off.
        let whole = |length: u32, step: f64| ((f64::from(length) / step).round() as u32).clamp(1, 16384);
        let out = (whole(frame.size.0, place.across.step), whole(frame.size.1, place.down.step));
        let mut run = Run { seen: Default::default(), kept: std::mem::take(between), stage: stage.clone(), is_whole: false, film: frame.size, out, count: *count, moved, filed: for_moving };
        let has = |programs: &[Program], range: Range<usize>, wish: &dyn Fn(Hook) -> bool| programs[range].iter().any(|one| one.steps.iter().any(|step| step.pass.hooks.iter().any(|hook| wish(*hook))));
        if !stage.is_rgb {
            for hook in [Hook::Native, Hook::Luma, Hook::Chroma] {
                // Beyond 1080p the networks for colour take more memory and time than there is.
                if !has(programs, parts.files.clone(), &|own| own == hook) || hook == Hook::Native && u64::from(stage.size.0) * u64::from(stage.size.1) > 1920 * 1088 { continue }
                if hook == Hook::Native { run.seen[0] = Some(Seen { image: tools.joined(card.device, card.context, card.ways, card.pool, stage, false)? }) } else { run.ensure(card, tools, hook)? }
                run.all(card, tools, programs, parts.files.clone(), hook)?;
                if hook == Hook::Native { run.seen[0] = None }
            }
        }
        let needs_whole = is_late || has(programs, parts.files.clone(), &|hook| (Hook::Main..=Hook::Prekernel).contains(&hook));
        let mut stage = run.planes(stage, *crisp);
        if !needs_whole { if !parts.is_last { *between = run.kept } return Ok(stage) }

        let size = stage.size;
        run.ensure_film(card, tools, programs, &parts.files, is_late)?;
        run.seen[Hook::Main as usize] = Some(Seen { image: tools.joined(card.device, card.context, card.ways, card.pool, &stage, true)? });
        (run.seen[1], run.seen[2], run.is_whole) = (None, None, true);
        for hook in [Hook::Main, Hook::Linear, Hook::Sigmoid, Hook::Prekernel] {
            if !has(programs, parts.files.clone(), &|own| own == hook) { continue }
            let main = made(run.seen[Hook::Main as usize].clone())?;
            let bends = match hook { Hook::Linear => Some(&*to_light), Hook::Sigmoid => Some(&*sigmoid), _ => None };
            run.seen[hook as usize] = Some(match bends { Some(bends) => run.plain(card, &bends[0], &main)?, None => main });
            run.all(card, tools, programs, parts.files.clone(), hook)?;
            let after = made(run.seen[hook as usize].clone())?;
            if hook != Hook::Main { run.seen[Hook::Main as usize] = Some(match bends { Some(bends) => { run.seen[hook as usize] = None; run.plain(card, &bends[1], &after)? } None => after }) }
        }
        let mut main = made(run.seen[Hook::Main as usize].clone())?;
        if main.size() != size { stage = resized(stage, main.size(), frame.size, *crisp) }
        if is_late {
            // From here on only what of it can be seen, and that is as large as on the screen.
            let base = match stage.way { sizing::Way::Lit => sizing::Way::Whole, way => way };
            let across = place.across.on(stage.grid[0]);
            let down = place.down.on(stage.grid[1]);
            let (down_w, down_h) = (across.step > 1.0 + 1e-9, down.step > 1.0 + 1e-9);
            let is_lit = !frame.colour.transfer.is_hdr() && frame.dolby.is_none() && !stage.is_rgb && stage.way == sizing::Way::Lit;
            for (at, line) in [across, down].iter().enumerate() {
                if at == 0 { run.seen[Hook::Prekernel as usize].get_or_insert(main.clone()); }
                let whole = if at == 0 { main.size().0 } else { main.size().1 };
                if line.is_same() && line.from == 0 && line.count == whole && line.begin.abs() < 1e-4 { continue }
                let lit_mode = if is_lit && if at == 0 { down_w } else { down_h } {
                    if down_w && down_h { if at == 0 { 1 } else { 2 } } else { 3 }
                } else { 0 };
                let way = if lit_mode != 0 { sizing::Way::Lit } else { base };
                lines[at].set(card.device, card.context, line, way)?;
                let size = if at == 0 { (line.count, main.size().1) } else { (main.size().0, line.count) };
                let own = &lines[at].line;
                let to = card.pool.take(card.device, size, DXGI_FORMAT_R16G16B16A16_FLOAT, false)?;
                for_sizing.set(card.context, &Filed { from: if at == 0 { [line.from as i32, 0] } else { [0, line.from as i32] }, held: [own.held, own.under], taps: own.taps as u32, lit: lit_mode, ..Filed::default() })?;
                card.ways.draw(card.context, &sized[at], &to.target, [0, 0, size.0, size.1], &[None, for_sizing.buffer()], &[Some(main.image.flat.clone()), lines[at].list.view()]);
                main = Seen { image: to };
            }
            for hook in [Hook::Postkernel, Hook::Scaled, Hook::Output] {
                run.seen[hook as usize] = Some(main);
                run.all(card, tools, programs, every.clone(), hook)?;
                main = made(run.seen[hook as usize].clone())?;
            }
            let there = |way: &Way, size: u32| {
                let grid = Grid { scale: 1.0 / way.step, shift: -(f64::from(way.from) + way.begin) / way.step };
                grid.resized(way.count, size)
            };
            stage.grid = [there(&place.across, main.size().0), there(&place.down, main.size().1)];
            stage.size = main.size();
        }
        if !parts.is_last { *between = run.kept }
        tools.parted(card.device, card.context, card.ways, card.pool, &stage, &main.image.flat, main.size(), stage.grid)
    }
}

/// Light that has another size than before covers the same.
fn resized(stage: Stage, size: (u32, u32), film: (u32, u32), crisp: Option<bool>) -> Stage {
    let grid = [stage.grid[0].resized(stage.size.0, size.0), stage.grid[1].resized(stage.size.1, size.1)];
    let way = if size.0 <= film.0 { stage.way } else if crisp == Some(true) { sizing::Way::Crisp } else { sizing::Way::Soft };
    Stage { grid, size, way, ..stage }
}

/// What there is of one picture while the files work on it.
struct Run<'a> { seen: [Option<Seen>; 10], kept: Own, stage: Stage, /// Light and colour have met.
    is_whole: bool, film: (u32, u32), out: (u32, u32), count: i32, moved: &'a ID3D11PixelShader, filed: &'a mut Given<Filed> }

impl Run<'_> {
    /// Light, colour or the film as it came, once somebody asks for it.
    fn ensure(&mut self, card: &mut Card, tools: &mut Tools, hook: Hook) -> Result<()> {
        if self.seen[hook as usize].is_some() { return Ok(()) }
        let (light, tint) = (hook == Hook::Luma, hook == Hook::Chroma);
        if light || tint {
            if self.is_whole || self.stage.is_rgb { return Ok(()) }
            self.seen[hook as usize] = Some(Seen { image: tools.plain_one(card.device, card.context, card.ways, card.pool, &self.stage, tint)? });
        } else if hook == Hook::Native { self.seen[0] = Some(Seen { image: tools.joined(card.device, card.context, card.ways, card.pool, &self.stage, true)? }) }
        Ok(())
    }
    /// The film as it came is lost once light and colour have met, so whoever wants it later gets it now.
    fn ensure_film(&mut self, card: &mut Card, tools: &mut Tools, programs: &[Program], range: &Range<usize>, is_late: bool) -> Result<()> {
        let wants = |one: &Program| one.steps.iter().any(|step| step.pass.binds.iter().any(|name| Hook::named(name) == Some(Hook::Native)));
        if programs[range.clone()].iter().any(wants) || is_late && programs.iter().any(wants) { self.ensure(card, tools, Hook::Native)? }
        Ok(())
    }
    /// Light and colour after the files for them.
    fn planes(&mut self, before: &Stage, crisp: Option<bool>) -> Stage {
        let mut stage = before.clone();
        if let Some(light) = &self.seen[Hook::Luma as usize] && light.image.format == DXGI_FORMAT_R16_FLOAT {
            if light.size() != stage.size { stage = resized(stage, light.size(), self.film, crisp) }
            (stage.light, stage.light_all, stage.from, stage.code[0], stage.code[1]) = (light.image.view.clone(), light.size(), (0, 0), 1.0, 0.0);
            stage.keeps.push(light.image.clone());
        }
        if let Some(tint) = &self.seen[Hook::Chroma as usize] && tint.image.format == DXGI_FORMAT_R16G16_FLOAT {
            if tint.size() != stage.tint_size {
                // Now as large as the film, and in the same places. One that is as large as before is where it was.
                let to = |film: u32, size: u32| Grid::larger(f64::from(size) / f64::from(film.max(1)));
                (stage.tint_grid, stage.tint_size, stage.led) = ([to(self.film.0, tint.size().0), to(self.film.1, tint.size().1)], tint.size(), None);
            }
            (stage.tint, stage.tint_all, stage.tint_from, stage.code[2], stage.code[3]) = (tint.image.view.clone(), tint.size(), (0, 0), 1.0, if stage.is_dolby { 0.0 } else { -0.5 });
            stage.keeps.push(tint.image.clone());
        }
        stage
    }
    /// One of our own passes, which leaves the size as it is.
    fn plain(&self, card: &mut Card, shader: &ID3D11PixelShader, from: &Seen) -> Result<Seen> {
        let size = from.size();
        let to = card.pool.take(card.device, size, DXGI_FORMAT_R16G16B16A16_FLOAT, false)?;
        card.ways.draw(card.context, shader, &to.target, [0, 0, size.0, size.1], &[], &[Some(from.image.flat.clone())]);
        Ok(Seen { image: to })
    }

    /// Every pass of these files that steps in there.
    fn all(&mut self, card: &mut Card, tools: &mut Tools, programs: &mut [Program], range: Range<usize>, hook: Hook) -> Result<()> {
        for at in range {
            for number in 0..programs[at].steps.len() {
                if programs[at].steps[number].pass.hooks.contains(&hook) { self.one(card, tools, &mut programs[at], at, number, hook)? }
            }
        }
        Ok(())
    }
    fn size(&self, program: &Program, at: usize, base: (u32, u32), name: &str) -> Option<(u32, u32)> {
        if name == "HOOKED" { return Some(base) }
        if name == "OUTPUT" { return Some(self.out) }
        if let Some(table) = program.tables.iter().find(|table| table.name == name) { return Some(table.size) }
        if let Some((_, seen)) = self.kept[at].iter().find(|(own, _)| own == name) { return Some(seen.size()) }
        let hook = Hook::named(name)?;
        if let Some(seen) = &self.seen[hook as usize] { return Some(seen.size()) }
        match hook {
            Hook::Native => Some(self.film),
            Hook::Main => Some(self.stage.size),
            Hook::Luma if !self.is_whole && !self.stage.is_rgb => Some(self.stage.size),
            Hook::Chroma if !self.is_whole && !self.stage.is_rgb => Some(self.stage.tint_size),
            _ => None,
        }
    }
    fn view(&mut self, card: &mut Card, tools: &mut Tools, program: &Program, at: usize, base: &Seen, name: &str) -> Result<Option<View>> {
        if name == "HOOKED" { return Ok(Some(base.image.flat.clone())) }
        if let Some(table) = program.tables.iter().find(|table| table.name == name) { return Ok(Some(table.view.clone())) }
        if let Some((_, seen)) = self.kept[at].iter().find(|(own, _)| own == name) { return Ok(Some(seen.image.flat.clone())) }
        let Some(mut hook) = Hook::named(name) else { return Ok(None) };
        // Until light and colour have met, that is the film as it came.
        if hook == Hook::Main && !self.is_whole { hook = Hook::Native }
        self.ensure(card, tools, hook)?;
        Ok(self.seen[hook as usize].as_ref().map(|seen| seen.image.flat.clone()))
    }
    fn one(&mut self, card: &mut Card, tools: &mut Tools, program: &mut Program, at: usize, number: usize, hook: Hook) -> Result<()> {
        let base = made(self.seen[hook as usize].clone())?;
        let step = &program.steps[number];
        let pass = &step.pass;
        let of = |sum: &Option<reader::Sum>, usual: f64| sum.as_ref().map_or(Some(usual), |sum| sum.of(|name| self.size(program, at, base.size(), name)));
        // mpv passes over what asks for a picture that isn't there, and so does this.
        if of(&pass.when, 1.0).is_none_or(|when| when == 0.0) { return Ok(()) }
        let sides = (of(&pass.width, f64::from(base.size().0)), of(&pass.height, f64::from(base.size().1)));
        let mut views = SmallVec::<[Option<View>; 16]>::new();
        for name in &pass.binds { match self.view(card, tools, program, at, &base, name)? { Some(view) => views.push(Some(view)), None => return Ok(()) } }
        let (Some(wide), Some(high)) = sides else { return Err(E_INVALIDARG.into()) };
        let (wide, high) = (wide.round(), high.round());
        if !(1.0..=16384.0).contains(&wide) || !(1.0..=16384.0).contains(&high) { return Err(E_INVALIDARG.into()) }
        let size = (wide as u32, high as u32);
        let parts = match (pass.components, hook) { (0, Hook::Luma) => 1, (0, Hook::Chroma) => 2, (0, _) => 4, (own, _) => own };
        // What goes on as light, as colour or as both has to be read like that.
        let name = if pass.save.is_empty() { hook.name() } else { pass.save.as_str() };
        let next = Hook::named(name).filter(|next| *next == hook || *next == Hook::Chroma && !self.is_whole);
        let parts = match next { Some(Hook::Luma) => 1, Some(Hook::Chroma) => 2, Some(_) => 4, None => parts };
        let format = match parts { 1 => DXGI_FORMAT_R16_FLOAT, 2 => DXGI_FORMAT_R16G16_FLOAT, _ => DXGI_FORMAT_R16G16B16A16_FLOAT };
        let mut to = card.pool.take(card.device, size, format, pass.block.is_some())?;
        let pair = |v: (u32, u32)| [v.0 as f32, v.1 as f32];
        let (random, count) = if step.changes { ((self.count as u32).wrapping_mul(0x9e37_79b1) as f32 / u32::MAX as f32, self.count) } else { (0.0, 0) };
        let (shift, name) = (pass.shift, name.to_string());
        let step = &mut program.steps[number];
        step.numbers.set(card.context, &Dimensions { input: pair(self.film), target: pair(self.out), random, frame: count, pass: pair(size) })?;
        let given = [step.numbers.buffer()];
        match &step.shader {
            Shader::Drawn(shader) => {
                // SAFETY: samplers of ours, which live for as long as the files.
                unsafe { card.context.PSSetSamplers(0, Some(&step.samplers)) };
                card.ways.draw(card.context, shader, &to.target, [0, 0, size.0, size.1], &given, &views);
            }
            Shader::Worked(shader) => {
                let [x, y, ..] = step.pass.block.unwrap_or([8; 4]);
                // SAFETY: as above.
                unsafe { card.context.CSSetSamplers(0, Some(&step.samplers)) };
                card.ways.run(card.context, shader, &[Some(made(to.access.clone())?)], (size.0.div_ceil(x), size.1.div_ceil(y), 1), &given, &views);
            }
        }
        if shift != [0.0; 2] {
            // Its result sits a little beside the film, and says by how much.
            let after = card.pool.take(card.device, size, format, false)?;
            self.filed.set(card.context, &Filed { by: shift, ..Filed::default() })?;
            card.ways.draw(card.context, self.moved, &after.target, [0, 0, size.0, size.1], &[None, self.filed.buffer()], &[Some(to.flat.clone())]);
            to = after;
        }
        let image = Seen { image: to };
        match next {
            Some(next) => self.seen[next as usize] = Some(image),
            None => match self.kept[at].iter_mut().find(|(own, _)| *own == name) { Some(own) => own.1 = image, None => self.kept[at].push((name, image)) },
        }
        // What no later pass of the file asks for makes room for the next.
        let is_later = |k: usize, own: &Hook| *own > hook || *own == hook && k > number;
        self.kept[at].retain(|(name, _)| program.steps.iter().enumerate().any(|(k, step)| {
            let pass = &step.pass;
            pass.hooks.iter().any(|own| is_later(k, own)) && (pass.binds.contains(name) || [&pass.when, &pass.width, &pass.height].into_iter().flatten().any(|sum| sum.names(name)))
        }));
        Ok(())
    }
}
