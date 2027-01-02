//! Stops the film for someone who falls asleep.

mod sleep_bar;
mod sleep_timer;

pub use sleep_bar::SleepBar;
pub use sleep_timer::{FilmToStop, SleepChoice, SleepTimer};

#[cfg(test)]
mod tests;
