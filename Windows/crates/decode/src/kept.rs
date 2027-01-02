//! The packets that a new decoder would need to go on where the one that plays is: from the last picture that stands by itself. They are there for when
//! the graphics card stops decoding in the middle of a film, and for the second layer, which is only decoded once it turned out to add something.

use std::collections::VecDeque;

use pplay_reel::{Seconds, ff};

/// A group of pictures of the fattest disc has 10 MB. What needs more than this isn't worth its memory, and goes on at the next picture that stands by itself.
const MOST: usize = 64 << 20;

/// A packet on its way into a decoder.
pub struct Piece { pub data: ff::Packet, pub at: Seconds, pub length: Seconds, pub is_key: bool, /// It is the second layer's, from a stream of its own.
    pub is_layer: bool }
impl Piece {
    pub fn another(&self) -> Piece { Piece { data: self.data.clone(), ..*self } }
}

#[derive(Default)]
pub struct Kept { pieces: VecDeque<Piece>, bytes: usize, /// It begins with a picture that stands by itself, and nothing is missing after that.
    is_whole: bool }

impl Kept {
    pub fn add(&mut self, piece: &Piece) {
        if !self.is_whole { if !piece.is_key || piece.is_layer { return } self.is_whole = true }
        self.bytes += piece.data.bytes().len();
        self.pieces.push_back(piece.another());
        if self.bytes > MOST { self.clear() }
    }
    /// Pictures up to this one are out. What only they needed goes.
    pub fn is_out(&mut self, at: Seconds) {
        // Two groups at most are in here, as a rule, so this looks at the keys only once in a while.
        let Some(next) = self.pieces.iter().enumerate().skip(1).filter(|(_, piece)| piece.is_key && !piece.is_layer && piece.at <= at).map(|(place, _)| place).last() else { return };
        for piece in self.pieces.drain(..next) { self.bytes -= piece.data.bytes().len() }
    }
    pub fn clear(&mut self) { *self = Kept::default() }
    /// All of them once more, if they are enough to begin with.
    pub fn again(&self) -> Option<impl Iterator<Item = Piece> + '_> { (self.is_whole && !self.pieces.is_empty()).then(|| self.pieces.iter().map(Piece::another)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(at: Seconds, is_key: bool, size: usize) -> Piece { Piece { data: ff::Packet::from_bytes(&vec![0; size]), at, length: 1.0, is_key, is_layer: false } }

    #[test]
    fn it_has_what_a_new_decoder_needs() {
        let mut kept = Kept::default();
        kept.add(&piece(0.0, false, 10));
        assert!(kept.again().is_none());
        for at in 1..9 { kept.add(&piece(f64::from(at), at % 4 == 1, 10)) }
        // The picture from before the second group isn't out yet.
        kept.is_out(4.0);
        assert_eq!(kept.again().unwrap().count(), 8);
        kept.is_out(5.0);
        assert_eq!(kept.again().unwrap().map(|one| one.at).collect::<Vec<_>>(), [5.0, 6.0, 7.0, 8.0]);
        assert_eq!(kept.bytes, 40);
        kept.add(&piece(9.0, false, MOST));
        assert!(kept.again().is_none());
        kept.add(&piece(10.0, false, 10));
        assert!(kept.again().is_none());
        kept.add(&piece(11.0, true, 10));
        assert_eq!(kept.again().unwrap().count(), 1);
    }
}
