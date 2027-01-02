//! What was made, as long as there is room for it.

use std::hash::{BuildHasher, Hash};

use hashbrown::HashTable;
use rustc_hash::FxBuildHasher;

const NONE: u32 = u32::MAX;

struct Held<K, V> { key: K, hash: u64, value: V, bytes: usize, before: u32, after: u32 }

/// Keeps what was asked for last, up to so many bytes. Asking doesn't need a key of its own, only what one is made of.
pub struct Memory<K, V> {
    table: HashTable<u32>,
    held: Vec<Option<Held<K, V>>>,
    free: Vec<u32>,
    /// What was asked for last, and longest ago.
    first: u32,
    last: u32,
    bytes: usize,
    most: usize,
}

pub fn hash(key: &impl Hash) -> u64 { FxBuildHasher.hash_one(key) }

impl<K, V: Clone> Memory<K, V> {
    pub fn new(most: usize) -> Memory<K, V> { Memory { table: HashTable::new(), held: Vec::new(), free: Vec::new(), first: NONE, last: NONE, bytes: 0, most } }

    pub fn bytes(&self) -> usize { self.bytes }

    /// - `hash`: as it was when it was put here.
    pub fn get(&mut self, hash: u64, is_it: impl Fn(&K) -> bool) -> Option<V> {
        let held = &self.held;
        let at = *self.table.find(hash, |at| held[*at as usize].as_ref().is_some_and(|held| held.hash == hash && is_it(&held.key)))?;
        if self.first != at {
            self.take_out(at);
            self.put_first(at);
        }
        self.held[at as usize].as_ref().map(|held| held.value.clone())
    }

    /// Gives back what had to go, so that it can go somewhere where nobody waits.
    #[must_use]
    pub fn put(&mut self, hash: u64, key: K, value: V, bytes: usize) -> Vec<V> where K: PartialEq {
        let mut gone = Vec::new();
        let held = &self.held;
        if let Some(at) = self.table.find(hash, |at| held[*at as usize].as_ref().is_some_and(|held| held.hash == hash && held.key == key))
            .copied() { gone.extend(self.remove(at)) }
        self.bytes += bytes;
        let new = Some(Held { key, hash, value, bytes, before: NONE, after: NONE });
        let at = match self.free.pop() { Some(at) => { self.held[at as usize] = new; at } None => { self.held.push(new); self.held.len() as u32 - 1 } };
        let held = &self.held;
        self.table.insert_unique(hash, at, |at| held[*at as usize].as_ref().map_or(0, |held| held.hash));
        self.put_first(at);
        while self.bytes > self.most && self.last != NONE { gone.extend(self.remove(self.last)) }
        gone
    }

    #[must_use]
    pub fn clear(&mut self) -> Vec<V> {
        let all = std::mem::replace(self, Memory::new(self.most));
        all.held.into_iter().flatten().map(|held| held.value).collect()
    }

    fn remove(&mut self, at: u32) -> Option<V> {
        self.take_out(at);
        let held = self.held[at as usize].take()?;
        if let Ok(place) = self.table.find_entry(held.hash, |other| *other == at) { place.remove(); }
        self.free.push(at);
        self.bytes -= held.bytes;
        Some(held.value)
    }

    fn take_out(&mut self, at: u32) {
        let Some((before, after)) = self.held[at as usize].as_ref().map(|held| (held.before, held.after)) else { return };
        match self.held.get_mut(before as usize).and_then(Option::as_mut) { Some(held) => held.after = after, None => self.first = after }
        match self.held.get_mut(after as usize).and_then(Option::as_mut) { Some(held) => held.before = before, None => self.last = before }
    }

    fn put_first(&mut self, at: u32) {
        let next = self.first;
        if let Some(held) = &mut self.held[at as usize] { (held.before, held.after) = (NONE, next) }
        match self.held.get_mut(next as usize).and_then(Option::as_mut) { Some(held) => held.before = at, None => self.last = at }
        self.first = at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_asked_for_longest_ago_goes_first() {
        let mut memory = Memory::new(30);
        for number in 0..3 { assert!(memory.put(hash(&number), number, number * 10, 10).is_empty()); }
        assert_eq!(memory.get(hash(&0), |key| *key == 0), Some(0));
        assert_eq!(memory.put(hash(&3), 3, 30, 10), [10]);
        assert_eq!(memory.get(hash(&1), |key| *key == 1), None);
        assert_eq!(memory.put(hash(&4), 4, 40, 25), [20, 0, 30]);
        assert_eq!(memory.bytes(), 25);
        // The same again takes its own place.
        assert_eq!(memory.put(hash(&4), 4, 41, 5), [40]);
        assert_eq!((memory.bytes(), memory.get(hash(&4), |key| *key == 4)), (5, Some(41)));
        // One that is too large for everything isn't kept.
        assert_eq!(memory.put(hash(&5), 5, 50, 31), [41, 50]);
        assert_eq!(memory.bytes(), 0);
        for number in 0..100 { let _ = memory.put(hash(&number), number, number, 1); }
        assert_eq!((memory.bytes(), memory.clear().len(), memory.bytes()), (30, 30, 0));
    }
}
