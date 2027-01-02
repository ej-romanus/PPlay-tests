use crate::title::OpenedFile;

/// What becomes of the film, for whoever keeps track of what was watched. Times are where the picture is, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayerReport {
    /// Several times a second while it plays, and after every skip.
    Moved { to: f64, of: f64 },
    Paused(bool),
    Ended,
    Failed,
    /// What is in the file, a moment after it began.
    Learned(OpenedFile),
    /// Where its credits begin that run to its end. Only when that is agreed.
    Credits(Option<f64>),
}
