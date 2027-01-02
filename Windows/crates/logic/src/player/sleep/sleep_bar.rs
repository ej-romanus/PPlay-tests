use pplay_base::tr;

use super::SleepChoice;

/// When the film stops by itself.
pub struct SleepBar;

impl SleepBar {
    /// What a button says. `None` is the one that turns it off.
    pub fn name(choice: Option<SleepChoice>, is_episode: bool) -> String {
        match choice {
            None => tr!("Off"),
            Some(SleepChoice::AtEnd) => if is_episode { tr!("This episode"; "sleep") } else { tr!("This film"; "sleep") },
            Some(SleepChoice::Minutes(60)) => tr!("1 hour"),
            Some(SleepChoice::Minutes(minutes)) => tr!("%@ min", minutes),
        }
    }
}
