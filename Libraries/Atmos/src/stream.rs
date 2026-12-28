//! From the bytes of a track to its sixteen sounds. The `truehd` crate has a decoder that does all of this, but it makes
//! new buffers for each unit, 1200 times a second. Here one set is used again and again.
use truehd::process::decode::{DecodedAccessUnit, Decoder};
use truehd::process::extract::Extractor;
use truehd::process::parse::Parser;
use truehd::structs::access_unit::AccessUnit;
use truehd::utils::errors::ExtractError;

/// The sixteen channels with the objects. The others are the stereo, 5.1 and 7.1 versions.
pub const WITH_OBJECTS: usize = 3;

pub enum Trouble {
    Damaged,
    NoObjects,
}

pub struct Stream {
    extractor: Extractor,
    parser: Parser,
    decoder: Decoder,
    unit: AccessUnit,
    sound: DecodedAccessUnit,
    has_objects: bool,
}

impl Stream {
    pub fn new() -> Self {
        let mut parser = Parser::default();
        parser.set_required_presentations(&std::array::from_fn(|i| i == WITH_OBJECTS));
        parser.set_check_fifo(false);
        Self {
            extractor: Extractor::default(),
            parser,
            decoder: Decoder::default(),
            unit: AccessUnit::default(),
            sound: DecodedAccessUnit::default(),
            has_objects: false,
        }
    }

    pub fn push(&mut self, data: &[u8]) {
        self.extractor.push_bytes(data);
    }

    /// The next unit of what was pushed, or nothing when it needs more. After damage it takes a new `Stream`.
    pub fn next(&mut self) -> Result<Option<&DecodedAccessUnit>, Trouble> {
        let frame = match self.extractor.next() {
            Some(Ok(frame)) => frame,
            Some(Err(ExtractError::InsufficientData)) | None => return Ok(None),
            Some(Err(_)) => return Err(Trouble::Damaged),
        };
        self.parser.parse_into(&frame, &mut self.unit).map_err(|_| Trouble::Damaged)?;
        // The parser keeps a list of the places where the film was cut, which would only grow.
        self.parser.take_branches();
        if let Some(sync) = &self.unit.major_sync_info {
            self.has_objects = sync.substream_info & 0x80 != 0;
        }
        if !self.has_objects {
            return Err(Trouble::NoObjects);
        }
        self.decoder.decode_presentation_into(&self.unit, WITH_OBJECTS, &mut self.sound).map_err(|_| Trouble::Damaged)?;
        Ok(Some(&self.sound))
    }
}
