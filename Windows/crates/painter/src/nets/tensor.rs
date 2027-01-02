//! The large networks through DirectML, on a Direct3D 12 device beside ours. There the graphics card's driver may do the work on the parts that it has for
//! networks only, which no shader reaches. Which of both is quicker is measured (`choose.rs`).
//!
//! The film goes over in a texture that both devices share, and what was made comes back in another. A fence that they share as well says when each may be
//! read: only the card waits for it. The list of commands is always the same one and is recorded once.

use std::ffi::c_void;
use std::mem::{ManuallyDrop, size_of_val};
use std::ptr::null;

use windows::Win32::AI::MachineLearning::DirectML::*;
use windows::Win32::Foundation::{CloseHandle, E_INVALIDARG, GENERIC_ALL, HANDLE, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter, IDXGIResource1};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HRESULT, GUID, Interface, PCSTR, PCWSTR, Result, s, w};

use super::card::{numbers, shader};
use super::model::{Act, Edge, End, Model, Source};
use super::plan::{part, sizes};
use super::{Input, Output, broken, made};
use super::code;

/// Whether it is one that can be done this way: every layer sees only the one before and looks at 3x3 dots, with nothing beyond the picture.
pub fn suits(model: &Model) -> bool {
    model.layers.iter().enumerate().all(|(number, layer)| {
        let sees = if number == 0 { matches!(layer.source, Source::Folded | Source::Light) } else { layer.source == Source::Earlier && layer.from.len() == 1 };
        let ends = if model.is_folded() { matches!(layer.end, End::Planes | End::Quadruple | End::Tone) } else { matches!(layer.end, End::Planes | End::Double) };
        sees && ends && layer.size == 3 && !layer.split && layer.edge == Edge::Zero && (layer.act == Act::Plain || layer.act == Act::Cut && layer.skip.is_none())
    })
}
/// How many values go in for each place, and how many of light come out. And which of the shaders bring them there and back.
fn ways(model: &Model) -> (u64, u64, [u32; 3]) { if model.is_folded() { (6, 16, [1, 2, 3]) } else { (1, 4, [4, 5, 6]) } }

/// DirectML's own library, which lies beside the app. Windows has one too, an older one on older systems, and that will do as well.
fn directml() -> Option<HMODULE> {
    static ONE: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    // SAFETY: a plain call. The library stays for as long as the app runs.
    let found = ONE.get_or_init(|| unsafe { LoadLibraryExW(w!("DirectML.dll"), None, LOAD_LIBRARY_SEARCH_APPLICATION_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()
        .map(|library| library.0 as usize));
    found.map(|library| HMODULE(library as *mut c_void))
}

/// Whether the card's driver does such layers in a way of its own, as it says itself. NVIDIA's goes to the parts of the card that are there for networks only.
pub fn has_own_way(adapter: &IDXGIAdapter) -> bool { own_ways(adapter).iter().any(|name| name.contains("Convolution")) }
/// The names of all that it has ways of its own for.
pub fn own_ways(adapter: &IDXGIAdapter) -> Vec<String> {
    let mut device: Option<ID3D12Device5> = None;
    // SAFETY: there is room for as many as are asked for, and the names live as long as the device.
    unsafe {
        if D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device).is_err() { return Vec::new() }
        let Some(device) = device else { return Vec::new() };
        let mut many = 0;
        if device.EnumerateMetaCommands(&mut many, None).is_err() { return Vec::new() }
        let mut all = vec![D3D12_META_COMMAND_DESC::default(); many as usize];
        if many == 0 || device.EnumerateMetaCommands(&mut many, Some(all.as_mut_ptr())).is_err() { return Vec::new() }
        all.iter().take(many as usize).filter(|one| !one.Name.is_null()).map(|one| one.Name.to_string().unwrap_or_default()).collect()
    }
}

fn device_for(device: &ID3D12Device) -> Result<IDMLDevice1> {
    type Create = unsafe extern "system" fn(*mut c_void, DML_CREATE_DEVICE_FLAGS, *const GUID, *mut *mut c_void) -> HRESULT;
    let library = directml().ok_or_else(broken)?;
    // SAFETY: the function has the shape that its header says, and gives an interface of the kind that it is asked for.
    unsafe {
        let create: Create = std::mem::transmute(GetProcAddress(library, s!("DMLCreateDevice")).ok_or_else(broken)?);
        let mut found = std::ptr::null_mut();
        create(device.as_raw(), DML_CREATE_DEVICE_FLAG_NONE, &IDMLDevice1::IID, &mut found).ok()?;
        if found.is_null() { return Err(broken()) }
        let device = IDMLDevice1::from_raw(found);
        let asks = DML_FEATURE_QUERY_TENSOR_DATA_TYPE_SUPPORT { DataType: DML_TENSOR_DATA_TYPE_FLOAT16 };
        let mut says = DML_FEATURE_DATA_TENSOR_DATA_TYPE_SUPPORT::default();
        device.CheckFeatureSupport(
            DML_FEATURE_TENSOR_DATA_TYPE_SUPPORT, size_of_val(&asks) as u32, Some(&asks as *const _ as *const _), size_of_val(&says) as u32,
                &mut says as *mut _ as *mut _,
        )?;
        if !says.IsSupported.as_bool() { return Err(broken()) }
        Ok(device)
    }
}

/// What lies on Direct3D 12: the network itself, between two textures.
pub struct Engine {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    list: ID3D12CommandList,
    fence: ID3D12Fence,
    times: ID3D12Resource,
    /// Ticks of its clock in a second.
    pace: f64,
    /// Everything that the list uses has to stay for as long as the card works on it.
    _kept: Vec<windows::core::IUnknown>,
}

impl Engine {
    /// - `film`: four dots of light for each place, and their colour. `to`: as `shaders/nets/tensors.hlsl` says.
    pub fn new(device: &ID3D12Device, model: &Model, places: (u32, u32), film: [&ID3D12Resource; 2], to: &ID3D12Resource,
        fence: ID3D12Fence) -> Result<Engine> {
        if !suits(model) { return Err(E_INVALIDARG.into()) }
        let learner = device_for(device)?;
        let mut kept: Vec<windows::core::IUnknown> = Vec::new();
        let each = (places.0 * places.1) as u64 * 2;
        let has_colour = model.has_colour();
        let (goes_in, comes_out, [take, give, _]) = ways(model);
        // SAFETY: every description and all that it points to lives for the call that takes it, and what the lists use is kept until the card is done.
        unsafe {
            let graph = Graph::new(&learner, model, places)?;
            let wishes = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, ..Default::default() };
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&wishes)?;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COMPUTE)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COMPUTE, &allocator, None)?;
            let initializer: IDMLOperatorInitializer = learner.CreateOperatorInitializer(Some(&[Some(graph.operator.clone())]))?;
            let (first, usual) = (initializer.GetBindingProperties(), graph.operator.GetBindingProperties());

            let many = first.RequiredDescriptorCount.max(1) + usual.RequiredDescriptorCount.max(1) + 6;
            let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: many, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0,
            })?;
            let size = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let (cpu, gpu) = (heap.GetCPUDescriptorHandleForHeapStart(), heap.GetGPUDescriptorHandleForHeapStart());
            let at = |place: u32| (D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + (place * size) as usize },
                D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + (place * size) as u64 });
            let ours = many - 6;

            let plain = |bytes: u64| buffer(device, bytes, D3D12_HEAP_TYPE_DEFAULT);
            let temporary = plain(first.TemporaryResourceSize.max(usual.TemporaryResourceSize))?;
            let persistent = plain(usual.PersistentResourceSize)?;
            let (seen, light, tone) = (plain(each * goes_in)?, plain(each * comes_out)?, if has_colour { plain(each * 8)? } else { None });
            let (seen, light) = (seen.ok_or_else(broken)?, light.ok_or_else(broken)?);
            // The weights go to the card once, and into whatever shape its driver likes.
            let sent = buffer(device, graph.weights.len() as u64, D3D12_HEAP_TYPE_UPLOAD)?.ok_or_else(broken)?;
            let mut to_there = std::ptr::null_mut();
            sent.Map(0, Some(&D3D12_RANGE::default()), Some(&mut to_there))?;
            std::ptr::copy_nonoverlapping(graph.weights.as_ptr(), to_there as *mut u8, graph.weights.len());
            sent.Unmap(0, None);
            let weights = plain(graph.weights.len() as u64)?.ok_or_else(broken)?;

            // Once: the weights.
            list.CopyBufferRegion(&weights, 0, &sent, 0, graph.weights.len() as u64);
            list.ResourceBarrier(&[change(&weights, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            let recorder: IDMLCommandRecorder = learner.CreateCommandRecorder()?;
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            let table: IDMLBindingTable = learner.CreateBindingTable(Some(&table_for(&initializer.cast()?, at(0), first.RequiredDescriptorCount)))?;
            let parts: Vec<DML_BUFFER_BINDING> = graph.inputs.iter().map(|part| part.map_or_else(DML_BUFFER_BINDING::default,
                |(start, size)| bound(&weights, start, size))).collect();
            let all = DML_BUFFER_ARRAY_BINDING { BindingCount: parts.len() as u32, Bindings: parts.as_ptr() };
            table.BindInputs(Some(&[DML_BINDING_DESC { Type: DML_BINDING_TYPE_BUFFER_ARRAY, Desc: &all as *const _ as *const _ }]));
            let whole = |of: &Option<ID3D12Resource>, size: u64| of.as_ref().map(|of| bound(of, 0, size));
            let (now, stays) = (whole(&temporary, first.TemporaryResourceSize), whole(&persistent, usual.PersistentResourceSize));
            if first.TemporaryResourceSize > 0 { table.BindTemporaryResource(Some(&of_one(&now))) }
            if usual.PersistentResourceSize > 0 { table.BindOutputs(Some(&[of_one(&stays)])) }
            recorder.RecordDispatch(&list, &initializer, &table);
            list.Close()?;
            queue.ExecuteCommandLists(&[Some(list.cast()?)]);
            let ready: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            queue.Signal(&ready, 1)?;
            // Without an event this call itself waits. It is made away from everything that draws.
            ready.SetEventOnCompletion(1, HANDLE::default())?;
            device.GetDeviceRemovedReason()?;

            // And for every picture.
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COMPUTE)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COMPUTE, &allocator, None)?;
            let clock: ID3D12QueryHeap = {
                let mut clock = None;
                device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut clock)?;
                made(clock)?
            };
            let times = buffer(device, 16, D3D12_HEAP_TYPE_READBACK)?.ok_or_else(broken)?;
            let [take, give] = [take, give].map(|step| part("tensors", step));
            let (take, give) = (code::find(take.key()).ok_or_else(broken)?, code::find(give.key()).ok_or_else(broken)?);
            let signature: ID3D12RootSignature = device.CreateRootSignature(0, &take)?;
            let pipeline = |code: &[u8]| device.CreateComputePipelineState::<ID3D12PipelineState>(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&signature),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr() as *const _, BytecodeLength: code.len() }, ..Default::default()
            });
            let (take, give) = (pipeline(&take)?, pipeline(&give)?);
            let dots = each as u32 / 2;
            for (place, film) in film.into_iter().enumerate() { device.CreateShaderResourceView(film, None, at(ours + place as u32).0) }
            device.CreateUnorderedAccessView(&seen, None, Some(&writes_halves(dots * goes_in as u32)), at(ours + 2).0);
            device.CreateShaderResourceView(&light, Some(&reads_halves(dots * comes_out as u32)), at(ours + 3).0);
            device.CreateShaderResourceView(tone.as_ref(), Some(&reads_halves(if has_colour { dots * 8 } else { 1 })), at(ours + 4).0);
            device.CreateUnorderedAccessView(to, None, None, at(ours + 5).0);

            let begin = |pipeline: &ID3D12PipelineState, place: u32| {
                list.SetComputeRootSignature(&signature);
                list.SetPipelineState(pipeline);
                list.SetComputeRoot32BitConstants(0, 4, [places.0, places.1, has_colour as u32, 0].as_ptr() as *const _, 0);
                list.SetComputeRootDescriptorTable(1, at(place).1);
                list.Dispatch(places.0.div_ceil(8), places.1.div_ceil(8), 1);
            };
            let (reads, writes, rests) = (D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON);
            list.EndQuery(&clock, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.ResourceBarrier(&[change(film[0], rests, reads), change(film[1], rests, reads), change(&seen, rests, writes)]);
            begin(&take, ours);
            list.ResourceBarrier(&[settled(&seen), change(&light, rests, writes)]);
            if let Some(tone) = &tone { list.ResourceBarrier(&[change(tone, rests, writes)]) }
            let table: IDMLBindingTable = learner.CreateBindingTable(Some(&table_for(&graph.operator.cast()?, at(first.RequiredDescriptorCount.max(1)),
                usual.RequiredDescriptorCount)))?;
            let now = whole(&temporary, usual.TemporaryResourceSize);
            if usual.TemporaryResourceSize > 0 { table.BindTemporaryResource(Some(&of_one(&now))) }
            if usual.PersistentResourceSize > 0 { table.BindPersistentResource(Some(&of_one(&stays))) }
            let film_in = Some(bound(&seen, 0, (each * goes_in).next_multiple_of(4)));
            // The weights are there already, so only the film is given.
            let inputs: Vec<DML_BINDING_DESC> = graph.inputs.iter().map(|part| if part.is_none() { of_one(&film_in) }
                else { DML_BINDING_DESC::default() }).collect();
            table.BindInputs(Some(&inputs));
            let (out, colour) = (Some(bound(&light, 0, each * comes_out)), tone.as_ref().map(|tone| bound(tone, 0, each * 8)));
            if has_colour { table.BindOutputs(Some(&[of_one(&out), of_one(&colour)])) } else { table.BindOutputs(Some(&[of_one(&out)])) }
            recorder.RecordDispatch(&list, &graph.operator, &table);
            list.ResourceBarrier(&[change(&light, writes, reads), change(to, rests, writes)]);
            if let Some(tone) = &tone { list.ResourceBarrier(&[change(tone, writes, reads)]) }
            begin(&give, ours + 3);
            // As it was, for the next time.
            list.ResourceBarrier(&[change(film[0], reads, rests), change(film[1], reads, rests), change(&seen, writes, rests), change(&light, reads, rests),
                change(to, writes, rests)]);
            if let Some(tone) = &tone { list.ResourceBarrier(&[change(tone, reads, rests)]) }
            list.EndQuery(&clock, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            list.ResolveQueryData(&clock, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &times, 0);
            list.Close()?;
            device.GetDeviceRemovedReason()?;

            for one in [Some(seen), Some(light), tone, temporary, persistent, Some(to.clone()), Some(film[0].clone()), Some(film[1].clone())].into_iter()
                .flatten() { kept.push(one.cast()?) }
            kept.extend([heap.cast()?, allocator.cast()?, clock.cast()?, signature.cast()?, take.cast()?, give.cast()?, graph.operator.cast()?, table.cast()?,
                learner.cast()?]);
            let pace = queue.GetTimestampFrequency()? as f64;
            Ok(Engine { device: device.clone(), queue, list: list.cast()?, fence, times, pace, _kept: kept })
        }
    }

    /// Begins once the fence says `after`, and says `done` afterwards. Waits for nothing.
    pub fn run(&self, after: u64, done: u64) -> Result<()> {
        // SAFETY: the list and all that it uses lives for as long as this does, and it waits for the card before it goes.
        unsafe {
            self.queue.Wait(&self.fence, after)?;
            self.queue.ExecuteCommandLists(&[Some(self.list.clone())]);
            self.queue.Signal(&self.fence, done)
        }
    }
    /// What the last one took that is done.
    pub fn milliseconds(&self) -> f64 {
        let mut ticks = [0u64; 2];
        // SAFETY: the buffer has these sixteen bytes. At worst they belong to two different pictures, which the check below sees.
        unsafe {
            let mut from = std::ptr::null_mut();
            if self.times.Map(0, None, Some(&mut from)).is_err() { return 0.0 }
            std::ptr::copy_nonoverlapping(from as *const u64, ticks.as_mut_ptr(), 2);
            self.times.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        let took = ticks[1].saturating_sub(ticks[0]) as f64 * 1000.0 / self.pace.max(1.0);
        if took < 1000.0 { took } else { 0.0 }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: waits until the card is done with everything that goes now. A device that is lost answers at once.
        unsafe {
            if let Ok(last) = self.device.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE) && self.queue.Signal(&last, 1).is_ok() {
                let _ = last.SetEventOnCompletion(1, HANDLE::default());
            }
        }
    }
}
fn buffer(device: &ID3D12Device, bytes: u64, kind: D3D12_HEAP_TYPE) -> Result<Option<ID3D12Resource>> {
    if bytes == 0 { return Ok(None) }
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: bytes.next_multiple_of(4), Height: 1, DepthOrArraySize: 1, MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: if kind == D3D12_HEAP_TYPE_DEFAULT { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS }
            else { D3D12_RESOURCE_FLAG_NONE }, ..Default::default()
    };
    let state = match kind { D3D12_HEAP_TYPE_UPLOAD => D3D12_RESOURCE_STATE_GENERIC_READ, D3D12_HEAP_TYPE_READBACK => D3D12_RESOURCE_STATE_COPY_DEST,
        _ => D3D12_RESOURCE_STATE_COMMON };
    let mut made = None;
    // SAFETY: what is described lives for the call.
    unsafe { device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, state, None,
        &mut made)? };
    Ok(made)
}

// These only borrow what they name, for the call that they are made for, so they don't count as another owner.

/// SAFETY: for use while `of` lives.
unsafe fn lent<T: Interface>(of: &T) -> ManuallyDrop<Option<T>> { unsafe { std::mem::transmute_copy(of) } }
fn bound(of: &ID3D12Resource, start: u64, size: u64) -> DML_BUFFER_BINDING {
    DML_BUFFER_BINDING { Buffer: unsafe { lent(of) }, Offset: start, SizeInBytes: size } }
fn of_one(one: &Option<DML_BUFFER_BINDING>) -> DML_BINDING_DESC {
    match one { Some(one) => DML_BINDING_DESC { Type: DML_BINDING_TYPE_BUFFER, Desc: one as *const _ as *const _ }, None => DML_BINDING_DESC::default() }
}
fn table_for(of: &IDMLDispatchable, at: (D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_GPU_DESCRIPTOR_HANDLE), many: u32) -> DML_BINDING_TABLE_DESC {
    DML_BINDING_TABLE_DESC { Dispatchable: unsafe { lent(of) }, CPUDescriptorHandle: at.0, GPUDescriptorHandle: at.1, SizeInDescriptors: many }
}
fn change(of: &ID3D12Resource, before: D3D12_RESOURCE_STATES, after: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
            pResource: unsafe { lent(of) }, Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, StateBefore: before, StateAfter: after,
        }) },
    }
}
fn settled(of: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 { UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: unsafe { lent(of) } }) },
    }
}
fn reads_halves(many: u32) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT_R16_FLOAT, ViewDimension: D3D12_SRV_DIMENSION_BUFFER, Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { NumElements: many, ..Default::default() } },
    }
}
fn writes_halves(many: u32) -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
    D3D12_UNORDERED_ACCESS_VIEW_DESC {
        Format: DXGI_FORMAT_R16_FLOAT, ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Buffer: D3D12_BUFFER_UAV { NumElements: many, ..Default::default() } },
    }
}

/// The network as DirectML takes it.
struct Graph {
    operator: IDMLCompiledOperator,
    weights: Vec<u8>,
    /// For each input where its weights lie, or none for the film.
    inputs: Vec<Option<(u64, u64)>>,
}

/// The shape of a tensor, and how it is described. Nothing in it may move while that is used.
struct Shape { sizes: [u32; 4], about: DML_BUFFER_TENSOR_DESC }
impl Shape {
    fn new(sizes: [u32; 4], stays: bool) -> Box<Shape> {
        let bytes = sizes.iter().map(|size| *size as u64).product::<u64>() * 2;
        let mut shape = Box::new(Shape { sizes, about: DML_BUFFER_TENSOR_DESC {
            DataType: DML_TENSOR_DATA_TYPE_FLOAT16, Flags: if stays { DML_TENSOR_FLAG_OWNED_BY_DML } else { DML_TENSOR_FLAG_NONE },
            DimensionCount: 4, Sizes: null(), Strides: null(), TotalTensorSizeInBytes: bytes.next_multiple_of(4), GuaranteedBaseOffsetAlignment: 0,
        } });
        shape.about.Sizes = shape.sizes.as_ptr();
        shape
    }
    fn desc(&self) -> DML_TENSOR_DESC { DML_TENSOR_DESC { Type: DML_TENSOR_TYPE_BUFFER, Desc: &self.about as *const _ as *const _ } }
}

impl Graph {
    /// SAFETY: none beyond that of the calls: all that they get lives until the graph is compiled.
    unsafe fn new(learner: &IDMLDevice1, model: &Model, (width, height): (u32, u32)) -> Result<Graph> {
        let mut operators: Vec<IDMLOperator> = Vec::new();
        let (mut weights, mut inputs) = (Vec::<u8>::new(), vec![None]);
        let (mut into, mut between, mut out) = (Vec::new(), Vec::new(), Vec::new());
        // Which operator has what each layer made.
        let mut made_by: Vec<u32> = Vec::new();
        let make = |kind, desc: *const c_void| -> Result<IDMLOperator> {
            let mut operator = None;
            unsafe { learner.CreateOperator(&DML_OPERATOR_DESC { Type: kind, Desc: desc }, &mut operator)? };
            made(operator)
        };
        for layer in &model.layers {
            let film = layer.source != Source::Earlier;
            // Four dots of light and two of colour, or one of light. What fills up the fours says nothing.
            let (seen, outs) = (if film { ways(model).0 as usize } else { layer.into * 4 }, layer.outs * 4);
            let mut keep = |values: &mut dyn Iterator<Item = f32>| {
                let start = weights.len();
                for value in values { weights.extend(super::halves::from_float(value).to_le_bytes()) }
                let size = (weights.len() - start).next_multiple_of(4);
                weights.resize((start + size).next_multiple_of(256), 0);
                inputs.push(Some((start as u64, size as u64)));
                inputs.len() as u32 - 1
            };
            let filter = keep(&mut (0..outs).flat_map(|out| (0..seen).flat_map(move |input| (0..9)
                .map(move |dot| layer.weight(out, input, dot / 3, dot % 3)))));
            let bias = keep(&mut layer.bias.iter().copied());
            let shapes = [
                Shape::new([1, seen as u32, height, width], false), Shape::new([outs as u32, seen as u32, 3, 3], true),
                    Shape::new([1, outs as u32, 1, 1], true),
                Shape::new([1, outs as u32, height, width], false),
            ];
            let [input_desc, filter_desc, bias_desc, output_desc] = [0, 1, 2, 3].map(|one: usize| shapes[one].desc());
            let cut = DML_ACTIVATION_RELU_OPERATOR_DESC::default();
            let act = DML_OPERATOR_DESC { Type: DML_OPERATOR_ACTIVATION_RELU, Desc: &cut as *const _ as *const _ };
            let (ones, nothing) = ([1u32; 2], [0u32; 2]);
            // What another layer adds comes before anything is cut.
            let cuts = layer.act == Act::Cut && layer.skip.is_none();
            if !matches!(layer.act, Act::Cut | Act::Plain) || layer.act == Act::Cut && layer.skip.is_some()
                || layer.size != 3 { return Err(E_INVALIDARG.into()) }
            let desc = DML_CONVOLUTION_OPERATOR_DESC {
                InputTensor: &input_desc, FilterTensor: &filter_desc, BiasTensor: &bias_desc, OutputTensor: &output_desc,
                    Mode: DML_CONVOLUTION_MODE_CROSS_CORRELATION,
                Direction: DML_CONVOLUTION_DIRECTION_FORWARD, DimensionCount: 2, Strides: ones.as_ptr(), Dilations: ones.as_ptr(),
                    StartPadding: ones.as_ptr(), EndPadding: ones.as_ptr(),
                OutputPadding: nothing.as_ptr(), GroupCount: 1, FusedActivation: if cuts { &act } else { null() },
            };
            operators.push(make(DML_OPERATOR_CONVOLUTION, &desc as *const _ as *const _)?);
            let mut node = operators.len() as u32 - 1;
            let edge = |from, to, place| DML_INPUT_GRAPH_EDGE_DESC { GraphInputIndex: from, ToNodeIndex: to, ToNodeInputIndex: place, Name: PCSTR::null() };
            let link = |from, to, place| DML_INTERMEDIATE_GRAPH_EDGE_DESC {
                FromNodeIndex: from, FromNodeOutputIndex: 0, ToNodeIndex: to, ToNodeInputIndex: place, Name: PCSTR::null() };
            into.extend([edge(filter, node, 1), edge(bias, node, 2)]);
            if film { into.push(edge(0, node, 0)) } else { between.push(link(made_by[layer.from[0]], node, 0)) }
            if let Some(skip) = layer.skip {
                let desc = DML_ELEMENT_WISE_ADD1_OPERATOR_DESC { ATensor: &output_desc, BTensor: &output_desc, OutputTensor: &output_desc,
                    FusedActivation: null() };
                operators.push(make(DML_OPERATOR_ELEMENT_WISE_ADD1, &desc as *const _ as *const _)?);
                node += 1;
                between.extend([link(node - 1, node, 0), link(made_by[skip], node, 1)]);
            }
            match layer.end {
                End::Planes => {}
                End::Quadruple | End::Double | End::Tone => out.push(DML_OUTPUT_GRAPH_EDGE_DESC {
                    FromNodeIndex: node, FromNodeOutputIndex: 0, GraphOutputIndex: (layer.end == End::Tone) as u32, Name: PCSTR::null() }),
                _ => return Err(E_INVALIDARG.into()),
            }
            made_by.push(node);
        }
        let about: Vec<DML_OPERATOR_GRAPH_NODE_DESC> = operators.iter()
            .map(|one| DML_OPERATOR_GRAPH_NODE_DESC { Operator: unsafe { lent(one) }, Name: PCSTR::null() }).collect();
        let nodes: Vec<DML_GRAPH_NODE_DESC> = about.iter().map(|one| DML_GRAPH_NODE_DESC {
            Type: DML_GRAPH_NODE_TYPE_OPERATOR, Desc: one as *const _ as *const _ }).collect();
        fn edges<T>(kind: DML_GRAPH_EDGE_TYPE, all: &[T]) -> Vec<DML_GRAPH_EDGE_DESC> {
            all.iter().map(|one| DML_GRAPH_EDGE_DESC { Type: kind, Desc: one as *const _ as *const _ }).collect() }
        let (into, between, out) = (edges(DML_GRAPH_EDGE_TYPE_INPUT, &into), edges(DML_GRAPH_EDGE_TYPE_INTERMEDIATE, &between),
            edges(DML_GRAPH_EDGE_TYPE_OUTPUT, &out));
        let desc = DML_GRAPH_DESC {
            InputCount: inputs.len() as u32, OutputCount: out.len() as u32, NodeCount: nodes.len() as u32, Nodes: nodes.as_ptr(),
                InputEdgeCount: into.len() as u32, InputEdges: into.as_ptr(),
            OutputEdgeCount: out.len() as u32, OutputEdges: out.as_ptr(), IntermediateEdgeCount: between.len() as u32, IntermediateEdges: between.as_ptr(),
        };
        let mut operator = None;
        unsafe { learner.CompileGraph(&desc, DML_EXECUTION_FLAG_ALLOW_HALF_PRECISION_COMPUTATION, &mut operator)? };
        Ok(Graph { operator: made(operator)?, weights, inputs })
    }
}

/// A network there, and the way to it and back.
pub struct Tensor {
    context: ID3D11DeviceContext4,
    fence: ID3D11Fence,
    done: u64,
    fold: ID3D11ComputeShader,
    unfold: ID3D11ComputeShader,
    /// For the way there, and the way back.
    about: [Option<ID3D11Buffer>; 2],
    over: [Option<ID3D11UnorderedAccessView>; 2],
    back: Option<ID3D11ShaderResourceView>,
    groups: [(u32, u32); 2],
    has_colour: bool,
    engine: Engine,
}

impl Tensor {
    pub fn open(device: &ID3D11Device, context: &ID3D11DeviceContext, adapter: &IDXGIAdapter, model: &Model, film: (u32, u32)) -> Result<Tensor> {
        if !suits(model) { return Err(E_INVALIDARG.into()) }
        // The film goes over in fours, whatever becomes of it there.
        let folded = (film.0.div_ceil(2), film.1.div_ceil(2));
        let (places, has_colour) = (sizes(model, film)[0], model.has_colour());
        // SAFETY: plain calls, and every handle is closed again. What was opened with one keeps what it stands for.
        unsafe {
            let device5: ID3D11Device5 = device.cast()?;
            let mut other = None;
            D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut other)?;
            let other: ID3D12Device = made(other)?;
            let share = |width, height| -> Result<(ID3D11Texture2D, ID3D12Resource)> {
                // The one format with so many bits that every card shares.
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: width, Height: height, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32,
                    MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32, ..Default::default()
                };
                let mut texture = None;
                device.CreateTexture2D(&desc, None, Some(&mut texture))?;
                let texture = made(texture)?;
                let handle = texture.cast::<IDXGIResource1>()?.CreateSharedHandle(None, GENERIC_ALL.0, PCWSTR::null())?;
                let mut there = None;
                let opened = other.OpenSharedHandle(handle, &mut there);
                let _ = CloseHandle(handle);
                opened?;
                Ok((texture, made(there)?))
            };
            let back = if model.is_folded() { (places.0 * 2, places.1 * if has_colour { 3 } else { 2 }) } else { places };
            let (light, colour, back) = (share(folded.0, folded.1)?, share(folded.0, folded.1)?, share(back.0, back.1)?);
            let mut fence = None;
            device5.CreateFence(0, D3D11_FENCE_FLAG_SHARED, &mut fence)?;
            let fence: ID3D11Fence = made(fence)?;
            let handle = fence.CreateSharedHandle(None, GENERIC_ALL.0, PCWSTR::null())?;
            let mut there = None;
            let opened = other.OpenSharedHandle(handle, &mut there);
            let _ = CloseHandle(handle);
            opened?;
            let engine = Engine::new(&other, model, places, [&light.1, &colour.1], &back.1, made(there)?)?;
            let place = |of: &ID3D11Texture2D| -> Result<Option<ID3D11UnorderedAccessView>> {
                let mut place = None; device.CreateUnorderedAccessView(of, None, Some(&mut place))?; Ok(place) };
            let mut view = None;
            device.CreateShaderResourceView(&back.0, None, Some(&mut view))?;
            let [fold, unfold] = [0, ways(model).2[2]].map(|step| part("tensors", step));
            let about = |places: (u32, u32)| numbers(device, &[places.0 as i32, places.1 as i32, film.0 as i32, film.1 as i32]).map(Some);
            Ok(Tensor {
                context: context.cast()?, fence, done: 0, fold: shader(device, &fold)?, unfold: shader(device, &unfold)?,
                about: [about(folded)?, about(places)?], over: [place(&light.0)?, place(&colour.0)?], back: view,
                groups: [folded, places].map(|(width, height)| (width.div_ceil(8), height.div_ceil(8))), has_colour, engine,
            })
        }
    }

    pub fn run(&mut self, context: &ID3D11DeviceContext, input: &Input, output: &Output) -> Result<()> {
        const NO_VIEWS: [Option<ID3D11ShaderResourceView>; 2] = [None, None];
        const NO_PLACES: [Option<ID3D11UnorderedAccessView>; 2] = [None, None];
        // SAFETY: everything that is bound lives until the end of this, and the arrays have as many as are said.
        unsafe {
            // What is still drawn into can't be read, and is nothing but 0 to whoever tries.
            context.OMSetRenderTargets(None, None);
            context.CSSetShaderResources(0, Some(&NO_VIEWS));
            context.CSSetConstantBuffers(0, Some(&[self.about[0].clone()]));
            context.CSSetUnorderedAccessViews(0, 2, Some(self.over.as_ptr()), None);
            context.CSSetShaderResources(0, Some(&[Some(input.light.clone()), Some(input.colour.clone())]));
            context.CSSetShader(&self.fold, None);
            context.Dispatch(self.groups[0].0, self.groups[0].1, 1);
            context.CSSetUnorderedAccessViews(0, 2, Some(NO_PLACES.as_ptr()), None);
            context.CSSetShaderResources(0, Some(&NO_VIEWS));
            self.context.Signal(&self.fence, self.done + 1)?;
            // Or the other device would wait for what this one hasn't begun.
            context.Flush();
            self.engine.run(self.done + 1, self.done + 2)?;
            self.done += 2;
            self.context.Wait(&self.fence, self.done)?;
            let to = [Some(output.light.clone()), self.has_colour.then(|| output.colour.clone())];
            context.CSSetUnorderedAccessViews(0, 2, Some(to.as_ptr()), None);
            context.CSSetShaderResources(0, Some(&[self.back.clone()]));
            context.CSSetConstantBuffers(0, Some(&[self.about[1].clone()]));
            context.CSSetShader(&self.unfold, None);
            context.Dispatch(self.groups[1].0, self.groups[1].1, 1);
            context.CSSetUnorderedAccessViews(0, 2, Some(NO_PLACES.as_ptr()), None);
            context.CSSetShaderResources(0, Some(&NO_VIEWS));
            context.CSSetShader(None, None);
        }
        Ok(())
    }
    pub fn milliseconds(&self) -> f64 { self.engine.milliseconds() }
}
