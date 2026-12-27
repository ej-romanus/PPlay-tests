//! Writes Dolby TrueHD with sixteen objects for the tests, since no film can be kept here. The sound is noise and the
//! objects move about, but every part a film uses is there: four substreams, filters, matrices that glide, and places.
use truehd::structs::sync::MAJOR_SYNC_FBA;

/// Samples in one unit.
pub const UNIT: usize = 40;
/// Units from one place where a decoder can start to the next.
pub const RESTART: u64 = 128;
/// Units from one time the places are said to the next: thirty times a second.
pub const PLACES: u64 = 40;

pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 8) % n
    }
}

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    len: usize,
}

impl Bits {
    fn put(&mut self, value: u64, count: usize) {
        for i in (0..count).rev() {
            if self.len % 8 == 0 {
                self.bytes.push(0);
            }
            *self.bytes.last_mut().unwrap() |= ((value >> i & 1) as u8) << (7 - self.len % 8);
            self.len += 1;
        }
    }
    fn align(&mut self) {
        self.put(0, (16 - self.len % 16) % 16);
    }
    fn check(&self, from: usize, width: usize, polynomial: u64, start: u64) -> u64 {
        (from..self.len).fold(start, |sum, i| {
            let bit = (self.bytes[i / 8] >> (7 - i % 8)) as u64 & 1;
            ((sum << 1) ^ (sum >> (width - 1) & 1) * polynomial ^ bit) & ((1 << width) - 1)
        })
    }
    fn parity(&self) -> u8 {
        self.bytes.iter().fold(0, |all, b| all ^ b)
    }
}

fn nibble(b: u8) -> u8 {
    (b ^ b >> 4) & 15
}

pub struct Film {
    random: Random,
    unit: u64,
    /// One in this many values is replaced by nonsense, under a correct checksum. None for a sound film.
    damage: Option<u64>,
    objects: bool,
}

impl Film {
    pub fn new(seed: u64) -> Self {
        Self { random: Random(seed * 2 + 1), unit: 0, damage: None, objects: true }
    }
    pub fn damaged(seed: u64, one_in: u64) -> Self {
        Self { damage: Some(one_in), ..Self::new(seed) }
    }
    /// Leaves out where the objects are.
    pub fn without_places(seed: u64) -> Self {
        Self { objects: false, ..Self::new(seed) }
    }

    fn say(&mut self, to: &mut Bits, value: u64, count: usize) {
        let hurt = self.damage.is_some_and(|n| self.random.below(n) == 0);
        to.put(if hurt { self.random.next() } else { value }, count);
    }
    fn some(&mut self, to: &mut Bits, spread: i64, count: usize) {
        let value = self.random.below(2 * spread as u64 + 1) as i64 - spread;
        self.say(to, value as u64, count);
    }

    fn sync(&mut self) -> Bits {
        let b = &mut Bits::default();
        b.put(MAJOR_SYNC_FBA as u64, 32);
        self.say(b, 0x0F << 15 | 0x4F, 32); // 48 kHz, 5.1 and 7.1
        self.say(b, 0xB752, 16);
        self.say(b, 0x1000, 16); // places come after the sound
        self.say(b, 0, 16);
        self.say(b, 1 << 15 | 6000, 16);
        self.say(b, 0x43FC, 16); // four substreams, and the sixteen channels need them all
        self.say(b, 1, 64);
        self.say(b, 1, 4);
        self.say(b, 15, 16);
        self.say(b, 3, 2);
        self.say(b, 0, 10);
        let sum = b.check(0, 16, 0x2D, 0);
        b.put(sum, 16);
        std::mem::take(b)
    }

    fn restart(&mut self, b: &mut Bits, n: usize, channels: (usize, usize)) {
        let from = b.len;
        self.say(b, if n == 3 { 0x31EC } else { 0x31EA }, 14);
        self.say(b, (self.unit + 10) * UNIT as u64 & 0xFFFF, 16);
        self.say(b, channels.0 as u64, 4);
        self.say(b, channels.1 as u64, 4);
        self.say(b, channels.1 as u64, 4);
        self.say(b, 0, 4);
        let seed = self.random.next();
        self.say(b, seed, 23);
        self.say(b, 0, 4);
        self.say(b, 24, 5);
        self.say(b, 24, 5);
        self.say(b, 24, 5);
        self.say(b, 0, 1 + 8 + 16);
        for i in 0..=channels.1 {
            self.say(b, i as u64, 6);
        }
        let sum = b.check(from, 8, 0x1D, 0);
        b.put(sum, 8);
    }

    fn matrices(&mut self, b: &mut Bits, n: usize, channels: usize) {
        if n < 3 {
            self.say(b, 2, 4);
            for i in 0..2 {
                self.say(b, i, 4);
                self.say(b, 14, 4);
                self.say(b, 0, 1);
                for _ in 0..channels + 2 {
                    self.say(b, 1, 1);
                    self.some(b, 2000, 16);
                }
            }
            return;
        }
        b.put(3, 2);
        self.say(b, 15, 4);
        for i in 0..16 {
            self.say(b, i, 4);
            self.say(b, 14, 4);
            self.say(b, 1, 3);
            self.say(b, (i == 0) as u64, 2);
            self.say(b, 1, 4);
            b.put(0xFFFF, 16);
        }
        for to in 0..16 {
            for from in 0..16 {
                if to == from { self.say(b, 12000, 16) } else { self.some(b, 500, 16) }
            }
        }
        b.put(7, 3);
        for _ in 0..16 {
            self.say(b, 3, 4);
            self.say(b, 2, 2);
        }
        for _ in 0..256 {
            self.some(b, 7, 4);
        }
    }

    /// Returns how many low bits each sample of a channel has.
    fn channel(&mut self, b: &mut Bits, n: usize) {
        b.put(1, 1);
        for (taps, spread) in [(4 + n % 3, 2600), (2, 1500)] {
            b.put(1, 1);
            self.say(b, taps as u64, 4);
            self.say(b, 14, 4);
            self.say(b, 14, 5);
            self.say(b, 0, 3);
            for _ in 0..taps {
                self.some(b, spread, 14);
            }
            self.say(b, 0, 1);
        }
        self.say(b, 0, 1);
        self.say(b, 1, 2);
        self.say(b, LOW as u64, 5);
    }

    fn substream(&mut self, n: usize, first: bool) -> Bits {
        let channels = [(0, 1), (2, 5), (6, 7), (8, 15)][n];
        let mut b = Bits::default();
        b.put(first as u64, 1);
        if first {
            b.put(1, 1);
            self.restart(&mut b, n, channels);
            b.put(0, 1);
            b.put(1, 1);
            self.say(&mut b, UNIT as u64, 9);
            b.put(1, 1);
            self.matrices(&mut b, n, channels.1 + 1);
            b.put(0, 2);
            for c in channels.0..=channels.1 {
                self.channel(&mut b, c);
            }
        }
        for _ in 0..UNIT {
            if n == 3 {
                let low = self.random.next();
                self.say(&mut b, low, 1);
            }
            for _ in channels.0..=channels.1 {
                // The commonest of the codes in a film, and a few of the longer ones.
                let (code, count) = [(4, 3), (5, 3), (6, 3), (7, 3), (4, 3), (6, 3), (3, 3), (1, 4)][self.random.below(8) as usize];
                self.say(&mut b, code, count);
                let low = self.random.next();
                self.say(&mut b, low, LOW);
            }
        }
        b.put(1, 1);
        b.align();
        let (parity, sum) = (b.parity() ^ 0xA9, b.check(0, 8, 0x63, 0xA2));
        b.put(parity as u64, 8);
        b.put(sum, 8);
        b
    }

    fn places(&mut self) -> Bits {
        let mut b = Bits::default();
        b.put(0, 2);
        self.say(&mut b, 15, 5);
        self.say(&mut b, 3, 2); // the first is the bass
        b.put(0, 1);
        self.say(&mut b, 1, 4);
        self.say(&mut b, 1, 4);
        self.say(&mut b, 0, 5);
        b.put(0, 1);
        self.say(&mut b, 0, 5);
        self.say(&mut b, 3, 6);
        self.say(&mut b, 2, 2);
        b.put(1, 1);
        for object in 0..16 {
            self.say(&mut b, 0, 1);
            self.say(&mut b, 0, 2);
            b.put(1, 1);
            if object > 0 {
                let place = self.random.next();
                self.say(&mut b, place & !(1 << 5) | 1 << 4, 17);
                self.say(&mut b, 0, 1);
                self.say(&mut b, 0, 3);
                self.say(&mut b, 1, 1);
                self.say(&mut b, (object % 5 == 0) as u64, 2);
                if object % 5 == 0 {
                    self.say(&mut b, 9, 5);
                }
                self.say(&mut b, 0, 1);
                self.say(&mut b, 0, 1);
            }
            self.say(&mut b, 0, 1);
        }
        b.put(0, (8 - b.len % 8) % 8);

        let mut frame = Bits::default();
        frame.put(0, 5);
        self.say(&mut frame, 11, 5);
        self.say(&mut frame, 0, 4);
        self.say(&mut frame, 1, 1);
        self.say(&mut frame, b.bytes.len() as u64, 8);
        frame.put(0, 1);
        for byte in &b.bytes {
            frame.put(*byte as u64, 8);
        }
        frame.put(0, 5 + 4);
        frame.put(0, (8 - frame.len % 8) % 8);

        let words = (frame.bytes.len() + 3).div_ceil(2);
        let mut all = Bits::default();
        let check = nibble((words >> 8 ^ words) as u8) ^ 15;
        all.put((check as u64) << 12 | words as u64, 16);
        all.put(frame.bytes.len() as u64, 16);
        for byte in &frame.bytes {
            all.put(*byte as u64, 8);
        }
        all.put(0, words * 16 + 16 - 8 - all.len);
        let parity = all.bytes[2..].iter().fold(0xA9, |all, b| all ^ b);
        all.put(parity as u64, 8);
        all
    }
}

/// Low bits of each sample. With the codes this makes about 10 Mbit/s, as much as the heaviest films have.
const LOW: usize = 10;

impl Iterator for Film {
    type Item = Vec<u8>;
    fn next(&mut self) -> Option<Vec<u8>> {
        let first = self.unit % RESTART == 0;
        let sync = if first { self.sync() } else { Bits::default() };
        let parts: Vec<Bits> = (0..4).map(|n| self.substream(n, first)).collect();
        let mut directory = Bits::default();
        let mut end = 0;
        for part in &parts {
            end += part.len / 16;
            directory.put(if first { 2 } else { 6 }, 4);
            directory.put(end as u64, 12);
        }
        let places = if self.objects && self.unit % PLACES == 3 { self.places() } else { Bits::default() };
        let words = 2 + (sync.len + directory.len + places.len) / 16 + end;
        let mut head = Bits::default();
        head.put(words as u64, 16);
        head.put(self.unit * UNIT as u64 & 0xFFFF, 16);
        head.bytes[0] |= (nibble(head.parity() ^ directory.parity()) ^ 15) << 4;
        self.unit += 1;
        let mut unit = head.bytes;
        for part in [sync, directory].iter().chain(&parts).chain([&places]) {
            unit.extend(&part.bytes);
        }
        Some(unit)
    }
}
