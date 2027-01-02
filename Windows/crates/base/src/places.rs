//! Where PPlay keeps its things, and what it carries with it.

use std::borrow::Cow;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};

include!(concat!(env!("OUT_DIR"), "/resources.rs"));

/// Debug builds and tests stay away from what the real app keeps.
const FOLDER: &str = if cfg!(debug_assertions) { "PPlay Debug" } else { "PPlay" };

static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Everything in folders under this one, for tests and the demo.
pub fn use_root(path: &Path) { *ROOT.write().unwrap() = Some(path.to_owned()) }

fn place(name: &str, usual: fn() -> PathBuf) -> PathBuf {
    match &*ROOT.read().unwrap() { Some(root) => root.join(name), None => usual() }
}

/// For what has to stay: the Swift app's Application Support.
pub fn kept() -> PathBuf { place("Kept", || usual().local.join(FOLDER)) }

/// For what can be fetched again.
pub fn cache() -> PathBuf { place("Cache", || if cfg!(windows) { usual().cache.join(FOLDER).join("Cache") } else { usual().cache.join(FOLDER) }) }

/// For what nobody needs after this run.
pub fn temporary() -> PathBuf { place("Temporary", || std::env::temp_dir().join(FOLDER)) }

pub fn logs() -> PathBuf { place("Logs", || usual().local.join(FOLDER).join("Logs")) }

/// The viewer's own folders.
pub fn downloads() -> PathBuf { place("Downloads", || usual().downloads.clone()) }
pub fn videos() -> PathBuf { place("Videos", || usual().videos.clone()) }
pub fn documents() -> PathBuf { place("Documents", || usual().documents.clone()) }

struct Usual { local: PathBuf, cache: PathBuf, downloads: PathBuf, videos: PathBuf, documents: PathBuf }

/// The system is asked once.
fn usual() -> &'static Usual {
    static USUAL: OnceLock<Usual> = OnceLock::new();
    USUAL.get_or_init(ask)
}

#[cfg(windows)]
fn ask() -> Usual {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    use windows::core::GUID;

    let home = std::env::var_os("USERPROFILE").map_or_else(std::env::temp_dir, PathBuf::from);
    let folder = |id: &GUID, otherwise: &str| {
        // SAFETY: Windows gives a text that ends with a zero, which is ours to free, or an error.
        unsafe {
            let Ok(path) = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) else { return home.join(otherwise) };
            let found = <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(path.as_wide());
            CoTaskMemFree(Some(path.0 as _));
            PathBuf::from(found)
        }
    };
    let local = folder(&FOLDERID_LocalAppData, "AppData/Local");
    Usual {
        cache: local.clone(),
        local,
        downloads: folder(&FOLDERID_Downloads, "Downloads"),
        videos: folder(&FOLDERID_Videos, "Videos"),
        documents: folder(&FOLDERID_Documents, "Documents"),
    }
}

#[cfg(not(windows))]
fn ask() -> Usual {
    let home = std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from);
    let folder =
        |name: &str, otherwise: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute()).unwrap_or_else(|| home.join(otherwise));
    Usual {
        local: folder("XDG_DATA_HOME", ".local/share"),
        cache: folder("XDG_CACHE_HOME", ".cache"),
        downloads: folder("XDG_DOWNLOAD_DIR", "Downloads"),
        videos: folder("XDG_VIDEOS_DIR", "Videos"),
        documents: folder("XDG_DOCUMENTS_DIR", "Documents"),
    }
}

/// Writes a file so that there is the one before or the new one, and never half of it, whatever happens meanwhile. Makes the folder if there is none.
/// It waits for the disk, so it belongs on another thread than the window's.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> { write_in(path, bytes, true) }

/// The same for what can be made again: whole for whoever reads it, but after a power cut it may be gone. Spares the disk a round.
pub fn write_lightly(path: &Path, bytes: &[u8]) -> io::Result<()> { write_in(path, bytes, false) }

fn write_in(path: &Path, bytes: &[u8], for_good: bool) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    // A name of its own, for two that write the same at the same time.
    let aside =
        folder.join(format!(".{}-{}-{}", path.file_name().unwrap_or_default().to_string_lossy(), std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let mut file = match fs::File::create(&aside) {
        Err(problem) if problem.kind() == io::ErrorKind::NotFound => { fs::create_dir_all(folder)?; fs::File::create(&aside)? }
        other => other?,
    };
    let written = file.write_all(bytes).and_then(|_| if for_good { file.sync_data() } else { Ok(()) });
    drop(file);
    let done = written.and_then(|_| replace(&aside, path));
    if done.is_err() { let _ = fs::remove_file(&aside); }
    done
}

/// Someone may have the file open for a moment, such as a scanner for viruses. Windows refuses then.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    /// It refuses two at the same time as well.
    static TURN: Mutex<()> = Mutex::new(());
    let once = || { let _turn = cfg!(windows).then(|| TURN.lock()); fs::rename(from, to) };
    for wait in [1, 5, 25, 100] {
        match once() {
            Err(problem) if cfg!(windows) && problem.kind() == io::ErrorKind::PermissionDenied => std::thread::sleep(std::time::Duration::from_millis(wait)),
            other => return other,
        }
    }
    once()
}

/// What the Swift app has in its bundle, such as "People.tsv". It lies in the program, so this costs nothing, and only what is read gets loaded.
pub fn resource(name: &str) -> Option<Cow<'static, [u8]>> {
    FILES.binary_search_by_key(&name, |(name, _)| *name).ok().map(|at| Cow::Borrowed(FILES[at].1))
}

/// The names of all of them.
pub fn resources() -> impl Iterator<Item = &'static str> { FILES.iter().map(|(name, _)| *name) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_whole() {
        let folder = std::env::temp_dir().join(format!("pplay-places-{}", std::process::id()));
        let file = folder.join("a/b.txt");
        write_whole(&file, b"one").unwrap();
        write_whole(&file, b"two").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"two");
        let threads: Vec<_> = (0..8u8)
            .map(|number| {
                let file = file.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        write_lightly(&file, &[number; 5000]).unwrap()
                    }
                })
            })
            .collect();
        for _ in 0..50 {
            let found = fs::read(&file).unwrap();
            assert!(found.len() == 3 || found.len() == 5000 && found.iter().all(|byte| *byte == found[0]))
        }
        for thread in threads {
            thread.join().unwrap()
        }
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1, "nothing is left beside it");
        assert!(write_whole(&folder.join("a"), b"a folder is there").is_err());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_app_carries_its_lists() {
        for name in [
            "People.tsv",
            "Facts.tsv",
            "SearchNames.tsv",
            "Speech.bin",
            "Lines.bin",
            "Taste.bin",
            "TasteTitles.tsv",
            "TasteStart.json",
            "Bungee font.txt",
        ] {
            assert!(resource(name).is_some_and(|bytes| matches!(bytes, Cow::Borrowed(bytes) if bytes.len() > 1000)), "{name}");
        }
        // The public tests are made without this one.
        let recipes = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../App/Player/Look/HDRRecipes.json");
        assert_eq!(resource("HDRRecipes.json").is_some(), std::path::Path::new(recipes).exists());
        assert!(resource("Nothing").is_none() && !resources().any(|name| name.starts_with('.')));
    }
}
