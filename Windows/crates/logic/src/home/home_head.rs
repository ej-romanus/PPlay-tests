//! The top of Home in a small window: films or series alone.

use super::HomeKind;
use pplay_base::{tr, tr_str};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadWay { Only(Option<HomeKind>), Discover }

/// What one can choose there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadChoice {
    /// Empty for the one that only has the sign for closing.
    pub text: &'static str,
    pub is_on: bool,
    /// For the screen reader, where that is something else.
    pub spoken: Option<String>,
    pub way: HeadWay,
}

pub struct HomeHead;

impl HomeHead {
    /// - `only`: films or series alone are on the page. The way back and what was chosen then have round ends together.
    pub fn choices(only: Option<HomeKind>) -> Vec<HeadChoice> {
        let choice = |text, is_on, spoken, way| HeadChoice { text, is_on, spoken, way };
        if let Some(only) = only {
            return vec![choice("", false, Some(tr!("Show everything")), HeadWay::Only(None)), choice(only.name(), true, None, HeadWay::Only(None))];
        }
        vec![
            choice(HomeKind::Series.name(), false, Some(tr!("Only series")), HeadWay::Only(Some(HomeKind::Series))),
            choice(HomeKind::Films.name(), false, Some(tr!("Only films")), HeadWay::Only(Some(HomeKind::Films))),
            choice(tr_str!("Discover"), false, None, HeadWay::Discover),
        ]
    }
}
