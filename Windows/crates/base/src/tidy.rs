//! Reads what was kept, also by another version of PPlay, and knows what day it is.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use serde_path_to_error::Segment;

use crate::dates::{Calendar, Date};
use crate::signal::Signal;

/// Reads what PPlay keeps on the device as JSON, also when another version wrote it. serde gives up on all of it for one thing that is missing or unknown,
/// and what the viewer kept would be gone. Here only that one thing is.
pub struct Saved;

impl Saved {
    /// - `example`: what has to be there and is missing or unknown is taken from it. It should have a value everywhere, also inside what is optional and
    ///   with one in each list.
    /// - `needed`: what can't be made up, such as an id. Names inside others are written as `origin.magnet.hash`.
    ///
    /// `None` if nothing can be made of it.
    pub fn read<T: Serialize + DeserializeOwned>(data: Option<&[u8]>, example: &T, needed: &[&str]) -> Option<T> {
        let data = data?;
        if let Ok(value) = serde_json::from_slice(data) { return Some(value) }
        mend(serde_json::from_slice(data).ok()?, &serde_json::to_value(example).ok()?, needed)
    }

    /// A list loses only those that nothing can be made of. The second says how many, and is `None` for what isn't a list at all.
    pub fn list<T: Serialize + DeserializeOwned>(data: Option<&[u8]>, example: &T, needed: &[&str]) -> (Vec<T>, Option<usize>) {
        let Some(data) = data else { return (vec![], Some(0)) };
        if let Ok(values) = serde_json::from_slice(data) { return (values, Some(0)) }
        let (Ok(Value::Array(stored)), Ok(example)) = (serde_json::from_slice(data), serde_json::to_value(example)) else { return (vec![], None) };
        let count = stored.len();
        let values: Vec<T> = stored.into_iter().filter_map(|stored| mend(stored, &example, needed)).collect();
        let lost = count - values.len();
        (values, Some(lost))
    }
}

/// A part of the way to a value.
#[derive(Clone, Debug)]
enum Key { Name(String), Number(usize) }

/// Asks serde what is wrong, puts that right, and asks again.
fn mend<T: DeserializeOwned>(mut stored: Value, example: &Value, needed: &[&str]) -> Option<T> {
    for _ in 0..200 {
        let problem = match serde_path_to_error::deserialize::<_, T>(&stored) { Ok(value) => return Some(value), Err(problem) => problem };
        let mut place: Vec<Key> = problem.path().iter().filter_map(|part| match part {
            Segment::Seq { index } => Some(Key::Number(*index)),
            Segment::Map { key } => Some(Key::Name(key.clone())),
            // The one of an enum that has something in it is named in the JSON too.
            Segment::Enum { variant } => Some(Key::Name(variant.clone())),
            Segment::Unknown => None,
        }).collect();
        let words = problem.inner().to_string();
        let mut next = None;
        if let Some(name) = words.strip_prefix("missing field `").and_then(|rest| rest.split('`').next()) {
            place.push(Key::Name(name.to_owned()));
            next = stand(&place, example, needed);
            // Without it, what it belongs to is of no use.
            if next.is_none() { place.pop(); }
            if matches!(next, Some(Value::Array(_))) { next = Some(Value::Array(vec![])) }
        }
        // Everything else is of the wrong kind, and goes. If it has to be there, serde misses it in the next round.
        if place.is_empty() { return None }
        let before = next.is_none().then(|| stored.clone());
        put(next, &place, &mut stored);
        // What can't be taken away can't be mended either.
        if before.is_some_and(|before| before == stored) { return None }
    }
    None
}

/// The example's value for this place, without what can't be made up.
fn stand(place: &[Key], example: &Value, needed: &[&str]) -> Option<Value> {
    let names: Vec<&str> = place.iter().filter_map(|key| match key { Key::Name(name) => Some(name.as_str()), Key::Number(_) => None }).collect();
    let name = names.join(".");
    if needed.contains(&name.as_str()) { return None }
    let mut value = find(place, example)?.clone();
    for inside in needed.iter().filter_map(|needed| needed.strip_prefix(&name)?.strip_prefix('.')) {
        put(None, &inside.split('.').map(|part| Key::Name(part.to_owned())).collect::<Vec<_>>(), &mut value);
    }
    Some(value)
}

/// In a list of the example, the first one speaks for all.
fn find<'a>(place: &[Key], tree: &'a Value) -> Option<&'a Value> {
    let Some(key) = place.first() else { return Some(tree) };
    let next = match (tree, key) { (Value::Object(object), Key::Name(name)) => object.get(name), (Value::Array(list), _) => list.first(), _ => None };
    find(&place[1..], next?)
}

/// Takes away what is there if there is nothing to put.
fn put(value: Option<Value>, place: &[Key], tree: &mut Value) {
    let Some((key, rest)) = place.split_first() else { if let Some(value) = value { *tree = value } return };
    match (tree, key) {
        (Value::Object(object), Key::Name(name)) => {
            if !rest.is_empty() { if let Some(inside) = object.get_mut(name) { put(value, rest, inside) } }
            else if let Some(value) = value { object.insert(name.clone(), value); } else { object.remove(name); }
        }
        // A name means that of each one.
        (Value::Array(list), Key::Name(_)) => for inside in list { put(value.clone(), place, inside) },
        (Value::Array(list), Key::Number(index)) if *index < list.len() => {
            if !rest.is_empty() { put(value, rest, &mut list[*index]) }
            else if let Some(value) = value { list[*index] = value } else { list.remove(*index); }
        }
        _ => {}
    }
}

/// The day it is, for whatever says "Today" or "Tomorrow". A page that reads it is drawn again when the day changes, also one that nobody has touched since
/// the evening before.
pub struct Today {
    /// When it began, where the viewer is.
    start: Signal<Date>,
    now: Box<dyn Fn() -> Date>,
    calendar: Box<dyn Fn() -> Calendar>,
}

impl Today {
    /// The one that the app goes by.
    pub fn shared() -> &'static Today {
        thread_local! { static SHARED: std::cell::OnceCell<&'static Today> = const { std::cell::OnceCell::new() }; }
        SHARED.with(|shared| *shared.get_or_init(|| {
            let today: &'static Today = Box::leak(Box::new(Today::new(Date::now, Calendar::viewers)));
            today.listen();
            today
        }))
    }

    pub fn new(now: impl Fn() -> Date + 'static, calendar: impl Fn() -> Calendar + 'static) -> Today {
        Today { start: Signal::new(calendar().start_of_day(now())), now: Box::new(now), calendar: Box::new(calendar) }
    }

    pub fn start(&self) -> Date { self.start.get() }

    /// The window says so when the clock or the time zone was changed, and when the computer wakes.
    pub fn look(&self) { self.start.set((self.calendar)().start_of_day((self.now)())) }

    /// Looks again at each midnight.
    fn listen(&'static self) {
        crate::exec::spawn(async move {
            loop {
                let (calendar, now) = ((self.calendar)(), (self.now)());
                let midnight = calendar.day(now, 1);
                crate::exec::seconds((midnight - now).max(1.0) + 0.05).await;
                self.look();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    enum Preset { Plain, Anime }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Picture { preset: Option<Preset>, sharpness: f64, steps: Vec<Step> }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Step { name: String, strength: i64 }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Magnet { hash: String, file: i64 }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Kept { id: String, note: String, picture: Option<Picture>, magnet: Option<Magnet>, places: Vec<i64> }

    fn example() -> Kept {
        Kept {
            id: "?".into(),
            note: String::new(),
            picture: Some(Picture { preset: Some(Preset::Plain), sharpness: 0.5, steps: vec![Step { name: "x".into(), strength: 7 }] }),
            magnet: Some(Magnet { hash: "?".into(), file: 0 }),
            places: vec![1],
        }
    }

    const NEEDED: &[&str] = &["id", "magnet.hash"];
    fn read(text: &str) -> Option<Kept> { Saved::read(Some(text.as_bytes()), &example(), NEEDED) }

    const WHOLE: &str =
        r#"{"id":"a","note":"n","picture":{"preset":"Anime","sharpness":0.9,"steps":[{"name":"s","strength":3}]},"magnet":{"hash":"h","file":2},"places":[4]}"#;

    #[test]
    fn what_is_whole_is_read_as_it_is() {
        assert_eq!(read(WHOLE).unwrap().places, [4]);
        assert_eq!(Saved::read::<Kept>(None, &example(), NEEDED), None);
        assert_eq!(read("no JSON"), None);
        assert_eq!(read("7"), None);
    }

    #[test]
    fn what_is_missing_comes_from_the_example() {
        let whole = read(WHOLE).unwrap();
        assert_eq!(read(&WHOLE.replace(r#""note":"n","#, "")).unwrap(), Kept { note: String::new(), ..whole.clone() });
        assert_eq!(read(&WHOLE.replace(r#","places":[4]"#, "")).unwrap(), Kept { places: vec![], ..whole.clone() }, "a list is empty, and not the example's");
        assert_eq!(read(&WHOLE.replace(r#""sharpness":0.9,"#, "")).unwrap().picture.unwrap().sharpness, 0.5);
        assert_eq!(read(&WHOLE.replace(r#","strength":3"#, "")).unwrap().picture.unwrap().steps, [Step { name: "s".into(), strength: 7 }]);
    }

    #[test]
    fn a_choice_from_a_newer_version_costs_only_itself() {
        let found = read(&WHOLE.replace("Anime", "Hologram")).unwrap().picture.unwrap();
        assert_eq!((found.preset, found.sharpness), (None, 0.9));
        assert_eq!(read(&WHOLE.replace(r#""note":"n""#, r#""note":7"#)).unwrap().note, "");
    }

    #[test]
    fn what_cannot_be_made_up_is_not() {
        assert_eq!(read(&WHOLE.replace(r#""id":"a","#, "")), None);
        assert_eq!(read(&WHOLE.replace(r#""hash":"h","#, "")).unwrap().magnet, None, "without its hash it is of no use");
        assert_eq!(read(&WHOLE.replace(r#""file":2"#, r#""file":"x""#)).unwrap().magnet, Some(Magnet { hash: "h".into(), file: 0 }));
    }

    #[test]
    fn a_list_loses_only_the_damaged_ones() {
        let list = format!("[{WHOLE},{},{}]", WHOLE.replace(r#""id":"a""#, r#""id":7"#), WHOLE.replace(r#""note":"n","#, ""));
        let (found, lost) = Saved::list(Some(list.as_bytes()), &example(), NEEDED);
        assert_eq!((found.len(), lost), (2, Some(1)));
        assert_eq!(Saved::list(Some(b"{}"), &example(), NEEDED), (vec![], None));
        assert_eq!(Saved::list(None, &example(), NEEDED), (vec![], Some(0)));
    }

    #[test]
    fn the_day_changes_at_midnight() {
        let calendar = || Calendar::new("Europe/Berlin", 2);
        let time = Rc::new(Cell::new(calendar().date(2026, 12, 31, 23, 59, 0).unwrap()));
        let now = time.clone();
        let today = Today::new(move || now.get(), calendar);
        assert_eq!(today.start(), calendar().date(2026, 12, 31, 0, 0, 0).unwrap());
        today.look();
        time.set(time.get() + 120.0);
        today.look();
        assert_eq!(today.start(), calendar().date(2027, 1, 1, 0, 0, 0).unwrap());
    }
}
