//! What the core remembers between launches: one JSON file per key, sealed if the app has a key for it.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::de::DeserializeOwned;

/// What the files are sealed with. The app keeps it in the Keychain.
pub type Key = [u8; 32];

/// How a sealed file begins. What isn't sealed is JSON, and that never starts like this.
const SEALED: &[u8] = b"PPlay1";
const NONCE: usize = 24;
#[cfg(unix)]
const OWNER_ONLY: u32 = 0o600;

pub struct Storage {
    folder: PathBuf,
    /// The account's login, the links of its add-ons and what was watched are only to be read with
    /// this. Without one the files are open, but only to their owner.
    seal: Option<XChaCha20Poly1305>,
    tickets: AtomicU64,
    /// The newest ticket written for each key. Held while writing, so writes never overlap.
    written: Mutex<HashMap<String, u64>>,
}

/// The order of a save. Taken when the value is captured, not when it is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket(u64);

impl Storage {
    pub fn open(folder: &Path, key: Option<Key>) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let storage = Storage {
            folder: folder.to_owned(),
            seal: key.map(|key| XChaCha20Poly1305::new(&key.into())),
            tickets: AtomicU64::new(1),
            written: Mutex::default(),
        };
        // If this fails, everything can still be read, and the next start tries again.
        let _ = storage.close_up();
        Ok(storage)
    }

    /// Seals what an earlier version left open, and takes away what a crash left half written.
    fn close_up(&self) -> io::Result<()> {
        for file in fs::read_dir(&self.folder)? {
            let path = file?.path();
            let ending = path.extension().and_then(|ending| ending.to_str());
            if ending == Some("new") {
                fs::remove_file(&path)?;
            }
            let (Some("json"), Some(key)) = (ending, path.file_stem().and_then(|key| key.to_str()))
            else {
                continue;
            };
            owner_only(&path)?;
            if self.seal.is_none() {
                continue;
            }
            let bytes = fs::read(&path)?;
            if !bytes.starts_with(SEALED) {
                self.replace(&path, &self.sealed(key, &bytes)?)?;
            }
        }
        Ok(())
    }

    fn sealed<'a>(&self, key: &str, bytes: &'a [u8]) -> io::Result<Cow<'a, [u8]>> {
        let Some(seal) = &self.seal else { return Ok(Cow::Borrowed(bytes)) };
        let mut nonce = [0; NONCE];
        getrandom::fill(&mut nonce).map_err(io::Error::other)?;
        // With its key's name, so that no file can stand in for another.
        let payload = Payload { msg: bytes, aad: key.as_bytes() };
        let closed = seal.encrypt(&XNonce::from(nonce), payload).map_err(io::Error::other)?;
        Ok(Cow::Owned([SEALED, &nonce, &closed].concat()))
    }

    /// `None` for what was sealed with another key, or changed since.
    fn unsealed<'a>(&self, key: &str, bytes: &'a [u8]) -> Option<Cow<'a, [u8]>> {
        let Some(rest) = bytes.strip_prefix(SEALED) else { return Some(Cow::Borrowed(bytes)) };
        let (nonce, closed) = rest.split_first_chunk::<NONCE>()?;
        let payload = Payload { msg: closed, aad: key.as_bytes() };
        self.seal.as_ref()?.decrypt(&XNonce::from(*nonce), payload).ok().map(Cow::Owned)
    }

    /// Reads a value. A damaged file is set aside and reads as nothing, because the account
    /// brings its contents back, and so is one that was sealed with another key. Any other failure is an error, so nothing overwrites a file
    /// that is only out of reach for now, such as before the first unlock after a restart.
    pub fn read<T: DeserializeOwned>(&self, key: &str) -> io::Result<Option<T>> {
        let path = self.path(key)?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let open = self.unsealed(key, &bytes);
        match open.and_then(|open| serde_json::from_slice(&open).ok()) {
            Some(value) => Ok(Some(value)),
            None => {
                fs::rename(&path, path.with_extension("damaged"))?;
                Ok(None)
            }
        }
    }

    pub fn ticket(&self) -> Ticket {
        Ticket(self.tickets.fetch_add(1, Ordering::Relaxed))
    }

    /// Writes a value, or removes it. Does nothing if a newer save got there first.
    pub fn write(&self, key: &str, value: Option<&[u8]>, ticket: Ticket) -> io::Result<()> {
        let path = self.path(key)?;
        let mut written = self.written.lock().unwrap_or_else(|held| held.into_inner());
        if written.get(key).is_some_and(|newest| *newest > ticket.0) {
            return Ok(());
        }
        match value {
            Some(bytes) => self.replace(&path, &self.sealed(key, bytes)?)?,
            None => match fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => {}
            },
        }
        written.insert(key.to_owned(), ticket.0);
        Ok(())
    }

    /// Written beside the old file and swapped in, so a crash leaves one or the other.
    fn replace(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let beside = path.with_extension("new");
        let mut file = open_owner_only(&beside)?;
        file.write_all(bytes)?;
        in_order(&file)?;
        drop(file);
        fs::rename(&beside, path)
    }

    fn path(&self, key: &str) -> io::Result<PathBuf> {
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
        if key.is_empty() || !key.bytes().all(plain) {
            return Err(io::Error::new(ErrorKind::InvalidInput, "not a storage key"));
        }
        Ok(self.folder.join(key).with_extension("json"))
    }
}

/// Closes a file to everybody else. Windows does that with the folder: what is in a user's own
/// application data is closed to others already.
#[cfg(unix)]
fn owner_only(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(OWNER_ONLY))
}

#[cfg(not(unix))]
fn owner_only(_: &Path) -> io::Result<()> {
    Ok(())
}

/// An empty file to write to, closed to others from its first moment on.
fn open_owner_only(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, OWNER_ONLY);
    options.open(path)
}

/// Makes sure the contents reach the disk before the new name does. Apple's barrier does that
/// without emptying the disk's cache, which would cost tens of milliseconds for every save.
#[cfg(target_vendor = "apple")]
fn in_order(file: &fs::File) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    match unsafe { libc::fcntl(file.as_raw_fd(), libc::F_BARRIERFSYNC) } {
        -1 => file.sync_data(),
        _ => Ok(()),
    }
}

#[cfg(not(target_vendor = "apple"))]
fn in_order(file: &fs::File) -> io::Result<()> {
    file.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn a_value_comes_back_after_a_restart() {
        let folder = folder();
        let storage = Storage::open(folder.path(), None).unwrap();
        storage.write("library", Some(b"[1,2]"), storage.ticket()).unwrap();

        let storage = Storage::open(folder.path(), None).unwrap();
        assert_eq!(storage.read::<Vec<u8>>("library").unwrap(), Some(vec![1, 2]));
        storage.write("library", None, storage.ticket()).unwrap();
        assert_eq!(storage.read::<Vec<u8>>("library").unwrap(), None);
        storage.write("library", None, storage.ticket()).unwrap();
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let folder = folder();
        let storage = Storage::open(folder.path(), None).unwrap();
        fs::write(folder.path().join("library.json"), b"[1,2").unwrap();

        assert_eq!(storage.read::<Vec<u8>>("library").unwrap(), None);
        assert_eq!(fs::read(folder.path().join("library.damaged")).unwrap(), b"[1,2");
        assert!(!folder.path().join("library.json").exists());
    }

    #[test]
    fn a_file_out_of_reach_is_an_error() {
        let folder = folder();
        let storage = Storage::open(folder.path(), None).unwrap();
        // A folder in the file's place can't be read as a file, whoever runs the test.
        fs::create_dir(folder.path().join("library.json")).unwrap();

        assert!(storage.read::<Vec<u8>>("library").is_err());
        assert!(folder.path().join("library.json").exists());
    }

    #[test]
    fn an_older_save_never_replaces_a_newer_one() {
        let folder = folder();
        let storage = Storage::open(folder.path(), None).unwrap();
        let (older, newer) = (storage.ticket(), storage.ticket());
        storage.write("profile", Some(b"2"), newer).unwrap();
        storage.write("profile", Some(b"1"), older).unwrap();
        storage.write("profile", None, older).unwrap();

        assert_eq!(storage.read::<u8>("profile").unwrap(), Some(2));
    }

    #[test]
    fn a_key_cannot_leave_the_folder() {
        let folder = folder();
        let storage = Storage::open(folder.path(), None).unwrap();
        for key in ["", "../profile", "a/b", "."] {
            assert!(storage.write(key, Some(b"1"), storage.ticket()).is_err(), "{key}");
        }
    }

    const KEY: Option<Key> = Some([7; 32]);

    #[test]
    fn a_sealed_value_shows_nothing_and_comes_back() {
        let folder = folder();
        let storage = Storage::open(folder.path(), KEY).unwrap();
        storage.write("profile", Some(br#""the login""#), storage.ticket()).unwrap();

        let file = fs::read(folder.path().join("profile.json")).unwrap();
        assert!(!file.windows(5).any(|part| part == b"login"));
        let storage = Storage::open(folder.path(), KEY).unwrap();
        assert_eq!(storage.read::<String>("profile").unwrap(), Some("the login".to_owned()));
    }

    #[test]
    fn what_an_earlier_version_left_open_is_sealed_at_the_next_start() {
        let folder = folder();
        let storage = Storage::open(folder.path(), None).unwrap();
        storage.write("profile", Some(br#""the login""#), storage.ticket()).unwrap();
        fs::write(folder.path().join("library.new"), b"the login").unwrap();

        let storage = Storage::open(folder.path(), KEY).unwrap();
        for file in fs::read_dir(folder.path()).unwrap() {
            let file = fs::read(file.unwrap().path()).unwrap();
            assert!(!file.windows(5).any(|part| part == b"login"));
        }
        assert_eq!(storage.read::<String>("profile").unwrap(), Some("the login".to_owned()));
    }

    #[test]
    fn a_sealed_file_only_opens_with_its_key_and_in_its_place() {
        for key in [None, Some([8; 32])] {
            let folder = folder();
            let storage = Storage::open(folder.path(), KEY).unwrap();
            storage.write("profile", Some(b"1"), storage.ticket()).unwrap();
            let storage = Storage::open(folder.path(), key).unwrap();
            assert_eq!(storage.read::<u8>("profile").unwrap(), None);
            assert!(folder.path().join("profile.damaged").exists());
        }
        let folder = folder();
        let storage = Storage::open(folder.path(), KEY).unwrap();
        storage.write("profile", Some(b"1"), storage.ticket()).unwrap();
        fs::rename(folder.path().join("profile.json"), folder.path().join("library.json")).unwrap();
        assert_eq!(storage.read::<u8>("library").unwrap(), None);
    }

    #[test]
    fn a_sealed_file_that_was_cut_short_is_set_aside() {
        let folder = folder();
        let storage = Storage::open(folder.path(), KEY).unwrap();
        storage.write("library", Some(b"[1,2]"), storage.ticket()).unwrap();
        let file = folder.path().join("library.json");
        let whole = fs::read(&file).unwrap();
        for length in [SEALED.len(), SEALED.len() + 3, whole.len() - 1] {
            fs::write(&file, &whole[..length]).unwrap();
            assert_eq!(storage.read::<Vec<u8>>("library").unwrap(), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_a_file() {
        use std::os::unix::fs::PermissionsExt;

        let folder = folder();
        let file = folder.path().join("profile.json");
        fs::write(&file, b"1").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        let mode = || fs::metadata(&file).unwrap().permissions().mode() & 0o777;

        let storage = Storage::open(folder.path(), None).unwrap();
        assert_eq!(mode(), 0o600);
        storage.write("profile", Some(b"2"), storage.ticket()).unwrap();
        assert_eq!(mode(), 0o600);
    }
}
