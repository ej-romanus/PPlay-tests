//! Sound from the thread that makes it to the one that the device wakes. Neither ever waits for the other.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// One thread writes and one reads. Its size is a whole number of frames, so that none is cut where it goes around.
pub(crate) struct Ring { slots: Box<[UnsafeCell<f32>]>, written: AtomicU64, read: AtomicU64 }
// SAFETY: a slot belongs to the writer from `read + len` on and to the reader up to `written`. Each says so after it is done with it.
unsafe impl Send for Ring {}
unsafe impl Sync for Ring {}
impl Ring {
    pub fn new(frames: usize, wide: usize) -> Ring {
        Ring { slots: (0..frames.max(1) * wide.max(1)).map(|_| UnsafeCell::new(0.0)).collect(), written: AtomicU64::new(0), read: AtomicU64::new(0) }
    }
    pub fn len(&self) -> usize {
        self.written.load(Ordering::Acquire).saturating_sub(self.read.load(Ordering::Acquire)) as usize
    }
    /// What has no room is left out. Nobody writes more than there is.
    pub fn write(&self, x: &[f32]) -> usize {
        let written = self.written.load(Ordering::Relaxed);
        let count = x.len().min(self.slots.len() - self.len());
        let first = (written % self.slots.len() as u64) as usize;
        let until_end = count.min(self.slots.len() - first);
        // SAFETY: these slots are the writer's until `written` goes past them.
        unsafe {
            let to = self.slots.as_ptr().cast::<f32>().cast_mut();
            std::ptr::copy_nonoverlapping(x.as_ptr(), to.add(first), until_end);
            std::ptr::copy_nonoverlapping(x.as_ptr().add(until_end), to, count - until_end);
        }
        self.written.store(written + count as u64, Ordering::Release);
        count
    }
    /// The next `count` at most, in two parts where it goes around. They are the reader's until [`Ring::release`].
    pub fn next(&self, count: usize) -> (&[f32], &[f32]) {
        let read = self.read.load(Ordering::Relaxed);
        let count = count.min(self.len());
        let first = (read % self.slots.len() as u64) as usize;
        let until_end = count.min(self.slots.len() - first);
        // SAFETY: nobody writes to them before they are released.
        unsafe {
            let from = self.slots.as_ptr().cast::<f32>();
            (std::slice::from_raw_parts(from.add(first), until_end), std::slice::from_raw_parts(from, count - until_end))
        }
    }
    pub fn release(&self, count: usize) { self.read.fetch_add(count as u64, Ordering::Release); }
    pub fn read(&self) -> u64 { self.read.load(Ordering::Acquire) }
}

/// Two numbers that belong together, from one thread to all others.
#[derive(Default)]
pub(crate) struct Pair { turn: AtomicU32, a: AtomicU64, b: AtomicU64 }
impl Pair {
    pub fn set(&self, a: u64, b: u64) {
        let turn = self.turn.load(Ordering::Relaxed);
        self.turn.store(turn.wrapping_add(1), Ordering::Relaxed);
        std::sync::atomic::fence(Ordering::Release);
        self.a.store(a, Ordering::Relaxed);
        self.b.store(b, Ordering::Relaxed);
        self.turn.store(turn.wrapping_add(2), Ordering::Release);
    }
    pub fn get(&self) -> (u64, u64) {
        loop {
            let turn = self.turn.load(Ordering::Acquire);
            let both = (self.a.load(Ordering::Relaxed), self.b.load(Ordering::Relaxed));
            std::sync::atomic::fence(Ordering::Acquire);
            if turn & 1 == 0 && self.turn.load(Ordering::Relaxed) == turn { return both }
            std::hint::spin_loop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_arrives_in_order() {
        let ring = std::sync::Arc::new(Ring::new(1000, 1));
        let writer = ring.clone();
        let other = std::thread::spawn(move || {
            let mut next = 0u32;
            while next < 2_000_000 {
                let part: Vec<f32> = (next..next + 333).map(|v| (v % 100_000) as f32).collect();
                next += writer.write(&part) as u32;
                if writer.len() > 700 { std::thread::yield_now() }
            }
            next
        });
        let mut seen = 0u32;
        loop {
            let is_over = other.is_finished();
            let (a, b) = ring.next(257);
            for v in a.iter().chain(b) { assert_eq!(*v, (seen % 100_000) as f32); seen += 1 }
            let count = a.len() + b.len();
            ring.release(count);
            if count == 0 && is_over { break }
        }
        assert_eq!(seen, other.join().unwrap());
    }
}
