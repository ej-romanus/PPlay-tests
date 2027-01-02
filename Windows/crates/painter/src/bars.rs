//! The black above and below a film, or beside it, which some films carry in their pictures (BlackBars.swift). The graphics card counts what is lit in every row and column, and this
//! says what that means.

/// How much of a picture is black at each side, as a part of it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Bars { pub top: f64, pub bottom: f64, pub left: f64, pub right: f64 }

/// How many dots of each line are looked at.
pub const ACROSS: u32 = 160;

impl Bars {
    pub const NOTHING: Bars = Bars { top: 0.0, bottom: 0.0, left: 0.0, right: 0.0 };
    /// Of a picture of so many dots. `lit` has a number for each row and then for each column: how many of its dots aren't black, and in the upper half how many clearly aren't.
    /// `None` where it is too dark to tell.
    pub fn of(lit: &[u32], (wide, high): (usize, usize)) -> Option<Bars> {
        if wide < 64 || high < 64 || lit.len() < wide + high { return None }
        let (rows, columns) = lit[..wide + high].split_at(high);
        // How many black lines there are from an edge on. The film has to begin along most of the line where they end, or it is only something bright on a black picture, such as a
        // title.
        let bar = |count: usize, line: &dyn Fn(usize) -> u32| {
            let much = |at: usize| f64::from(line(at) & 0xffff) / f64::from(ACROSS);
            let first = (0..count * 2 / 5).find(|at| much(*at) > 0.02)?;
            if first <= 2 { return Some(0) }
            (first..first + 5).any(|at| much(at) > 0.6).then_some(first)
        };
        let (top, bottom) = (bar(high, &|at| rows[at])?, bar(high, &|at| rows[high - 1 - at])?);
        let (left, right) = (bar(wide, &|at| columns[at])?, bar(wide, &|at| columns[wide - 1 - at])?);
        // They are made to be alike. If they aren't, one of them is a dark part of the film.
        if top.abs_diff(bottom) > (high / 100).max(4) || left.abs_diff(right) > (wide / 100).max(4) { return None }
        // The first line is often half black.
        let part = |bar: usize, whole: usize| if bar == 0 { 0.0 } else { (bar + 1) as f64 / whole as f64 };
        Some(Bars { top: part(top, high), bottom: part(bottom, high), left: part(left, wide), right: part(right, wide) })
    }
    /// Whether they are still black in this picture.
    pub fn hold(&self, lit: &[u32], (wide, high): (usize, usize)) -> bool {
        if lit.len() < wide + high { return true }
        // Next to the film a little of it spills over.
        let lines = |part: f64, count: usize| ((part * count as f64) as usize).saturating_sub(4);
        let (rows, columns) = lit[..wide + high].split_at(high);
        let is_black = |lines: &[u32], across: usize| {
            let count: u32 = lines.iter().map(|line| line >> 16).sum();
            // Twelve of all that are two rows and four dots apart.
            lines.is_empty() || f64::from(count) * (across as f64 / 4.0 / f64::from(ACROSS)) / 2.0 <= 12.0
        };
        is_black(&rows[..lines(self.top, high)], wide) && is_black(&rows[high - lines(self.bottom, high)..], wide)
            && is_black(&columns[..lines(self.left, wide)], high) && is_black(&columns[wide - lines(self.right, wide)..], high)
    }
    /// What is left of a picture, in whole dots: where it begins, and its size.
    pub fn film(&self, (wide, high): (u32, u32)) -> [u32; 4] {
        // Even ones, so that the film's colour begins with a dot of its own.
        let at = |part: f64, whole: u32| ((part * f64::from(whole)).round() as u32).next_multiple_of(2).min(whole);
        let (left, top) = (at(self.left, wide), at(self.top, high));
        let (right, bottom) = (wide.saturating_sub(at(self.right, wide)), high.saturating_sub(at(self.bottom, high)));
        if right <= left + 16 || bottom <= top + 16 { return [0, 0, wide, high] }
        [left, top, right - left, bottom - top]
    }
    fn is_like(&self, other: &Bars) -> bool { [(self.top, other.top), (self.bottom, other.bottom), (self.left, other.left), (self.right, other.right)].iter().all(|(a, b)| (a - b).abs() < 0.004) }
}

/// Decides from many pictures whether they belong to the film.
#[derive(Clone, Copy, Debug, Default)]
pub struct Judge { pub bars: Bars, pub is_done: bool, last: Option<Bars>, since: f64, alike: u32, looks: u32, was_wrong: bool }
impl Judge {
    pub fn see(&mut self, seen: Option<Bars>, time: f64) {
        if self.is_done || self.bars != Bars::NOTHING { return }
        self.looks += 1;
        let Some(seen) = seen else {
            // Dark for minutes on end.
            if self.looks > 1200 { self.is_done = true }
            return
        };
        if self.last.is_some_and(|last| last.is_like(&seen)) && time >= self.since { self.alike += 1 } else { (self.last, self.since, self.alike) = (Some(seen), time, 1) }
        if seen.is_like(&Bars::NOTHING) {
            // A studio's sign can fill a picture whose film doesn't.
            if self.alike >= 160 { self.is_done = true }
        } else if self.alike >= 4 && time - self.since >= if self.was_wrong { 240.0 } else { 1.5 } { self.bars = seen }
    }
    /// They weren't black after all.
    pub fn give_back(&mut self) {
        if self.bars == Bars::NOTHING { return }
        (self.bars, self.last, self.alike, self.looks, self.is_done) = (Bars::NOTHING, None, 0, 0, self.was_wrong);
        self.was_wrong = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(top: usize, bottom: usize, more: &[(usize, u32)]) -> Vec<u32> {
        let (wide, high) = (1920, 1080);
        let mut lit: Vec<u32> = (0..high).map(|row| if row < top || row >= high - bottom { 0 } else { 160 | 160 << 16 }).collect();
        lit.extend((0..wide).map(|_| 120 | 120 << 16));
        for (row, count) in more { lit[*row] = count | count << 16 }
        lit
    }
    #[test]
    fn bars_are_found() {
        let size = (1920, 1080);
        let seen = Bars::of(&picture(138, 138, &[]), size).unwrap();
        assert!((seen.top - 139.0 / 1080.0).abs() < 1e-9 && seen.left == 0.0);
        assert_eq!(seen.film((1920, 1080)), [0, 140, 1920, 800]);
        assert_eq!(Bars::of(&picture(0, 0, &[]), size), Some(Bars::NOTHING));
        // A dark part of the film on one side, a title on black, and nothing but black.
        assert_eq!(Bars::of(&picture(138, 0, &[]), size), None);
        assert_eq!(Bars::of(&picture(600, 400, &[(300, 20)]), size), None);
        assert_eq!(Bars::of(&vec![0; 3000], size), None);
        // Words in the bar below.
        assert!(seen.hold(&picture(138, 138, &[]), size) && !seen.hold(&picture(138, 138, &[(1000, 30)]), size) && seen.hold(&picture(138, 138, &[(1000, 2)]), size));
    }
    #[test]
    fn they_have_to_stay_for_a_while() {
        let bars = Bars { top: 0.13, bottom: 0.13, ..Bars::NOTHING };
        let mut judge = Judge::default();
        for look in 0..6 { judge.see(Some(bars), f64::from(look) * 0.25) }
        assert_eq!(judge.bars, Bars::NOTHING);
        judge.see(Some(bars), 1.5);
        assert_eq!(judge.bars, bars);
        judge.give_back();
        for look in 0..900 { judge.see(Some(bars), 2.0 + f64::from(look) * 0.25) }
        assert_eq!(judge.bars, Bars::NOTHING);
        for look in 900..1000 { judge.see(Some(bars), 2.0 + f64::from(look) * 0.25) }
        assert_eq!(judge.bars, bars);
        // A second time is enough.
        judge.give_back();
        assert!(judge.is_done);
        let mut judge = Judge::default();
        for look in 0..160 { judge.see(Some(Bars::NOTHING), f64::from(look) * 0.25) }
        assert!(judge.is_done);
        let mut judge = Judge::default();
        for look in 0..1201 { judge.see(None, f64::from(look) * 0.25) }
        assert!(judge.is_done);
    }
}
