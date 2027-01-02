//! What was made lately, by what it was made of.

use hashbrown::HashTable;

/// Holds between `most` and twice as many things. What was not asked for during the time in which `most` new ones came is let go,
/// without keeping an order of everything.
pub struct Kept<T> { young: HashTable<(u64, T)>, old: HashTable<(u64, T)>, most: usize }

impl<T> Kept<T> {
    pub fn new(most: usize) -> Kept<T> { Kept { young: HashTable::with_capacity(most), old: HashTable::new(), most } }

    pub fn get(&mut self, hash: u64, mut is_it: impl FnMut(&T) -> bool) -> Option<&mut T> {
        let same = |one: &(u64, T)| one.0 == hash;
        // Looked up twice where it is found, because the borrow checker can't see that the first one ended.
        if self.young.find(hash, |one| same(one) && is_it(&one.1)).is_none() {
            let (one, _) = self.old.find_entry(hash, |one| same(one) && is_it(&one.1)).ok()?.remove();
            self.add(hash, one.1);
        }
        self.young.find_mut(hash, |one| same(one) && is_it(&one.1)).map(|one| &mut one.1)
    }

    pub fn add(&mut self, hash: u64, one: T) {
        if self.young.len() >= self.most {
            std::mem::swap(&mut self.young, &mut self.old);
            self.young.clear();
        }
        self.young.insert_unique(hash, (hash, one), |one| one.0);
    }

    pub fn clear(&mut self) { self.young.clear(); self.old.clear(); }

    #[cfg(test)]
    pub fn len(&self) -> usize { self.young.len() + self.old.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_used_stays_and_the_rest_goes() {
        let mut kept = Kept::new(10);
        for number in 0..100_u64 {
            kept.add(number, number);
            assert_eq!(kept.get(0, |one| *one == 0).copied(), Some(0));
            assert!(kept.len() <= 20);
        }
        assert!(kept.get(50, |one| *one == 50).is_none());
        assert_eq!(kept.get(99, |one| *one == 99).copied(), Some(99));
    }
}
