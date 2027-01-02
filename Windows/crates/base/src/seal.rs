//! Secrets, and what has secrets in it.
//!
//! [`Keychain`] keeps one small secret each, as Apple's does: Windows seals it for the viewer's own account, so a copy of the file says nothing
//! elsewhere. [`Seal`] closes what PPlay itself keeps and what can have the viewer's own keys in it, with a key that is in there.

use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Mutex;

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::hkdf::{HKDF_SHA256, KeyType, Salt};
use ring::rand::{SecureRandom, SystemRandom};

use crate::places;

/// What the system says for itself when it can't keep or open a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// It won't have anything for PPlay later either. Otherwise it may be over in a moment.
    pub is_for_good: bool,
    pub words: String,
}

impl fmt::Display for Problem { fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result { write!(to, "Windows said: {}", self.words) } }
impl std::error::Error for Problem {}

impl From<std::io::Error> for Problem { fn from(problem: std::io::Error) -> Self { Problem { is_for_good: false, words: problem.to_string() } } }

/// Keeps a secret under this name.
pub fn seal(name: &str, secret: &[u8]) -> Result<(), Problem> {
    let file = place(name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let folder = file.parent().unwrap();
        fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    Ok(places::write_whole(&file, &closed(name, secret)?)?)
}

/// `None` if there is nothing, or if what is there isn't for this account, such as after moving to another computer.
pub fn unseal(name: &str) -> Result<Option<Vec<u8>>, Problem> {
    match fs::read(place(name)) {
        Ok(kept) => Ok(opened(name, &kept)),
        Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(None),
        Err(problem) => Err(problem.into()),
    }
}

pub fn forget(name: &str) -> Result<(), Problem> {
    match fs::remove_file(place(name)) { Err(problem) if problem.kind() != ErrorKind::NotFound => Err(problem.into()), _ => Ok(()) }
}

/// Names can have anything in them, and a file can't.
fn place(name: &str) -> PathBuf {
    let file: String = name
        .bytes()
        .map(|byte| if byte.is_ascii_alphanumeric() || b"-_".contains(&byte) { char::from(byte).to_string() } else { format!("%{byte:02x}") })
        .collect();
    places::kept().join("Secrets").join(file)
}

#[cfg(not(windows))]
fn closed(_: &str, secret: &[u8]) -> Result<Vec<u8>, Problem> { Ok(secret.to_vec()) }
#[cfg(not(windows))]
fn opened(_: &str, kept: &[u8]) -> Option<Vec<u8>> { Some(kept.to_vec()) }

/// The name is sealed in with it, so nothing can stand in for something else.
#[cfg(windows)]
fn closed(name: &str, secret: &[u8]) -> Result<Vec<u8>, Problem> {
    use windows::Win32::Security::Cryptography::{CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData};
    use windows::core::PCWSTR;
    let (secret, entropy, mut result) = (blob(secret), blob(name.as_bytes()), Default::default());
    // SAFETY: the blobs point to slices that live longer than the call, which only reads them, and the result is ours to free.
    unsafe { CryptProtectData(&secret, PCWSTR::null(), Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut result) }
        .map_err(|problem| Problem { is_for_good: false, words: problem.message() })?;
    Ok(taken(result))
}

#[cfg(windows)]
fn opened(name: &str, kept: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::{CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};
    let (kept, entropy, mut result) = (blob(kept), blob(name.as_bytes()), Default::default());
    // SAFETY: as above.
    unsafe { CryptUnprotectData(&kept, None, Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut result) }.ok()?;
    Some(taken(result))
}

#[cfg(windows)]
fn blob(bytes: &[u8]) -> windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB {
    windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
}

#[cfg(windows)]
fn taken(blob: windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> Vec<u8> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    if blob.pbData.is_null() { return Vec::new() }
    // SAFETY: Windows made it this long, and gave it to us.
    unsafe {
        let bytes = std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(blob.pbData.cast())));
        bytes
    }
}

/// One secret of PPlay, by what it is for.
#[derive(Clone, Debug)]
pub struct Keychain { name: String }

impl Keychain {
    pub fn new(service: &str, account: &str) -> Keychain { Keychain { name: format!("{service}.{account}") } }
    /// `None` if there is nothing.
    pub fn read(&self) -> Result<Option<Vec<u8>>, Problem> { unseal(&self.name) }
    pub fn keep(&self, secret: &[u8]) -> Result<(), Problem> { seal(&self.name, secret) }
    pub fn remove(&self) -> Result<(), Problem> { forget(&self.name) }
}

/// The key that seals what the core and the app keep: the account's login, the add-ons with the viewer's keys in their links, the library and what was
/// watched.
pub struct CoreKey;

/// Two that both found none would each make one, and what was sealed with the first could never be read again.
static KNOWN: Mutex<Option<Option<Vec<u8>>>> = Mutex::new(None);

impl CoreKey {
    pub fn current() -> Result<Option<Vec<u8>>, Problem> {
        let mut known = KNOWN.lock().unwrap();
        if let Some(known) = &*known { return Ok(known.clone()) }
        let found = CoreKey::in_keychain(&Keychain::new("core", "key"))?;
        *known = Some(found.clone());
        Ok(found)
    }

    /// Makes one if there is none yet. `None` where there is no place for it for good, and the files stay open then. Whatever may be over in a moment is
    /// an error: with another key or none, what is sealed would be taken for damaged.
    pub fn in_keychain(keychain: &Keychain) -> Result<Option<Vec<u8>>, Problem> {
        let found = || {
            if let Some(kept) = keychain.read()? && kept.len() == 32 { return Ok(kept) }
            let mut new = vec![0; 32];
            SystemRandom::new().fill(&mut new).map_err(|_| Problem { is_for_good: false, words: "there is no chance to be had".into() })?;
            keychain.keep(&new)?;
            Ok(new)
        };
        match found() { Ok(key) => Ok(Some(key)), Err(Problem { is_for_good: true, .. }) => Ok(None), Err(problem) => Err(problem) }
    }
}

/// Seals what PPlay itself keeps on the device and what can have the viewer's own keys in it, such as the links that add-ons give. The core seals its
/// files by itself, and both keys come from the one that Windows keeps.
#[derive(Clone)]
pub struct Seal { key: Option<LessSafeKey> }

/// How something sealed begins. What is open is JSON, which doesn't start like this.
const MARK: &[u8] = b"PPlayS1";

struct Bytes32;
impl KeyType for Bytes32 { fn len(&self) -> usize { 32 } }

impl Seal {
    /// - `secret`: what the system keeps. Everything stays open without one.
    pub fn new(secret: Option<&[u8]>) -> Seal {
        let key = secret.and_then(|secret| {
            let mut key = [0; 32];
            Salt::new(HKDF_SHA256, &[]).extract(secret).expand(&[b"PPlay app"], Bytes32).ok()?.fill(&mut key).ok()?;
            Some(LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &key).ok()?))
        });
        Seal { key }
    }

    /// Fails while the key can't be read. Nothing may be written then, or what is there would be lost.
    pub fn current() -> Result<Seal, Problem> { Ok(Seal::new(CoreKey::current()?.as_deref())) }

    pub fn is_open(&self) -> bool { self.key.is_none() }

    pub fn is_sealed(data: &[u8]) -> bool { data.starts_with(MARK) }

    /// - `name`: what it is. It only opens under the same one, so nothing can stand in for something else.
    pub fn close(&self, data: &[u8], name: &str) -> Result<Vec<u8>, Problem> {
        let Some(key) = &self.key else { return Ok(data.to_vec()) };
        let fault = |_| Problem { is_for_good: false, words: "it can't be sealed".into() };
        let mut nonce = [0; NONCE_LEN];
        SystemRandom::new().fill(&mut nonce).map_err(fault)?;
        let begin = MARK.len() + NONCE_LEN;
        let mut closed = Vec::with_capacity(begin + data.len() + CHACHA20_POLY1305.tag_len());
        closed.extend_from_slice(MARK);
        closed.extend_from_slice(&nonce);
        closed.extend_from_slice(data);
        let tag = key.seal_in_place_separate_tag(Nonce::assume_unique_for_key(nonce), Aad::from(name), &mut closed[begin..]).map_err(fault)?;
        closed.extend_from_slice(tag.as_ref());
        Ok(closed)
    }

    /// What was never sealed comes back as it is. `None` for what was sealed with another key, or changed since.
    pub fn open(&self, data: &[u8], name: &str) -> Option<Vec<u8>> {
        if !Seal::is_sealed(data) { return Some(data.to_vec()) }
        let (nonce, sealed) = data[MARK.len()..].split_at_checked(NONCE_LEN)?;
        let mut sealed = sealed.to_vec();
        let length = self.key.as_ref()?.open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, Aad::from(name), &mut sealed).ok()?.len();
        sealed.truncate(length);
        Some(sealed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seal_only_opens_with_its_key_under_its_name() {
        let (seal, other, none) = (Seal::new(Some(&[1; 32])), Seal::new(Some(&[2; 32])), Seal::new(None));
        let words = b"the link";
        let closed = seal.close(words, "a").unwrap();
        assert!(Seal::is_sealed(&closed) && !closed.windows(words.len()).any(|part| part == words));
        assert_ne!(closed, seal.close(words, "a").unwrap(), "nobody sees that two are the same");
        assert_eq!(seal.open(&closed, "a").as_deref(), Some(&words[..]));
        assert_eq!(seal.open(&closed, "b"), None);
        assert!(other.open(&closed, "a").is_none() && none.open(&closed, "a").is_none());
        for length in [7, 10, closed.len() - 1] { assert_eq!(seal.open(&closed[..length], "a"), None) }
        assert_eq!(seal.open(words, "a").as_deref(), Some(&words[..]), "from before it was sealed");
        assert_eq!(none.close(words, "a").unwrap(), words);
    }

    #[test]
    fn a_secret_stays_until_it_is_forgotten() {
        let _alone = crate::tests::own_root();
        let secret = Keychain::new("ratings", "key/of: a viewer");
        assert_eq!(secret.read(), Ok(None));
        secret.keep(b"one").unwrap();
        secret.keep(b"two").unwrap();
        assert_eq!(secret.read().unwrap().as_deref(), Some(&b"two"[..]));
        assert_eq!(Keychain::new("ratings", "other").read(), Ok(None));
        secret.remove().unwrap();
        secret.remove().unwrap();
        assert_eq!(secret.read(), Ok(None));
    }

    #[test]
    fn everybody_gets_the_same_key_at_the_same_time() {
        let _alone = crate::tests::own_root();
        let keys: Vec<_> = (0..16).map(|_| std::thread::spawn(CoreKey::current)).map(|thread| thread.join().unwrap().unwrap()).collect();
        assert!(keys.iter().all(|key| key == &keys[0] && key.as_ref().is_some_and(|key| key.len() == 32)));
        assert_eq!(CoreKey::in_keychain(&Keychain::new("core", "key")).unwrap(), keys[0], "and after the next start");
    }
}
