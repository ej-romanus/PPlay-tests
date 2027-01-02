//! Films on this computer, read ahead by a thread of their own: a disk may have to begin to turn first, and one in the network can hang.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime};

use pplay_base::net::Bytes;
use pplay_reel::Fault;

use crate::store::Store;

/// So much is read at once.
const PIECE: u64 = 1 << 20;
/// A file that changed no longer ago than this may still be written.
const FRESH: Duration = Duration::from_secs(8);

#[derive(Clone)]
pub(crate) struct Disk { file: Arc<File>, jobs: Sender<(Weak<Store>, u32)> }

pub(crate) enum Grows { To(u64), /// Not now, but somebody may still be writing it.
    Maybe, No }

impl Disk {
    pub fn open(path: &Path) -> Result<Disk, Fault> {
        let file = File::open(path).map_err(|problem| Fault::Unreadable(problem.to_string()))?;
        if !file.metadata().is_ok_and(|about| about.is_file()) { return Err(Fault::Unreadable("this isn’t a file".into())) }
        let (jobs, next) = channel();
        let file = Arc::new(file);
        let mine = file.clone();
        std::thread::Builder::new().name("film file".into()).spawn(move || work(&mine, next)).map_err(|problem| Fault::Other(problem.to_string()))?;
        Ok(Disk { file, jobs })
    }
    pub fn length(&self) -> u64 { self.file.metadata().map_or(0, |about| about.len()) }
    /// What lies beyond what was the end until now.
    pub fn grows(&self, length: u64) -> Grows {
        let Ok(about) = self.file.metadata() else { return Grows::No };
        if about.len() > length { return Grows::To(about.len()) }
        let age = about.modified().ok().and_then(|when| SystemTime::now().duration_since(when).ok());
        if age.is_some_and(|age| age < FRESH) { Grows::Maybe } else { Grows::No }
    }
    pub fn ask(&self, store: Weak<Store>, id: u32) { let _ = self.jobs.send((store, id)); }
}

/// Ends with the last sender, which the store has.
fn work(file: &File, jobs: Receiver<(Weak<Store>, u32)>) {
    for (store, id) in jobs {
        loop {
            // Held only for a moment: whoever closes the film doesn't wait for a disk.
            let Some(wanted) = store.upgrade().and_then(|store| store.wanted(id)) else { break };
            let size = wanted.to.map_or(PIECE, |to| (to - wanted.from).min(PIECE)) as usize;
            let mut bytes = vec![0; size];
            let came = read_at(file, &mut bytes, wanted.from);
            let Some(store) = store.upgrade() else { break };
            match came {
                Ok(0) => { store.ends(id, None); break }
                Ok(count) => { bytes.truncate(count); if !store.brings(id, Bytes::from(bytes)) { break } }
                Err(problem) => { store.ends(id, Some(Fault::Other(problem.to_string()))); break }
            }
        }
    }
}

#[cfg(unix)]
pub(crate) fn read_at(file: &File, into: &mut [u8], at: u64) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    loop { match file.read_at(into, at) { Err(problem) if problem.kind() == io::ErrorKind::Interrupted => {} result => return result } }
}
#[cfg(windows)]
pub(crate) fn read_at(file: &File, into: &mut [u8], at: u64) -> io::Result<usize> { std::os::windows::fs::FileExt::seek_read(file, into, at) }

pub(crate) fn write_at(file: &File, mut bytes: &[u8], mut at: u64) -> io::Result<()> {
    while !bytes.is_empty() {
        #[cfg(unix)]
        let count = std::os::unix::fs::FileExt::write_at(file, bytes, at)?;
        #[cfg(windows)]
        let count = std::os::windows::fs::FileExt::seek_write(file, bytes, at)?;
        if count == 0 { return Err(io::ErrorKind::WriteZero.into()) }
        (bytes, at) = (&bytes[count..], at + count as u64);
    }
    Ok(())
}

/// A file that nobody else can see, and of which nothing is left, whatever happens. `None` if the disk has no room for it.
pub(crate) fn scratch(size: u64) -> Option<File> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let folder = pplay_base::places::temporary();
    if free(&folder).is_some_and(|free| size > free / 2) { return None }
    std::fs::create_dir_all(&folder).ok()?;
    let path: PathBuf = folder.join(format!("film-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_DELETE_ON_CLOSE, and FILE_ATTRIBUTE_TEMPORARY: Windows keeps it in memory as long as it can
        options.custom_flags(0x0400_0000).attributes(0x100).share_mode(0);
    }
    let file = options.open(&path).ok()?;
    #[cfg(unix)]
    let _ = std::fs::remove_file(&path);
    Some(file)
}

#[cfg(windows)]
fn free(folder: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;
    let mut free = 0;
    // SAFETY: the text and the number outlive the call.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder.as_os_str()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}
#[cfg(not(windows))]
fn free(_: &Path) -> Option<u64> { None }
