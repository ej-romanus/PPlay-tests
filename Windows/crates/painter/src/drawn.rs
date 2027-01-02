//! What a drawn film gets besides the network that makes its lines crisp (`shaders/drawn.hlsl`): red and blue go back to where green is, the lines are finished and kept true to the
//! film, and colour loses its haze beside them and goes along with the crisp light. The processor only looks at a few numbers now and then, on a thread of its own, and nothing waits.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use crate::aside::{self, Shift};
use crate::card::*;
use crate::film::Stage;
use crate::finer::Finer;
use crate::kept::{self, Field, Fit, Lines};
use crate::nets::halves::to_float;
use crate::painter::code;

/// As drawn.hlsl takes it.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct About {
    size: [i32; 2], tint_size: [i32; 2], place: [f32; 2], noise: f32, step: f32, bell: [f32; 8], wide: [f32; 8],
    gain: f32, least: f32, narrow: f32, most: f32, soft: f32, deep: f32, red: [f32; 2], blue: [f32; 2], more_red: [f32; 2], more_blue: [f32; 2], none: [f32; 2],
    over: [f32; 4], down: [f32; 4], alike: f32, much: f32, from: [i32; 2],
}

struct Shaders {
    line_ways: ID3D11ComputeShader, line_even: ID3D11ComputeShader, line_narrow: ID3D11ComputeShader, across: ID3D11ComputeShader, down: ID3D11ComputeShader, missing: ID3D11ComputeShader, back: ID3D11ComputeShader,
    haze: ID3D11ComputeShader, cleaned: ID3D11ComputeShader, stored: ID3D11ComputeShader, right: [ID3D11ComputeShader; 3],
    spots: ID3D11ComputeShader, fields: ID3D11ComputeShader, field: ID3D11ComputeShader, grain: ID3D11ComputeShader, middle: ID3D11ComputeShader,
}

/// The crisp light as soft as colour is stored, and how colour goes along with it.
#[derive(Clone)]
pub struct Led { pub stored: Arc<Image>, pub changes: Arc<Image> }

/// Numbers that shaders leave for the processor.
struct Told { found: Found, reading: Reading, count: usize }
impl Told {
    fn new(device: &ID3D11Device, count: usize) -> Result<Told> { let found = Found::new(device, count as u32, false)?; Ok(Told { reading: Reading::new(device, found.size)?, found, count }) }
}

enum Job { Fit(Field, bool), Aside { light: Vec<f32>, tint: Vec<[f32; 2]>, size: (usize, usize), mix: [f32; 4], shot: u32 } }
enum Answer { Fit(Fit, bool), Aside(Option<Shift>, u32) }
/// Does the sums that take some milliseconds. It sleeps until there are some, and ends when nobody wants any more.
struct Helper { ask: Sender<Job>, hear: Receiver<Answer> }
impl Helper {
    fn new() -> std::io::Result<Helper> {
        let ((ask, jobs), (tell, hear)) = (channel::<Job>(), channel());
        std::thread::Builder::new().name("lines".into()).spawn(move || {
            for job in jobs {
                let answer = match job {
                    Job::Fit(field, is_another) => Answer::Fit(kept::measure(&field), is_another),
                    Job::Aside { light, tint, size, mix, shot } => Answer::Aside(aside::measure(&aside::Middle { w: size.0, h: size.1, light: &light, tint: &tint }, mix), shot),
                };
                if tell.send(answer).is_err() { return }
            }
        })?;
        Ok(Helper { ask, hear })
    }
}

/// For one film.
pub struct Drawn {
    shaders: Shaders, about: Given<About>, helper: Option<Helper>,
    size: (u32, u32),
    spots: Told, field: Told, busy: Found, middle: Told,
    /// Whether the next picture is measured, for its lines and for where its colours lie.
    wants_field: bool, wants_middle: Option<u32>,
    seen: Vec<f32>, fit: Fit, is_looking: bool, is_another: bool, looked: u32,
    watch: aside::Watch, mix: [f32; 4],
}
impl Drawn {
    pub fn new(device: &ID3D11Device, size: (u32, u32)) -> Result<Drawn> {
        let shaders = Shaders {
            line_ways: worker(device, code!("line-ways"))?, line_even: worker(device, code!("line-even"))?, line_narrow: worker(device, code!("line-narrow"))?, across: worker(device, code!("kept-across"))?,
            down: worker(device, code!("kept-down"))?, missing: worker(device, code!("kept-missing"))?, back: worker(device, code!("kept-back"))?, haze: worker(device, code!("haze"))?,
            cleaned: worker(device, code!("cleaned"))?, stored: worker(device, code!("as-stored"))?,
            right: [worker(device, code!("right-apart"))?, worker(device, code!("right-light"))?, worker(device, code!("right-tint"))?], spots: worker(device, code!("spots"))?,
            fields: worker(device, code!("fields"))?, field: worker(device, code!("field"))?, grain: worker(device, code!("grain"))?, middle: worker(device, code!("middle"))?,
        };
        let (wide, high) = field_of(size);
        let (half_wide, half_high) = middle_of(size);
        let grains = grains(size);
        Ok(Drawn { shaders, about: Given::new(device)?, helper: Helper::new().ok(), size, spots: Told::new(device, kept::SPOTS.0 * kept::SPOTS.1)?, field: Told::new(device, 1 + wide * high + grains.1 * grains.2)?,
            busy: Found::new(device, ((size.0 as usize / wide).max(1) * (size.1 as usize / high).max(1)) as u32, false)?, middle: Told::new(device, half_wide * half_high * 3)?,
            wants_field: false, wants_middle: None, seen: Vec::new(), fit: Fit::default(), is_looking: false, is_another: true, looked: 0, watch: aside::Watch::default(), mix: [0.0; 4] })
    }

    #[cfg(test)]
    pub fn knows(&mut self, fit: Fit) { self.fit = fit }
    #[cfg(test)]
    pub fn fit(&self) -> Fit { self.fit }
    #[cfg(test)]
    pub fn shift(&self) -> Shift { self.watch.shift() }

    fn about(&self, from: &Stage) -> About {
        let pair = |v: (u32, u32)| [v.0 as i32, v.1 as i32];
        let place = from.tint_grid.map(|grid| -grid.shift as f32);
        // Colour that lies on a dot of light was made from those on both sides as well, and colour between two of them from these.
        let share = |place: f32| if place > 0.1 { [0.0, 0.5, 0.5, 0.0] } else { [0.25, 0.5, 0.25, 0.0] };
        let m = &from.mix;
        About { size: pair(from.size), tint_size: pair(from.tint_size), place, over: share(place[0]), down: share(place[1]), step: grains(self.size).0 as f32,
            more_red: [m[0][2] as f32, -m[1][2] as f32], more_blue: [-m[1][1] as f32, m[2][1] as f32], ..About::default() }
    }

    /// Hears what was found in pictures before this one, and asks for what has to be known of this one.
    fn listen(&mut self, context: &Context) {
        if let Some(helper) = &self.helper {
            while let Ok(answer) = helper.hear.try_recv() {
                match answer {
                    // What another scene shows is taken as it is.
                    Answer::Fit(fit, is_another) => { self.fit = Fit::settled(if is_another { Fit::default() } else { self.fit }, fit); self.is_looking = false }
                    Answer::Aside(shift, shot) => if let Some(shift) = shift { self.watch.add(shift, shot) },
                }
            }
        }
        let (size, helper) = (self.size, &self.helper);
        if let Some(now) = self.spots.reading.take(context, self.spots.count, |all| all.iter().map(|v| f32::from_bits(*v)).collect::<Vec<_>>()) {
            self.is_another |= self.seen.is_empty() || kept::is_cut(&self.seen, &now);
            if self.watch.wants(&now.iter().map(|v| v * 219.0 / 255.0).collect::<Vec<_>>()) { self.wants_middle = Some(self.watch.shot()) }
            self.seen = now;
            self.looked += 1;
            // Looked at again twice a second and when another scene begins.
            if !self.is_looking && (self.is_another || !self.fit.any() || self.looked >= 12) { self.wants_field = true }
        }
        if let Some(found) = self.field.reading.take(context, self.field.count, |all| field_from(all, size)) {
            self.is_looking = false;
            if let (Some(field), Some(helper)) = (found, helper) {
                let is_another = std::mem::take(&mut self.is_another);
                self.looked = 0;
                self.is_looking = helper.ask.send(Job::Fit(field, is_another)).is_ok();
            }
        }
        let (mix, shot) = (self.mix, self.watch.shot());
        if let Some(job) = self.middle.reading.take(context, self.middle.count, |all| middle_from(all, size, mix, shot)) && let Some(helper) = helper { let _ = helper.ask.send(job); }
    }

    /// Red and blue back in their place, where they lie beside green. `from` is the film's own picture, light from 0 to 1.
    pub fn righted(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, from: &Stage) -> Result<Stage> {
        self.listen(context);
        let mut about = self.about(from);
        self.mix = [about.more_red[0], about.more_blue[0], about.more_red[1], about.more_blue[1]];
        let (light, tint) = (&from.keeps[0].flat, &from.keeps[1].flat);
        if self.spots.reading.can_ask() {
            self.about.set(context, &about)?;
            ways.run(context, &self.shaders.spots, &[Some(self.spots.found.access.clone())], (1, 1, 1), &[None, self.about.buffer()], &[Some(light.clone())]);
            self.spots.reading.ask(context, &self.spots.found);
        }
        let half = middle_of(self.size);
        if self.wants_middle.is_some() && self.middle.reading.can_ask() && self.helper.is_some() && half.0 >= 160 && half.1 >= 90 {
            self.wants_middle = None;
            about.from = [(from.tint_size.0 as i32 - half.0 as i32) / 2, (from.tint_size.1 as i32 - half.1 as i32) / 2];
            self.about.set(context, &about)?;
            ways.run(context, &self.shaders.middle, &[Some(self.middle.found.access.clone())], ((half.0 as u32).div_ceil(8), (half.1 as u32).div_ceil(8), 1), &[None, self.about.buffer()], &[Some(light.clone()), Some(tint.clone())]);
            self.middle.reading.ask(context, &self.middle.found);
        }
        let shift = self.watch.shift();
        if !shift.any() { return Ok(from.clone()) }
        (about.red, about.blue) = (shift.red, shift.blue);
        self.about.set(context, &about)?;
        let given = [None, self.about.buffer()];
        let apart = pool.take(device, from.size, DXGI_FORMAT_R16G16_FLOAT, true)?;
        let (to_light, to_tint) = (pool.take(device, from.size, DXGI_FORMAT_R16_FLOAT, true)?, pool.take(device, from.tint_size, DXGI_FORMAT_R16G16_FLOAT, true)?);
        for (shader, to, a, b) in [(&self.shaders.right[0], &apart, light, tint), (&self.shaders.right[1], &to_light, light, &apart.flat), (&self.shaders.right[2], &to_tint, tint, &apart.flat)] {
            ways.run(context, shader, &[to.access.clone()], groups(to.size), &given, &[Some(a.clone()), Some(b.clone())]);
        }
        Ok(from.after(to_light, to_tint))
    }

    /// Finishes what the network made of `from`, twice as large. Gives the light, and with it colour without haze and what leads it.
    #[allow(clippy::too_many_arguments)]
    pub fn finished(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, finer: &mut Finer, from: &Stage, large: Arc<Image>, bold: i32) -> Result<(Arc<Image>, Arc<Image>, Led)> {
        let (film, tint) = (from.keeps[0].flat.clone(), from.keeps[1].flat.clone());
        let mut about = self.about(from);
        if self.wants_field && self.field.reading.can_ask() && self.helper.is_some() {
            self.wants_field = false;
            self.is_looking = true;
            self.about.set(context, &about)?;
            let (given, views) = ([None, self.about.buffer()], [Some(film.clone()), Some(large.flat.clone()), None, None, Some(self.busy.view.clone())]);
            let ((wide, high), grains) = (field_of(self.size), grains(self.size));
            // SAFETY: a buffer of ours.
            unsafe { context.ClearUnorderedAccessViewUint(&self.busy.access, &[0; 4]) };
            let fields = ((self.size.0 as usize / wide).max(1) as u32 * 76, (self.size.1 as usize / high).max(1) as u32 * 43);
            ways.run(context, &self.shaders.fields, &[Some(self.busy.access.clone())], (fields.0.div_ceil(8), fields.1.div_ceil(8), 1), &given, &views[..1]);
            ways.run(context, &self.shaders.field, &[Some(self.field.found.access.clone())], ((wide as u32).div_ceil(8), (high as u32).div_ceil(8), 1), &given, &views);
            ways.run(context, &self.shaders.grain, &[Some(self.field.found.access.clone())], ((grains.1 as u32).div_ceil(8), (grains.2 as u32).div_ceil(8), 1), &given, &views[..1]);
            self.field.reading.ask(context, &self.field.found);
        }
        let fit = self.fit;
        let light = if fit.any() { self.kept(device, context, ways, pool, &film, &large, &mut about, fit, Lines::of(bold))? } else { large };
        // How colour goes along with light is learned from the film as it is, where the two are equally soft.
        let changes = finer.changes(device, context, ways, pool, from)?;
        // Ours has three fifths of the film's finest grain at most. In very strong grain the haze can't be told from it.
        let alike = 0.015 + 2.0 * 0.6 * fit.noise;
        (about.noise, about.alike, about.much) = (fit.noise, 0.5 / (alike * alike), ((0.018 - fit.noise) / 0.008).clamp(0.0, 1.0));
        self.about.set(context, &about)?;
        let given = [None, self.about.buffer()];
        let (beside, clean) = (pool.take(device, from.tint_size, DXGI_FORMAT_R16G16B16A16_FLOAT, true)?, pool.take(device, from.tint_size, DXGI_FORMAT_R16G16_FLOAT, true)?);
        ways.run(context, &self.shaders.haze, &[beside.access.clone()], groups(beside.size), &given, &[Some(tint.clone()), None, Some(light.flat.clone())]);
        ways.run(context, &self.shaders.cleaned, &[clean.access.clone()], groups(clean.size), &given, &[Some(beside.flat.clone()), Some(tint), Some(light.flat.clone()), Some(changes.flat.clone())]);
        let stored = pool.take(device, from.tint_size, DXGI_FORMAT_R16_FLOAT, true)?;
        ways.run(context, &self.shaders.stored, &[stored.access.clone()], groups(stored.size), &given, &[Some(light.flat.clone())]);
        Ok((light, clean, Led { stored, changes }))
    }
    /// First the lines, then what is missing.
    #[allow(clippy::too_many_arguments)]
    fn kept(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, film: &View, large: &Arc<Image>, about: &mut About, fit: Fit, lines: Lines) -> Result<Arc<Image>> {
        *about = About { noise: fit.noise, bell: kept::bell(fit.blur, kept::REACH), wide: kept::bell(fit.widest(), kept::REACH), gain: 1.5, least: 0.8 * (0.002 + fit.noise), narrow: lines.narrow, most: lines.most,
            soft: lines.soft, deep: lines.deep, ..*about };
        self.about.set(context, about)?;
        let given = [None, self.about.buffer()];
        let mut four = || pool.take(device, self.size, DXGI_FORMAT_R16G16B16A16_FLOAT, true);
        let (one, two) = (four()?, four()?);
        let mut wide = || pool.take(device, large.size, DXGI_FORMAT_R16_FLOAT, true);
        let (even, narrow, back) = (wide()?, wide()?, wide()?);
        let s = &self.shaders;
        for (shader, to, a, b) in [(&s.line_ways, &one, &large.flat, None), (&s.line_even, &even, &large.flat, Some(&one.flat)), (&s.line_narrow, &narrow, &even.flat, Some(&one.flat)), (&s.across, &one, &narrow.flat, None),
            (&s.down, &two, &one.flat, Some(film)), (&s.missing, &one, &two.flat, None), (&s.back, &back, &one.flat, Some(&narrow.flat))] {
            ways.run(context, shader, &[to.access.clone()], groups(to.size), &given, &[Some(a.clone()), b.cloned()]);
        }
        Ok(back)
    }
}

pub fn groups(size: (u32, u32)) -> (u32, u32, u32) { (size.0.div_ceil(8), size.1.div_ceil(8), 1) }
fn field_of(size: (u32, u32)) -> (usize, usize) { (kept::FIELD.0.min(size.0.max(1) as usize), kept::FIELD.1.min(size.1.max(1) as usize)) }
fn middle_of(size: (u32, u32)) -> (usize, usize) { ((aside::WIDE / 2).min(size.0 as usize / 2).max(1), (aside::HIGH / 2).min(size.1 as usize / 2).max(1)) }
/// How far apart the noise is looked at, and how often across and down. A large picture needn't be looked at more often.
fn grains(size: (u32, u32)) -> (usize, usize, usize) {
    let (wide, high) = (size.0.max(8) as usize, size.1.max(8) as usize);
    let step = (kept::APART..).find(|step| (wide / step) * (high / step) < 20_000).unwrap_or(kept::APART);
    (step, (wide - 3) / step + 1, (high - 3) / step + 1)
}
/// None where a picture has hardly any edges.
fn field_from(all: &[u32], size: (u32, u32)) -> Option<Field> {
    let (w, h) = field_of(size);
    let most = all[0] as f32 / 4096.0;
    if w < 64 || h < 64 || most / ((w / 5) * (h / 5)) as f32 <= 0.01 { return None }
    let (dots, noise) = all[1..].split_at(w * h);
    Some(Field { w, h, film: dots.iter().map(|v| to_float(*v as u16)).collect(), ours: dots.iter().map(|v| to_float((v >> 16) as u16)).collect(),
        noise: kept::middle(&mut noise.iter().map(|v| f32::from_bits(*v)).collect::<Vec<_>>()) })
}
fn middle_from(all: &[u32], size: (u32, u32), mix: [f32; 4], shot: u32) -> Job {
    let (half, high) = middle_of(size);
    let (w, h) = (half * 2, high * 2);
    let pair = |v: u32| [to_float(v as u16), to_float((v >> 16) as u16)];
    let (mut light, mut tint) = (vec![0.0; w * h], Vec::with_capacity(half * high));
    for (at, [above, below, own]) in all.as_chunks::<3>().0.iter().enumerate() {
        let (x, y) = (at % half * 2, at / half * 2);
        light[y * w + x..][..2].copy_from_slice(&pair(*above));
        light[(y + 1) * w + x..][..2].copy_from_slice(&pair(*below));
        tint.push(pair(*own));
    }
    Job::Aside { light, tint, size: (w, h), mix, shot }
}
