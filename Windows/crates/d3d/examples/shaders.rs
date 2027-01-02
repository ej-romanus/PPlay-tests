//! Compiles the shaders. Run by `shaders/build.sh` after a change of them; what comes out is kept beside them, so that nobody else needs a compiler.
//!
//!     shaders.exe <d3dcompiler_47.dll> <folder of the shaders>

#[cfg(windows)]
fn main() {
    use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS};
    use windows::Win32::Graphics::Direct3D::{ID3DBlob, ID3DInclude};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{HRESULT, HSTRING, PCSTR, s};

    type Compile = unsafe extern "system" fn(
        *const u8, usize, PCSTR, *const u8, Option<ID3DInclude>, PCSTR, PCSTR, u32, u32, *mut Option<ID3DBlob>, *mut Option<ID3DBlob>,
    ) -> HRESULT;
    let arguments: Vec<String> = std::env::args().collect();
    let folder = std::path::Path::new(&arguments[2]);
    // SAFETY: the library is Microsoft's compiler, and the function has the shape that its header says.
    let compile: Compile = unsafe {
        let library = LoadLibraryW(&HSTRING::from(&*arguments[1])).expect("the compiler");
        std::mem::transmute(GetProcAddress(library, s!("D3DCompile")).expect("D3DCompile"))
    };
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for file in ["scene.hlsl", "blur.hlsl"] {
        // How lines end doesn't matter.
        for byte in std::fs::read(folder.join(file)).expect("the source").into_iter().filter(|byte| *byte != b'\r') {
            sum = (sum ^ byte as u64).wrapping_mul(0x100_0000_01b3)
        }
    }
    for (file, entry, model) in [
        ("scene", s!("corner"), s!("vs_5_0")),
        ("scene", s!("pixel"), s!("ps_5_0")),
        ("blur", s!("corner"), s!("vs_5_0")),
        ("blur", s!("shrink"), s!("ps_5_0")),
        ("blur", s!("soften"), s!("ps_5_0")),
    ] {
        let source = std::fs::read(folder.join(file).with_extension("hlsl")).expect("the source");
        let (mut code, mut words) = (None, None);
        // SAFETY: all pointers are to memory that lives on for the call, and what comes back is owned.
        let result = unsafe {
            compile(
                source.as_ptr(),
                source.len(),
                PCSTR::null(),
                std::ptr::null(),
                None,
                entry,
                model,
                D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_WARNINGS_ARE_ERRORS,
                0,
                &mut code,
                &mut words,
            )
        };
        let bytes = |blob: &ID3DBlob| unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec() };
        if let Some(words) = &words { println!("{}", String::from_utf8_lossy(&bytes(words))) }
        if result.is_err() { println!("{file}: {result:?}"); std::process::exit(1) }
        let code = bytes(&code.expect("code"));
        let name = format!("{file}-{}.cso", unsafe { entry.to_string() }.unwrap());
        println!("{name}: {} bytes", code.len());
        std::fs::write(folder.join(name), code).expect("written");
    }
    // A test sees to it that nobody changes the source and forgets the rest.
    std::fs::write(folder.join("source.sum"), format!("{sum:016x}\n")).expect("written");
}

#[cfg(not(windows))]
fn main() { println!("This compiles the shaders, on Windows or under Wine.") }
