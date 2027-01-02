//! A second look into the same film, apart from the one that plays: small pictures for the timeline and for chapters.

use std::time::Instant;

use pplay_decode::{Small, Strip, Tape};
use pplay_film::{Film, Source, Step};
use pplay_reel::ff::Stream;
use pplay_reel::{Fault, Packet, Seconds, Stop};

/// A film of which only the pictures are read, and only those that stand by themselves are wanted.
pub struct Beside { film: Film, stream: Stream }
impl Beside {
    pub fn open(source: &Source, stop: &Stop) -> Result<Beside, Fault> {
        let mut film = Film::open(source, stop)?;
        let picture = film.about().picture.ok_or_else(|| Fault::Unreadable("there are no pictures in it".into()))?;
        let stream = film.about().streams[picture].clone();
        film.choose(&[picture]);
        // One picture is all that is wanted from each place.
        film.link().load_ahead(1.0, 16 << 20);
        Ok(Beside { film, stream })
    }
}
impl Tape for Beside {
    fn stream(&self) -> &Stream { &self.stream }
    fn jump(&mut self, to: Seconds) -> Result<(), Fault> { self.film.jump(to, true).map(drop) }
    fn next(&mut self, until: Instant) -> Result<Option<Packet>, Fault> {
        loop {
            match self.film.next()? {
                Step::Packet(packet) => return Ok(Some(packet)),
                Step::End => return Ok(None),
                _ => {}
            }
            if Instant::now() >= until { return Err(Fault::Silent) }
        }
    }
}

/// Makes the pictures. Everything in it waits, so it belongs on a thread of its own.
pub struct Previews(Box<dyn FnMut(Seconds) -> Option<Small> + Send>, Stop);
impl Previews {
    /// - `place`: the address where the film really is, if the one that plays knows it already, and the one that it has otherwise.
    /// - `width`: of a picture, at most.
    pub fn new(source: Source, width: u32) -> Previews {
        let stop = Stop::new();
        let theirs = stop.clone();
        let mut strip = Strip::new(move |near| Beside::open(&Source { near, ..source.clone() }, &theirs), width, stop.clone());
        Previews(Box::new(move |at| strip.picture(at)), stop)
    }
    pub fn picture(&mut self, at: Seconds) -> Option<Small> { (self.0)(at) }
    /// Ends whatever it waits for, from any thread.
    pub fn stop(&self) -> Stop { self.1.clone() }
}
