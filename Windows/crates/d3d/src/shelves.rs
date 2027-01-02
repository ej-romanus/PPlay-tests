//! Finds places for small boxes in a large one, on shelves as in a cupboard.

pub struct Shelves { width: u32, height: u32, shelves: Vec<Shelf>, /// Below all shelves.
    pub bottom: u32, /// The furthest that any box reaches to the right.
    pub right: u32 }

struct Shelf { top: u32, height: u32, used: u32 }

impl Shelves {
    pub fn new(width: u32, height: u32) -> Shelves { Shelves { width, height, shelves: Vec::new(), bottom: 0, right: 0 } }

    pub fn clear(&mut self) { self.shelves.clear(); (self.bottom, self.right) = (0, 0) }

    /// More room, with everything staying where it is.
    pub fn grow(&mut self, width: u32, height: u32) { (self.width, self.height) = (self.width.max(width), self.height.max(height)) }

    pub fn place(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        if width > self.width || height > self.height { return None }
        let wide = self.width;
        // The lowest shelf that is high enough. One that is much too high only when there is no room for another.
        let best = self.shelves.iter_mut().filter(|shelf| shelf.height >= height && shelf.used + width <= wide).min_by_key(|shelf| shelf.height);
        let has_room = self.bottom + height <= self.height;
        let shelf = match best {
            Some(shelf) if shelf.height <= height + height / 4 + 2 || !has_room => shelf,
            _ if has_room => {
                // A little higher than needed, for the next ones.
                let tall = height.next_multiple_of(4).min(self.height - self.bottom);
                self.shelves.push(Shelf { top: self.bottom, height: tall, used: 0 });
                self.bottom += tall;
                self.shelves.last_mut()?
            }
            _ => return None,
        };
        let at = (shelf.used, shelf.top);
        shelf.used += width;
        self.right = self.right.max(shelf.used);
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_lies_over_another() {
        let mut shelves = Shelves::new(256, 256);
        let mut placed: Vec<(u32, u32, u32, u32)> = Vec::new();
        let mut seed = 7u32;
        let mut next = |most: u32| { seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345); seed / 65536 % most + 1 };
        let mut area = 0;
        loop {
            let (width, height) = (next(20), next(24));
            let Some((x, y)) = shelves.place(width, height) else { break };
            assert!(x + width <= 256 && y + height <= 256);
            assert!(placed.iter().all(|old| x >= old.0 + old.2 || old.0 >= x + width || y >= old.1 + old.3 || old.1 >= y + height));
            placed.push((x, y, width, height));
            area += width * height;
        }
        assert!(area > 256 * 256 / 2, "{area}");
        assert_eq!(shelves.place(300, 1), None);
        shelves.clear();
        assert_eq!(shelves.place(256, 256), Some((0, 0)));
    }
}
