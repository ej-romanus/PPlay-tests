//! A list of films and series: its name, what is known of it, and its first posters if they are known.

use super::{AddonList, KeptLists, TitleList};
use crate::core::Url;
use crate::look::{Measures, MeasuresKind};
use pplay_base::tr;
use pplay_draw::{Size, size};

#[derive(Clone, Debug, PartialEq)]
pub struct ListCard { pub name: String, pub facts: Vec<String>, pub posters: Vec<Url> }

impl ListCard {
    pub fn size(measures: &Measures) -> Size {
        if measures.kind() == MeasuresKind::Phone { size(measures.column().min(300.0), 116.0) } else { size(344.0, 132.0) }
    }

    /// What is read out.
    pub fn label(&self) -> String { std::iter::once(&self.name).chain(&self.facts).map(String::as_str).collect::<Vec<_>>().join(", ") }

    /// In the menu of a card.
    pub fn keeps(list: &TitleList) -> String { if KeptLists::shared().holds(list) { tr!("Don’t keep this list") } else { tr!("Keep this list") } }

    /// So many blanks stand there while lists are on their way.
    pub fn blanks(measures: &Measures) -> usize { (measures.page() / ListCard::size(measures).w) as usize + 1 }
}

impl From<&TitleList> for ListCard {
    fn from(list: &TitleList) -> ListCard { ListCard { name: list.name.clone(), facts: list.facts(), posters: list.posters.clone().unwrap_or_default() } }
}

impl From<&AddonList> for ListCard {
    fn from(list: &AddonList) -> ListCard { ListCard { name: list.name.clone(), facts: vec![tr!("From %@", list.addon)], posters: list.posters.clone() } }
}
