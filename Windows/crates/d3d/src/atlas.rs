//! What is known of the two atlases, large textures with many small things in them: letters and outlines in one, which has a byte for each
//! pixel, emoji and small pictures in the other. They have several pages. When there is no room, the page that nothing has used for the
//! longest time is emptied.

use rustc_hash::FxHashMap;

use crate::masks::Mask;
use crate::shelves::Shelves;

/// Where something is, without the empty pixel around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub x: u16, pub y: u16, pub width: u16, pub height: u16, pub left: i16, pub top: i16, pub page: u8, pub is_colored: bool }

/// What something is known by: what kind of thing, and two numbers that no other has.
pub type Name = (u64, u64);

#[derive(Clone, Copy)]
pub enum Found { /// It has no pixels.
    Nothing, At(Place), /// It is being made, as the job with this number.
    Coming(u32) }

struct Page { shelves: Shelves, used: u32 }

/// Pixels that have to go into a texture, with their empty border.
pub struct Load { pub page: u8, pub x: u32, pub y: u32, pub width: u32, pub height: u32, pub data: Vec<u8> }

pub struct Atlas {
    /// Of one page, in pixels.
    pub side: u32,
    pages: Vec<Page>,
    /// As many as it may have before old ones are emptied.
    most: usize,
    pub loads: Vec<Load>,
}

impl Atlas {
    fn new(most: usize) -> Atlas { Atlas { side: 1024, pages: Vec::new(), most, loads: Vec::new() } }
    pub fn pages(&self) -> u32 { self.pages.len() as u32 }

    /// - `emptied`: is told which page lost everything.
    fn room(&mut self, width: u32, height: u32, now: u32, mut emptied: impl FnMut(u8)) -> Option<(u8, u32, u32)> {
        let side = width.max(height);
        if side > 16384 { return None }
        if side > self.side {
            self.side = side.next_power_of_two();
            for page in &mut self.pages { page.shelves.grow(self.side, self.side) }
        }
        for (number, page) in self.pages.iter_mut().enumerate().rev() {
            if let Some((x, y)) = page.shelves.place(width, height) { page.used = now; return Some((number as u8, x, y)) }
        }
        // What this picture needs itself stays, even when there is too much of it.
        let oldest = self.pages.iter().enumerate().filter(|(_, page)| page.used != now).min_by_key(|(_, page)| page.used).map(|(number, _)| number);
        let number = match oldest {
            Some(number) if self.pages.len() >= self.most => { self.pages[number].shelves.clear(); emptied(number as u8); number }
            _ if self.pages.len() < 100 => { self.pages.push(Page { shelves: Shelves::new(self.side, self.side), used: now }); self.pages.len() - 1 }
            _ => return None,
        };
        let page = &mut self.pages[number];
        page.used = now;
        page.shelves.place(width, height).map(|(x, y)| (number as u8, x, y))
    }
}

pub struct Atlases {
    pub masks: Atlas,
    pub colors: Atlas,
    found: FxHashMap<Name, Found>,
    now: u32,
    /// Grows when a page was emptied, so that the same place may show something else.
    pub age: u32,
}

impl Atlases {
    pub fn new() -> Atlases { Atlases { masks: Atlas::new(8), colors: Atlas::new(4), found: FxHashMap::default(), now: 0, age: 0 } }

    pub fn begin(&mut self) { self.now = self.now.wrapping_add(1) }

    #[inline]
    pub fn find(&mut self, name: Name) -> Option<Found> {
        let found = *self.found.get(&name)?;
        if let Found::At(place) = found {
            let atlas = if place.is_colored { &mut self.colors } else { &mut self.masks };
            atlas.pages[place.page as usize].used = self.now;
        }
        Some(found)
    }

    pub fn is_coming(&mut self, name: Name, job: u32) { self.found.insert(name, Found::Coming(job)); }

    pub fn put(&mut self, name: Name, mask: Option<Mask>) -> Found {
        let found = self.place(mask).map_or(Found::Nothing, Found::At);
        self.found.insert(name, found);
        found
    }

    fn place(&mut self, mask: Option<Mask>) -> Option<Place> {
        let mask = mask.filter(|mask| mask.width > 0 && mask.height > 0)?;
        let (width, height) = (mask.width + 2, mask.height + 2);
        let Atlases { masks, colors, found, now, age } = self;
        let atlas = if mask.is_colored { colors } else { masks };
        let (page, x, y) = atlas.room(width, height, *now, |page| {
            found.retain(|_, found| !matches!(found, Found::At(place) if place.page == page && place.is_colored == mask.is_colored));
            *age += 1;
        })?;
        // An empty pixel all around, so that what is beside it is never seen.
        let bytes = if mask.is_colored { 4 } else { 1 };
        let mut data = vec![0u8; (width * height) as usize * bytes];
        let (wide, inner) = (width as usize * bytes, mask.width as usize * bytes);
        for (to, from) in data.chunks_exact_mut(wide).skip(1).zip(mask.data.chunks_exact(inner)) { to[bytes..bytes + inner].copy_from_slice(from) }
        atlas.loads.push(Load { page, x, y, width, height, data });
        Some(Place {
            x: x as u16 + 1, y: y as u16 + 1, width: mask.width as u16, height: mask.height as u16,
            left: mask.left.clamp(-32768, 32767) as i16, top: mask.top.clamp(-32768, 32767) as i16, page, is_colored: mask.is_colored,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(side: u32) -> Option<Mask> { Some(Mask { left: 1, top: 2, width: side, height: side, data: vec![255; (side * side) as usize], is_colored: false }) }

    #[test]
    fn old_pages_are_emptied_and_used_ones_stay() {
        let mut atlases = Atlases::new();
        atlases.begin();
        atlases.put((1, 0), mask(500));
        let mut number = 1;
        // Nothing of one picture is lost, even if it needs more than there should be.
        for _ in 0..50 { number += 1; atlases.put((1, number), mask(500)); }
        assert_eq!((atlases.age, atlases.masks.pages()), (0, 13));
        for _ in 0..30 { atlases.begin(); assert!(matches!(atlases.find((1, 0)), Some(Found::At(_)))); number += 1; atlases.put((1, number), mask(500)); }
        assert_eq!(atlases.masks.pages(), 13);
        assert!(atlases.age > 0);
        assert!(atlases.find((1, 7)).is_none());
    }

    #[test]
    fn a_very_large_one_makes_all_pages_larger() {
        let mut atlases = Atlases::new();
        atlases.begin();
        let Found::At(small) = atlases.put((1, 0), mask(10)) else { panic!() };
        let Found::At(large) = atlases.put((1, 1), mask(1500)) else { panic!() };
        assert_eq!(atlases.masks.side, 2048);
        assert_eq!((small.x, small.y, small.left, small.top), (1, 1, 1, 2));
        assert!(large.y > small.y + small.height || large.page != small.page);
        assert!(matches!(atlases.put((1, 2), None), Found::Nothing));
    }
}
