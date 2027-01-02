//! Makes one picture of two: of the two layers of Dolby Vision's profile 7, and of the two halves of a combed one.

use std::sync::Arc;

use pplay_reel::dolby::layers::Tables;
use pplay_reel::dolby::{Dolby, Mapping};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use crate::card::*;
use crate::curves;
use crate::film::Stage;
use crate::painter::code;

/// As planes.hlsl and layer.hlsl take it.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Planes { pub from: [i32; 2], pub size: [i32; 2], pub tint_from: [i32; 2], pub tint_size: [i32; 2], pub smooth: [f32; 4], pub by: [f32; 4], pub second_from: [i32; 2], pub second_tint_from: [i32; 2] }
impl Planes {
    pub fn of(stage: &Stage) -> Planes {
        let pair = |v: (u32, u32)| [v.0 as i32, v.1 as i32];
        Planes { from: pair(stage.from), size: pair(stage.size), tint_from: pair(stage.tint_from), tint_size: pair(stage.tint_size), ..Planes::default() }
    }
}

/// Combed pictures.
pub struct Wholes { pub planes: Given<Planes>, look: ID3D11ComputeShader, judge: ID3D11ComputeShader, light: ID3D11PixelShader, tint: ID3D11PixelShader, found: Found, is_new: bool }
impl Wholes {
    pub fn new(device: &ID3D11Device) -> Result<Wholes> {
        Ok(Wholes { planes: Given::new(device)?, look: worker(device, code!("combs-look"))?, judge: worker(device, code!("combs-judge"))?, light: pixel(device, code!("whole-light"))?, tint: pixel(device, code!("whole-tint"))?,
            found: Found::new(device, 4, true)?, is_new: false })
    }
    /// The next film hasn't had any combs yet. Its first picture sees to that: nothing may be given to the card here.
    pub fn forget(&mut self) { self.is_new = true }
    /// Nothing comes back to the processor: the card decides for itself whether the picture is combed, and if it isn't, it is only copied.
    pub fn make(&mut self, context: &Context, device: &ID3D11Device, ways: &Ways, pool: &mut Pool, stage: &Stage, is_top_first: bool) -> Result<Stage> {
        if std::mem::take(&mut self.is_new) {
            // SAFETY: a buffer of ours.
            unsafe { context.ClearUnorderedAccessViewUint(&self.found.access, &[0; 4]) }
        }
        // To steps of eight bits.
        let by = stage.code[0] * if stage.code[1] == 0.0 { 255.0 } else { 219.0 };
        self.planes.set(context, &Planes { by: [0.0, 0.0, by, if is_top_first { 0.0 } else { 1.0 }], ..Planes::of(stage) })?;
        let given = [None, self.planes.buffer()];
        let views = [Some(stage.light.clone()), Some(stage.tint.clone()), Some(self.found.view.clone())];
        ways.run(context, &self.look, &[Some(self.found.access.clone())], ((stage.size.0 / 8).div_ceil(8), ((stage.size.1 - 2) / 8).div_ceil(8), 1), &given, &views[..1]);
        ways.run(context, &self.judge, &[Some(self.found.access.clone())], (1, 1, 1), &given, &[]);
        let light = pool.take(device, stage.size, DXGI_FORMAT_R16_UNORM, false)?;
        ways.draw(context, &self.light, &light.target, [0, 0, stage.size.0, stage.size.1], &given, &views);
        let tint = pool.take(device, stage.tint_size, DXGI_FORMAT_R16G16_UNORM, false)?;
        ways.draw(context, &self.tint, &tint.target, [0, 0, stage.tint_size.0, stage.tint_size.1], &given, &views);
        Ok(stage.after(light, tint))
    }
}
impl Stage {
    /// The same picture in two textures of ours, with the same numbers.
    pub fn after(&self, light: Arc<Image>, tint: Arc<Image>) -> Stage {
        Stage { light: light.view.clone(), tint: tint.view.clone(), from: (0, 0), tint_from: (0, 0), light_all: light.size, tint_all: tint.size, led: None, keeps: vec![light, tint], planes: Vec::new(), frame: None, ..self.clone() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct Bend { low: [f32; 4], high: [f32; 4], count: [u32; 4] }

/// Dolby Vision's curves, and its second layer.
pub struct Layers { planes: Given<Planes>, bend: Given<Bend>, pieces: List, sums: List, table: Option<View>, bent: Option<Arc<Mapping>>, summed: Option<Arc<Mapping>>, light: ID3D11PixelShader, tint: ID3D11PixelShader }
impl Layers {
    pub fn new(device: &ID3D11Device) -> Result<Layers> {
        Ok(Layers { planes: Given::new(device)?, bend: Given::new(device)?, pieces: List::new(DXGI_FORMAT_R32G32B32A32_FLOAT), sums: List::new(DXGI_FORMAT_R32_SINT), table: None, bent: None, summed: None,
            light: pixel(device, code!("add-light"))?, tint: pixel(device, code!("add-tint"))? })
    }
    /// What the shaders need for these curves. They hardly ever change, so it is there already.
    pub fn curves(&mut self, device: &ID3D11Device, context: &Context, mapping: &Arc<Mapping>) -> Result<(ID3D11Buffer, View, View)> {
        if !self.bent.as_ref().is_some_and(|known| Arc::ptr_eq(known, mapping) || known == mapping) {
            self.bent = None;
            let (rows, count) = curves::pieces(mapping);
            let [low, high] = curves::ends(mapping);
            self.bend.set(context, &Bend { low, high, count })?;
            self.pieces.set(device, context, &rows)?;
            let all = curves::table(mapping);
            let desc = D3D11_TEXTURE2D_DESC { Width: curves::STEPS as u32, Height: 3, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_R32_FLOAT, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0 };
            let data = D3D11_SUBRESOURCE_DATA { pSysMem: all.as_ptr() as *const _, SysMemPitch: curves::STEPS as u32 * 4, SysMemSlicePitch: 0 };
            let (mut texture, mut view) = (None, None);
            // SAFETY: three rows of so many numbers, which are copied.
            unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture))?; device.CreateShaderResourceView(&made(texture)?, None, Some(&mut view))? };
            self.table = view;
            self.bent = Some(mapping.clone());
        }
        Ok((made(self.bend.buffer())?, made(self.table.clone())?, made(self.pieces.view())?))
    }
    /// Both layers in one. `None` where the second isn't as it has to be, and then the first is used by itself.
    #[allow(clippy::too_many_arguments)]
    pub fn add(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, dolby: &Dolby, first: &Stage, second: &Stage) -> Result<Option<Stage>> {
        let mapping = &dolby.mapping;
        if mapping.layer.is_none() || (second.size.0 * 2, second.size.1 * 2) != first.size || !first.size.0.is_multiple_of(4) || !first.size.1.is_multiple_of(4) || first.size.0 < 16
            || (first.tint_size.0 * 2, first.tint_size.1 * 2) != first.size || (second.tint_size.0 * 2, second.tint_size.1 * 2) != second.size { return Ok(None) }
        if !self.summed.as_ref().is_some_and(|known| Arc::ptr_eq(known, mapping) || known == mapping) {
            self.summed = None;
            let Some(tables) = Tables::new(mapping, false) else { return Ok(None) };
            self.sums.set(device, context, &curves::sums(&tables))?;
            self.summed = Some(mapping.clone());
        }
        self.curves(device, context, mapping)?;
        let pair = |v: (u32, u32)| [v.0 as i32, v.1 as i32];
        // Both have ten bits. Of the second nothing but its numbers counts, whatever it says about its colours.
        self.planes.set(context, &Planes { by: [first.code[0] * 1024.0, second.ten_bits, 0.0, 0.0], second_from: pair(second.from), second_tint_from: pair(second.tint_from), ..Planes::of(first) })?;
        let given = [None, self.planes.buffer(), self.bend.buffer()];
        let mut views = [const { None }; 10];
        (views[0], views[1], views[2], views[3], views[4], views[9]) = (Some(first.light.clone()), Some(first.tint.clone()), Some(second.light.clone()), Some(second.tint.clone()), self.sums.view(), self.pieces.view());
        let light = pool.take(device, first.size, DXGI_FORMAT_R16_UNORM, false)?;
        ways.draw(context, &self.light, &light.target, [0, 0, first.size.0, first.size.1], &given, &views);
        let tint = pool.take(device, first.tint_size, DXGI_FORMAT_R16G16_UNORM, false)?;
        ways.draw(context, &self.tint, &tint.target, [0, 0, first.tint_size.0, first.tint_size.1], &given, &views);
        // Twelve bits at the top of sixteen.
        let by = 65535.0 / 65536.0;
        Ok(Some(Stage { code: [by, 0.0, by, 0.0], is_bent: true, ..first.after(light, tint) }))
    }
}
