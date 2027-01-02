//! Which form of a network is the quickest on this card. Nobody can say that ahead: sixteen bits are twice as quick on one card and slower on the next. So
//! each is tried once, on a device of its own that nothing else waits for, and what came of it is remembered until the card or its driver is another one.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_WAIT_TIMEOUT, IDXGIAdapter, IDXGIDevice};
use windows::Win32::System::Threading::{GetCurrentThread, GetThreadPriority, SetThreadPriority, THREAD_PRIORITY, THREAD_PRIORITY_LOWEST};
use windows::core::{Interface, Result};

use super::card::{Card, Times};
use super::model::Model;
use super::plan::{FORMS, Form, SAFE, Sums, steps};
use super::tensor::{self, Tensor};
use super::{Input, Output, made};

/// How one is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way { Shaders(Form), DirectML }

impl Way {
    pub fn name(self) -> String { match self { Way::Shaders(form) => form.name(), Way::DirectML => "directml".into() } }
    pub fn named(name: &str) -> Option<Way> { if name == "directml" { Some(Way::DirectML) } else { Form::named(name).map(Way::Shaders) } }
}

/// The film for which they are tried. What they take goes with its dots.
const SIZE: (u32, u32) = (640, 368);
/// How long the first picture may take. Some drivers only make a shader when it is used, and need seconds for the large ones.
const FIRST: Duration = Duration::from_secs(20);
/// What is as quick as this on the parts that a card has for networks is taken at once, in milliseconds for a million dots of the film: a film in full HD is
/// then done in 0.7 of the time of one of its pictures. Nothing else is tried, as that would keep the card and the processor busy for long.
const GOOD: f64 = 14.0;
/// No other way is tried after this long.
const LONG: Duration = Duration::from_secs(8);

/// A device for trying things out.
pub struct Trial { device: ID3D11Device, context: ID3D11DeviceContext, adapter: IDXGIAdapter }

/// What [`Trial::watch`] saw, in milliseconds.
#[allow(dead_code, reason = "only examples/bench.rs watches")]
pub struct Seen { pub open: f64, pub first: f64, /** When each picture was done after the first, and what the card says it took. */ pub all: Vec<(f64, f64)> }

/// One way, ready to draw.
enum Ready { Card(Box<(Card, Times)>), Tensor(Box<Tensor>) }

impl Trial {
    /// - `quietly`: the driver makes its shaders on this thread alone. By itself it takes a thread for every core of the processor, and for the large networks
    ///   it is busy for many seconds, while a film may be playing.
    pub fn new(adapter: &IDXGIAdapter, quietly: bool) -> Result<Trial> {
        let (mut device, mut context) = (None, None);
        // SAFETY: what comes back goes into places that live on.
        unsafe {
            D3D11CreateDevice(
                adapter, D3D_DRIVER_TYPE_UNKNOWN, Default::default(), if quietly { D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS } else { D3D11_CREATE_DEVICE_FLAG(0) },
                    Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                    D3D11_SDK_VERSION,
                Some(&mut device), None, Some(&mut context),
            )?;
            let device = made(device)?;
            // A film that plays meanwhile goes first.
            if let Ok(dxgi) = device.cast::<IDXGIDevice>() { let _ = dxgi.SetGPUThreadPriority(-7); }
            Ok(Trial { device, context: made(context)?, adapter: adapter.clone() })
        }
    }
    /// Calculates in sixteen bits at all.
    pub fn has_half(&self) -> bool { has_half(&self.device) }
    /// Which ways there are for a network. The plain ones are only for comparing.
    fn ways(&self, model: &Model) -> Vec<Way> {
        let has_half = self.has_half();
        let mut seen: Vec<Vec<u64>> = Vec::new();
        let mut ways: Vec<Way> = FORMS.into_iter().filter(|form| form.sums != Sums::Plain && (has_half || !form.half)).filter(|form| {
            // Some networks are drawn the same way in several forms.
            let same: Vec<u64> = steps(model, *form).iter().map(|step| step.program.key()).collect();
            let is_new = !seen.contains(&same);
            seen.push(same);
            is_new
        }).map(Way::Shaders).collect();
        if tensor::suits(model) { ways.insert(0, Way::DirectML) }
        ways
    }

    /// Milliseconds for a picture each way, or none where it can't be done. The quickest of a few pictures counts: others may use the card too.
    fn measure(&self, model: &Model, size: (u32, u32), ways: &[Way], rounds: usize, most: Duration) -> Vec<Option<f64>> {
        let began = Instant::now();
        let Ok(scene) = Scene::new(&self.device, model, size) else { return vec![None; ways.len()] };
        let mut best = vec![None; ways.len()];
        for (way, best) in ways.iter().zip(&mut best) {
            if began.elapsed() > most { break }
            match self.one(model, size, *way, &scene, rounds) { Ok(took) => *best = took.first().copied(), Err(error) => log::info!("{}: {error}", way.name()) }
        }
        best
    }

    #[allow(dead_code, reason = "only examples/bench.rs watches")]
    /// How one goes for that long. Some drivers give the card a shader that they made in a hurry and a better one later, and only this shows it.
    pub fn watch(&self, which: &str, size: (u32, u32), way: Way, long: Duration) -> Result<Seen> {
        let model = Model::read(super::pace::plain(which)).ok_or_else(super::broken)?;
        let scene = Scene::new(&self.device, &model, size)?;
        let since = |began: Instant| began.elapsed().as_secs_f64() * 1000.0;
        let began = Instant::now();
        let mut ready = self.ready(&model, size, way)?;
        let open = since(began);
        self.picture(&mut ready, &scene, FIRST)?;
        let first = since(began) - open;
        let (began, mut all) = (Instant::now(), Vec::new());
        while began.elapsed() < long { let took = self.picture(&mut ready, &scene, FIRST)?; all.push((since(began), took)) }
        Ok(Seen { open, first, all })
    }

    fn ready(&self, model: &Model, size: (u32, u32), way: Way) -> Result<Ready> {
        Ok(match way {
            Way::Shaders(form) => Ready::Card(Box::new((Card::open(&self.device, model, form, size, false)?, Times::new(&self.device)?))),
            Way::DirectML => Ready::Tensor(Box::new(Tensor::open(&self.device, &self.context, &self.adapter, model, size)?)),
        })
    }
    /// Draws one and waits for it: what the card says it took, 0 where it doesn't know.
    fn picture(&self, ready: &mut Ready, scene: &Scene, most: Duration) -> Result<f64> {
        let (input, output) = (Input { light: &scene.light, colour: &scene.colour }, Output { light: &scene.large, colour: &scene.tone });
        let took = match ready {
            Ready::Card(card) => {
                let (card, times) = &mut **card;
                times.begin(&self.context);
                card.run(&self.context, &input, &output, false);
                times.end(&self.context);
                times.wait(&self.context, most)?
            }
            Ready::Tensor(tensor) => {
                tensor.run(&self.context, &input, &output)?;
                self.finish(most)?;
                tensor.milliseconds()
            }
        };
        Ok(if took.is_finite() { took } else { 0.0 })
    }

    fn one(&self, model: &Model, size: (u32, u32), way: Way, scene: &Scene, rounds: usize) -> Result<Vec<f64>> {
        let mut ready = self.ready(model, size, way)?;
        // The first ones are slower: the driver finishes its shaders, and the card wakes up.
        for _ in 0..2 { self.picture(&mut ready, scene, FIRST)?; }
        let mut all = Vec::with_capacity(rounds);
        for _ in 0..rounds { let took = self.picture(&mut ready, scene, FIRST)?; if took > 0.0 { all.push(took) } }
        all.sort_by(f64::total_cmp);
        if all.is_empty() { Err(super::broken()) } else { Ok(all) }
    }

    /// Waits for the card.
    pub fn finish(&self, most: Duration) -> Result<()> {
        let mut query = None;
        // SAFETY: as above, and the answer has room for what is asked.
        unsafe {
            self.device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query))?;
            let query = made(query)?;
            self.context.End(&query);
            self.context.Flush();
            let until = Instant::now() + most;
            let mut is_done = 0i32;
            while is_done == 0 {
                self.context.GetData(&query, Some(&mut is_done as *mut _ as *mut _), 4, 0)?;
                if is_done == 0 { if Instant::now() > until { return Err(DXGI_ERROR_WAIT_TIMEOUT.into()) } std::thread::sleep(Duration::from_micros(500)) }
            }
        }
        Ok(())
    }
}

pub fn has_half(device: &ID3D11Device) -> bool {
    let mut says = D3D11_FEATURE_DATA_SHADER_MIN_PRECISION_SUPPORT::default();
    // SAFETY: the answer has room for what is asked.
    let asked = unsafe { device.CheckFeatureSupport(D3D11_FEATURE_SHADER_MIN_PRECISION_SUPPORT, &mut says as *mut _ as *mut _, size_of_val(&says) as u32) };
    asked.is_ok() && says.AllOtherShaderStagesMinPrecision & D3D11_SHADER_MIN_PRECISION_16_BIT.0 as u32 != 0
}

/// Pictures with something in them: some cards are quicker where all is the same.
struct Scene { light: ID3D11ShaderResourceView, colour: ID3D11ShaderResourceView, large: ID3D11UnorderedAccessView, tone: ID3D11UnorderedAccessView }
impl Scene {
    fn new(device: &ID3D11Device, model: &Model, (width, height): (u32, u32)) -> Result<Scene> {
        let parts = if model.sees_picture() { 4 } else { 1 };
        let texture = |width: u32, height: u32, parts: u32, writes: bool| -> Result<ID3D11Texture2D> {
            let mut seed = 7u32;
            let dots: Vec<u16> = if writes { Vec::new() } else {
                (0..width * height * parts).map(|_| { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    super::halves::from_float((seed >> 20) as f32 / 4096.0) }).collect()
            };
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width, Height: height, MipLevels: 1, ArraySize: 1,
                    Format: match parts { 1 => DXGI_FORMAT_R16_FLOAT, 2 => DXGI_FORMAT_R16G16_FLOAT, _ => DXGI_FORMAT_R16G16B16A16_FLOAT },
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT,
                BindFlags: if writes { D3D11_BIND_UNORDERED_ACCESS.0 } else { D3D11_BIND_SHADER_RESOURCE.0 } as u32, ..Default::default()
            };
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: dots.as_ptr() as *const _, SysMemPitch: width * parts * 2, SysMemSlicePitch: 0 };
            let mut texture = None;
            // SAFETY: there are as many dots as the description says.
            unsafe { device.CreateTexture2D(&desc, (!writes).then_some(&data as *const _), Some(&mut texture))? };
            made(texture)
        };
        let seen = |texture: ID3D11Texture2D| -> Result<ID3D11ShaderResourceView> {
            let mut view = None; unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view))? }; made(view) };
        let drawn = |texture: ID3D11Texture2D| -> Result<ID3D11UnorderedAccessView> {
            let mut view = None; unsafe { device.CreateUnorderedAccessView(&texture, None, Some(&mut view))? }; made(view) };
        let scale = model.scale();
        Ok(Scene {
            light: seen(texture(width, height, parts, false)?)?, colour: seen(texture(width.div_ceil(2), height.div_ceil(2), 2, false)?)?,
            large: drawn(texture(width * scale, height * scale, parts, true)?)?, tone: drawn(texture(width, height, 2, true)?)?,
        })
    }
}

/// What is known of this card: for each shape of a network the quickest way, and milliseconds for a million dots of the film.
static KNOWN: Mutex<Known> = Mutex::new(None);
type Known = Option<(String, BTreeMap<u64, (String, f64)>)>;
/// Counts what was written down in another way before.
const VERSION: u32 = 2;

fn file() -> PathBuf { pplay_base::places::cache().join("networks.txt") }

/// The card and its driver.
fn card(adapter: &IDXGIAdapter) -> String {
    // SAFETY: questions to an object that lives.
    unsafe {
        let driver = adapter.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_or_default();
        let desc = adapter.GetDesc().unwrap_or_default();
        format!("{VERSION} {:04x}:{:04x}:{:08x}:{:x} {driver:x}", desc.VendorId, desc.DeviceId, desc.SubSysId, desc.Revision)
    }
}

/// Networks of the same shape take the same time, whatever their weights.
fn shape(model: &Model) -> u64 {
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for form in FORMS { for step in steps(model, form) { sum = (sum ^ step.program.key()).wrapping_mul(0x100_0000_01b3) } }
    sum
}

/// What was found out about this card, now or before, and the card's words.
fn known(adapter: &IDXGIAdapter) -> (MutexGuard<'static, Known>, String) {
    let card = card(adapter);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if known.as_ref().is_none_or(|known| known.0 != card) {
        let text = std::fs::read_to_string(file()).unwrap_or_default();
        let mut lines = text.lines();
        let mut all = BTreeMap::new();
        if lines.next() == Some(&*card) {
            for line in lines {
                let mut parts = line.splitn(3, '\t');
                if let (Some(Ok(shape)), Some(Ok(took)), Some(way)) = (parts.next().map(|one| u64::from_str_radix(one, 16)),
                    parts.next().map(str::parse::<f64>), parts.next()) { all.insert(shape, (way.to_string(), took)); }
            }
        }
        *known = Some((card.clone(), all));
    }
    (known, card)
}

/// The quickest way for a network on this card, and milliseconds for a million dots of the film, 0 where nobody knows. The first time it is
/// measured, which takes a second or so: never on a thread that anybody waits for.
pub fn best(adapter: &IDXGIAdapter, model: &Model) -> (Way, f64) {
    let shape = shape(model);
    let (mut known, card) = known(adapter);
    let Some((_, all)) = known.as_mut() else { return (Way::Shaders(SAFE), 0.0) };
    if let Some((way, took)) = all.get(&shape) && let Some(way) = Way::named(way) { return (way, *took) }
    // Nobody else measures meanwhile, or both would be wrong.
    let Ok(trial) = Trial::new(adapter, true) else { return (Way::Shaders(SAFE), 0.0) };
    // SAFETY: plain calls for this thread. A film that plays needs the processor more.
    let before = unsafe { let before = GetThreadPriority(GetCurrentThread()); let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST); before };
    let (mut ways, dots) = (trial.ways(model), (SIZE.0 * SIZE.1) as f64 / 1e6);
    let mut took = Vec::new();
    if ways[0] == Way::DirectML && tensor::has_own_way(adapter) {
        took = trial.measure(model, SIZE, &ways[..1], 4, LONG);
        if took[0].is_some_and(|took| took <= GOOD * dots) { ways.truncate(1) }
    }
    let rest = trial.measure(model, SIZE, &ways[took.len()..], 4, LONG);
    took.extend(rest);
    // SAFETY: as above.
    unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY(before)); }
    let best = ways.iter().zip(&took).filter_map(|(way, took)| Some((*way, (*took)?))).min_by(|one, two| one.1.total_cmp(&two.1));
    let Some((way, took)) = best else { return (Way::Shaders(SAFE), 0.0) };
    let took = took / dots;
    log::info!("{} is the quickest of {} ways: {took:.2} ms for a million dots", way.name(), ways.len());
    all.insert(shape, (way.name(), took));
    let text: String = std::iter::once(format!("{card}\n")).chain(all.iter().map(|(shape, (way, took))| format!("{shape:016x}\t{took:.4}\t{way}\n"))).collect();
    // Written beside it first, so that it is never half there.
    let (file, beside) = (file(), file().with_extension("new"));
    if let Some(folder) = file.parent() { let _ = std::fs::create_dir_all(folder); }
    if std::fs::write(&beside, text).and_then(|()| std::fs::rename(&beside, &file)).is_err() { log::info!("what was measured can't be kept") }
    (way, took)
}
