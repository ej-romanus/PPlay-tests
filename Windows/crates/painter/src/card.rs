//! What every pass needs: textures, numbers for the shaders, and one way to draw and to work out. Whoever calls these holds `Graphics::lock`.

use std::ffi::c_void;
use std::sync::Arc;

use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Error, Result};

pub type View = ID3D11ShaderResourceView;
pub type Context = ID3D11DeviceContext;

/// What was asked for, which is there whenever the call said so.
pub fn made<T>(what: Option<T>) -> Result<T> { what.ok_or_else(|| Error::from(E_POINTER)) }

/// A texture that one pass fills and another reads.
pub struct Image {
    pub texture: ID3D11Texture2D,
    /// As a row of pictures with one in it, which is how the passes read the film's planes, and as a plain one.
    pub view: View, pub flat: View,
    pub target: ID3D11RenderTargetView,
    /// Only for those that were asked for with it.
    pub access: Option<ID3D11UnorderedAccessView>,
    pub size: (u32, u32), pub format: DXGI_FORMAT, pub levels: u32,
}

pub fn bytes(format: DXGI_FORMAT) -> u32 {
    match format { DXGI_FORMAT_R8_UNORM => 1, DXGI_FORMAT_R16_UNORM | DXGI_FORMAT_R16_FLOAT | DXGI_FORMAT_R8G8_UNORM => 2, DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_UNORM => 8, _ => 4 }
}

/// A view of one slice as a row of one picture.
pub fn slice_of(device: &ID3D11Device, texture: &ID3D11Texture2D, slice: u32, format: DXGI_FORMAT) -> Result<View> {
    let desc = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: format, ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2DARRAY,
        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Texture2DArray: D3D11_TEX2D_ARRAY_SRV { MostDetailedMip: 0, MipLevels: 1, FirstArraySlice: slice, ArraySize: 1 } } };
    let mut view = None;
    // SAFETY: the description and the place for the answer live for the call.
    unsafe { device.CreateShaderResourceView(texture, Some(&desc), Some(&mut view))? };
    made(view)
}

impl Image {
    pub fn new(device: &ID3D11Device, size: (u32, u32), format: DXGI_FORMAT, is_written: bool, levels: u32) -> Result<Image> {
        let bind = D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0 | if is_written { D3D11_BIND_UNORDERED_ACCESS.0 } else { 0 };
        let desc = D3D11_TEXTURE2D_DESC { Width: size.0.max(1), Height: size.1.max(1), MipLevels: levels, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: bind as u32, CPUAccessFlags: 0, MiscFlags: if levels > 1 { D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32 } else { 0 } };
        let (mut texture, mut flat, mut target, mut access) = (None, None, None, None);
        // SAFETY: descriptions and places for the answers live for the calls.
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture: ID3D11Texture2D = made(texture)?;
            device.CreateShaderResourceView(&texture, None, Some(&mut flat))?;
            device.CreateRenderTargetView(&texture, None, Some(&mut target))?;
            if is_written { device.CreateUnorderedAccessView(&texture, None, Some(&mut access))? }
            Ok(Image { view: slice_of(device, &texture, 0, format)?, texture, flat: made(flat)?, target: made(target)?, access, size, format, levels })
        }
    }
    fn weight(&self) -> u64 { u64::from(self.size.0) * u64::from(self.size.1) * u64::from(bytes(self.format)) }
}

/// Textures that are used again. One is free as soon as nobody else has it, so a pass never waits and nothing is made while a film goes on.
#[derive(Default)]
pub struct Pool { images: Vec<(Arc<Image>, u64)>, now: u64 }
impl Pool {
    pub fn take(&mut self, device: &ID3D11Device, size: (u32, u32), format: DXGI_FORMAT, is_written: bool) -> Result<Arc<Image>> {
        let size = (size.0.max(1), size.1.max(1));
        let now = self.now;
        if let Some((image, used)) = self.images.iter_mut().find(|(image, _)| Arc::strong_count(image) == 1 && image.size == size && image.format == format && image.access.is_some() == is_written) {
            *used = now;
            return Ok(image.clone())
        }
        let image = Arc::new(Image::new(device, size, format, is_written, 1)?);
        self.images.push((image.clone(), now));
        Ok(image)
    }
    /// After every picture. What nobody needed for a while goes, as after another look or another size of the window.
    pub fn tidy(&mut self) {
        self.now += 1;
        let now = self.now;
        if now.is_multiple_of(16) { self.images.retain(|(image, used)| Arc::strong_count(image) > 1 || now - used < 48) }
    }
    pub fn clear(&mut self) { self.images.clear() }
    pub fn weight(&self) -> u64 { self.images.iter().map(|(image, _)| image.weight()).sum() }
}

fn buffer(device: &ID3D11Device, size: usize, usage: D3D11_USAGE, bind: i32, filled: Option<*const c_void>) -> Result<ID3D11Buffer> {
    let desc = D3D11_BUFFER_DESC { ByteWidth: size as u32, Usage: usage, BindFlags: bind as u32, CPUAccessFlags: if usage == D3D11_USAGE_DYNAMIC { D3D11_CPU_ACCESS_WRITE.0 as u32 } else { 0 },
        MiscFlags: 0, StructureByteStride: 0 };
    let data = filled.map(|from| D3D11_SUBRESOURCE_DATA { pSysMem: from, SysMemPitch: 0, SysMemSlicePitch: 0 });
    let mut made_ = None;
    // SAFETY: `filled` points to as many bytes as the buffer has, which whoever calls sees to.
    unsafe { device.CreateBuffer(&desc, data.as_ref().map(|data| data as *const _), Some(&mut made_))? };
    made(made_)
}
/// Copies these into a buffer that the processor writes.
fn write<T: Copy>(context: &Context, to: &ID3D11Buffer, values: &[T]) -> Result<()> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: the buffer is at least as large as the values, and nobody else has the context. What was in it is given up, so nothing waits.
    unsafe {
        context.Map(to, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        std::ptr::copy_nonoverlapping(values.as_ptr(), mapped.pData as *mut T, values.len());
        context.Unmap(to, 0);
    }
    Ok(())
}

/// Numbers of one shape that a shader asks for by name. Only given to the card when they are others.
pub struct Given<T> { buffer: ID3D11Buffer, last: Option<T> }
impl<T: Copy + PartialEq> Given<T> {
    pub fn new(device: &ID3D11Device) -> Result<Given<T>> {
        const { assert!(size_of::<T>().is_multiple_of(16)) };
        Ok(Given { buffer: buffer(device, size_of::<T>(), D3D11_USAGE_DYNAMIC, D3D11_BIND_CONSTANT_BUFFER.0, None)?, last: None })
    }
    /// Whether they were others.
    pub fn set(&mut self, context: &Context, values: &T) -> Result<bool> {
        if self.last.as_ref() == Some(values) { return Ok(false) }
        self.last = None;
        write(context, &self.buffer, std::slice::from_ref(values))?;
        self.last = Some(*values);
        Ok(true)
    }
    pub fn buffer(&self) -> Option<ID3D11Buffer> { Some(self.buffer.clone()) }
}

/// A long list of numbers.
pub struct List { buffer: Option<(ID3D11Buffer, View)>, room: usize, format: DXGI_FORMAT }
impl List {
    pub fn new(format: DXGI_FORMAT) -> List { List { buffer: None, room: 0, format } }
    pub fn set<T: Copy>(&mut self, device: &ID3D11Device, context: &Context, values: &[T]) -> Result<()> {
        let size = std::mem::size_of_val(values);
        if size > self.room || self.buffer.is_none() {
            let room = size.max(256).next_power_of_two();
            let made_ = buffer(device, room, D3D11_USAGE_DYNAMIC, D3D11_BIND_SHADER_RESOURCE.0, None)?;
            let desc = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: self.format, ViewDimension: D3D11_SRV_DIMENSION_BUFFER, Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D11_BUFFER_SRV {
                Anonymous1: D3D11_BUFFER_SRV_0 { FirstElement: 0 }, Anonymous2: D3D11_BUFFER_SRV_1 { NumElements: room as u32 / if self.format == DXGI_FORMAT_R32G32B32A32_FLOAT { 16 } else { 4 } } } } };
            let mut view = None;
            // SAFETY: the description fits the buffer that was made for it.
            unsafe { device.CreateShaderResourceView(&made_, Some(&desc), Some(&mut view))? };
            (self.buffer, self.room) = (Some((made_, made(view)?)), room);
        }
        match &self.buffer { Some((to, _)) => write(context, to, values), None => Ok(()) }
    }
    pub fn view(&self) -> Option<View> { self.buffer.as_ref().map(|(_, view)| view.clone()) }
}

/// Numbers that shaders write, and that the processor may read some pictures later.
pub struct Found { pub buffer: ID3D11Buffer, pub access: ID3D11UnorderedAccessView, pub view: View, pub size: u32 }
impl Found {
    pub fn new(device: &ID3D11Device, count: u32, is_signed: bool) -> Result<Found> {
        let zeros = vec![0u32; count as usize];
        let buffer = buffer(device, count as usize * 4, D3D11_USAGE_DEFAULT, D3D11_BIND_UNORDERED_ACCESS.0 | D3D11_BIND_SHADER_RESOURCE.0, Some(zeros.as_ptr() as *const _))?;
        let format = if is_signed { DXGI_FORMAT_R32_SINT } else { DXGI_FORMAT_R32_UINT };
        let to = D3D11_UNORDERED_ACCESS_VIEW_DESC { Format: format, ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
            Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 { Buffer: D3D11_BUFFER_UAV { FirstElement: 0, NumElements: count, Flags: 0 } } };
        let from = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: format, ViewDimension: D3D11_SRV_DIMENSION_BUFFER, Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D11_BUFFER_SRV {
            Anonymous1: D3D11_BUFFER_SRV_0 { FirstElement: 0 }, Anonymous2: D3D11_BUFFER_SRV_1 { NumElements: count } } } };
        let (mut access, mut view) = (None, None);
        // SAFETY: both descriptions fit the buffer.
        unsafe { device.CreateUnorderedAccessView(&buffer, Some(&to), Some(&mut access))?; device.CreateShaderResourceView(&buffer, Some(&from), Some(&mut view))? };
        Ok(Found { buffer, access: made(access)?, view: made(view)?, size: count * 4 })
    }
}
/// Brings what shaders found to the processor, without ever waiting for it: what isn't there yet is asked for again with the next picture.
pub struct Reading { copies: Vec<(ID3D11Buffer, bool)>, next: usize }
impl Reading {
    pub fn new(device: &ID3D11Device, size: u32) -> Result<Reading> {
        let one = || {
            let desc = D3D11_BUFFER_DESC { ByteWidth: size, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, StructureByteStride: 0 };
            let mut copy = None;
            // SAFETY: the description and the place for the answer live for the call.
            unsafe { device.CreateBuffer(&desc, None, Some(&mut copy))? };
            Ok((made(copy)?, false))
        };
        Ok(Reading { copies: (0..3).map(|_| one()).collect::<Result<_>>()?, next: 0 })
    }
    pub fn can_ask(&self) -> bool { !self.copies[self.next].1 }
    pub fn ask(&mut self, context: &Context, what: &Found) {
        let (copy, is_asked) = &mut self.copies[self.next];
        if *is_asked { return }
        // SAFETY: both are as large as each other.
        unsafe { context.CopyResource(&*copy, &what.buffer) };
        *is_asked = true;
        self.next = (self.next + 1) % self.copies.len();
    }
    /// The oldest that is there.
    pub fn take<R>(&mut self, context: &Context, size: usize, look: impl FnOnce(&[u32]) -> R) -> Option<R> {
        let count = self.copies.len();
        let (copy, is_asked) = (0..count).map(|i| (self.next + i) % count).find(|i| self.copies[*i].1).and_then(|i| self.copies.get_mut(i))?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the copy has at least `size` numbers, which are read before it is closed again.
        unsafe {
            context.Map(&*copy, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut mapped)).ok()?;
            let answer = look(std::slice::from_raw_parts(mapped.pData as *const u32, size));
            context.Unmap(&*copy, 0);
            *is_asked = false;
            Some(answer)
        }
    }
    pub fn forget(&mut self) { for copy in &mut self.copies { copy.1 = false } }
}

/// What is the same for every pass.
pub struct Ways { smooth: ID3D11SamplerState, raster: ID3D11RasterizerState, over: ID3D11BlendState, corner: ID3D11VertexShader }
impl Ways {
    pub fn new(device: &ID3D11Device) -> Result<Ways> {
        let sampler = D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxLOD: f32::MAX, MaxAnisotropy: 1, ComparisonFunc: D3D11_COMPARISON_NEVER, ..Default::default() };
        let raster = D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: true.into(), ..Default::default() };
        let mut over = D3D11_BLEND_DESC::default();
        over.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC { BlendEnable: true.into(), SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA, BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA, BlendOpAlpha: D3D11_BLEND_OP_ADD, RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8 };
        let (mut a, mut b, mut c) = (None, None, None);
        // SAFETY: descriptions and places for the answers live for the calls.
        unsafe { device.CreateSamplerState(&sampler, Some(&mut a))?; device.CreateRasterizerState(&raster, Some(&mut b))?; device.CreateBlendState(&over, Some(&mut c))? };
        Ok(Ways { smooth: made(a)?, raster: made(b)?, over: made(c)?, corner: corner(device, include_bytes!("../shaders/corner.cso"))? })
    }
    /// Sets what every pass needs. Nothing is as somebody else left it.
    pub fn begin(&self, context: &Context) {
        // SAFETY: plain calls with objects that live. Nothing is drawn into that may still be read.
        unsafe {
            context.ClearState();
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.corner, None);
            context.RSSetState(&self.raster);
            context.PSSetSamplers(0, Some(&[Some(self.smooth.clone())]));
            context.CSSetSamplers(0, Some(&[Some(self.smooth.clone())]));
        }
    }
    /// One pass over a part of a target.
    pub fn draw(&self, context: &Context, shader: &ID3D11PixelShader, target: &ID3D11RenderTargetView, [x, y, wide, high]: [u32; 4], given: &[Option<ID3D11Buffer>], views: &[Option<View>]) {
        const NONE: [Option<View>; 16] = [const { None }; 16];
        // SAFETY: as above. The views are taken away again, as the next pass may draw into what this one read.
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: x as f32, TopLeftY: y as f32, Width: wide as f32, Height: high as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
            context.PSSetShader(shader, None);
            context.PSSetConstantBuffers(0, Some(given));
            context.PSSetShaderResources(0, Some(views));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&NONE[..views.len().min(16)]));
        }
    }
    /// One pass that writes wherever it likes.
    pub fn run(&self, context: &Context, shader: &ID3D11ComputeShader, to: &[Option<ID3D11UnorderedAccessView>], groups: (u32, u32, u32), given: &[Option<ID3D11Buffer>], views: &[Option<View>]) {
        const NONE: [Option<View>; 16] = [const { None }; 16];
        const NOWHERE: [Option<ID3D11UnorderedAccessView>; 4] = [const { None }; 4];
        // SAFETY: as above. What it writes isn't a target any more.
        unsafe {
            context.OMSetRenderTargets(None, None);
            context.CSSetShader(shader, None);
            context.CSSetConstantBuffers(0, Some(given));
            context.CSSetShaderResources(0, Some(views));
            context.CSSetUnorderedAccessViews(0, to.len() as u32, Some(to.as_ptr()), None);
            context.Dispatch(groups.0, groups.1, groups.2);
            context.CSSetUnorderedAccessViews(0, to.len().min(4) as u32, Some(NOWHERE.as_ptr()), None);
            context.CSSetShaderResources(0, Some(&NONE[..views.len().min(16)]));
        }
    }
    /// Rectangles one over the other.
    pub fn patches(&self, context: &Context, (corner, dot): (&ID3D11VertexShader, &ID3D11PixelShader), count: u32, given: Option<ID3D11Buffer>, places: Option<View>, page: &View) {
        // SAFETY: as above; the target is still the one of the pass before.
        unsafe {
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.OMSetBlendState(&self.over, None, u32::MAX);
            context.VSSetShader(corner, None);
            context.PSSetShader(dot, None);
            context.VSSetConstantBuffers(0, Some(&[given.clone()]));
            context.PSSetConstantBuffers(0, Some(&[given]));
            context.VSSetShaderResources(0, Some(&[places]));
            context.PSSetShaderResources(1, Some(&[Some(page.clone())]));
            context.DrawInstanced(4, count, 0, 0);
        }
    }
}

pub fn corner(device: &ID3D11Device, code: &[u8]) -> Result<ID3D11VertexShader> { let mut shader = None; /* SAFETY: bytecode of ours. */ unsafe { device.CreateVertexShader(code, None, Some(&mut shader))? }; made(shader) }
pub fn pixel(device: &ID3D11Device, code: &[u8]) -> Result<ID3D11PixelShader> { let mut shader = None; /* SAFETY: bytecode of ours or of the system's compiler. */ unsafe { device.CreatePixelShader(code, None, Some(&mut shader))? }; made(shader) }
pub fn worker(device: &ID3D11Device, code: &[u8]) -> Result<ID3D11ComputeShader> { let mut shader = None; /* SAFETY: as above. */ unsafe { device.CreateComputeShader(code, None, Some(&mut shader))? }; made(shader) }

/// How long the card took, known some pictures later and without waiting for it.
pub struct Timer { asked: Vec<Asked>, next: usize, pub millis: f64 }
struct Asked { whole: ID3D11Query, begin: ID3D11Query, end: ID3D11Query, is_out: bool }
impl Timer {
    pub fn new(device: &ID3D11Device) -> Result<Timer> {
        let query = |kind| { let mut query = None; /* SAFETY: both pointers live for the call. */ unsafe { device.CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut query))? }; made(query) };
        let asked = (0..6).map(|_| Ok(Asked { whole: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?, begin: query(D3D11_QUERY_TIMESTAMP)?, end: query(D3D11_QUERY_TIMESTAMP)?, is_out: false })).collect::<Result<_>>()?;
        Ok(Timer { asked, next: 0, millis: 0.0 })
    }
    /// Whether it measures this time: not while the card is that far behind.
    pub fn begin(&mut self, context: &Context) -> bool {
        let one = &self.asked[self.next];
        if one.is_out { return false }
        // SAFETY: queries of this device.
        unsafe { context.Begin(&one.whole); context.End(&one.begin) };
        true
    }
    pub fn end(&mut self, context: &Context) {
        let one = &mut self.asked[self.next];
        // SAFETY: as above, and `begin` came before.
        unsafe { context.End(&one.end); context.End(&one.whole) };
        one.is_out = true;
        self.next = (self.next + 1) % self.asked.len();
    }
    /// What has become known since.
    pub fn read(&mut self, context: &Context, mut each: impl FnMut(f64)) {
        for one in self.asked.iter_mut().filter(|one| one.is_out) {
            let mut whole = D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default();
            // "Not yet" counts as a success too, and then nothing is written.
            let (mut begin, mut end) = (u64::MAX, u64::MAX);
            // SAFETY: each place is as large as what is asked for. Nothing is sent to the card for it.
            unsafe {
                let flags = D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32;
                let _ = context.GetData(&one.whole, Some(&mut whole as *mut _ as *mut c_void), size_of_val(&whole) as u32, flags);
                if whole.Frequency == 0 { continue }
                let _ = context.GetData(&one.begin, Some(&mut begin as *mut _ as *mut c_void), 8, flags);
                let _ = context.GetData(&one.end, Some(&mut end as *mut _ as *mut c_void), 8, flags);
            }
            if begin == u64::MAX || end == u64::MAX { continue }
            one.is_out = false;
            if !whole.Disjoint.as_bool() && end >= begin { self.millis = (end - begin) as f64 * 1000.0 / whole.Frequency as f64; each(self.millis) }
        }
    }
}
