//! Makes what the card takes of the viewer's files, with the compiler that is a part of Windows, and keeps it. A large network takes a minute the first time, and nothing after that.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, SystemTime};

use windows::Win32::Graphics::Direct3D::Fxc::D3DCOMPILE_OPTIMIZATION_LEVEL3;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_FLAGS, LoadLibraryExW};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::core::{HRESULT, PCSTR, s, w};

use super::reader::WRONG;
use super::translate::translate;

/// Goes up whenever something else than before comes out of the same file.
const VERSION: &str = "1 47";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// What nobody used for so long goes.
const KEPT: Duration = DAY.saturating_mul(180);

type Compile = unsafe extern "system" fn(*const c_void, usize, PCSTR, *const c_void, *const c_void, PCSTR, PCSTR, u32, u32, *mut Option<ID3DBlob>, *mut Option<ID3DBlob>) -> HRESULT;
/// Only loaded once somebody has a file that needs it.
fn compiler() -> Option<Compile> {
    static COMPILER: OnceLock<Option<Compile>> = OnceLock::new();
    *COMPILER.get_or_init(|| {
        // Of the system's own folder and no other. Tests have Microsoft's beside them, as Wine's lacks some of it.
        let from = LOAD_LIBRARY_FLAGS(if cfg!(test) { 0 } else { 0x800 });
        // SAFETY: the library is the system's, it is never let go of, and the function has the shape that its header says.
        unsafe {
            let library = LoadLibraryExW(w!("d3dcompiler_47.dll"), None, from).map_err(|problem| log::warn!("There is no shader compiler: {problem}")).ok()?;
            Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Compile>(GetProcAddress(library, s!("D3DCompile"))?))
        }
    })
}
fn bytes(blob: &ID3DBlob) -> Vec<u8> {
    // SAFETY: a blob says how long it is, and lives for as long as it is copied.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()).to_vec() }
}
fn compile(source: &str, is_worked_out: bool) -> Result<Vec<u8>, String> {
    let compile = compiler().ok_or("Windows has no shader compiler.")?;
    let (mut code, mut words) = (None, None);
    // SAFETY: all pointers are to memory that lives on for the call, and what comes back is owned.
    let result = unsafe {
        compile(source.as_ptr() as *const c_void, source.len(), PCSTR::null(), std::ptr::null(), std::ptr::null(), s!("main"), if is_worked_out { s!("cs_5_0") } else { s!("ps_5_0") }, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0,
            &mut code, &mut words)
    };
    code.filter(|_| result.is_ok()).map(|code| bytes(&code)).ok_or_else(|| words.map_or_else(|| result.message(), |words| String::from_utf8_lossy(&bytes(&words)).into_owned()))
}

/// By what goes in, so an edited file gets another name. Long enough that no two ever have the same.
fn name(program: &str, is_worked_out: bool) -> String {
    let all = VERSION.bytes().chain([u8::from(is_worked_out)]).chain(program.bytes());
    format!("{:032x}.dxbc", all.fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58du128, |sum, byte| (sum ^ u128::from(byte)).wrapping_mul(0x0100_0000_0000_0000_0000_013b)))
}
/// Bytecode says how long it is. One that the power went out on isn't taken.
fn is_whole(code: &[u8]) -> bool { code.starts_with(b"DXBC") && code.get(24..28).is_some_and(|size| size == (code.len() as u32).to_le_bytes()) }
fn known(path: &Path) -> Option<Vec<u8>> {
    let code = std::fs::read(path).ok().filter(|code| is_whole(code))?;
    // So that what is used stays. Once a month is enough.
    if let Ok(file) = std::fs::File::options().append(true).open(path) && let Ok(about) = file.metadata() && about.modified().is_ok_and(|then| then.elapsed().is_ok_and(|age| age > DAY * 30)) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some(code)
}
fn keep(path: &Path, code: &[u8]) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let part = path.with_extension(format!("{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    // Without room for it, the next film waits for it again, and that is all.
    if std::fs::write(&part, code).and_then(|()| std::fs::rename(&part, path)).is_err() { let _ = std::fs::remove_file(&part); }
}
fn tidy(folder: &Path) {
    let Ok(all) = std::fs::read_dir(folder) else { return };
    for one in all.flatten() {
        let age = one.metadata().and_then(|about| about.modified()).ok().and_then(|then| then.elapsed().ok()).unwrap_or_default();
        let is_part = one.path().extension().is_some_and(|end| end == "part");
        if age > if is_part { DAY } else { KEPT } { let _ = std::fs::remove_file(one.path()); }
    }
}

fn folder() -> PathBuf { pplay_base::places::cache().join("Shaders") }
/// The card's driver didn't take it, so it is of no use.
pub fn forget(program: &(String, bool)) { let _ = std::fs::remove_file(folder().join(name(&program.0, program.1))); }

/// The bytecode of programs, each with whether it is worked out instead of drawn, in their order. Uses a part of the processor, and only what other things leave. Ends early once nobody
/// wants it any more.
pub fn all(programs: &[(String, bool)], is_wanted: &AtomicBool) -> Result<Vec<Vec<u8>>, String> {
    static TIDY: Once = Once::new();
    let folder = folder();
    TIDY.call_once(|| { let _ = std::fs::create_dir_all(&folder); tidy(&folder) });
    let made: Vec<Mutex<Option<Vec<u8>>>> = programs.iter().map(|(program, is_worked_out)| Mutex::new(known(&folder.join(name(program, *is_worked_out))))).collect();
    let missing: Vec<usize> = (0..made.len()).filter(|at| made[*at].lock().is_ok_and(|made| made.is_none())).collect();
    let (next, problem) = (AtomicUsize::new(0), Mutex::new(None::<String>));
    let work = || {
        // SAFETY: the thread that runs this, which ends after it.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        while let Some(at) = missing.get(next.fetch_add(1, Ordering::Relaxed)) {
            if !is_wanted.load(Ordering::Relaxed) || problem.lock().is_ok_and(|problem| problem.is_some()) { return }
            let (program, is_worked_out) = &programs[*at];
            match translate(program, *is_worked_out).and_then(|source| compile(&source, *is_worked_out)) {
                Ok(code) => { keep(&folder.join(name(program, *is_worked_out)), &code); if let Ok(mut to) = made[*at].lock() { *to = Some(code) } }
                Err(why) => { log::warn!("A shader can't be used: {}", why.trim()); if let Ok(mut problem) = problem.lock() { *problem = Some(WRONG.why.into()) } }
            }
        }
    };
    // The film has to go on meanwhile, and the fans needn't turn up for it.
    let many = std::thread::available_parallelism().map_or(1, |many| many.get() / 2).clamp(1, 4).min(missing.len());
    std::thread::scope(|threads| for _ in 0..many { let _ = std::thread::Builder::new().name("shader compiler".into()).spawn_scoped(threads, work); });
    if let Ok(Some(problem)) = problem.into_inner() { return Err(problem) }
    made.into_iter().map(|made| made.into_inner().ok().flatten().ok_or_else(|| "It wasn’t finished.".to_string())).collect()
}
#[cfg(test)]
pub fn is_known(program: &(String, bool)) -> bool { known(&folder().join(name(&program.0, program.1))).is_some() }
