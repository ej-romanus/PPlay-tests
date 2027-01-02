//! Gets a picture of the film in front of the shaders: from the decoder's own textures without a copy, or from memory with one.

use std::sync::Arc;

use pplay_d3d::Graphics;
use pplay_reel::{Frame, Layout, Pixels, Planes};
use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Error, Interface, Result};

use crate::drawn::Led;
use crate::card::{Context, Image, Pool, View, Ways, made, slice_of};
use crate::place::Grid;
use crate::sizing;
use crate::work::codes;

/// A picture in front of a pass: its light, its colour, and how both are to be read. Each pass makes another of these.
#[derive(Clone)]
pub struct Stage {
    pub light: View, pub tint: View,
    /// What keeps them: textures of ours, and the film's own picture.
    pub keeps: Vec<Arc<Image>>, pub planes: Vec<Arc<Loaded>>, pub frame: Option<Arc<Frame>>,
    /// The first dot of each in its texture, and the sizes of both textures.
    pub from: (u32, u32), pub tint_from: (u32, u32), pub light_all: (u32, u32), pub tint_all: (u32, u32),
    /// Colour goes along with the crisp light of a network.
    pub led: Option<Led>,
    /// See `Work::code`.
    pub code: [f32; 4],
    /// How many dots of light there are, and where they and those of colour lie.
    pub size: (u32, u32), pub tint_size: (u32, u32), pub grid: [Grid; 2], pub tint_grid: [Grid; 2],
    /// What makes whole numbers of ten bits of it.
    pub ten_bits: f32,
    /// Red and blue are in there, and no colour.
    pub is_rgb: bool,
    /// From light and colour to red, green and blue.
    pub mix: crate::light::Three,
    /// Dolby Vision's own numbers, and whether its curves were used already.
    pub is_dolby: bool,
    pub is_bent: bool,
    /// How it is made smaller, and whether that may be while it is light.
    pub way: sizing::Way,
}

/// A texture that the processor fills.
pub struct Loaded { texture: ID3D11Texture2D, pub view: View, size: (u32, u32), format: DXGI_FORMAT }
#[derive(Default)]
pub struct Uploads { all: Vec<(Arc<Loaded>, u64)>, now: u64 }
impl Uploads {
    fn take(&mut self, device: &ID3D11Device, size: (u32, u32), format: DXGI_FORMAT) -> Result<Arc<Loaded>> {
        self.now += 1;
        let now = self.now;
        if let Some((one, used)) = self.all.iter_mut().find(|(one, _)| Arc::strong_count(one) == 1 && one.size == size && one.format == format) { *used = now; return Ok(one.clone()) }
        self.all.retain(|(one, used)| Arc::strong_count(one) > 1 || now - used < 32);
        let desc = D3D11_TEXTURE2D_DESC { Width: size.0, Height: size.1, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, MiscFlags: 0 };
        let mut texture = None;
        // SAFETY: the description and the place for the answer live for the call.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
        let texture = made(texture)?;
        let one = Arc::new(Loaded { view: slice_of(device, &texture, 0, format)?, texture, size, format });
        self.all.push((one.clone(), now));
        Ok(one)
    }
    pub fn clear(&mut self) { self.all.clear() }
}

/// Views of the decoder's textures. It goes round through a few, so each is made once.
#[derive(Default)]
pub struct Views { all: Vec<(usize, u32, View, View, u64)>, now: u64 }
impl Views {
    fn of(&mut self, device: &ID3D11Device, texture: &ID3D11Texture2D, slice: u32, formats: (DXGI_FORMAT, DXGI_FORMAT)) -> Result<(View, View)> {
        self.now += 1;
        let (now, key) = (self.now, texture.as_raw() as usize);
        if let Some(one) = self.all.iter_mut().find(|one| (one.0, one.1) == (key, slice)) { one.4 = now; return Ok((one.2.clone(), one.3.clone())) }
        // A view keeps its texture, and so nothing else can be at that address meanwhile. What the film doesn't use any more goes, or the memory of the one before would stay.
        self.all.retain(|one| now - one.4 < 64);
        let (light, tint) = (slice_of(device, texture, slice, formats.0)?, slice_of(device, texture, slice, formats.1)?);
        self.all.push((key, slice, light.clone(), tint.clone(), now));
        Ok((light, tint))
    }
    pub fn clear(&mut self) { self.all.clear() }
}

/// What a picture of no use to the painter is told with.
fn wrong(what: &str) -> Error { Error::new(E_INVALIDARG, what) }

pub struct Loader { pub uploads: Uploads, pub views: Views, pub paired: ID3D11PixelShader }
impl Loader {
    pub fn load(&mut self, graphics: &Graphics, context: &Context, ways: &Ways, pool: &mut Pool, frame: &Arc<Frame>) -> Result<Stage> {
        let device = graphics.device();
        match &frame.pixels {
            Pixels::Card(card) => {
                if card.graphics != graphics.number() { return Err(wrong("The picture is on another graphics card.")) }
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                // SAFETY: a question to a texture that the frame keeps.
                unsafe { card.texture.GetDesc(&mut desc) };
                let formats = match desc.Format {
                    DXGI_FORMAT_NV12 => (DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM),
                    DXGI_FORMAT_P010 | DXGI_FORMAT_P016 => (DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM),
                    _ => return Err(Error::new(E_NOTIMPL, "The decoder gave a picture in another way than in two planes.")),
                };
                let (light, tint) = self.views.of(device, &card.texture, card.slice, formats)?;
                Ok(stage(frame, card.layout, light, tint, (desc.Width, desc.Height), (desc.Width.div_ceil(2), desc.Height.div_ceil(2)), Vec::new(), Vec::new(), Some(frame.clone())))
            }
            Pixels::Memory(planes) => self.upload(device, context, ways, pool, frame, planes),
        }
    }

    fn upload(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, frame: &Arc<Frame>, planes: &Planes) -> Result<Stage> {
        let layout = planes.layout;
        let (one, two) = if layout.bits <= 8 { (DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM) } else { (DXGI_FORMAT_R16_UNORM, DXGI_FORMAT_R16G16_UNORM) };
        let size_of = if layout.bits <= 8 { 1 } else { 2 };
        let mut held = Vec::with_capacity(3);
        for (number, plane) in planes.planes.iter().enumerate().take(if layout.is_grey { 1 } else if layout.is_paired { 2 } else { 3 }) {
            if plane.width == 0 || plane.height == 0 || plane.bytes.is_null() || plane.width > 16384 || plane.height > 16384 { return Err(wrong("The picture has no dots.")) }
            let is_pair = number == 1 && layout.is_paired;
            let to = self.uploads.take(device, (plane.width, plane.height), if is_pair { two } else { one })?;
            let row = plane.width as usize * size_of * if is_pair { 2 } else { 1 };
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: the frame keeps the plane, which has as many rows as it says, each `stride` from the last and at least `row` long. The texture has the same size, and
            // what was in it before is given up.
            unsafe {
                context.Map(&to.texture, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
                let dots = mapped.pData as *mut u8;
                if plane.stride == mapped.RowPitch as isize && plane.stride as usize >= row {
                    std::ptr::copy_nonoverlapping(plane.bytes, dots, plane.stride as usize * (plane.height as usize - 1) + row)
                } else {
                    for line in 0..plane.height as usize { std::ptr::copy_nonoverlapping(plane.bytes.offset(plane.stride * line as isize), dots.add(mapped.RowPitch as usize * line), row) }
                }
                context.Unmap(&to.texture, 0);
            }
            held.push(to);
        }
        let first = held.first().ok_or_else(|| wrong("The picture has no light."))?;
        let (light, all) = (first.view.clone(), first.size);
        if layout.is_grey { return Ok(stage(frame, layout, light.clone(), light, all, (1, 1), Vec::new(), held, None)) }
        let tint = held.get(1).ok_or_else(|| wrong("The picture has no colour."))?;
        let size = tint.size;
        if layout.is_paired { return Ok(stage(frame, layout, light, tint.view.clone(), all, size, Vec::new(), held.clone(), None)) }
        let red = held.get(2).filter(|red| red.size == size).ok_or_else(|| wrong("The picture has half of its colour."))?;
        // Two planes in one: every pass after this reads only half as often.
        let both = pool.take(device, size, two, false)?;
        ways.draw(context, &self.paired, &both.target, [0, 0, size.0, size.1], &[], &[Some(tint.view.clone()), Some(red.view.clone())]);
        Ok(stage(frame, layout, light, both.view.clone(), all, size, vec![both], held, None))
    }
    pub fn clear(&mut self) { self.uploads.clear(); self.views.clear() }
}

#[allow(clippy::too_many_arguments)]
fn stage(frame: &Frame, layout: Layout, light: View, tint: View, light_all: (u32, u32), tint_all: (u32, u32), keeps: Vec<Arc<Image>>, planes: Vec<Arc<Loaded>>, own: Option<Arc<Frame>>) -> Stage {
    let is_rgb = frame.colour.matrix == pplay_reel::Matrix::Rgb;
    Stage { light, tint, keeps, planes, frame: own, from: frame.from, tint_from: if layout.is_grey { (0, 0) } else { (frame.from.0 >> layout.smaller.0, frame.from.1 >> layout.smaller.1) }, light_all, tint_all, led: None,
        code: codes(layout, &frame.colour, frame.dolby.is_some()), size: frame.size,
        tint_size: if layout.is_grey { (1, 1) } else { (frame.size.0.div_ceil(1 << layout.smaller.0), frame.size.1.div_ceil(1 << layout.smaller.1)) }, grid: [Grid::SAME; 2],
        tint_grid: if layout.is_grey { [Grid { scale: 0.0, shift: 0.0 }; 2] } else { Grid::of_colour(layout, frame.colour.place) }, is_rgb, mix: crate::light::unmixed(frame.colour.matrix, frame.colour.transfer == pplay_reel::Transfer::Hlg), is_dolby: frame.dolby.is_some(), is_bent: false, ten_bits: if layout.is_low { 65535.0 } else { 65535.0 / 64.0 }, way: sizing::Way::Lit }
}
