//! What to do about a film that waits for more of itself.

/// What to do about a film that waits for more of itself. It only counts, in seconds of a clock that never jumps.
#[derive(Clone, Debug, Default)]
pub struct Stall { reconnected: Option<f64>, dry: Vec<f64> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    Wait,
    /// Open the film again at the same place, because the connection may be dead.
    Reconnect,
    /// That didn't help.
    OtherSource,
}

impl Stall {
    /// Nothing came in for this long.
    pub const PATIENCE: f64 = 8.0;
    /// A skip can take a slow server a while.
    pub const AFTER_SKIP: f64 = 20.0;
    /// So long after a reconnection, the next one gets a try of its own again.
    pub const FORGETS: f64 = 180.0;
    /// A film that ran dry this often within five minutes comes too slowly for its size.
    pub const MOST: usize = 4;
    pub const WITHIN: f64 = 300.0;

    /// - `quiet`: for how long nothing has come in.
    pub fn waits(&mut self, quiet: f64, is_after_skip: bool, now: f64) -> Advice {
        if quiet < if is_after_skip { Stall::AFTER_SKIP } else { Stall::PATIENCE } { return Advice::Wait }
        if self.reconnected.is_some_and(|reconnected| now - reconnected < Stall::FORGETS) { return Advice::OtherSource }
        self.reconnected = Some(now);
        Advice::Reconnect
    }

    /// The film had to stop in the middle.
    pub fn ran_dry(&mut self, now: f64) -> Advice {
        self.dry.retain(|before| now - before < Stall::WITHIN);
        self.dry.push(now);
        if self.dry.len() < Stall::MOST { return Advice::Wait }
        self.dry.clear();
        Advice::OtherSource
    }
}
