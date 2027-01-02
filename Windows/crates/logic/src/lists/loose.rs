//! Reads what others wrote as they like: a number can be a text there, and anything can be missing.

use crate::core::{Url, address};
use serde_json::Value;

pub struct Loose;

impl Loose {
    pub fn number(value: Option<&Value>) -> Option<f64> {
        match value? {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse().ok(),
            Value::Bool(is_on) => Some(f64::from(u8::from(*is_on))),
            _ => None,
        }
        .filter(|number| number.is_finite())
    }

    pub fn whole(value: Option<&Value>) -> Option<i64> { Loose::number(value).map(f64::round).filter(|number| number.abs() < 9.2e18).map(|number| number as i64) }
    pub fn count(value: Option<&Value>) -> Option<i64> { Loose::whole(value).filter(|count| *count >= 0) }
    pub fn text(value: Option<&Value>) -> Option<&str> { value?.as_str().map(str::trim).filter(|text| !text.is_empty()) }

    /// One address or several, by themselves or each inside something.
    pub fn pictures(value: Option<&Value>) -> Vec<Url> {
        let mut found = Vec::new();
        Loose::gather(value, &mut found);
        found
    }

    fn gather(value: Option<&Value>, found: &mut Vec<Url>) {
        match value {
            Some(Value::Array(list)) => for one in list { Loose::gather(Some(one), found) },
            Some(Value::Object(entry)) => Loose::gather(entry.get("poster").or_else(|| entry.get("url")), found),
            _ => {
                let Some(text) = Loose::text(value) else { return };
                let picture = if text.starts_with('/') { address(&format!("https://image.tmdb.org/t/p/w342{text}")) } else { address(text) };
                found.extend(picture.filter(|picture| picture.scheme() == "https"));
            }
        }
    }
}
