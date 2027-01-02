//! The engine itself: `pptorrent.dll`, made from Libraries/Torrents by scripts/torrents.sh. `PPTorrent.h` describes its functions.

use std::ffi::{CStr, CString, c_char};
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What an engine for torrents can do. One that is written in Rust could take the place of the library here. Called on one thread, never the window's.
pub trait Machine: Send + Sync {
    /// Starts it with a [`TorrentConfig`](crate::TorrentConfig)'s text, and gives the port of its server on this PC. While it runs, it gives the
    /// port that it has. An error is for viewers if it is a sentence.
    fn start(&self, config: &str) -> Result<u16, String>;
    /// Ends every film and connection. What is complete stays on the disk. Does nothing if it isn't running.
    fn stop(&self);
    /// How many bytes a second others may get, or nothing below 0.
    fn set_upload(&self, bytes_per_second: i64);
}

struct Functions {
    start: unsafe extern "C" fn(*const c_char, *mut *mut c_char) -> i32,
    stop: unsafe extern "C" fn(),
    set_upload: unsafe extern "C" fn(i64),
    free: unsafe extern "C" fn(*mut c_char),
}

/// The library is loaded with the first start. It can never be unloaded, nor may there be two of them in one app.
#[derive(Default)]
pub struct Library;

static FUNCTIONS: OnceLock<Functions> = OnceLock::new();

impl Library {
    const NAME: &str = if cfg!(windows) { "pptorrent.dll" } else { "libpptorrent.so" };

    /// With its whole path, or a file of that name in some other folder could be taken.
    fn places() -> Vec<PathBuf> {
        let mut places = Vec::new();
        if let Some(folder) = std::env::current_exe().ok().as_deref().and_then(Path::parent) { places.push(folder.join(Self::NAME)) }
        // Where scripts/torrents.sh puts it, and for tests of others where the system looks.
        if cfg!(debug_assertions) {
            let media = std::env::var_os("PPLAY_MEDIA").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join("media")));
            if let Some(media) = media { places.push(media.join(if cfg!(windows) { "windows/bin" } else { "linux/lib" }).join(Self::NAME)) }
            if cfg!(unix) { places.extend(std::env::split_paths(&std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default()).map(|folder| folder.join(Self::NAME))) }
        }
        places
    }

    /// One that isn't there may come back, as when a virus scanner let it go again. So the next start looks anew.
    fn functions() -> Result<&'static Functions, String> {
        if let Some(had) = FUNCTIONS.get() { return Ok(had) }
        let Some(path) = Self::places().into_iter().find(|path| path.is_file()) else { return Err(format!("{} is missing", Self::NAME)) };
        // SAFETY: the library is our own, and what runs as it is loaded only starts Go. The types are those of PPTorrent.h, and the build of the library
        // fails if it has others. It is never unloaded, so its functions last as long as the app.
        let found = unsafe {
            let library = ManuallyDrop::new(libloading::Library::new(&path).map_err(|problem| problem.to_string())?);
            let say = |problem: libloading::Error| problem.to_string();
            Functions {
                start: *library.get(b"PPTorrentStart\0").map_err(say)?,
                stop: *library.get(b"PPTorrentStop\0").map_err(say)?,
                set_upload: *library.get(b"PPTorrentSetUpload\0").map_err(say)?,
                free: *library.get(b"PPTorrentFree\0").map_err(say)?,
            }
        };
        Ok(FUNCTIONS.get_or_init(|| found))
    }
}

impl Machine for Library {
    fn start(&self, config: &str) -> Result<u16, String> {
        let functions = Self::functions()?;
        let config = CString::new(config).map_err(|problem| problem.to_string())?;
        let mut problem: *mut c_char = std::ptr::null_mut();
        // SAFETY: both pointers hold for the call. The message is a text that ends with 0 and is given back with the library's own function, once.
        unsafe {
            let port = (functions.start)(config.as_ptr(), &mut problem);
            let reason = (!problem.is_null()).then(|| {
                let reason = CStr::from_ptr(problem).to_string_lossy().into_owned();
                (functions.free)(problem);
                reason
            });
            u16::try_from(port).ok().filter(|port| *port > 0).ok_or(reason.unwrap_or_default())
        }
    }

    // SAFETY of both: they take no pointers, and may be called at any time.
    fn stop(&self) { if let Some(functions) = FUNCTIONS.get() { unsafe { (functions.stop)() } } }
    fn set_upload(&self, bytes_per_second: i64) { if let Some(functions) = FUNCTIONS.get() { unsafe { (functions.set_upload)(bytes_per_second) } } }
}

/// How many bytes the app may still write where this folder is.
pub(crate) fn free_space(folder: &Path) -> Option<i64> {
    #[cfg(windows)]
    {
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let mut free = 0u64;
        // SAFETY: the path and the number hold for the call.
        unsafe { GetDiskFreeSpaceExW(&windows::core::HSTRING::from(folder), Some(&mut free), None, None) }.ok()?;
        Some(i64::try_from(free).unwrap_or(i64::MAX))
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = CString::new(folder.as_os_str().as_bytes()).ok()?;
        // SAFETY: the path and the values hold for the call, and all zeros are fine for values that are only written.
        let found = unsafe {
            let mut found: libc::statvfs = std::mem::zeroed();
            (libc::statvfs(path.as_ptr(), &mut found) == 0).then_some(found)?
        };
        Some(i64::try_from(found.f_bavail as u64 * found.f_frsize as u64).unwrap_or(i64::MAX))
    }
}
