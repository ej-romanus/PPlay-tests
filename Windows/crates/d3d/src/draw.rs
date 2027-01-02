//! Draws a plan with the graphics card.

use std::mem::size_of;

use pplay_draw::{Picture, Scene};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, D3D_SRV_DIMENSION_TEXTURE2DARRAY};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{Result, s};

use crate::atlas::Atlas;
use crate::bend;
use crate::graphics::{Graphics, made, name};
use crate::plan::{Blur, Cut, Draw, FilmIs, GpuClip, GpuStop, Pass, Plan, Planner, Snap, TEXTURES, Texture, Thing};
use crate::textures::{Kept, Textures};

static SCENE_CORNER: &[u8] = include_bytes!("../shaders/scene-corner.cso");
static SCENE_PIXEL: &[u8] = include_bytes!("../shaders/scene-pixel.cso");
static BLUR_CORNER: &[u8] = include_bytes!("../shaders/blur-corner.cso");
static BLUR_SHRINK: &[u8] = include_bytes!("../shaders/blur-shrink.cso");
static BLUR_SOFTEN: &[u8] = include_bytes!("../shaders/blur-soften.cso");

/// What is seen where the film is.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Film {
    /// It has a plane of its own behind the window's, and is seen through a hole.
    #[default] Behind,
    /// There is none: black.
    Missing,
    /// A view of a texture, and its size in pixels. It is stretched over the film's area.
    Texture(ID3D11ShaderResourceView, u32, u32),
}

/// What drawing came to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drawn {
    /// The part of the target that is different now, as left, top, right and bottom. `None` when nothing is.
    pub changed: Option<[i32; 4]>,
    /// Something is still growing or shrinking, as far as anybody can tell from here. If nothing moves any more, drawing the same once more
    /// makes its letters as sharp as they can be.
    pub wants_again: bool,
    /// Something of the window's own is seen, and not only a hole for the film.
    pub shows: bool,
}

struct Buffer { buffer: ID3D11Buffer, view: Option<ID3D11ShaderResourceView>, room: usize }

/// A texture that can be drawn to and then looked at.
struct Canvas { target: ID3D11RenderTargetView, view: ID3D11ShaderResourceView, size: (u32, u32) }

struct Sheet { texture: ID3D11Texture2D, view: ID3D11ShaderResourceView, side: u32, pages: u32 }

/// Same as `Target` in `scene.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Constants { target_step: [f32; 2], mask_step: [f32; 2], small_step: [f32; 2], room: [f32; 2] }

/// Same as `Blur` in `blur.hlsl`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct BlurConstants {
    from: [i32; 2], mask_from: [i32; 2], inside: [i32; 4],
    smaller: i32, count: i32, is_masked: i32, room: i32,
    direction: [f32; 2], each: [f32; 2],
    places: [[f32; 4]; 12],
}

struct Tools {
    corner: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    blur_corner: ID3D11VertexShader,
    shrink: ID3D11PixelShader,
    soften: ID3D11PixelShader,
    over: ID3D11BlendState,
    hole: ID3D11BlendState,
    all: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    depth: ID3D11DepthStencilState,
    bilinear: ID3D11SamplerState,
    bends: ID3D11ShaderResourceView,
    constants: ID3D11Buffer,
    blur_constants: ID3D11Buffer,
    things: Option<Buffer>, clips: Option<Buffer>, stops: Option<Buffer>, numbers: Option<Buffer>,
    masks: Option<Sheet>, colors: Option<Sheet>,
    /// By depth, less one, and number.
    groups: Vec<Vec<Option<Canvas>>>,
    blurred: Vec<Canvas>,
    scratch: Option<Canvas>,
}

/// Draws scenes with Direct3D 11.
pub struct D3d {
    graphics: Graphics,
    planner: Planner,
    plan: Plan,
    before: Plan,
    kept: Kept,
    tools: Tools,
    film: Film,
    film_changed: bool,
    /// The parts that changed with the last few pictures, the newest first. `None` for all of it.
    changes: [Option<Cut>; 4],
    has_before: bool,
    numbers: Vec<Number>,
    /// How many pictures ago groups were needed.
    without_groups: u32,
}

/// For each thing: its number, and how far the pixels of its texture are from the screen's.
#[repr(C)]
#[derive(Clone, Copy)]
struct Number { number: u32, origin: [i16; 2] }

impl D3d {
    pub fn new(graphics: &Graphics, textures: &Textures) -> Result<D3d> {
        let mut kept = Kept::new(textures.clone());
        kept.renew(graphics);
        Ok(D3d {
            graphics: graphics.clone(),
            planner: Planner::new(),
            plan: Plan::default(),
            before: Plan::default(),
            kept,
            tools: Tools::new(graphics)?,
            film: Film::Behind,
            film_changed: false,
            changes: [None; 4], has_before: false, numbers: Vec::new(), without_groups: 0,
        })
    }

    pub fn graphics(&self) -> &Graphics { &self.graphics }
    pub fn textures(&self) -> &Textures { &self.kept.textures }
    /// Of the film's texture, when it comes as one. Call it with every new picture of the film.
    pub fn set_film(&mut self, film: Film) { self.film_changed |= film != Film::Behind || self.film != film; self.film = film }
    pub fn film(&self) -> &Film { &self.film }
    /// What was drawn last didn't reach the screen. Everything is drawn with the next picture.
    pub(crate) fn forget(&mut self) { self.has_before = false }
    /// Makes everything again on another device.
    pub(crate) fn renew(&mut self, graphics: &Graphics) -> Result<()> {
        self.tools = Tools::new(graphics)?;
        self.kept.renew(graphics);
        self.planner.renew();
        self.graphics = graphics.clone();
        // A texture of the old device can't be looked at any more.
        if matches!(self.film, Film::Texture(..)) { self.film = Film::Missing }
        self.has_before = false;
        Ok(())
    }
    pub fn set_snap(&mut self, snap: Snap) { self.planner.snap = snap; self.has_before = false }
    /// Pictures are kept on the graphics card up to so many bytes, besides what is seen at the moment. Usually 256 MB.
    pub fn set_memory(&mut self, most: usize) { self.kept.most = most }
    /// What its pictures take on the graphics card at the moment, in bytes.
    pub fn memory(&self) -> usize { self.kept.bytes() }
    /// For tests: pictures that weren't prepared are taken over while the window waits.
    pub fn waits_for_pictures(&mut self, waits: bool) { self.kept.waits = waits }
    /// Lets go of everything that isn't seen at the moment: when the window is hidden, or a film fills it.
    pub fn trim(&mut self) {
        self.kept.trim();
        self.tools.scratch = None;
        if self.plan.depths.iter().skip(1).flatten().all(|pass| pass.things.is_empty()) { self.tools.groups.clear(); self.tools.blurred.clear() }
    }
    /// How many things and how many draws the last picture was made of.
    pub fn counts(&self) -> (usize, usize) { (self.plan.thing_count(), self.plan.draw_count()) }

    /// Works out what has to be drawn. Takes the processor a while, but not the graphics card.
    pub fn plan(&mut self, scene: &Scene, size: (u32, u32)) {
        std::mem::swap(&mut self.plan, &mut self.before);
        self.kept.begin();
        let film = match &self.film {
            Film::Behind => FilmIs::Behind,
            Film::Missing => FilmIs::Missing,
            Film::Texture(_, width, height) => FilmIs::Texture(*width, *height),
        };
        self.planner.make(scene, size, film, &mut self.kept, &mut self.plan);
    }

    /// Draws a scene.
    /// - `target`: asked for only when something has to be drawn: what to draw to, and how many pictures ago it was drawn to last. 0 when nobody
    ///   knows what is in it.
    ///
    /// What is the same as in the picture before isn't drawn again, and if all of it is, the target stays untouched.
    pub fn draw(&mut self, scene: &Scene, target: impl FnOnce() -> Result<(ID3D11RenderTargetView, usize)>, size: (u32, u32)) -> Result<Drawn> {
        self.plan(scene, size);
        let mut change = self.plan.change(&self.before);
        if !self.has_before { (change.part, change.groups) = (None, true) }
        if std::mem::take(&mut self.film_changed) {
            change.part = None;
            change.groups |= self.plan.depths.iter().skip(1).flatten().any(|pass| pass.textures.contains(&Texture::Film))
        }
        let drawn = Drawn { changed: None, wants_again: self.planner.is_unfinished, shows: self.plan.shows };
        if change.part.is_some_and(Cut::is_empty) && !change.groups {
            self.load()?;
            self.kept.end();
            return Ok(drawn);
        }
        if change.part.is_some_and(Cut::is_empty) { self.has_before = false; return Ok(drawn) }
        // Until everything went well nobody knows what the target shows.
        self.has_before = false;
        let (view, age) = target()?;
        let whole = Cut::new(0, 0, size.0 as i32, size.1 as i32);
        let part = match change.part {
            Some(part) if age > 0 && age <= self.changes.len() => {
                self.changes[..age - 1].iter().try_fold(part, |all, old| old.map(|old| all.or(old))).unwrap_or(whole)
            }
            _ => whole,
        };
        self.changes.rotate_right(1);
        self.changes[0] = change.part;
        self.load()?;
        let graphics = self.graphics.clone();
        let lock = graphics.lock();
        let result = self.submit(&view, size, part, change.groups);
        drop(lock);
        result?;
        self.has_before = true;
        self.kept.end();
        let changed = change.part.unwrap_or(whole);
        Ok(Drawn { changed: Some([changed.left, changed.top, changed.right, changed.bottom]), ..drawn })
    }

    /// New letters, outlines and small pictures go into their textures.
    fn load(&mut self) -> Result<()> {
        let atlases = &mut self.planner.atlases;
        if atlases.masks.loads.is_empty() && atlases.colors.loads.is_empty() { return Ok(()) }
        let _lock = self.graphics.lock();
        load(&self.graphics, &mut self.tools.masks, &mut atlases.masks, DXGI_FORMAT_R8_UNORM, "PPlay letters")?;
        load(&self.graphics, &mut self.tools.colors, &mut atlases.colors, DXGI_FORMAT_R8G8B8A8_UNORM, "PPlay small pictures")
    }

    fn submit(&mut self, target: &ID3D11RenderTargetView, size: (u32, u32), part: Cut, groups: bool) -> Result<()> {
        let D3d { graphics, plan, tools, kept, film, numbers, .. } = self;
        let context = graphics.context();
        // All things of all textures in one buffer, and for each its number.
        numbers.clear();
        // The last one is the ground of the window.
        let ground = plan.thing_count();
        for pass in plan.depths.iter().flatten() { for origin in &pass.origins { numbers.push(Number { number: numbers.len() as u32, origin: *origin }) } }
        numbers.push(Number { number: ground as u32, origin: [0, 0] });
        fill_buffer(graphics, &mut tools.things, ground + 1, "PPlay things", |to: &mut [Thing]| {
            let mut first = 0;
            for pass in plan.depths.iter().flatten() { to[first..first + pass.things.len()].copy_from_slice(&pass.things); first += pass.things.len() }
            to[ground] = Thing::ground(size, plan.background);
        })?;
        fill_buffer(graphics, &mut tools.clips, plan.clips.len().max(1), "PPlay clips", |to: &mut [GpuClip]| {
            to[..plan.clips.len()].copy_from_slice(&plan.clips)
        })?;
        fill_buffer(graphics, &mut tools.stops, plan.stops.len().max(1), "PPlay gradients", |to: &mut [GpuStop]| {
            to[..plan.stops.len()].copy_from_slice(&plan.stops)
        })?;
        fill_buffer(graphics, &mut tools.numbers, ground + 1, "PPlay numbers", |to: &mut [Number]| to.copy_from_slice(numbers))?;

        tools.set(context);
        let mut firsts: Vec<Vec<u32>> = Vec::with_capacity(plan.depths.len());
        let mut first = 0;
        for depth in &plan.depths { firsts.push(depth.iter().map(|pass| { let at = first; first += pass.things.len() as u32; at }).collect()) }
        let has_groups = plan.depths.iter().skip(1).flatten().any(|pass| pass.size != (0, 0));
        if groups && has_groups { tools.make_room(graphics, plan)? }
        if groups {
            for depth in (1..plan.depths.len()).rev() {
                for (number, pass) in plan.depths[depth].iter().enumerate().filter(|(_, pass)| pass.size != (0, 0)) {
                    let Some(canvas) = &tools.groups[depth - 1][number] else { continue };
                    // SAFETY: the view lives, and nothing looks at its texture at the moment.
                    unsafe {
                        context.PSSetShaderResources(0, Some(&[const { None }; 6 + TEXTURES]));
                        context.ClearRenderTargetView(&canvas.target, &[0.0; 4]);
                    }
                    tools.pass(
                        context,
                        plan,
                        pass,
                        firsts[depth][number],
                        &canvas.target,
                        canvas.size,
                        Cut::new(0, 0, pass.size.0 as i32, pass.size.1 as i32),
                        None,
                        kept,
                        film,
                    )?;
                }
                let mut has_blurred = false;
                for (number, blur) in plan.blurs.iter().enumerate().filter(|(_, blur)| blur.depth as usize == depth) {
                    tools.blur(graphics, number, blur)?;
                    has_blurred = true
                }
                if has_blurred { tools.set(context) }
            }
        }
        self.without_groups = if has_groups { 0 } else { self.without_groups + 1 };
        // A page without groups may be followed by one with some at once, but not by many.
        if self.without_groups == 600 { tools.groups.clear(); tools.blurred.clear(); tools.scratch = None }

        let (Some(pass), true) = (plan.depths.first().and_then(|depth| depth.first()), !part.is_empty()) else { return Ok(()) };
        let is_whole = part == Cut::new(0, 0, size.0 as i32, size.1 as i32);
        // SAFETY: as above.
        unsafe {
            context.PSSetShaderResources(0, Some(&[const { None }; 6 + TEXTURES]));
            if is_whole { context.ClearRenderTargetView(target, &plan.background) }
        }
        tools.pass(context, plan, pass, firsts[0][0], target, size, part, (!is_whole).then_some(ground as u32), kept, film)?;
        // Nothing holds on to the window's picture or to the film's.
        // SAFETY: taking things away needs nothing.
        unsafe {
            context.OMSetRenderTargets(None, None);
            context.PSSetShaderResources(0, Some(&[const { None }; 6 + TEXTURES]));
        }
        Ok(())
    }
}

fn rect(of: Cut) -> RECT { RECT { left: of.left, top: of.top, right: of.right, bottom: of.bottom } }

impl Tools {
    fn new(graphics: &Graphics) -> Result<Tools> {
        let device = graphics.device();
        let (mut corner, mut pixel, mut layout, mut blur_corner, mut shrink, mut soften) = (None, None, None, None, None, None);
        let input = |name, format, offset| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            SemanticIndex: 0,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset,
            InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
            InstanceDataStepRate: 1,
        };
        let blend = |source, rest, is_on: bool| -> Result<ID3D11BlendState> {
            let mut desc = D3D11_BLEND_DESC::default();
            desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: is_on.into(),
                SrcBlend: source,
                DestBlend: rest,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: source,
                DestBlendAlpha: rest,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut state = None;
            // SAFETY: the description lives for the call.
            unsafe { device.CreateBlendState(&desc, Some(&mut state))? };
            made(state)
        };
        let (mut raster, mut depth, mut bilinear, mut bends, mut constants, mut blur_constants) = (None, None, None, None, None, None);
        let table = bend::table();
        // SAFETY: all descriptions and data live for the calls that read them, and have the sizes they say. The code of the shaders is what
        // Microsoft's compiler made.
        unsafe {
            device.CreateVertexShader(SCENE_CORNER, None, Some(&mut corner))?;
            device.CreatePixelShader(SCENE_PIXEL, None, Some(&mut pixel))?;
            device.CreateInputLayout(
                &[input(s!("NUMBER"), DXGI_FORMAT_R32_UINT, 0), input(s!("ORIGIN"), DXGI_FORMAT_R16G16_SINT, 4)],
                SCENE_CORNER,
                Some(&mut layout),
            )?;
            device.CreateVertexShader(BLUR_CORNER, None, Some(&mut blur_corner))?;
            device.CreatePixelShader(BLUR_SHRINK, None, Some(&mut shrink))?;
            device.CreatePixelShader(BLUR_SOFTEN, None, Some(&mut soften))?;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    ScissorEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut raster),
            )?;
            device.CreateDepthStencilState(&D3D11_DEPTH_STENCIL_DESC { DepthEnable: false.into(), ..Default::default() }, Some(&mut depth))?;
            device.CreateSamplerState(&D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER, MaxAnisotropy: 1, MaxLOD: D3D11_FLOAT32_MAX, ..Default::default()
            }, Some(&mut bilinear))?;
            let side = bend::SIDE as u32;
            let desc = D3D11_TEXTURE3D_DESC {
                Width: side, Height: side, Depth: bend::DEPTH as u32, MipLevels: 1, Format: DXGI_FORMAT_R16_FLOAT, Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0,
            };
            let mut texture = None;
            device.CreateTexture3D(
                &desc,
                Some(&D3D11_SUBRESOURCE_DATA { pSysMem: table.as_ptr() as *const _, SysMemPitch: side * 2, SysMemSlicePitch: side * side * 2 }),
                Some(&mut texture),
            )?;
            let texture = made(texture)?;
            name(&texture, "PPlay corners");
            device.CreateShaderResourceView(&texture, None, Some(&mut bends))?;
            let constant = |size| D3D11_BUFFER_DESC {
                ByteWidth: size,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            device.CreateBuffer(&constant(size_of::<Constants>() as u32), None, Some(&mut constants))?;
            device.CreateBuffer(&constant(size_of::<BlurConstants>() as u32), None, Some(&mut blur_constants))?;
        }
        let tools = Tools {
            corner: made(corner)?, pixel: made(pixel)?, layout: made(layout)?, blur_corner: made(blur_corner)?, shrink: made(shrink)?, soften: made(soften)?,
            over: blend(D3D11_BLEND_ONE, D3D11_BLEND_INV_SRC_ALPHA, true)?,
            hole: blend(D3D11_BLEND_ZERO, D3D11_BLEND_INV_SRC_ALPHA, true)?,
            all: blend(D3D11_BLEND_ONE, D3D11_BLEND_ZERO, false)?,
            raster: made(raster)?,
            depth: made(depth)?,
            bilinear: made(bilinear)?,
            bends: made(bends)?,
            constants: made(constants)?,
            blur_constants: made(blur_constants)?,
            things: None, clips: None, stops: None, numbers: None, masks: None, colors: None, groups: Vec::new(), blurred: Vec::new(), scratch: None,
        };
        name(&tools.corner, "PPlay scene corner");
        name(&tools.pixel, "PPlay scene pixel");
        name(&tools.constants, "PPlay target");
        name(&tools.blur_constants, "PPlay blur");
        Ok(tools)
    }

    /// Everything that is the same for all passes. Somebody else may have changed any of it since the last picture.
    fn set(&self, context: &ID3D11DeviceContext) {
        let numbers = self.numbers.as_ref().map(|numbers| numbers.buffer.clone());
        // SAFETY: everything lives on in `self`, and the context is held by the caller.
        unsafe {
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.IASetInputLayout(&self.layout);
            context.IASetVertexBuffers(0, 1, Some(&numbers), Some(&(size_of::<Number>() as u32)), Some(&0));
            context.VSSetShader(&self.corner, None);
            context.HSSetShader(None, None);
            context.DSSetShader(None, None);
            context.GSSetShader(None, None);
            context.PSSetShader(&self.pixel, None);
            context.VSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.bilinear.clone())]));
            context.VSSetShaderResources(0, Some(&[self.things.as_ref().and_then(|buffer| buffer.view.clone())]));
            context.RSSetState(&self.raster);
            context.OMSetDepthStencilState(&self.depth, 0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pass(
        &self,
        context: &ID3D11DeviceContext,
        plan: &Plan,
        pass: &Pass,
        first: u32,
        target: &ID3D11RenderTargetView,
        size: (u32, u32),
        part: Cut,
        ground: Option<u32>,
        kept: &Kept,
        film: &Film,
    ) -> Result<()> {
        let each = |sheet: &Option<Sheet>| { let side = 1.0 / sheet.as_ref().map_or(1, |sheet| sheet.side) as f32; [side, side] };
        write(
            context,
            &self.constants,
            &Constants {
                target_step: [2.0 / size.0 as f32, 2.0 / size.1 as f32],
                mask_step: each(&self.masks),
                small_step: each(&self.colors),
                room: [0.0; 2],
            },
        )?;
        let view = |buffer: &Option<Buffer>| buffer.as_ref().and_then(|buffer| buffer.view.clone());
        let sheet = |sheet: &Option<Sheet>| sheet.as_ref().map(|sheet| sheet.view.clone());
        // SAFETY: everything lives on in `self`, in the plan or with the caller, who holds the context.
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: size.0 as f32,
                Height: size.1 as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            context.RSSetScissorRects(Some(&[rect(part)]));
            context.PSSetShaderResources(
                0,
                Some(&[view(&self.things), view(&self.clips), view(&self.stops), sheet(&self.masks), sheet(&self.colors), Some(self.bends.clone())]),
            );
            // `ClearRenderTargetView` knows no parts, and not every system can do it otherwise.
            if let Some(ground) = ground { context.OMSetBlendState(&self.all, None, u32::MAX); context.DrawInstanced(4, 1, 0, ground) }
            let mut is_hole = None;
            for draw in pass.draws.iter().filter(|draw| draw.count > 0) {
                if is_hole != Some(draw.is_hole) {
                    context.OMSetBlendState(if draw.is_hole { &self.hole } else { &self.over }, None, u32::MAX);
                    is_hole = Some(draw.is_hole)
                }
                self.look_at(context, plan, pass, draw, kept, film);
                context.DrawInstanced(4, draw.count, 0, first + draw.first);
            }
        }
        Ok(())
    }

    /// - Safety: the caller holds the context.
    unsafe fn look_at(&self, context: &ID3D11DeviceContext, plan: &Plan, pass: &Pass, draw: &Draw, kept: &Kept, film: &Film) {
        let textures = &pass.textures[draw.textures.0 as usize..draw.textures.1 as usize];
        if textures.is_empty() { return }
        let mut views: [Option<ID3D11ShaderResourceView>; TEXTURES] = [const { None }; TEXTURES];
        for (view, texture) in views.iter_mut().zip(textures) {
            *view = match *texture {
                Texture::Picture(id) => kept.view(id).cloned(),
                Texture::Groups(depth, page) => {
                    self.groups.get(depth as usize - 1).and_then(|pages| pages.get(page as usize)?.as_ref()).map(|canvas| canvas.view.clone())
                }
                Texture::Blurred(number) => plan.blurs.get(number as usize).and_then(|_| self.blurred.get(number as usize)).map(|canvas| canvas.view.clone()),
                Texture::Film => if let Film::Texture(view, ..) = film { Some(view.clone()) } else { None },
            }
        }
        // SAFETY: the caller's.
        unsafe { context.PSSetShaderResources(6, Some(&views[..textures.len()])) }
    }

    /// Textures for all groups, as large as they have to be.
    fn make_room(&mut self, graphics: &Graphics, plan: &Plan) -> Result<()> {
        self.groups.resize_with(self.groups.len().max(plan.depths.len() - 1), Vec::new);
        for (pages, passes) in self.groups.iter_mut().zip(&plan.depths[1..]) {
            pages.resize_with(pages.len().max(passes.len()), || None);
            for (canvas, pass) in pages.iter_mut().zip(passes) {
                if pass.size != (0, 0) && canvas.as_ref().is_none_or(|canvas| canvas.size != pass.size) {
                    *canvas = Some(Canvas::new(graphics, pass.size, "PPlay groups")?)
                }
            }
        }
        for (number, blur) in plan.blurs.iter().enumerate() {
            if self.blurred.get(number).is_none_or(|canvas| canvas.size != blur.canvas) {
                let canvas = Canvas::new(graphics, blur.canvas, "PPlay blurred")?;
                if number < self.blurred.len() { self.blurred[number] = canvas } else { self.blurred.push(canvas) }
            }
            if self.scratch.as_ref().is_none_or(|canvas| canvas.size.0 < blur.canvas.0 || canvas.size.1 < blur.canvas.1) {
                let old = self.scratch.take().map_or((0, 0), |canvas| canvas.size);
                self.scratch = Some(Canvas::new(graphics, (blur.canvas.0.max(old.0), blur.canvas.1.max(old.1)), "PPlay scratch")?);
            }
        }
        Ok(())
    }

    fn blur(&self, graphics: &Graphics, number: usize, blur: &Blur) -> Result<()> {
        let context = graphics.context();
        let (Some(source), Some(result), Some(scratch)) =
            (self.groups[blur.depth as usize - 1][blur.page as usize].as_ref(), self.blurred.get(number), self.scratch.as_ref())
        else {
            return Ok(());
        };
        let size = blur.size();
        let from = [blur.inside.left - blur.reach, blur.inside.top - blur.reach];
        let mask = blur.mask.unwrap_or_default();
        let mut constants = BlurConstants {
            from, mask_from: [from[0] + mask.0, from[1] + mask.1], inside: [blur.inside.left, blur.inside.top, blur.inside.right, blur.inside.bottom],
            smaller: blur.smaller as i32, is_masked: blur.mask.is_some() as i32, ..Default::default()
        };
        // Making it smaller and larger again blurs a little too.
        let by = blur.smaller as f64;
        let extra = if blur.smaller == 1 { 0.0 } else { (by * by - 1.0) / 12.0 + by * by / 6.0 };
        let deviation = (blur.deviation * blur.deviation - extra).max(0.0).sqrt() / by;
        constants.count = places(deviation, &mut constants.places);

        // SAFETY: everything lives on in `self`, and the caller holds the context.
        unsafe {
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.IASetInputLayout(None);
            context.VSSetShader(&self.blur_corner, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.blur_constants.clone())]));
            context.OMSetBlendState(&self.all, None, u32::MAX);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: size.0 as f32,
                Height: size.1 as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            context.RSSetScissorRects(Some(&[RECT { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 }]));
        }
        let mut go = |shader: &ID3D11PixelShader, from: &Canvas, to: &Canvas, direction: [f32; 2]| -> Result<()> {
            constants.each = [1.0 / from.size.0 as f32, 1.0 / from.size.1 as f32];
            constants.direction = [direction[0] * constants.each[0], direction[1] * constants.each[1]];
            write(context, &self.blur_constants, &constants)?;
            // SAFETY: as above. A texture is never looked at and drawn to at once: what was looked at is taken away first.
            unsafe {
                context.PSSetShaderResources(0, Some(&[None]));
                context.OMSetRenderTargets(Some(&[Some(to.target.clone())]), None);
                context.ClearRenderTargetView(&to.target, &[0.0; 4]);
                context.PSSetShaderResources(0, Some(&[Some(from.view.clone())]));
                context.PSSetShader(shader, None);
                context.Draw(3, 0);
            }
            Ok(())
        };
        go(&self.shrink, source, result, [0.0; 2])?;
        go(&self.soften, result, scratch, [1.0, 0.0])?;
        go(&self.soften, scratch, result, [0.0, 1.0])
    }
}

/// The places a blur looks at: how far away, and how much each counts. Two pixels are taken at once by looking between them.
fn places(deviation: f64, to: &mut [[f32; 4]; 12]) -> i32 {
    let most = (to.len() - 1) * 2;
    let arm = ((deviation * 3.0).ceil().max(1.0) as usize).min(most);
    let weight = |at: usize| if at > arm { 0.0 } else { (-((at * at) as f64) / (2.0 * deviation * deviation).max(1e-9)).exp() };
    let all = weight(0) + 2.0 * (1..=arm).map(weight).sum::<f64>();
    to[0] = [0.0, (weight(0) / all) as f32, 0.0, 0.0];
    let mut count = 1;
    for near in (1..=arm).step_by(2) {
        let (one, two) = (weight(near), weight(near + 1));
        if one + two <= 0.0 { break }
        to[count] = [(near as f64 + two / (one + two)) as f32, ((one + two) / all) as f32, 0.0, 0.0];
        count += 1;
    }
    count as i32
}

/// Writes numbers that a shader gets for a whole draw.
fn write<T: Copy>(context: &ID3D11DeviceContext, buffer: &ID3D11Buffer, value: &T) -> Result<()> {
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: the buffer was made for writing and with the size of `T`, and is closed again before anything uses it.
    unsafe {
        context.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        std::ptr::copy_nonoverlapping(value as *const T as *const u8, mapped.pData as *mut u8, size_of::<T>());
        context.Unmap(buffer, 0);
    }
    Ok(())
}

/// Fills a buffer anew. It is made larger when there is more than ever before.
fn fill_buffer<T: Copy>(graphics: &Graphics, buffer: &mut Option<Buffer>, count: usize, title: &str, fill: impl FnOnce(&mut [T])) -> Result<()> {
    let is_numbers = size_of::<T>() == size_of::<Number>();
    if buffer.as_ref().is_none_or(|buffer| buffer.room < count) {
        let room = (count + count / 2).max(256);
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: (room * size_of::<T>()) as u32, Usage: D3D11_USAGE_DYNAMIC, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            BindFlags: if is_numbers { D3D11_BIND_VERTEX_BUFFER.0 } else { D3D11_BIND_SHADER_RESOURCE.0 } as u32,
            MiscFlags: if is_numbers { 0 } else { D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32 },
            StructureByteStride: if is_numbers { 0 } else { size_of::<T>() as u32 },
        };
        let (mut new, mut view) = (None, None);
        // SAFETY: the description lives for the call.
        unsafe { graphics.device().CreateBuffer(&desc, None, Some(&mut new))? };
        let new = made(new)?;
        name(&new, title);
        if !is_numbers { unsafe { graphics.device().CreateShaderResourceView(&new, None, Some(&mut view))? } }
        *buffer = Some(Buffer { buffer: new, view, room });
    }
    let Some(buffer) = buffer else { return Ok(()) };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: the buffer has room for `count` of them, is written from its beginning, and is closed again before anything uses it. All types
    // that come here are numbers without gaps, for which every byte is fine, and are only written.
    unsafe {
        graphics.context().Map(&buffer.buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        fill(std::slice::from_raw_parts_mut(mapped.pData as *mut T, count));
        graphics.context().Unmap(&buffer.buffer, 0);
    }
    Ok(())
}

/// Brings an atlas' texture up to what is known of it.
fn load(graphics: &Graphics, sheet: &mut Option<Sheet>, atlas: &mut Atlas, format: DXGI_FORMAT, title: &str) -> Result<()> {
    if atlas.loads.is_empty() { return Ok(()) }
    let context = graphics.context();
    if sheet.as_ref().is_none_or(|sheet| sheet.side < atlas.side || sheet.pages < atlas.pages()) {
        let pages = atlas.pages();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: atlas.side, Height: atlas.side, MipLevels: 1, ArraySize: pages, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, CPUAccessFlags: 0, MiscFlags: 0,
        };
        let (mut texture, mut view) = (None, None);
        // A single page is looked at as a list of pages too.
        let mut look = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: format, ViewDimension: D3D_SRV_DIMENSION_TEXTURE2DARRAY, ..Default::default() };
        look.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_SRV { MostDetailedMip: 0, MipLevels: 1, FirstArraySlice: 0, ArraySize: pages };
        // SAFETY: the descriptions live for the calls, the caller holds the context, and the old pages fit into the new ones.
        unsafe {
            graphics.device().CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = made(texture)?;
            name(&texture, title);
            graphics.device().CreateShaderResourceView(&texture, Some(&look), Some(&mut view))?;
            if let Some(old) = sheet.as_ref() {
                for page in 0..old.pages.min(pages) {
                    context.CopySubresourceRegion(&texture, page, 0, 0, 0, &old.texture, page, None)
                }
            }
            *sheet = Some(Sheet { texture, view: made(view)?, side: atlas.side, pages });
        }
    }
    let Some(sheet) = sheet else { return Ok(()) };
    for load in atlas.loads.drain(..) {
        let area = D3D11_BOX { left: load.x, top: load.y, front: 0, right: load.x + load.width, bottom: load.y + load.height, back: 1 };
        // SAFETY: the data has as many lines of as many bytes as it says, and its place lies within the page.
        unsafe {
            context.UpdateSubresource(
                &sheet.texture,
                load.page as u32,
                Some(&area),
                load.data.as_ptr() as *const _,
                (load.data.len() / load.height as usize) as u32,
                0,
            )
        }
    }
    Ok(())
}

impl Canvas {
    fn new(graphics: &Graphics, size: (u32, u32), title: &str) -> Result<Canvas> {
        let (_, target, view) = drawable(graphics, size.0, size.1, title)?;
        Ok(Canvas { target, view, size })
    }
}

pub(crate) fn drawable(
    graphics: &Graphics,
    width: u32,
    height: u32,
    title: &str,
) -> Result<(ID3D11Texture2D, ID3D11RenderTargetView, ID3D11ShaderResourceView)> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width, Height: height, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32, CPUAccessFlags: 0, MiscFlags: 0,
    };
    let (mut texture, mut target, mut view) = (None, None, None);
    // SAFETY: the description lives for the calls.
    unsafe {
        graphics.device().CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture = made(texture)?;
        name(&texture, title);
        graphics.device().CreateRenderTargetView(&texture, None, Some(&mut target))?;
        graphics.device().CreateShaderResourceView(&texture, None, Some(&mut view))?;
        Ok((texture, made(target)?, made(view)?))
    }
}

/// Reads a texture of four bytes for each pixel back into memory. Slow, for tests and for pictures of a film.
pub fn read_back(graphics: &Graphics, texture: &ID3D11Texture2D) -> Result<Picture> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    let mut copy = None;
    let _lock = graphics.lock();
    let context = graphics.context();
    // SAFETY: the copy is as large as the original and made for reading; while it is open its lines are read, each as long as it says.
    unsafe {
        texture.GetDesc(&mut desc);
        let (width, height, is_bgr) = (desc.Width as usize, desc.Height as usize, desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM);
        (desc.Usage, desc.BindFlags, desc.CPUAccessFlags, desc.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
        graphics.device().CreateTexture2D(&desc, None, Some(&mut copy))?;
        let copy = made(copy)?;
        context.CopyResource(&copy, texture);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let mut pixels = Vec::with_capacity(width * height * 4);
        for line in 0..height {
            pixels.extend_from_slice(std::slice::from_raw_parts((mapped.pData as *const u8).add(line * mapped.RowPitch as usize), width * 4))
        }
        context.Unmap(&copy, 0);
        if is_bgr { for pixel in pixels.as_chunks_mut::<4>().0 { pixel.swap(0, 2) } }
        Ok(Picture::new(desc.Width, desc.Height, pixels))
    }
}

/// A renderer whose screen is a texture, for tests and for pictures of a page.
pub struct Offscreen { pub d3d: D3d, canvas: Option<(ID3D11Texture2D, ID3D11RenderTargetView, (u32, u32))> }

impl Offscreen {
    pub fn new(graphics: &Graphics) -> Result<Offscreen> {
        let mut d3d = D3d::new(graphics, &Textures::new(graphics))?;
        d3d.waits_for_pictures(true);
        Ok(Offscreen::with(d3d))
    }
    pub fn with(d3d: D3d) -> Offscreen { Offscreen { d3d, canvas: None } }
    /// What was drawn, which may be looked at by shaders too.
    pub fn texture(&self) -> Option<&ID3D11Texture2D> { self.canvas.as_ref().map(|canvas| &canvas.0) }

    pub fn show(&mut self, scene: &Scene) -> Result<Drawn> {
        let side = |points: f64| (points * scene.scale - 0.02).ceil().clamp(1.0, 16384.0) as u32;
        let size = (side(scene.size.w), side(scene.size.h));
        if self.canvas.as_ref().is_none_or(|canvas| canvas.2 != size) {
            let (texture, target, _) = drawable(&self.d3d.graphics, size.0, size.1, "PPlay test")?;
            self.canvas = Some((texture, target, size));
            self.d3d.has_before = false;
        }
        let Some((_, target, _)) = &self.canvas else { return Ok(Drawn::default()) };
        self.d3d.draw(scene, || Ok((target.clone(), 1)), size)
    }

    pub fn read_back(&self) -> Result<Picture> {
        let (texture, ..) = self.canvas.as_ref().ok_or_else(windows::core::Error::empty)?;
        read_back(&self.d3d.graphics, texture)
    }
}

impl pplay_draw::Renderer for Offscreen {
    fn draw(&mut self, scene: &Scene) { if let Err(error) = self.show(scene) { log::error!("nothing was drawn: {error}") } }
}

const _: () = assert!(size_of::<Thing>() == 96 && size_of::<GpuClip>() == 64 && size_of::<GpuStop>() == 32 && size_of::<Number>() == 8);
