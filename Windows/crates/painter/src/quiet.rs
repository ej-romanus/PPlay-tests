//! "Less noise": takes the noise off calm places of a film and leaves the rest (`shaders/quiet.hlsl`, from `PPQuiet.h` and `PPQuieter.mm`).

use std::sync::Arc;

use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use crate::card::*;
use crate::drawn::groups;
use crate::film::Stage;
use crate::painter::code;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Default)]
struct About { from: [i32; 2], size: [i32; 2], scale: f32, none: [f32; 3] }

/// What is done for light, and for colour.
struct Steps { across: ID3D11ComputeShader, cells: ID3D11ComputeShader, share: ID3D11ComputeShader, done: ID3D11ComputeShader }
pub struct Quiet { light: Steps, tint: Steps, noise: ID3D11ComputeShader, spread: ID3D11ComputeShader, down: ID3D11ComputeShader, about: Given<About> }
impl Quiet {
    pub fn new(device: &ID3D11Device) -> Result<Quiet> {
        Ok(Quiet {
            light: Steps { across: worker(device, code!("quiet-across"))?, cells: worker(device, code!("quiet-cells"))?, share: worker(device, code!("quiet-share"))?, done: worker(device, code!("quiet-done"))? },
            tint: Steps { across: worker(device, code!("quiet-across-tint"))?, cells: worker(device, code!("quiet-cells-tint"))?, share: worker(device, code!("quiet-share-tint"))?, done: worker(device, code!("quiet-done-tint"))? },
            noise: worker(device, code!("quiet-noise"))?, spread: worker(device, code!("quiet-spread"))?, down: worker(device, code!("quiet-spread-down"))?, about: Given::new(device)?,
        })
    }
    pub fn run(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage) -> Result<Stage> {
        // What makes parts of all there is from the film's numbers, which don't use all of it.
        let is_whole = stage.is_dolby || stage.code[1] == 0.0;
        let scales = [stage.code[0] * if is_whole { 1.0 } else { 219.0 / 255.0 }, stage.code[2] * if is_whole { 1.0 } else { 224.0 / 255.0 }];
        let pair = |v: (u32, u32)| [v.0 as i32, v.1 as i32];
        let light = self.part(device, context, ways, pool, (&stage.light, pair(stage.from), stage.size), scales[0], false)?;
        // The one dot that a film without colour has needs nothing, and is left.
        if stage.tint_size.0 < 2 || stage.tint_size.1 < 2 { return Ok(Stage { code: [stage.code[0] / scales[0], stage.code[1], 0.0, 0.0], ten_bits: 1023.0, ..stage.after(light.clone(), light) }) }
        let tint = self.part(device, context, ways, pool, (&stage.tint, pair(stage.tint_from), stage.tint_size), scales[1], true)?;
        Ok(Stage { code: [stage.code[0] / scales[0], stage.code[1], stage.code[2] / scales[1], stage.code[3]], ten_bits: 1023.0, ..stage.after(light, tint) })
    }
    /// Seven steps. All but the last are half as wide and high as the film.
    fn part(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, (film, from, size): (&View, [i32; 2], (u32, u32)), scale: f32, is_tint: bool) -> Result<Arc<Image>> {
        self.about.set(context, &About { from, size: [size.0 as i32, size.1 as i32], scale, none: [0.0; 3] })?;
        let steps = if is_tint { &self.tint } else { &self.light };
        let half = (size.0.div_ceil(2), size.1.div_ceil(2));
        let between = if is_tint { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_R16G16_FLOAT };
        let (rows, shares) = (pool.take(device, half, between, true)?, pool.take(device, half, between, true)?);
        let (parts, bands) = (pool.take(device, (64, 36), DXGI_FORMAT_R16G16_FLOAT, true)?, pool.take(device, (8, 1), DXGI_FORMAT_R16_FLOAT, true)?);
        let out = pool.take(device, size, if is_tint { DXGI_FORMAT_R16G16_UNORM } else { DXGI_FORMAT_R16_UNORM }, true)?;
        let given = [None, self.about.buffer()];
        let (wide, high) = ((half.0.div_ceil(32), half.1.div_ceil(8), 1), (half.0.div_ceil(8), half.1.div_ceil(32), 1));
        let film = Some(film.clone());
        for (shader, to, groups, views) in [
            (&steps.across, &rows, wide, [film.clone(), None, None]),
            (&steps.cells, &parts, (8, 5, 1), [None, Some(rows.flat.clone()), None]),
            (&self.noise, &bands, (1, 1, 1), [None, Some(parts.flat.clone()), None]),
            (&steps.share, &shares, high, [None, Some(rows.flat.clone()), Some(bands.flat.clone())]),
            (&self.spread, &rows, wide, [None, Some(shares.flat.clone()), None]),
            (&self.down, &shares, high, [None, Some(rows.flat.clone()), None]),
            (&steps.done, &out, groups(size), [film, Some(shares.flat.clone()), None]),
        ] { ways.run(context, shader, &[to.access.clone()], groups, &given, &views) }
        Ok(out)
    }
}
