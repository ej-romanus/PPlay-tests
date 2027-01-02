//! A network on Direct3D 11, in one of its forms.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::{
    D3D_SRV_DIMENSION_BUFFER, D3D_SRV_DIMENSION_BUFFEREX, D3D_SRV_DIMENSION_TEXTURE2DARRAY,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAIT_TIMEOUT;
use windows::core::Result;

use super::code;
use super::model::{Kind, Model, Source};
use super::plan::{CELL, Form, Program, Shelves, Step, part, reaches, shelves, sizes, steps};
use super::{Input, Output, broken, made};

/// Where the shaders look for what is always there.
const SKIPPED: usize = 7;
const LIGHT: usize = 8;
const COLOUR: usize = 9;
const CELLS: usize = 10;
const PLACES: usize = 11;

struct Shelf { view: ID3D11ShaderResourceView, place: ID3D11UnorderedAccessView }

struct Draw {
    shader: ID3D11ComputeShader,
    numbers: [Option<ID3D11Buffer>; 4],
    views: [Option<ID3D11ShaderResourceView>; PLACES],
    to: To,
    groups: (u32, u32),
    /// Where the card finds how many groups there are for what changed.
    listed: u32,
}
enum To { Shelf(ID3D11UnorderedAccessView), Light, Colour }

pub struct Card {
    draws: Vec<Draw>,
    /// What shelves begin with. Only buffers read beyond their edge.
    clear: Vec<ID3D11UnorderedAccessView>,
    smooth: Option<ID3D11SamplerState>,
    everywhere: Option<ID3D11Buffer>,
    changes: Option<Changes>,
    sees_folded: bool,
}

impl Card {
    /// - `finds_changes`: also gets ready for [`Card::run`] with only what changed.
    pub fn open(device: &ID3D11Device, model: &Model, form: Form, film: (u32, u32), finds_changes: bool) -> Result<Card> {
        let (sizes, shelves, steps) = (sizes(model, film), shelves(model, film), steps(model, form));
        let has_buffers = form.buffers && !model.is_guesser();
        let made_shelves = shelves.all.iter().map(|(slices, size)| shelf(device, *slices as u32, *size, has_buffers, model.is_guesser()))
            .collect::<Result<Vec<_>>>()?;
        let can_find = finds_changes && !model.is_guesser() && !model.sees_picture();
        let changes = if can_find { Some(Changes::new(device, model, film)?) } else { None };
        let everywhere = Some(numbers(device, &[[0u32; 4]])?);
        let mut shaders: Vec<(Program, ID3D11ComputeShader)> = Vec::new();
        let mut draws = Vec::with_capacity(steps.len());
        for step in &steps {
            let shader = match shaders.iter().find(|one| one.0 == step.program) {
                Some((_, shader)) => shader.clone(),
                None => { let shader = shader(device, &step.program)?; shaders.push((step.program.clone(), shader.clone())); shader }
            };
            draws.push(draw(device, model, step, shader, film, &sizes, (&shelves, &made_shelves), changes.as_ref(), everywhere.clone())?);
        }
        let mut smooth = None;
        let desc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default()
        };
        // SAFETY: what is described lives for the call, and what comes back goes into a place that lives on.
        unsafe { device.CreateSamplerState(&desc, Some(&mut smooth))? };
        let clear = if has_buffers { made_shelves.iter().map(|shelf| shelf.place.clone()).collect() } else { Vec::new() };
        Ok(Card { draws, clear, smooth, everywhere, changes, sees_folded: model.is_folded() })
    }

    pub fn finds_changes(&self) -> bool { self.changes.is_some() }
    /// The next picture is made as a whole.
    pub fn forget(&mut self) { if let Some(changes) = &mut self.changes { changes.knows = false } }

    /// - `only_changes`: `output` still has the picture before, and only what differs from that is made.
    pub fn run(&mut self, context: &ID3D11DeviceContext, input: &Input, output: &Output, only_changes: bool) {
        // SAFETY: everything that is bound lives until the end of this, and the arrays have as many as are said.
        unsafe {
            // What is still drawn into can't be read, and is nothing but 0 to whoever tries.
            context.OMSetRenderTargets(None, None);
            for place in self.clear.drain(..) { context.ClearUnorderedAccessViewFloat(&place, &[0.0; 4]) }
            context.CSSetSamplers(0, Some(&[self.smooth.clone()]));
            let listed = match &mut self.changes {
                Some(changes) if only_changes => { changes.find(context, input.light, self.sees_folded.then_some(input.colour)); true }
                Some(changes) => { changes.knows = false; false }
                None => false,
            };
            for draw in &self.draws {
                let to = match &draw.to { To::Shelf(place) => Some(place.clone()), To::Light => Some(output.light.clone()),
                    To::Colour => Some(output.colour.clone()) };
                // First where it writes, which takes that away from where it was read.
                context.CSSetUnorderedAccessViews(0, 1, Some(&to), None);
                let mut views = draw.views.clone();
                views[LIGHT] = Some(input.light.clone());
                views[COLOUR] = Some(input.colour.clone());
                let mut all = draw.numbers.clone();
                if listed && let Some(changes) = &self.changes { views[CELLS] = Some(changes.cells.clone()); all[2] = changes.some.clone() }
                    else { all[2] = self.everywhere.clone() }
                context.CSSetShaderResources(0, Some(&views));
                context.CSSetConstantBuffers(0, Some(&all));
                context.CSSetShader(&draw.shader, None);
                match &self.changes {
                    Some(changes) if listed => context.DispatchIndirect(&changes.groups, draw.listed),
                    _ => context.Dispatch(draw.groups.0, draw.groups.1, 1),
                }
            }
            context.CSSetUnorderedAccessViews(0, 1, Some(&None), None);
            context.CSSetShaderResources(0, Some(&[const { None }; PLACES]));
            context.CSSetShader(None, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    device: &ID3D11Device, model: &Model, step: &Step, shader: ID3D11ComputeShader, film: (u32, u32), sizes: &[(u32, u32)], shelves: (&Shelves, &[Shelf]),
    changes: Option<&Changes>, everywhere: Option<ID3D11Buffer>,
) -> Result<Draw> {
    let (layer, places) = (&model.layers[step.layer], sizes[step.layer]);
    let view = |of: usize| shelves.0.of[of].map(|shelf| shelves.1[shelf].view.clone());
    let mut views = [const { None }; PLACES];
    for (place, from) in layer.from.iter().enumerate() { views[place] = view(*from) }
    if let Some(skip) = layer.skip { views[SKIPPED] = view(skip) }
    if matches!(layer.kind, Kind::WeaveRows | Kind::WeaveColumns) {
        views[0] = view(step.layer - 1);
        if step.layer > 1 { views[1] = view(step.layer - 2) }
    }
    let list = changes.map_or(0, |changes| changes.lists.iter().position(|dots| *dots == changes.reaches[step.layer]).unwrap_or(0) as u32 + 1);
    let about = Where { places: [places.0 as i32, places.1 as i32], film: [film.0 as i32, film.1 as i32], within: [1.0 / film.0 as f32, 1.0 / film.1 as f32],
        first: step.first as u32, begins: list * changes.map_or(0, |changes| changes.most) };
    let some = |rows: &[[f32; 4]]| if rows.is_empty() { Ok(None) } else { numbers(device, rows).map(Some) };
    let to = match shelves.0.of[step.layer] {
        Some(shelf) => To::Shelf(shelves.1[shelf].place.clone()),
        None if matches!(layer.end, super::model::End::Tone | super::model::End::Colour) => To::Colour,
        None => To::Light,
    };
    let each = (CELL / step.covers.0) * (CELL / step.covers.1);
    Ok(Draw {
        shader, views, to,
        numbers: [Some(numbers(device, &[about])?), some(&step.weights)?, everywhere, some(&step.ends)?],
        groups: (places.0.div_ceil(step.covers.0), places.1.div_ceil(step.covers.1)),
        listed: list * 24 + if each == 2 { 12 } else { 0 },
    })
}

/// As `Where` in `shaders/nets/common.hlsl`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Where { places: [i32; 2], film: [i32; 2], within: [f32; 2], first: u32, begins: u32 }

/// Numbers that never change.
pub(super) fn numbers<T: Copy>(device: &ID3D11Device, all: &[T]) -> Result<ID3D11Buffer> {
    let size = size_of_val(all) as u32;
    let desc = D3D11_BUFFER_DESC { ByteWidth: size, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
    let data = D3D11_SUBRESOURCE_DATA { pSysMem: all.as_ptr() as *const _, ..Default::default() };
    let mut buffer = None;
    // SAFETY: the data is as long as the description says, and is copied by the call.
    unsafe { device.CreateBuffer(&desc, Some(&data), Some(&mut buffer))? };
    made(buffer)
}

pub(super) fn shader(device: &ID3D11Device, program: &Program) -> Result<ID3D11ComputeShader> {
    let Some(code) = code::find(program.key()) else { log::error!("the shader {program:?} wasn't made ahead"); return Err(broken()) };
    let mut shader = None;
    // SAFETY: the code lives for the call.
    unsafe { device.CreateComputeShader(&code, None, Some(&mut shader))? };
    made(shader)
}

fn shelf(device: &ID3D11Device, slices: u32, (width, height): (u32, u32), in_buffers: bool, single: bool) -> Result<Shelf> {
    let binds = (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32;
    let format = if single { DXGI_FORMAT_R16_FLOAT } else { DXGI_FORMAT_R16G16B16A16_FLOAT };
    let (mut view, mut place) = (None, None);
    // SAFETY: what is described lives for the calls, and what comes back goes into places that live on.
    unsafe {
        if in_buffers {
            // One more dot after each row and one more row, which stay empty.
            let count = (width + 1) * (height + 1) * slices;
            let (buffer, one, two) = buffer(device, count * 8, count, format, 0, 0)?;
            drop(buffer);
            return Ok(Shelf { view: one, place: two });
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width, Height: height, MipLevels: 1, ArraySize: slices, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: binds, ..Default::default()
        };
        let mut texture = None;
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture = made(texture)?;
        // Said in full, or one slice alone wouldn't be a view of several.
        let reads = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: format, ViewDimension: D3D_SRV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Texture2DArray: D3D11_TEX2D_ARRAY_SRV {
                MostDetailedMip: 0, MipLevels: 1, FirstArraySlice: 0, ArraySize: slices } },
        };
        let writes = D3D11_UNORDERED_ACCESS_VIEW_DESC {
            Format: format, ViewDimension: D3D11_UAV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 { Texture2DArray: D3D11_TEX2D_ARRAY_UAV { MipSlice: 0, FirstArraySlice: 0, ArraySize: slices } },
        };
        device.CreateShaderResourceView(&texture, Some(&reads), Some(&mut view))?;
        device.CreateUnorderedAccessView(&texture, Some(&writes), Some(&mut place))?;
    }
    Ok(Shelf { view: made(view)?, place: made(place)? })
}

/// A buffer that is read and written as `count` values, or in bytes where the format is unknown.
fn buffer(device: &ID3D11Device, bytes: u32, count: u32, format: DXGI_FORMAT, more: u32, binds: u32) -> Result<(ID3D11Buffer, ID3D11ShaderResourceView,
    ID3D11UnorderedAccessView)> {
    let raw = format == DXGI_FORMAT_R32_TYPELESS;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: bytes, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32 | binds,
        MiscFlags: more | if raw { D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0 as u32 } else { 0 }, ..Default::default()
    };
    let (mut buffer, mut view, mut place) = (None, None, None);
    // SAFETY: as above.
    unsafe {
        device.CreateBuffer(&desc, None, Some(&mut buffer))?;
        let buffer = made(buffer)?;
        let mut reads = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: format, ..Default::default() };
        if raw {
            reads.ViewDimension = D3D_SRV_DIMENSION_BUFFEREX;
            reads.Anonymous.BufferEx = D3D11_BUFFEREX_SRV { FirstElement: 0, NumElements: count, Flags: D3D11_BUFFEREX_SRV_FLAG_RAW.0 as u32 };
        } else {
            reads.ViewDimension = D3D_SRV_DIMENSION_BUFFER;
            reads.Anonymous.Buffer = D3D11_BUFFER_SRV { Anonymous1: D3D11_BUFFER_SRV_0 { FirstElement: 0 },
                Anonymous2: D3D11_BUFFER_SRV_1 { NumElements: count } };
        }
        let writes = D3D11_UNORDERED_ACCESS_VIEW_DESC {
            Format: format, ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
            Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 { Buffer: D3D11_BUFFER_UAV {
                FirstElement: 0, NumElements: count, Flags: if raw { D3D11_BUFFER_UAV_FLAG_RAW.0 as u32 } else { 0 } } },
        };
        device.CreateShaderResourceView(&buffer, Some(&reads), Some(&mut view))?;
        device.CreateUnorderedAccessView(&buffer, Some(&writes), Some(&mut place))?;
        Ok((buffer, made(view)?, made(place)?))
    }
}

/// Finds what is new in a picture, and has the card draw only that. See `shaders/nets/changes.hlsl`.
struct Changes {
    /// For each layer how far around a change it has to go, and each of those numbers once.
    reaches: Vec<u32>,
    lists: Vec<u32>,
    /// How many cells there are.
    most: u32,
    groups: ID3D11Buffer,
    cells: ID3D11ShaderResourceView,
    some: Option<ID3D11Buffer>,
    knows: bool,
    steps: [ID3D11ComputeShader; 3],
    about: [Option<ID3D11Buffer>; 2],
    reach: Option<ID3D11Buffer>,
    writes: [[Option<ID3D11UnorderedAccessView>; 2]; 3],
    /// The fields that changed, and the sums of those that didn't.
    found: [Option<ID3D11ShaderResourceView>; 2],
    stays: ID3D11UnorderedAccessView,
    old: [Option<ID3D11ShaderResourceView>; 2],
    sizes: [(u32, u32); 2],
    begins: Vec<u32>,
}

/// As in `shaders/nets/changes.hlsl`.
#[repr(C)]
#[derive(Clone, Copy)]
struct About { film: [i32; 2], fields: [i32; 2], many: [i32; 2], cell: i32, is_all: u32 }

impl Changes {
    fn new(device: &ID3D11Device, model: &Model, film: (u32, u32)) -> Result<Changes> {
        let (reaches, seen) = reaches(model);
        // The first has the cells that are new themselves, and the others those that a layer makes.
        let mut lists = Vec::new();
        for dots in &reaches { if !lists.contains(dots) { lists.push(*dots) } }
        let cell = CELL * if model.layers[0].source == Source::Folded { 2 } else { 1 };
        let (many, fields) = ((film.0.div_ceil(cell), film.1.div_ceil(cell)), (film.0.div_ceil(8), film.1.div_ceil(8)));
        let most = many.0 * many.1;
        // The card takes no more groups than this at once.
        if lists.len() > 15 || most * 4 > 65_535 { return Err(broken()) }
        let all = lists.len() as u32 + 1;
        let (groups, _, groups_place) = buffer(device, all * 24, all * 6, DXGI_FORMAT_R32_TYPELESS, D3D11_RESOURCE_MISC_DRAWINDIRECT_ARGS.0 as u32, 0)?;
        let (_, cells, cells_place) = buffer(device, all * most * 4, all * most, DXGI_FORMAT_R32_UINT, 0, 0)?;
        let (_, changed, changed_place) = buffer(device, fields.0 * fields.1 * 4, fields.0 * fields.1, DXGI_FORMAT_R32_UINT, 0, 0)?;
        let (_, sums, stays) = buffer(device, 16, 4, DXGI_FORMAT_R32_TYPELESS, 0, 0)?;
        let plane = |format, width, height| -> Result<(ID3D11ShaderResourceView, ID3D11UnorderedAccessView)> {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width, Height: height, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32, ..Default::default()
            };
            let (mut texture, mut view, mut place) = (None, None, None);
            // SAFETY: as above.
            unsafe {
                device.CreateTexture2D(&desc, None, Some(&mut texture))?;
                let texture = made(texture)?;
                device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
                device.CreateUnorderedAccessView(&texture, None, Some(&mut place))?;
            }
            Ok((made(view)?, made(place)?))
        };
        let light = plane(DXGI_FORMAT_R16_UNORM, film.0, film.1)?;
        let colour = plane(DXGI_FORMAT_R16G16_UNORM, film.0.div_ceil(2), film.1.div_ceil(2))?;
        let about = |is_all| numbers(device, &[About {
            film: [film.0 as i32, film.1 as i32], fields: [fields.0 as i32, fields.1 as i32], many: [many.0 as i32, many.1 as i32], cell: cell as i32, is_all,
        }]).map(Some);
        let mut reach = [[0u32; 4]; 16];
        reach[0] = [0, 0, 0, all];
        for (number, dots) in lists.iter().enumerate() { reach[number + 1] = [*dots, (number as u32 + 1) * most, seen, all] }
        let [one, two, three] = [0, 1, 2].map(|step| part("changes", step));
        Ok(Changes {
            reaches, most, groups, cells, knows: false,
            some: Some(numbers(device, &[[1u32, 0, 0, 0]])?),
            steps: [shader(device, &one)?, shader(device, &two)?, shader(device, &three)?],
            about: [about(0)?, about(1)?],
            reach: Some(numbers(device, &reach)?),
            writes: [[Some(changed_place), Some(stays.clone())], [Some(cells_place), Some(groups_place)], [Some(light.1), Some(colour.1)]],
            found: [Some(changed), Some(sums)], stays,
            old: [Some(light.0), Some(colour.0)],
            sizes: [(fields.0.div_ceil(8), fields.1.div_ceil(8)), (many.0.div_ceil(8), many.1.div_ceil(8))],
            begins: (0..all).flat_map(|_| [0, 1, 1, 0, 1, 1]).collect(),
            lists,
        })
    }

    /// SAFETY: called with views and a context of the device that this was made with.
    unsafe fn find(&mut self, context: &ID3D11DeviceContext, light: &ID3D11ShaderResourceView, colour: Option<&ID3D11ShaderResourceView>) {
        let film = [Some(light.clone()), colour.cloned()];
        let about = [self.about[!self.knows as usize].clone(), self.reach.clone()];
        let nothing: [Option<ID3D11ShaderResourceView>; 4] = [const { None }; 4];
        unsafe {
            context.UpdateSubresource(&self.groups, 0, None, self.begins.as_ptr() as *const _, 0, 0);
            context.ClearUnorderedAccessViewUint(&self.stays, &[0; 4]);
            context.CSSetShaderResources(0, Some(&nothing));
            context.CSSetConstantBuffers(0, Some(&about));
            for step in 0..3 {
                context.CSSetUnorderedAccessViews(0, 2, Some(self.writes[step].as_ptr()), None);
                let views = match step {
                    0 => [film[0].clone(), film[1].clone(), self.old[0].clone(), self.old[1].clone()],
                    1 => [self.found[0].clone(), self.found[1].clone(), None, None],
                    _ => [film[0].clone(), film[1].clone(), Some(self.cells.clone()), None],
                };
                context.CSSetShaderResources(0, Some(&views));
                context.CSSetShader(&self.steps[step], None);
                // Nothing is known of an earlier picture, so nothing can be compared with it.
                if step == 2 { context.DispatchIndirect(&self.groups, 0) }
                else if step == 1 || self.knows { context.Dispatch(self.sizes[step].0, self.sizes[step].1, 1) }
                context.CSSetUnorderedAccessViews(0, 2, Some([const { None }; 2].as_ptr()), None);
                context.CSSetShaderResources(0, Some(&nothing));
            }
        }
        self.knows = true;
    }
}

/// How long the card took for a picture. What it says comes a few pictures later, and nothing waits for it.
pub struct Times { rings: Vec<Ring>, next: usize, milliseconds: f64 }
struct Ring { all: ID3D11Query, begin: ID3D11Query, end: ID3D11Query, runs: bool }

impl Times {
    pub fn new(device: &ID3D11Device) -> Result<Times> {
        let query = |kind| {
            let mut query = None;
            // SAFETY: what comes back goes into a place that lives on.
            unsafe { device.CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut query))? };
            made(query)
        };
        let ring = || Ok(Ring { all: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?, begin: query(D3D11_QUERY_TIMESTAMP)?, end: query(D3D11_QUERY_TIMESTAMP)?,
            runs: false });
        Ok(Times { rings: (0..6).map(|_| ring()).collect::<Result<Vec<_>>>()?, next: 0, milliseconds: 0.0 })
    }
    pub fn begin(&mut self, context: &ID3D11DeviceContext) {
        // One that is still on its way after five others is asked for the last time.
        let place = self.next;
        if self.rings[place].runs && let Some(took) = self.read(context, place, false) { self.milliseconds = took }
        let ring = &mut self.rings[place];
        ring.runs = true;
        // SAFETY: queries of the context's own device.
        unsafe { context.Begin(&ring.all); context.End(&ring.begin) }
    }
    pub fn end(&mut self, context: &ID3D11DeviceContext) {
        let ring = &self.rings[self.next];
        // SAFETY: as above.
        unsafe { context.End(&ring.end); context.End(&ring.all) }
        self.next = (self.next + 1) % self.rings.len();
    }
    /// What the last one took that is known.
    pub fn milliseconds(&self) -> f64 { self.milliseconds }

    /// None while nobody knows, or when the card's clock changed meanwhile.
    fn read(&self, context: &ID3D11DeviceContext, place: usize, flushes: bool) -> Option<f64> {
        let ring = &self.rings[place];
        let flags = if flushes { 0 } else { D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32 };
        // "Not yet" counts as success too, so what is asked for tells whether it came.
        let (mut all, mut begin, mut end) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT { Frequency: 0, Disjoint: true.into() }, u64::MAX, u64::MAX);
        // SAFETY: the answers have as many bytes as is said.
        unsafe {
            context.GetData(&ring.all, Some(&mut all as *mut _ as *mut _), size_of_val(&all) as u32, flags).ok()?;
            context.GetData(&ring.begin, Some(&mut begin as *mut _ as *mut _), 8, flags).ok()?;
            context.GetData(&ring.end, Some(&mut end as *mut _ as *mut _), 8, flags).ok()?;
        }
        (all.Frequency > 0 && begin != u64::MAX && end != u64::MAX).then(|| if all.Disjoint.as_bool() { 0.0 }
            else { end.saturating_sub(begin) as f64 * 1000.0 / all.Frequency as f64 })
            .filter(|took| *took > 0.0 || flushes)
    }
    /// Waits for the last one. Only for trying out.
    pub fn wait(&mut self, context: &ID3D11DeviceContext, most: Duration) -> Result<f64> {
        let place = (self.next + self.rings.len() - 1) % self.rings.len();
        let until = Instant::now() + most;
        // SAFETY: a plain call.
        unsafe { context.Flush() };
        loop {
            if let Some(took) = self.read(context, place, true) { self.rings[place].runs = false; self.milliseconds = took;
                return if took > 0.0 { Ok(took) } else { Ok(f64::INFINITY) } }
            if Instant::now() > until { return Err(DXGI_ERROR_WAIT_TIMEOUT.into()) }
            std::thread::sleep(Duration::from_micros(300));
        }
    }
}
