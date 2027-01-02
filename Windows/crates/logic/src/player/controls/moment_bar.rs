//! Picture by picture, keeping one of them, and playing a part or all of the film again and again.

use crate::player::Clock;
use crate::player::touch::Loop;
use pplay_base::tr;

pub struct MomentWords;

impl MomentWords {
    /// For the button that repeats a part.
    pub fn button(now: Option<Loop>) -> String {
        match now {
            None => tr!("Repeat from here"),
            Some(Loop::From(_)) => tr!("End the part here"),
            Some(Loop::Between(..)) => tr!("Stop repeating"),
        }
    }

    /// The line below it.
    pub fn about(now: Option<Loop>) -> String {
        match now {
            None => tr!("To repeat a part, go to its start, and then to its end."),
            Some(Loop::From(start)) => tr!("The part starts at %@. Go to where it ends.", Clock::text(start)),
            Some(Loop::Between(start, end)) => tr!("Repeats from %@ to %@.", Clock::text(start), Clock::text(end)),
        }
    }
}
