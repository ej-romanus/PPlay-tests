//! The people of a title beside each other, with their faces.

use super::Person;
use rustc_hash::FxHashMap;

pub struct CastStrip;

impl CastStrip {
    /// Below that, names alone say as much.
    /// - `known`: those that are known, by their names.
    pub fn is_worth_it(people: &[String], known: &FxHashMap<String, Person>) -> bool {
        let faces = people.iter().filter(|name| known.get(*name).is_some_and(|person| person.picture.is_some())).count();
        faces >= people.len().clamp(1, 3)
    }
}
