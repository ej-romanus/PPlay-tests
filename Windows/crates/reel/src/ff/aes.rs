//! Pieces of an HLS stream that are locked with AES-128, as FFmpeg's "crypto" way of reading opens them.

use std::ffi::{c_int, c_void};
use std::ptr::NonNull;

use super::{ffi, BROKEN_DATA, NO_MEMORY, Reads};

// From libavutil/aes.h, which has nothing else.
unsafe extern "C" {
    fn av_aes_alloc() -> *mut c_void;
    fn av_aes_init(aes: *mut c_void, key: *const u8, bits: c_int, decrypt: c_int) -> c_int;
    fn av_aes_crypt(aes: *mut c_void, to: *mut u8, from: *const u8, blocks: c_int, start: *mut u8, decrypt: c_int);
}

const BLOCK: usize = 16;

/// The bytes of a locked piece as they were before.
pub(super) struct Unlocked { from: Box<dyn Reads>, aes: NonNull<c_void>, start: [u8; BLOCK], /// As it came, up to `locked`.
    buffer: Vec<u8>, locked: usize, /// What is open and not yet taken, in `open`.
    open: Vec<u8>, taken: usize, has_ended: bool }
// SAFETY: one owner has the key's memory.
unsafe impl Send for Unlocked {}

impl Unlocked {
    /// - `key`, `start`: in hexadecimal, as FFmpeg hands them on.
    pub fn new(from: Box<dyn Reads>, key: &str, start: &str) -> Result<Unlocked, c_int> {
        let (key, start) = (bytes(key).ok_or(BROKEN_DATA)?, bytes(start).ok_or(BROKEN_DATA)?);
        let aes = NonNull::new(unsafe { av_aes_alloc() }).ok_or(NO_MEMORY)?;
        let made = Unlocked { from, aes, start, buffer: vec![0; 64 << 10], locked: 0, open: Vec::new(), taken: 0, has_ended: false };
        // SAFETY: a key of 128 bits is 16 bytes long.
        unsafe { av_aes_init(made.aes.as_ptr(), key.as_ptr(), 128, 1) };
        Ok(made)
    }
}
impl Drop for Unlocked { fn drop(&mut self) { unsafe { ffi::av_free(self.aes.as_ptr()) } } }

impl Reads for Unlocked {
    fn read(&mut self, into: &mut [u8]) -> Result<usize, c_int> {
        loop {
            if self.taken < self.open.len() {
                let count = into.len().min(self.open.len() - self.taken);
                into[..count].copy_from_slice(&self.open[self.taken..self.taken + count]);
                self.taken += count;
                return Ok(count);
            }
            if self.has_ended { return Ok(0) }
            let count = self.from.read(&mut self.buffer[self.locked..])?;
            self.has_ended = count == 0;
            self.locked += count;
            // The last block says how many bytes at its end aren't real, so it waits until it is known to be the last.
            let whole = self.locked / BLOCK * BLOCK;
            let ready = if self.has_ended { whole } else { whole.saturating_sub(BLOCK) };
            if ready == 0 { if self.has_ended { return Ok(0) } continue }
            self.open.resize(ready, 0);
            // SAFETY: both have room for so many blocks.
            unsafe { av_aes_crypt(self.aes.as_ptr(), self.open.as_mut_ptr(), self.buffer.as_ptr(), (ready / BLOCK) as c_int, self.start.as_mut_ptr(), 1) };
            self.taken = 0;
            self.buffer.copy_within(ready..self.locked, 0);
            self.locked -= ready;
            if self.has_ended && let Some(&more) = self.open.last() && (1..=BLOCK).contains(&(more as usize)) { self.open.truncate(ready - more as usize) }
        }
    }
    // Each piece is read once, from its start.
    fn jump(&mut self, _to: u64) -> Result<(), c_int> { Err(super::NOT_VALID) }
    fn length(&mut self) -> Option<u64> { None }
    fn can_jump(&self) -> bool { false }
}

fn bytes(text: &str) -> Option<[u8; BLOCK]> {
    if text.len() != 2 * BLOCK || !text.is_ascii() { return None }
    let mut all = [0; BLOCK];
    for (place, byte) in all.iter_mut().enumerate() { *byte = u8::from_str_radix(&text[2 * place..2 * place + 2], 16).ok()? }
    Some(all)
}
