//! Compiles the painter's shaders. Run by `shaders/build.sh` after a change of them; what comes out is kept beside them, so that nobody else needs a compiler.
//!
//!     paint_shaders.exe <d3dcompiler_47.dll> <folder of the shaders> [part of a name]

#[path = "../shaders/list.rs"]
mod list;

#[cfg(windows)]
fn main() {
    use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS};
    use windows::Win32::Graphics::Direct3D::{D3D_SHADER_MACRO, ID3DBlob, ID3DInclude};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{HRESULT, HSTRING, PCSTR, s};

    type Compile = unsafe extern "system" fn(
        *const u8, usize, PCSTR, *const D3D_SHADER_MACRO, Option<ID3DInclude>, PCSTR, PCSTR, u32, u32, *mut Option<ID3DBlob>, *mut Option<ID3DBlob>,
    ) -> HRESULT;
    let arguments: Vec<String> = std::env::args().collect();
    let folder = std::path::Path::new(&arguments[2]);
    let wish = arguments.get(3).cloned().unwrap_or_default();
    // SAFETY: the library is Microsoft's compiler, and the function has the shape that its header says.
    let compile: Compile = unsafe {
        let library = LoadLibraryW(&HSTRING::from(&*arguments[1])).expect("the compiler");
        std::mem::transmute(GetProcAddress(library, s!("D3DCompile")).expect("D3DCompile"))
    };
    let mut is_right = true;
    for shader in list::ALL.iter().filter(|shader| shader.name.contains(&wish)) {
        let mut source = Vec::new();
        if shader.has_common { source.extend(std::fs::read(folder.join("common.hlsl")).expect("the source")) }
        source.extend(std::fs::read(folder.join(shader.file).with_extension("hlsl")).expect("the source"));
        let (entry, model) = (format!("{}\0", shader.entry), format!("{}\0", shader.model));
        let way = format!("{}\0", shader.way);
        let macros = [D3D_SHADER_MACRO { Name: s!("WAY"), Definition: PCSTR(way.as_ptr()) }, D3D_SHADER_MACRO::default()];
        let (mut code, mut words) = (None, None);
        // SAFETY: all pointers are to memory that lives on for the call, and what comes back is owned.
        let result = unsafe {
            compile(source.as_ptr(), source.len(), PCSTR::null(), macros.as_ptr(), None, PCSTR(entry.as_ptr()), PCSTR(model.as_ptr()), D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_WARNINGS_ARE_ERRORS, 0,
                &mut code, &mut words)
        };
        // SAFETY: a blob says how long it is.
        let bytes = |blob: &ID3DBlob| unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec() };
        if let Some(words) = &words { println!("{}: {}", shader.name, String::from_utf8_lossy(&bytes(words))) }
        let Some(code) = code.filter(|_| result.is_ok()) else { println!("{}: {result:?}", shader.name); is_right = false; continue };
        let code = bytes(&code);
        println!("{}: {} bytes", shader.name, code.len());
        std::fs::write(folder.join(format!("{}.cso", shader.name)), code).expect("written");
    }
    if !is_right { std::process::exit(1) }
    // A test sees to it that nobody changes the source and forgets the rest.
    if wish.is_empty() { std::fs::write(folder.join("source.sum"), format!("{}\n", list::sum(|file| std::fs::read(folder.join(file)).expect("the source")))).expect("written") }
}

#[cfg(not(windows))]
fn main() { println!("This compiles {} shaders, on Windows or under Wine.", list::ALL.len()); let _ = list::sum(|_| Vec::new()); let _ = list::ALL.iter().map(|one| (one.name, one.file, one.entry, one.model, one.way, one.has_common)).count(); }
