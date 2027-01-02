//! Gives colour the fine detail that only light still has, and holds back what compression left behind in light (`shaders/finer.hlsl`, from `PPFollower.mm` and `PPTruer.mm`).

use std::sync::Arc;

use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Result;

use crate::card::*;
use crate::drawn::groups;
use crate::film::Stage;
use crate::fine::{self, Soft, Waves};
use crate::painter::code;

pub struct Finer {
    blocks: [ID3D11ComputeShader; 2], together: [ID3D11ComputeShader; 2], followed: ID3D11ComputeShader, held: ID3D11ComputeShader,
    ms: [ID3D11ComputeShader; 5], soft: Given<Soft>, waves: Given<Waves>,
}
/// Which part of the film lies where on the screen: how many of its dots there are for one of the screen, and where the first of the screen lies.
#[derive(Clone, Copy)]
pub struct Lie { pub step: [f64; 2], pub begin: [f64; 2] }
impl Finer {
    pub fn new(device: &ID3D11Device) -> Result<Finer> {
        Ok(Finer {
            blocks: [worker(device, code!("blocks-large"))?, worker(device, code!("blocks-small"))?],
            together: [worker(device, code!("together-large"))?, worker(device, code!("together-small"))?],
            followed: worker(device, code!("followed"))?, held: worker(device, code!("held-back"))?,
            ms: [worker(device, code!("blocks-ms"))?, worker(device, code!("solve4"))?, worker(device, code!("blend2"))?, worker(device, code!("smooth2"))?, worker(device, code!("followed-ms"))?],
            soft: Given::new(device)?, waves: Given::new(device)?,
        })
    }
    fn about(stage: &Stage, soft: Soft) -> Soft {
        let pair = |v: (u32, u32)| [v.0 as i32, v.1 as i32];
        // Colour that lies on a dot of light was made from those on both sides as well, and colour between two of them from these.
        let share = |grid: crate::place::Grid| if -grid.shift > 0.1 { [0.0, 0.5, 0.5, 0.0] } else { [0.25, 0.5, 0.25, 0.0] };
        let light = stage.light_all;
        Soft { over: share(stage.tint_grid[0]), down: share(stage.tint_grid[1]), scale: [stage.code[0] * fine::LIGHT, stage.code[2] * fine::COLOUR],
            from: pair(stage.from), size: pair(stage.size), tint_from: pair(stage.tint_from), tint_size: pair(stage.tint_size),
            one_dot: [1.0 / light.0 as f32, 1.0 / light.1 as f32], one_tint: [1.0 / stage.tint_all.0 as f32, 1.0 / stage.tint_all.1 as f32],
            offset: [stage.code[1] * fine::LIGHT - 0.5 * fine::LIGHT, stage.code[3] * fine::COLOUR], ..soft }
    }
    /// How light and colour go together in every block of the film. `small`: an ordinary film's.
    #[allow(clippy::too_many_arguments)]
    fn blocks(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, stage: &Stage, small: bool) -> Result<(Arc<Image>, Arc<Image>)> {
        let side = if small { 2 } else { 4 };
        let size = (stage.tint_size.0.div_ceil(side), stage.tint_size.1.div_ceil(side));
        let mut four = || pool.take(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT, true);
        let (one, two, changes) = (four()?, four()?, four()?);
        let three = if small { None } else { Some(four()?) };
        let keeps = pool.take(device, size, DXGI_FORMAT_R16G16_FLOAT, true)?;
        let given = [None, self.soft.buffer()];
        let to = [one.access.clone(), two.access.clone(), three.as_ref().and_then(|three| three.access.clone())];
        let times = if small { 2 } else { 1 };
        ways.run(context, &self.blocks[usize::from(small)], &to[..if small { 2 } else { 3 }], groups((size.0.div_ceil(times), size.1.div_ceil(times))), &given, &[Some(stage.light.clone()), Some(stage.tint.clone())]);
        ways.run(context, &self.together[usize::from(small)], &[changes.access.clone(), keeps.access.clone()], groups(size), &given, &[Some(one.flat.clone()), Some(two.flat.clone()), three.as_ref().map(|three| three.flat.clone())]);
        Ok((changes, keeps))
    }
    /// For a drawn film whose lines are far crisper than it has them: how much blue and red change with light, for every two by two dots of colour.
    pub fn changes(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, film: &Stage) -> Result<Arc<Image>> {
        self.soft.set(context, &Finer::about(film, Soft::LED))?;
        Ok(self.blocks(device, context, ways, pool, film, true)?.0)
    }
    /// Light without what compression left behind.
    #[allow(clippy::too_many_arguments)]
    pub fn held_back(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, picture: &Arc<Image>, strength: f64, is_hdr: bool) -> Result<Arc<Image>> {
        self.waves.set(context, &Waves::new(strength, is_hdr))?;
        let to = pool.take(device, picture.size, picture.format, true)?;
        ways.run(context, &self.held, &[to.access.clone()], (picture.size.0.div_ceil(28), picture.size.1.div_ceil(28), 1), &[None, None, self.waves.buffer()], &[Some(picture.flat.clone())]);
        Ok(to)
    }
    /// Colour that follows light. `picture` has the size of the screen, and `film` is as it was stored.
    #[allow(clippy::too_many_arguments)]
    pub fn followed(&mut self, device: &ID3D11Device, context: &Context, ways: &Ways, pool: &mut Pool, picture: &Arc<Image>, film: &Stage, lie: Lie, sharper: f32, is_drawn: bool, is_hdr: bool) -> Result<Arc<Image>> {
        let grows = lie.step[0] < 1.0 || lie.step[1] < 1.0;
        let use_ms = is_hdr && !grows;
        let side = if use_ms || !is_hdr { 2.0 } else { 4.0 };
        let mut soft = Finer::about(film, if is_hdr { Soft::of_hdr(lie.step, grows, sharper, is_drawn) } else { Soft::of_ordinary(lie.step, grows, sharper, is_drawn) });
        for way in 0..2 {
            // A block's own middle is one and a half dots of colour after its first, or half a one, and is half of a block.
            let size = if way == 0 { film.tint_size.0 } else { film.tint_size.1 };
            let blocks = f64::from(size.div_ceil(side as u32));
            let tint = lie.begin[way] * film.tint_grid[way].scale + film.tint_grid[way].shift;
            (soft.start[way], soft.by[way]) = ((((tint - (side - 1.0) / 2.0) / side + 0.5) / blocks) as f32, (lie.step[way] * film.tint_grid[way].scale / side / blocks) as f32);
        }
        self.soft.set(context, &soft)?;
        let to = pool.take(device, picture.size, picture.format, true)?;
        let given = [None, self.soft.buffer()];
        if use_ms {
            let s2 = (film.tint_size.0.div_ceil(2), film.tint_size.1.div_ceil(2));
            let s4 = (s2.0.div_ceil(2), s2.1.div_ceil(2));
            let mut take = |s| pool.take(device, s, DXGI_FORMAT_R16G16B16A16_FLOAT, true);
            let (one2, two2, raw_b, raw_r) = (take(s2)?, take(s2)?, take(s2)?, take(s2)?);
            let (one4, two4, dn4, c0, c1, c2) = (take(s4)?, take(s4)?, take(s4)?, take(s4)?, take(s4)?, take(s4)?);
            // 1. Fused 2x2 + 4x4 moments
            ways.run(context, &self.ms[0], &[one2.access.clone(), two2.access.clone(), one4.access.clone(), two4.access.clone(), dn4.access.clone()], groups(s4), &given, &[Some(film.light.clone()), Some(film.tint.clone())]);
            // 2. Coarse 4x4 solve
            ways.run(context, &self.ms[1], &[c0.access.clone(), c1.access.clone(), c2.access.clone()], groups(s4), &given, &[Some(one4.flat.clone()), Some(two4.flat.clone()), Some(dn4.flat.clone())]);
            // 3. Fine 2x2 solve + confidence blend with 4x4
            ways.run(context, &self.ms[2], &[raw_b.access.clone(), raw_r.access.clone()], groups(s2), &given, &[Some(one2.flat.clone()), Some(two2.flat.clone()), Some(c0.flat.clone()), Some(c1.flat.clone()), Some(c2.flat.clone())]);
            // 4. 3x3 tent post-smooth (reuses one2/two2 as coeff_b/coeff_r)
            ways.run(context, &self.ms[3], &[one2.access.clone(), two2.access.clone()], groups(s2), &given, &[Some(raw_b.flat.clone()), Some(raw_r.flat.clone())]);
            // 5. Fast shared-memory single-filter application (16x16 threads = 32x32 output pixels)
            ways.run(context, &self.ms[4], &[to.access.clone()], (picture.size.0.div_ceil(32), picture.size.1.div_ceil(32), 1), &given, &[Some(picture.flat.clone()), Some(one2.flat.clone()), Some(two2.flat.clone())]);
            return Ok(to);
        }
        let (changes, keeps) = self.blocks(device, context, ways, pool, film, !is_hdr)?;
        ways.run(context, &self.followed, &[to.access.clone()], (picture.size.0.div_ceil(32), picture.size.1.div_ceil(32), 1), &given, &[Some(picture.flat.clone()), Some(changes.flat.clone()), Some(keeps.flat.clone())]);
        Ok(to)
    }
}
