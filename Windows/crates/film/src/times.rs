//! Which moment of the film lies where in its file, for saying how much of it is here.

use pplay_reel::Seconds;

#[derive(Default)]
pub(crate) struct Times { /// Places that are known, in order, both ways.
    known: Vec<(u64, Seconds)>, length: Seconds }

impl Times {
    pub fn set(&mut self, mut known: Vec<(u64, Seconds)>, length: Seconds) {
        known.sort_unstable_by_key(|(byte, _)| *byte);
        known.dedup_by(|next, before| next.0 == before.0 || next.1 <= before.1);
        (self.known, self.length) = (known, length);
    }
    /// A place that went by. Only where nothing lists them, and no more than one for each few seconds.
    pub fn learn(&mut self, byte: u64, time: Seconds) {
        let place = self.known.partition_point(|(known, _)| *known <= byte);
        let far = |other: Option<&(u64, Seconds)>, is_later: bool| other.is_none_or(|(_, known)| if is_later { known - time > 5.0 } else {
            time - known > 5.0 });
        if far(place.checked_sub(1).and_then(|before| self.known.get(before)), false)
            && far(self.known.get(place), true) { self.known.insert(place, (byte, time)) }
    }
    /// - `size`: of the file, if anybody knows.
    pub fn at(&self, byte: u64, size: Option<u64>) -> Seconds {
        if size.is_some_and(|size| byte >= size) { return self.length }
        let place = self.known.partition_point(|(known, _)| *known <= byte);
        let (from, start) = if place > 0 { self.known[place - 1] } else { (0, 0.0) };
        let (to, end) = match (self.known.get(place), size) { (Some(next), _) => *next, (None, Some(size)) => (size, self.length), _ => return start };
        if to <= from { start } else { start + (end - start).max(0.0) * (byte - from) as f64 / (to - from) as f64 }
    }
}

#[test]
fn between_two_places_it_is_as_far_as_the_bytes_are() {
    let mut times = Times::default();
    times.set(vec![(1000, 10.0), (100, 0.0), (1000, 11.0), (900, 50.0)], 100.0);
    assert_eq!(times.at(50, Some(2000)), 0.0);
    assert_eq!(times.at(500, Some(2000)), 25.0);
    assert_eq!(times.at(2000, Some(2000)), 100.0);
    times.set(vec![], 100.0);
    assert_eq!(times.at(500, Some(2000)), 25.0);
    times.learn(1000, 80.0);
    times.learn(1001, 81.0);
    assert_eq!(times.at(1500, Some(2000)), 90.0);
}
