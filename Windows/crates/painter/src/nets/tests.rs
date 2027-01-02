//! On a graphics card, or under Wine on one that the processor plays (`shaders/nets/test.sh`).

use std::sync::{LazyLock, Mutex};

use pplay_d3d::Graphics;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::card::Card;
use super::halves::{from_float, to_float};
use super::model::Model;
use super::plan::{FORMS, Form};
use super::twin::{self, Plane};
use super::{Input, Output};

pub static ONE: LazyLock<Mutex<Graphics>> = LazyLock::new(|| Mutex::new(Graphics::any().expect("a device")));

pub struct Texture { texture: ID3D11Texture2D, pub view: ID3D11ShaderResourceView, pub place: ID3D11UnorderedAccessView, target: ID3D11RenderTargetView, size: (usize, usize), parts: usize }

impl Texture {
    pub fn new(graphics: &Graphics, width: usize, height: usize, parts: usize) -> Texture {
        let format = match parts { 1 => DXGI_FORMAT_R16_FLOAT, 2 => DXGI_FORMAT_R16G16_FLOAT, _ => DXGI_FORMAT_R16G16B16A16_FLOAT };
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width as u32, Height: height as u32, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0 | D3D11_BIND_RENDER_TARGET.0) as u32, ..Default::default()
        };
        let (mut texture, mut view, mut place, mut target) = (None, None, None, None);
        unsafe {
            graphics.device().CreateTexture2D(&desc, None, Some(&mut texture)).unwrap();
            let texture = texture.unwrap();
            graphics.device().CreateShaderResourceView(&texture, None, Some(&mut view)).unwrap();
            graphics.device().CreateUnorderedAccessView(&texture, None, Some(&mut place)).unwrap();
            graphics.device().CreateRenderTargetView(&texture, None, Some(&mut target)).unwrap();
            Texture { texture, view: view.unwrap(), place: place.unwrap(), target: target.unwrap(), size: (width, height), parts }
        }
    }
    pub fn fill(&self, graphics: &Graphics, plane: &Plane) {
        let halves: Vec<u16> = plane.values.iter().map(|value| from_float(*value)).collect();
        unsafe { graphics.context().UpdateSubresource(&self.texture, 0, None, halves.as_ptr() as *const _, (self.size.0 * self.parts * 2) as u32, 0) }
    }
    pub fn of(graphics: &Graphics, plane: &Plane) -> Texture { let made = Texture::new(graphics, plane.width, plane.height, plane.parts);
        made.fill(graphics, plane); made }
    pub fn read(&self, graphics: &Graphics) -> Plane {
        let mut plane = Plane::new(self.size.0, self.size.1, self.parts);
        unsafe {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            self.texture.GetDesc(&mut desc);
            (desc.Usage, desc.BindFlags, desc.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
            let mut copy = None;
            graphics.device().CreateTexture2D(&desc, None, Some(&mut copy)).unwrap();
            let copy = copy.unwrap();
            graphics.context().CopyResource(&copy, &self.texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            graphics.context().Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
            for y in 0..self.size.1 {
                let row = std::slice::from_raw_parts((mapped.pData as *const u8).add(y * mapped.RowPitch as usize) as *const u16, self.size.0 * self.parts);
                for (x, half) in row.iter().enumerate() { plane.values[y * self.size.0 * self.parts + x] = to_float(*half) }
            }
            graphics.context().Unmap(&copy, 0);
        }
        plane
    }
}

/// Lines, a fade and some grain, in numbers that sixteen bits can hold.
pub fn film(width: usize, height: usize, parts: usize) -> Plane {
    let mut seed = 7u32;
    let mut made = Plane::of(width, height, parts, |x, y, part| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let line = if (x * 2 + y * 3 + part * 5) % 23 < 3 { -0.5 } else { 0.0 };
        (0.3 + 0.5 * x as f32 / width as f32 + line + (seed >> 24) as f32 / 4096.0 + 0.1 * (y as f32 * 0.7).sin()).clamp(0.0, 1.0)
    });
    made.values.iter_mut().for_each(|value| *value = to_float(from_float(*value)));
    made
}

struct Scene { light: Texture, colour: Texture, large: Texture, tone: Texture, twin: twin::Made }
fn scene(graphics: &Graphics, model: &Model, (width, height): (usize, usize)) -> Scene {
    let (light, colour) = (film(width, height, if model.sees_picture() { 4 } else { 1 }), film(width.div_ceil(2), height.div_ceil(2), 2));
    let (scale, parts) = (model.scale() as usize, if model.sees_picture() && !model.has_colour() { 4 } else { 1 });
    Scene {
        twin: twin::run(model, &light, &colour), light: Texture::of(graphics, &light), colour: Texture::of(graphics, &colour),
        large: Texture::new(graphics, width * scale, height * scale, parts), tone: Texture::new(graphics, width, height, 2),
    }
}
impl Scene {
    fn draw(&self, graphics: &Graphics, card: &mut Card, only_changes: bool) {
        let _lock = graphics.lock();
        self.was_drawn(graphics);
        card.run(graphics.context(), &Input { light: &self.light.view, colour: &self.colour.view },
            &Output { light: &self.large.place, colour: &self.tone.place }, only_changes);
    }
    /// The film's planes come from a pass that drew them, and are still bound for that.
    fn was_drawn(&self, graphics: &Graphics) { unsafe { graphics.context().OMSetRenderTargets(Some(&[Some(self.light.target.clone()), Some(self.colour.target.clone())]), None) } }
    /// How far it is from what plain arithmetic says.
    fn off(&self, graphics: &Graphics) -> (f32, f32) {
        let mut worst = (0f32, 0f32);
        for (made, twin) in [(&self.large, &self.twin.light), (&self.tone, &self.twin.colour)] {
            if let Some(twin) = twin { let off = made.read(graphics).apart(twin); worst = (worst.0.max(off.0), worst.1.max(off.1)) }
        }
        worst
    }
}

fn compare(name: &str, size: (usize, usize), forms: &[Form]) {
    let graphics = ONE.lock().unwrap_or_else(|poison| poison.into_inner());
    let model = Model::read(name).unwrap();
    let scene = scene(&graphics, &model, size);
    for form in forms {
        let mut card = Card::open(graphics.device(), &model, *form, (size.0 as u32, size.1 as u32), false).unwrap();
        scene.draw(&graphics, &mut card, false);
        let off = scene.off(&graphics);
        println!("{name}, {}: {:.5} at most, {:.6} on average", form.name(), off.0, off.1);
        assert!(off.0 < 0.012 && off.1 < 0.001, "{name}, {}: {off:?}", form.name());
    }
}

#[test]
fn every_form_gives_the_same_picture() {
    for name in ["ArtCNN_C4F16_Film", "CuNNy-4x16-DS", "FSRCNNX_x2_16-0-4-1", "Anime4K_Restore_CNN_L", "Anime4K_Upscale_CNN_x2_M", "nnedi3-nns64-win8x4"] {
        compare(name, (75, 50), &FORMS) }
}

/// From Direct3D 11 over to DirectML and back, as in a film. Wine can't share anything between the two.
#[test]
fn directml_gives_the_same_picture_to_the_film() {
    let graphics = ONE.lock().unwrap_or_else(|poison| poison.into_inner());
    for name in ["PPlay_Film", "PPlay_Anime", "ArtCNN_C4F16_Film"] {
        let (model, size) = (Model::read(name).unwrap(), (75usize, 50usize));
        let scene = scene(&graphics, &model, size);
        let mut tensor = match super::tensor::Tensor::open(graphics.device(), graphics.context(), graphics.adapter(), &model, (size.0 as u32, size.1 as u32)) {
            Ok(tensor) => tensor,
            Err(problem) => { println!("not here: {problem}"); return }
        };
        for _ in 0..2 {
            let _lock = graphics.lock();
            scene.was_drawn(&graphics);
            tensor.run(graphics.context(), &Input { light: &scene.light.view, colour: &scene.colour.view }, &Output { light: &scene.large.place, colour: &scene.tone.place }).unwrap();
        }
        let off = scene.off(&graphics);
        println!("{name}, directml: {:.5} at most, {:.6} on average", off.0, off.1);
        assert!(off.0 < 0.012 && off.1 < 0.001, "{name}: {off:?}");
    }
}

/// A card that the processor plays needs minutes for the wide ones, so these are by themselves.
#[test]
#[ignore = "it takes long without a graphics card"]
fn every_form_of_the_wide_ones_gives_the_same_picture() {
    for name in ["ArtCNN_C4F32_DS", "ArtCNN_C4F32_Chroma", "CuNNy-8x32-DS", "Anime4K_Upscale_CNN_x2_UL", "PPlay_Film", "PPlay_Anime"] {
        compare(name, (75, 50), &FORMS) }
}

#[test]
#[ignore = "it takes long without a graphics card"]
fn every_network_is_right() { for name in Model::names() { compare(name, (70, 41), &FORMS[3..4]) } }

/// Compiles all shaders: `shaders/nets/build.sh`.
#[test]
#[ignore = "it writes code.bin"]
fn compiles() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS};
    use windows::Win32::Graphics::Direct3D::ID3DBlob;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{HRESULT, HSTRING, PCSTR, s};
    type Compile = unsafe extern "system" fn(*const u8, usize, PCSTR, *const u8, *const u8, PCSTR, PCSTR, u32, u32, *mut Option<ID3DBlob>,
        *mut Option<ID3DBlob>) -> HRESULT;
    // Wine's environment is empty, so this is a file.
    let about = std::fs::read_to_string("build.txt").expect("build.txt: the compiler, the folder of the shaders, and where the code goes");
    let [compiler, folder, to, ..] = about.lines().collect::<Vec<_>>()[..] else { panic!("three lines") };
    // SAFETY: the library is Microsoft's compiler, and the function has the shape that its header says.
    let compile: Compile = unsafe { std::mem::transmute(GetProcAddress(LoadLibraryW(&HSTRING::from(compiler)).expect("the compiler"), s!("D3DCompile"))
        .expect("D3DCompile")) };
    let old = std::path::Path::new(to);
    let only = about.lines().nth(3);
    let programs: Vec<_> = super::write::programs().into_iter().filter(|one| only.is_none_or(|only| format!("{one:?}").contains(only)))
        .map(|one| (one.key(), one)).collect();
    println!("{} shaders", programs.len());
    let (next, failed, made) = (AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|scope| for _ in 0..4 { scope.spawn(|| while let Some((key, program)) = programs.get(next.fetch_add(1, Ordering::Relaxed)) {
        let text = super::write::text(program, |file| std::fs::read_to_string(format!("{folder}/{file}.hlsl")).unwrap());
        let mut sum = 0xcbf2_9ce4_8422_2325u64;
        for byte in text.bytes() { sum = (sum ^ byte as u64).wrapping_mul(0x100_0000_01b3) }
        // What was compiled before isn't again.
        let kept = old.join(format!("{sum:016x}.cso"));
        let code = std::fs::read(&kept).unwrap_or_else(|_| {
            let (mut code, mut words) = (None, None);
            let began = std::time::Instant::now();
            // SAFETY: all pointers are to memory that lives on for the call, and what comes back is owned.
            let result = unsafe {
                compile(text.as_ptr(), text.len(), PCSTR::null(), std::ptr::null(), std::ptr::null(), s!("main"), s!("cs_5_0"),
                    D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_WARNINGS_ARE_ERRORS, 0, &mut code, &mut words)
            };
            let bytes = |blob: &ID3DBlob| unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec() };
            if let Some(words) = &words { println!("{}", String::from_utf8_lossy(&bytes(words))) }
            if result.is_err() { println!("{program:?}: {result:?}"); failed.fetch_add(1, Ordering::Relaxed); return Vec::new() }
            let code = bytes(&code.expect("code"));
            println!("{program:?}: {} bytes, {:?}", code.len(), began.elapsed());
            std::fs::write(&kept, &code).unwrap();
            code
        });
        made.lock().unwrap().push((*key, code));
    }); });
    assert_eq!(failed.into_inner(), 0, "some can't be compiled");
    let packed = super::code::pack(made.into_inner().unwrap());
    println!("{} bytes", packed.len());
    std::fs::write(format!("{folder}/code.bin"), packed).unwrap();
    std::fs::write(format!("{folder}/source.sum"), super::write::sum(|file| std::fs::read_to_string(format!("{folder}/{file}.hlsl")).unwrap())).unwrap();
}

/// The large ones on Direct3D 12 alone, for where nothing can be shared between two devices, as under Wine.
#[test]
fn directml_gives_the_same_picture() {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::core::Interface;
    let mut device = None;
    if let Err(error) = unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device) } { println!("no Direct3D 12 here: {error}"); return }
    let device: ID3D12Device = device.unwrap();
    unsafe {
        // Wine doesn't know what a card can do with whole networks, and DirectML then gives up instead of doing without.
        #[link(name = "kernel32")]
        unsafe extern "system" { fn VirtualProtect(at: *const std::ffi::c_void, size: usize, may: u32, before: *mut u32) -> i32; }
        unsafe extern "system" fn none(_: *mut std::ffi::c_void, many: *mut u32, _: *mut std::ffi::c_void) -> windows::core::HRESULT {
            unsafe { *many = 0 }; windows::core::HRESULT(0) }
        let five: ID3D12Device5 = device.cast().unwrap();
        let (mut many, mut before) = (0, 0u32);
        if five.EnumerateMetaCommands(&mut many, None).is_err() {
            let place = &raw const Interface::vtable(&five).EnumerateMetaCommands as *mut usize;
            // 4: it may be read and written.
            assert_ne!(VirtualProtect(place as *const _, 8, 4, &mut before), 0);
            *place = none as *const () as usize;
        }
    }
    let (width, height) = (74usize, 50usize);
    for name in ["PPlay_Film", "PPlay_Anime", "ArtCNN_C4F16_Film"] {
        let model = Model::read(name).unwrap();
        // What goes over is folded for all of them.
        let folded = (width as u32 / 2, height as u32 / 2);
        let places = if model.is_folded() { folded } else { (width as u32, height as u32) };
        let (light, colour) = (film(width, height, 1), film(width / 2, height / 2, 2));
        let twin = twin::run(&model, &light, &colour);
        let four = Plane::of(width / 2, height / 2, 4, |x, y, part| light.at(x * 2 + part % 2, y * 2 + part / 2, 0));
        let two = Plane::of(width / 2, height / 2, 4, |x, y, part| if part < 2 { colour.at(x, y, part) - 0.5 } else { 0.0 });
        unsafe {
            let texture = |width: u32, height: u32| {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: width as u64, Height: height, DepthOrArraySize: 1, MipLevels: 1,
                        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, ..Default::default()
                };
                let mut made = None;
                device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc,
                    D3D12_RESOURCE_STATE_COMMON, None, &mut made).unwrap();
                let made: ID3D12Resource = made.unwrap();
                made
            };
            let wide = |plane: &Plane| (plane.width * 8).next_multiple_of(256);
            let bytes = |size: usize, kind| {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: size as u64, Height: 1, DepthOrArraySize: 1, MipLevels: 1,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default()
                };
                let state = if kind == D3D12_HEAP_TYPE_UPLOAD { D3D12_RESOURCE_STATE_GENERIC_READ } else { D3D12_RESOURCE_STATE_COPY_DEST };
                let mut made = None;
                device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, state, None,
                    &mut made).unwrap();
                let made: ID3D12Resource = made.unwrap();
                made
            };
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let copy = |from: &ID3D12Resource, to: &ID3D12Resource, size: (usize, usize), is_up: bool, done: u64| {
                let buffer = D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: DXGI_FORMAT_R16G16B16A16_FLOAT, Width: size.0 as u32, Height: size.1 as u32, Depth: 1,
                        RowPitch: (size.0 * 8).next_multiple_of(256) as u32 } } };
                let at = |resource: &ID3D12Resource, is_buffer: bool| D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(resource), Type: if is_buffer { D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT }
                        else { D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX },
                    Anonymous: if is_buffer { buffer } else { D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } },
                };
                let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
                list.CopyTextureRegion(&at(to, !is_up), 0, 0, 0, &at(from, is_up), None);
                list.Close().unwrap();
                queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
                queue.Signal(&fence, done).unwrap();
                fence.SetEventOnCompletion(done, Default::default()).unwrap();
            };
            let mut done = 0;
            let mut up = |plane: &Plane| {
                let (buffer, to) = (bytes(wide(plane) * plane.height, D3D12_HEAP_TYPE_UPLOAD), texture(plane.width as u32, plane.height as u32));
                let mut there = std::ptr::null_mut();
                buffer.Map(0, None, Some(&mut there)).unwrap();
                for y in 0..plane.height { for x in 0..plane.width * 4 {
                    *(there as *mut u8).add(y * wide(plane)).cast::<u16>().add(x) = from_float(plane.values[y * plane.width * 4 + x]) } }
                buffer.Unmap(0, None);
                done += 1;
                copy(&buffer, &to, (plane.width, plane.height), true, done);
                to
            };
            let (four, two) = (up(&four), up(&two));
            let rows = if model.has_colour() { 3 } else { 2 };
            let (wide_back, rows) = if model.is_folded() { (places.0 * 2, places.1 * rows) } else { places };
            let made = texture(wide_back, rows);
            let ours: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let engine = match super::tensor::Engine::new(&device, &model, places, [&four, &two], &made, ours.clone()) {
                Ok(engine) => engine, Err(error) => { println!("DirectML can't be used here: {error}"); return }
            };
            // Twice, because the list is used again and again.
            for turn in 0..2 { ours.Signal(turn * 2 + 1).unwrap(); engine.run(turn * 2 + 1, turn * 2 + 2).unwrap();
                ours.SetEventOnCompletion(turn * 2 + 2, Default::default()).unwrap() }
            let mut plane = Plane::new(wide_back as usize, rows as usize, 4);
            let back = bytes(wide(&plane) * plane.height, D3D12_HEAP_TYPE_READBACK);
            copy(&made, &back, (plane.width, plane.height), false, done + 1);
            let mut there = std::ptr::null_mut();
            back.Map(0, None, Some(&mut there)).unwrap();
            for y in 0..plane.height { for x in 0..plane.width * 4 { plane.values[y * plane.width * 4 + x] = to_float(*(there as *const u8)
                .add(y * wide(&plane)).cast::<u16>().add(x)) } }
            back.Unmap(0, None);
            let light = Plane::of(width * 2, height * 2, 1, |x, y, _| if !model.is_folded() { plane.at(x / 2, y / 2, x % 2 + y % 2 * 2).clamp(0.0, 1.0) } else { plane.at(x / 4 * 2 + (y % 4 & 1), y / 4 * 2 + (y % 4 >> 1), x % 4) });
            let off = light.apart(twin.light.as_ref().unwrap());
            println!("{name} through DirectML: {:.5} at most, {:.6} on average, {:.2} ms", off.0, off.1, engine.milliseconds());
            assert!(off.0 < 0.012 && off.1 < 0.001);
            if let Some(twin) = &twin.colour {
                let tone = Plane::of(width, height, 2, |x, y, part| plane.at(x / 2 * 2 + y % 2, places.1 as usize * 2 + y / 2, x % 2 * 2 + part) + 0.5);
                let off = tone.apart(twin);
                println!("and its colour: {:.5} at most, {:.6} on average", off.0, off.1);
                assert!(off.0 < 0.012 && off.1 < 0.001);
            }
        }
    }
}

/// Small parts of a picture change, and then the card only makes those again. What comes out is what it would be for the whole.
#[test]
fn only_what_changed_is_made_again() {
    let graphics = ONE.lock().unwrap_or_else(|poison| poison.into_inner());
    let (width, height) = (330usize, 250usize);
    // A real card's driver needs up to a minute for each form of the large one.
    for (name, forms) in [("ArtCNN_C4F16_Anime", &[FORMS[0], FORMS[2], FORMS[5]][..]), ("PPlay_Film", &[FORMS[5]])] {
        let model = Model::read(name).unwrap();
        let mut scene = scene(&graphics, &model, (width, height));
        let (light, colour) = (film(width, height, 1), film(width / 2, height / 2, 2));
        for &form in forms {
            scene.light.fill(&graphics, &light);
            let mut card = Card::open(graphics.device(), &model, form, (width as u32, height as u32), true).unwrap();
            assert!(card.finds_changes());
            scene.twin = twin::run(&model, &light, &colour);
            scene.draw(&graphics, &mut card, true);
            assert!(scene.off(&graphics).0 < 0.012, "{name}: the first is a whole one");
            // Nothing but the same once more: what stands there isn't touched.
            let mark = Plane::of(scene.large.size.0, scene.large.size.1, 1, |_, _, _| 7.0);
            scene.large.fill(&graphics, &mark);
            scene.draw(&graphics, &mut card, true);
            assert!(scene.large.read(&graphics).values.iter().all(|value| *value == 7.0), "{name}: nothing was new");
            // A bright patch in one place, over the edge of a cell. Far from it nothing is drawn, and near it everything is right.
            let mut next = light.clone();
            for y in 120..141 { for x in 90..110 { next.values[y * width + x] = if (x + y) % 5 < 2 { 0.95 } else { 0.1 } } }
            scene.light.fill(&graphics, &next);
            scene.draw(&graphics, &mut card, true);
            let (made, twin) = (scene.large.read(&graphics), twin::run(&model, &next, &colour));
            let (twin, reach) = (twin.light.unwrap(), model.reach() as usize * if model.is_folded() { 2 } else { 1 });
            let mut drawn = 0;
            for y in 0..height * 2 { for x in 0..width * 2 {
                let value = made.at(x, y, 0);
                let is_near = (90 - reach..110 + reach).contains(&(x / 2)) && (120 - reach..141 + reach).contains(&(y / 2));
                if value == 7.0 { assert!(!is_near, "{name}: {x}, {y} wasn't made again"); continue }
                drawn += 1;
                assert!((value - twin.at(x, y, 0)).abs() < 0.012, "{name}, {}: {x}, {y} is {value} instead of {}", form.name(), twin.at(x, y, 0));
            } }
            println!("{name}, {}: {:.0} % was made again", form.name(), drawn as f64 * 100.0 / (width * height * 4) as f64);
            assert!(drawn < width * height * 4 / 2);
            // Another drawing altogether.
            let last = Plane::of(width, height, 1, |x, y, _| 1.0 - light.at(x, y, 0));
            scene.light.fill(&graphics, &last);
            scene.twin = twin::run(&model, &last, &colour);
            scene.draw(&graphics, &mut card, true);
            let off = scene.off(&graphics);
            assert!(off.0 < 0.012, "{name}: {off:?} for another picture");
        }
    }
}

/// The whole way, as the painter goes it: a network is chosen, made beside, and takes over.
#[test]
fn a_line_begins_and_gives_way() {
    let folder = std::env::temp_dir().join("pplay-nets-test");
    let _ = std::fs::remove_dir_all(&folder);
    pplay_base::places::use_root(&folder);
    let graphics = ONE.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
    let size = (128usize, 72usize);
    let model = Model::read("ArtCNN_C4F16_Film").unwrap();
    let scene = scene(&graphics, &model, size);
    // So much time that any card does it.
    let mut line = super::Line::new(&graphics, "ArtCNN_C4F32.glsl", (size.0 as u32, size.1 as u32), 1e6).unwrap();
    assert!(super::Line::new(&graphics, "nothing.glsl", (64, 64), 40.0).is_none());
    let until = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let wait = |line: &mut super::Line, name: &str| {
        loop {
            let is_there = match line.net() {
                Some((net, _)) => {
                    let _lock = graphics.lock();
                    net.run(graphics.context(), &Input { light: &scene.light.view, colour: &scene.colour.view },
                        &Output { light: &scene.large.place, colour: &scene.tone.place }).unwrap();
                    unsafe { graphics.context().Flush() };
                    true
                }
                None => false,
            };
            if is_there && line.name() == Some(name) { return }
            assert!(!line.has_failed() && std::time::Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    wait(&mut line, "ArtCNN_C4F32");
    // Too late three times: the smaller one comes, and the larger one draws until then.
    for _ in 0..3 { assert!(line.net().is_some()); line.look(40.0, 0.0, 0, 3) }
    wait(&mut line, "ArtCNN_C4F16");
    assert!(std::fs::read_to_string(folder.join("Cache/networks.txt")).unwrap().lines().count() >= 3);
    line.lost();
    assert!(line.net().is_none() && line.has_failed());
}
