//! What the viewer has set, and what else PPlay remembers in a few words: what `UserDefaults` is in the Swift app, with the same keys and meanings.
//!
//! All of it is in memory and in `settings.json` in the app's folder, which is written a moment after a change, on another thread, and never half.
//! Reading notes the reader, so a view that reads a setting is built again when it changes, whichever thread changed it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, RwLock};
use std::thread::ThreadId;
use std::time::Duration;

use base64::Engine;
use rustc_hash::FxHashMap;
use serde::de::{DeserializeOwned, Error as _, MapAccess, SeqAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::exec::Door;
use crate::signal::{Bind, State, is_noted};

/// What a setting can be.
#[derive(Clone, Debug, PartialEq)]
pub enum Value { Bool(bool), Int(i64), Float(f64), Text(String), Data(Vec<u8>), List(Vec<Value>), Map(BTreeMap<String, Value>) }

impl Value {
    /// "YES" on the command line is as good as `true`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            Value::Int(value) => Some(*value != 0),
            Value::Float(value) => Some(*value != 0.0),
            Value::Text(text) => match text.to_ascii_lowercase().as_str() {
                "yes" | "true" | "1" => Some(true),
                "no" | "false" | "0" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Bool(value) => Some(*value as i64),
            Value::Int(value) => Some(*value),
            Value::Float(value) => Some(*value as i64),
            Value::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Bool(value) => Some(*value as i64 as f64),
            Value::Int(value) => Some(*value as f64),
            Value::Float(value) => Some(*value),
            Value::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> { match self { Value::Text(text) => Some(text), _ => None } }
    pub fn as_data(&self) -> Option<&[u8]> { match self { Value::Data(data) => Some(data), _ => None } }
}

impl From<bool> for Value { fn from(value: bool) -> Self { Value::Bool(value) } }
impl From<i64> for Value { fn from(value: i64) -> Self { Value::Int(value) } }
impl From<i32> for Value { fn from(value: i32) -> Self { Value::Int(value.into()) } }
impl From<f64> for Value { fn from(value: f64) -> Self { Value::Float(value) } }
impl From<&str> for Value { fn from(value: &str) -> Self { Value::Text(value.to_owned()) } }
impl From<String> for Value { fn from(value: String) -> Self { Value::Text(value) } }
impl From<Vec<u8>> for Value { fn from(value: Vec<u8>) -> Self { Value::Data(value) } }
impl From<&[u8]> for Value { fn from(value: &[u8]) -> Self { Value::Data(value.to_vec()) } }
impl From<Vec<Value>> for Value { fn from(value: Vec<Value>) -> Self { Value::List(value) } }
impl From<Vec<String>> for Value { fn from(value: Vec<String>) -> Self { Value::List(value.into_iter().map(Value::Text).collect()) } }
impl From<BTreeMap<String, Value>> for Value { fn from(value: BTreeMap<String, Value>) -> Self { Value::Map(value) } }

/// What JSON has no word for stands in an object with one of these names.
const WORDS: &str = "$words";
const BYTES: &str = "$bytes";
const NUMBER: &str = "$number";

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        fn one<S: Serializer>(to: S, name: &str, value: &str) -> Result<S::Ok, S::Error> {
            let mut map = to.serialize_map(Some(1))?;
            map.serialize_entry(name, value)?;
            map.end()
        }
        match self {
            Value::Bool(value) => to.serialize_bool(*value),
            Value::Int(value) => to.serialize_i64(*value),
            Value::Float(value) if value.is_finite() => to.serialize_f64(*value),
            Value::Float(value) => one(to, NUMBER, &value.to_string()),
            Value::Text(text) => to.serialize_str(text),
            // Nearly all of it is JSON, which one can read as it is.
            Value::Data(data) => match std::str::from_utf8(data) {
                Ok(words) => one(to, WORDS, words),
                Err(_) => one(to, BYTES, &base64::prelude::BASE64_STANDARD.encode(data)),
            },
            Value::List(list) => list.serialize(to),
            Value::Map(map) => map.serialize(to),
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Value;
            fn expecting(&self, to: &mut fmt::Formatter) -> fmt::Result { to.write_str("a setting") }
            fn visit_bool<E>(self, value: bool) -> Result<Value, E> { Ok(Value::Bool(value)) }
            fn visit_i64<E>(self, value: i64) -> Result<Value, E> { Ok(Value::Int(value)) }
            fn visit_u64<E>(self, value: u64) -> Result<Value, E> { Ok(i64::try_from(value).map_or(Value::Float(value as f64), Value::Int)) }
            fn visit_f64<E>(self, value: f64) -> Result<Value, E> { Ok(Value::Float(value)) }
            fn visit_str<E>(self, value: &str) -> Result<Value, E> { Ok(Value::Text(value.to_owned())) }
            fn visit_string<E>(self, value: String) -> Result<Value, E> { Ok(Value::Text(value)) }
            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Value, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = list.next_element()? { values.push(value) }
                Ok(Value::List(values))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
                let mut values = BTreeMap::new();
                while let Some((name, value)) = map.next_entry::<String, Value>()? {
                    match (name.as_str(), value) {
                        (WORDS, Value::Text(words)) => return Ok(Value::Data(words.into_bytes())),
                        (BYTES, Value::Text(bytes)) => return base64::prelude::BASE64_STANDARD.decode(bytes).map(Value::Data).map_err(A::Error::custom),
                        (NUMBER, Value::Text(number)) => return number.parse().map(Value::Float).map_err(A::Error::custom),
                        (_, value) => { values.insert(name, value); }
                    }
                }
                Ok(Value::Map(values))
            }
        }
        from.deserialize_any(Reader)
    }
}

type Values = FxHashMap<Box<str>, Value>;

#[derive(Default)]
struct Store {
    values: Values,
    /// From the command line. They win, and are never written.
    arguments: Values,
    /// `None` is the usual place.
    file: Option<PathBuf>,
    is_read: bool,
}

/// What is in memory. The lock is only ever held for a look or a change, never while a file is read or written, except for the first look.
static STORE: RwLock<Option<Store>> = RwLock::new(None);

struct Writing { is_due: bool, is_busy: bool }
static WRITING: Mutex<Writing> = Mutex::new(Writing { is_due: false, is_busy: false });
static WRITTEN: Condvar = Condvar::new();

/// Long enough that a slider writes once, and short enough that nothing is lost when the computer goes off.
const MOMENT: Duration = Duration::from_millis(400);

thread_local! {
    /// Settings that only this thread has, for tests.
    static ALONE: RefCell<Option<Store>> = const { RefCell::new(None) };
    static READERS: RefCell<Readers> = RefCell::default();
}

/// Who reads which setting, on one thread.
#[derive(Default)]
struct Readers { slots: FxHashMap<Box<str>, State<()>>, is_known: bool }

impl Drop for Readers {
    fn drop(&mut self) { if self.is_known { let me = std::thread::current().id(); THREADS.lock().unwrap().retain(|(thread, _)| *thread != me) } }
}

/// The threads that have readers, which is the window's, and in tests each one's own.
static THREADS: Mutex<Vec<(ThreadId, Door)>> = Mutex::new(Vec::new());

fn note(key: &str) {
    if !is_noted() { return }
    READERS.with_borrow_mut(|readers| {
        if !readers.is_known {
            readers.is_known = true;
            THREADS.lock().unwrap().push((std::thread::current().id(), Door::new()));
        }
        match readers.slots.get(key) {
            Some(slot) => slot.note(),
            None => { let slot = State::make(()); slot.note(); readers.slots.insert(key.into(), slot); }
        }
    })
}

/// `None` is every key.
fn tell(key: Option<&str>) {
    let here = |key: Option<&str>| {
        let slots: smallvec::SmallVec<[State<()>; 1]> = READERS.with_borrow(|readers| match key {
            Some(key) => readers.slots.get(key).copied().into_iter().collect(),
            None => readers.slots.values().copied().collect(),
        });
        for slot in slots {
            slot.tell()
        }
    };
    here(key);
    if ALONE.with_borrow(Option::is_some) { return }
    let me = std::thread::current().id();
    for (_, door) in THREADS.lock().unwrap().iter().filter(|(thread, _)| *thread != me) {
        let key = key.map(str::to_owned);
        door.send(move || here(key.as_deref()));
    }
}

fn usual_file() -> PathBuf { crate::places::kept().join("settings.json") }

/// What was there when a file couldn't be read stays beside it, for whoever wants to look.
fn read(file: &Path) -> Values {
    let Ok(bytes) = std::fs::read(file) else { return Values::default() };
    match serde_json::from_slice::<FxHashMap<Box<str>, serde_json::Value>>(&bytes) {
        // One that another version wrote in a way that isn't known costs only itself.
        Ok(all) => all.into_iter().filter_map(|(key, value)| Some((key, Value::deserialize(value).ok()?))).collect(),
        Err(problem) => {
            log::error!("the settings can't be read: {problem}");
            let _ = std::fs::rename(file, file.with_file_name("settings-unread.json"));
            Values::default()
        }
    }
}

fn look<R>(look: impl FnOnce(&Store) -> R) -> R {
    if ALONE.with_borrow(Option::is_some) { return ALONE.with_borrow(|alone| look(alone.as_ref().expect("this thread has its own"))) }
    loop {
        if let Some(store) = STORE.read().unwrap().as_ref().filter(|store| store.is_read) { return look(store) }
        change(|_| {});
    }
}

fn change<R>(change: impl FnOnce(&mut Store) -> R) -> R {
    ALONE.with_borrow_mut(|alone| {
        if let Some(store) = alone { return change(store) }
        let mut store = STORE.write().unwrap();
        let store = store.get_or_insert_default();
        if !store.is_read {
            store.is_read = true;
            store.values = read(&store.file.clone().unwrap_or_else(usual_file));
        }
        change(store)
    })
}

/// Writes in a moment. The thread for it is only there until that is done, so nothing waits while nothing changes.
fn write_soon() {
    if ALONE.with_borrow(Option::is_some) { return }
    let mut writing = WRITING.lock().unwrap();
    writing.is_due = true;
    if writing.is_busy { return }
    let started = std::thread::Builder::new().name("settings".into()).spawn(|| loop {
        // Woken before the time is up when someone can't wait.
        let (writing, _) = WRITTEN.wait_timeout_while(WRITING.lock().unwrap(), MOMENT, |writing| writing.is_due).unwrap();
        drop(writing);
        write_now();
        let mut writing = WRITING.lock().unwrap();
        if !writing.is_due { writing.is_busy = false; break }
    });
    // Without a thread it is written with the next change, or at the end.
    writing.is_busy = started.is_ok();
}

fn write_now() {
    /// One after the other, or an older one could come last.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap();
    if !std::mem::take(&mut WRITING.lock().unwrap().is_due) { return }
    let Some((file, text)) = STORE.read().unwrap().as_ref().filter(|store| store.is_read).map(|store| {
        let values: BTreeMap<&str, &Value> = store.values.iter().map(|(key, value)| (&**key, value)).collect();
        (store.file.clone().unwrap_or_else(usual_file), serde_json::to_vec_pretty(&values))
    }) else { return };
    let done = text.map_err(std::io::Error::from).and_then(|text| crate::places::write_whole(&file, &text));
    if let Err(problem) = done { log::error!("the settings can't be written: {problem}") }
}

pub struct Settings;

impl Settings {
    /// Looks at a setting where it is.
    pub fn with<R>(key: &str, see: impl FnOnce(Option<&Value>) -> R) -> R {
        note(key);
        look(|store| see(store.arguments.get(key).or_else(|| store.values.get(key))))
    }

    pub fn get(key: &str) -> Option<Value> { Settings::with(key, |value| value.cloned()) }
    pub fn has(key: &str) -> bool { Settings::with(key, |value| value.is_some()) }
    pub fn bool(key: &str) -> Option<bool> { Settings::with(key, |value| value?.as_bool()) }
    pub fn int(key: &str) -> Option<i64> { Settings::with(key, |value| value?.as_int()) }
    pub fn float(key: &str) -> Option<f64> { Settings::with(key, |value| value?.as_float()) }

    /// Numbers are texts too, as with `UserDefaults`.
    pub fn text(key: &str) -> Option<String> {
        Settings::with(key, |value| match value? {
            Value::Text(text) => Some(text.clone()),
            Value::Int(value) => Some(value.to_string()),
            Value::Float(value) => Some(value.to_string()),
            _ => None,
        })
    }

    pub fn data(key: &str) -> Option<Vec<u8>> { Settings::with(key, |value| value?.as_data().map(<[u8]>::to_vec)) }

    /// A list of texts.
    pub fn texts(key: &str) -> Option<Vec<String>> {
        Settings::with(key, |value| match value? { Value::List(list) => list.iter().map(|value| value.as_text().map(str::to_owned)).collect(), _ => None })
    }

    pub fn json<T: DeserializeOwned>(key: &str) -> Option<T> { Settings::with(key, |value| serde_json::from_slice(value?.as_data()?).ok()) }

    pub fn set(key: &str, value: impl Into<Value>) {
        let value = value.into();
        let is_new = change(|store| {
            match store.values.get_mut(key) {
                Some(before) if *before == value => false,
                Some(before) => { *before = value; true }
                None => { store.values.insert(key.into(), value); true }
            }
        });
        if is_new { write_soon(); tell(Some(key)) }
    }

    pub fn set_json<T: Serialize>(key: &str, value: &T) {
        match serde_json::to_vec(value) { Ok(data) => Settings::set(key, data), Err(problem) => log::error!("the setting {key} can't be kept: {problem}") }
    }

    pub fn remove(key: &str) { if change(|store| store.values.remove(key)).is_some() { write_soon(); tell(Some(key)) } }

    /// All that have a value, without those of the command line.
    pub fn keys() -> Vec<String> { let mut keys: Vec<String> = look(|store| store.values.keys().map(|key| key.to_string()).collect()); keys.sort(); keys }

    /// "-Theme cinema" on the command line wins over what is kept, as with `UserDefaults`, and is never written.
    pub fn with_arguments(list: &[String]) {
        let mut arguments = Values::default();
        let mut list = list.iter().peekable();
        while let Some(name) = list.next() {
            let Some(key) = name.strip_prefix('-').filter(|key| !key.is_empty()) else { continue };
            // A name without a value says nothing here, such as "-demo" alone. A number can be below zero.
            let Some(value) = list.next_if(|value| !value.starts_with('-') || value.parse::<f64>().is_ok()) else { continue };
            arguments.insert(key.into(), Value::Text(value.clone()));
        }
        change(|store| store.arguments = arguments);
        tell(None);
    }

    /// Writes at once what is still to be written, and waits for it. For the end of the app.
    pub fn flush() { write_now() }

    /// The settings of another folder from now on. For tests and the demo.
    pub fn use_folder(path: &Path) {
        Settings::flush();
        // Also after `alone`.
        ALONE.set(None);
        {
            let mut store = STORE.write().unwrap();
            let store = store.get_or_insert_default();
            (store.values, store.file, store.is_read) = (Values::default(), Some(path.join("settings.json")), false);
        }
        tell(None);
    }

    pub fn forget_everything() {
        change(|store| (store.values, store.arguments) = Default::default());
        write_soon();
        tell(None);
    }

    /// Gives this thread settings of its own, with nothing in them, which are never written. For tests, which run side by side.
    pub fn alone() { ALONE.set(Some(Store { is_read: true, ..Store::default() })); tell(None) }
}

/// What can be a setting.
pub trait Kept: Clone + PartialEq + 'static {
    /// `None` for what makes no sense. The usual value counts then.
    fn read(value: &Value) -> Option<Self>;
    fn write(&self) -> Value;
}

impl Kept for bool { fn read(value: &Value) -> Option<Self> { value.as_bool() } fn write(&self) -> Value { Value::Bool(*self) } }
impl Kept for i64 { fn read(value: &Value) -> Option<Self> { value.as_int() } fn write(&self) -> Value { Value::Int(*self) } }
impl Kept for f64 { fn read(value: &Value) -> Option<Self> { value.as_float() } fn write(&self) -> Value { Value::Float(*self) } }
impl Kept for String { fn read(value: &Value) -> Option<Self> { value.as_text().map(str::to_owned) } fn write(&self) -> Value { Value::Text(self.clone()) } }
impl Kept for Vec<u8> { fn read(value: &Value) -> Option<Self> { value.as_data().map(<[u8]>::to_vec) } fn write(&self) -> Value { Value::Data(self.clone()) } }

/// What `@AppStorage` is: a key with its usual value.
#[derive(Clone, Copy, Debug)]
pub struct Setting<T: Kept> { pub key: &'static str, pub usual: T }

impl<T: Kept> Setting<T> {
    pub const fn new(key: &'static str, usual: T) -> Setting<T> { Setting { key, usual } }
    pub fn get(&self) -> T { Settings::with(self.key, |value| value.and_then(T::read)).unwrap_or_else(|| self.usual.clone()) }
    /// The value, without being told when it changes.
    pub fn peek(&self) -> T { crate::signal::untracked(|| self.get()) }
    pub fn set(&self, value: T) { Settings::set(self.key, value.write()) }
    pub fn bind(&self) -> Bind<T> { let (one, other) = (self.clone(), self.clone()); Bind::new(move || one.get(), move |value| other.set(value)) }
    /// Back to the usual one.
    pub fn reset(&self) { Settings::remove(self.key) }
}

impl Setting<bool> { pub fn toggle(&self) { self.set(!self.peek()) } }

/// Lets an enum be a setting, by the words that the Swift app has for its cases, and gives `raw()`, `from_raw(…)` and `ALL`.
///
/// ```ignore
/// kept_enum!(SkipChoice { Button = "button", ByItself = "byItself" });              // for an enum that is already there
/// kept_enum!(pub enum SkipChoice { Button = "button", ByItself = "byItself" });     // makes it, and serde writes it as the same words
/// ```
#[macro_export]
macro_rules! kept_enum {
    ($name:ident { $($case:ident = $raw:literal),+ $(,)? }) => {
        impl $name {
            #[allow(dead_code)]
            pub const ALL: &'static [$name] = &[$($name::$case),+];
            pub const fn raw(&self) -> &'static str { match self { $($name::$case => $raw),+ } }
            pub fn from_raw(raw: &str) -> Option<$name> { match raw { $($raw => Some($name::$case),)+ _ => None } }
        }
        impl $crate::settings::Kept for $name {
            fn read(value: &$crate::settings::Value) -> Option<Self> { $name::from_raw(value.as_text()?) }
            fn write(&self) -> $crate::settings::Value { $crate::settings::Value::Text(self.raw().to_owned()) }
        }
    };
    ($(#[$about:meta])* $seen:vis enum $name:ident { $($(#[$said:meta])* $case:ident = $raw:literal),+ $(,)? }) => {
        $(#[$about])* #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $seen enum $name { $($(#[$said])* $case),+ }
        $crate::kept_enum!($name { $($case = $raw),+ });
        impl $crate::serde::Serialize for $name {
            fn serialize<S: $crate::serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> { to.serialize_str(self.raw()) }
        }
        impl<'de> $crate::serde::Deserialize<'de> for $name {
            fn deserialize<D: $crate::serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                let raw = <String as $crate::serde::Deserialize>::deserialize(from)?;
                $name::from_raw(&raw).ok_or_else(|| <D::Error as $crate::serde::de::Error>::unknown_variant(&raw, &[$($raw),+]))
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Effect;
    use std::rc::Rc;

    kept_enum!(pub enum Choice { Never = "never", Always = "always" });

    #[test]
    fn a_setting_has_a_usual_value_and_tells_its_readers() {
        Settings::alone();
        const SHOWS: Setting<bool> = Setting::new("Shows", true);
        const CHOICE: Setting<Choice> = Setting::new("Choice", Choice::Always);
        let seen = Rc::new(RefCell::new(vec![]));
        let notes = seen.clone();
        let _effect = Effect::new(move || notes.borrow_mut().push((SHOWS.get(), CHOICE.get())));
        SHOWS.set(true);
        assert_eq!(Settings::bool("Shows"), Some(true), "what was chosen is kept, also when it is the usual one");
        SHOWS.toggle();
        crate::exec::run_due();
        CHOICE.bind().set(Choice::Never);
        crate::exec::run_due();
        Settings::set("Choice", "something newer");
        Settings::set("Else", 1);
        crate::exec::run_due();
        SHOWS.reset();
        crate::exec::run_due();
        // A reader may be told once more of the same choice, but it misses none.
        let mut seen = seen.take();
        seen.dedup();
        assert_eq!(seen, [(true, Choice::Always), (false, Choice::Always), (false, Choice::Never), (false, Choice::Always), (true, Choice::Always)]);
    }

    #[test]
    fn everything_comes_back_from_the_file() {
        let _alone = crate::tests::own_root();
        let all = [
            ("a", Value::Bool(true)),
            ("b", Value::Int(1)),
            ("c", Value::Float(1.0)),
            ("d", "ü".into()),
            ("e", Value::Data(br#"{"a":1}"#.to_vec())),
            ("f", Value::Data(vec![0, 255])),
            ("g", Value::List(vec![1.into(), "x".into()])),
            ("h", Value::Map([("i".to_owned(), 0.25.into())].into())),
            ("i", Value::Float(f64::INFINITY)),
        ];
        for (key, value) in all.clone() {
            Settings::set(key, value)
        }
        Settings::set_json("j", &[1, 2]);
        Settings::flush();
        let folder = crate::places::kept();
        Settings::use_folder(&folder);
        for (key, value) in all { assert_eq!(Settings::get(key), Some(value)) }
        assert_eq!(Settings::json::<Vec<i32>>("j"), Some(vec![1, 2]));
        assert_eq!(Settings::keys().len(), 10);
        // Written by itself after a moment.
        Settings::set("k", 7);
        let file = folder.join("settings.json");
        let begun = std::time::Instant::now();
        while !std::fs::read_to_string(&file).unwrap().contains("\"k\"") {
            assert!(begun.elapsed().as_secs() < 5);
            std::thread::sleep(Duration::from_millis(20))
        }
        // One of them is in a way that nobody knows, and then the whole file.
        std::fs::write(&file, r#"{"a": null, "b": 3}"#).unwrap();
        Settings::use_folder(&folder);
        assert_eq!((Settings::get("a"), Settings::int("b")), (None, Some(3)));
        std::fs::write(&file, "{\"a\": 1").unwrap();
        Settings::use_folder(&folder);
        assert!(Settings::keys().is_empty() && folder.join("settings-unread.json").exists());
    }

    #[test]
    fn the_command_line_wins_and_is_never_kept() {
        Settings::alone();
        Settings::set("Theme", "ticket");
        Settings::with_arguments(&["-Theme", "cinema", "-demo", "-silent", "YES", "-delay", "-0.5", "loose", "-number", "3"].map(str::to_owned));
        assert_eq!(Settings::text("Theme").as_deref(), Some("cinema"));
        assert_eq!(
            (Settings::bool("silent"), Settings::float("delay"), Settings::int("number"), Settings::has("demo")),
            (Some(true), Some(-0.5), Some(3), false)
        );
        Settings::set("Theme", "daylight");
        assert_eq!(Settings::text("Theme").as_deref(), Some("cinema"));
        assert_eq!(Settings::keys(), ["Theme"]);
    }

    #[test]
    fn another_thread_tells_the_readers_here() {
        let _alone = crate::tests::own_root();
        let seen = Rc::new(RefCell::new(vec![]));
        let notes = seen.clone();
        let _effect = Effect::new(move || notes.borrow_mut().push(Settings::int("From there")));
        std::thread::spawn(|| Settings::set("From there", 5)).join().unwrap();
        crate::exec::run_due();
        assert_eq!(*seen.borrow(), [None, Some(5)]);
    }
}
