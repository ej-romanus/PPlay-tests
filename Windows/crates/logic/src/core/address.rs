//! Addresses as add-ons and browsers write them.

pub use url::Url;

/// An address as add-ons and browsers write it. A few characters are fine there that are not allowed in one, such as the |
/// between the options of an add-on. Encoding the whole path would take every % in it too, and the "tt1%3A2%3A5" of an episode
/// would go out as "tt1%253A2%253A5". This encodes only what has to be.
pub fn address(text: &str) -> Option<Url> { Url::parse(&encoding_only_invalid(text)).ok() }

pub fn encoding_only_invalid(address: &str) -> std::borrow::Cow<'_, str> {
    let bytes = address.as_bytes();
    if bytes.iter().all(|byte| is_plain(*byte)) { return address.into() }
    // The host has rules of its own, such as the brackets of an IPv6 address.
    let start = address.find("://").map_or(0, |scheme| {
        let host = scheme + 3;
        address[host..].find(['/', '?', '#']).map_or(address.len(), |end| host + end)
    });
    let mut encoded = String::with_capacity(address.len() + 16);
    encoded.push_str(&address[..start]);
    for place in start..bytes.len() {
        let byte = bytes[place];
        let is_encoded = byte == b'%' && place + 2 < bytes.len() && bytes[place + 1].is_ascii_hexdigit() && bytes[place + 2].is_ascii_hexdigit();
        if is_plain(byte) || is_encoded {
            encoded.push(byte as char);
        } else {
            const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
            encoded.push('%');
            encoded.push(DIGITS[(byte >> 4) as usize] as char);
            encoded.push(DIGITS[(byte & 15) as usize] as char);
        }
    }
    encoded.into()
}

fn is_plain(byte: u8) -> bool { byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/?#".contains(&byte) }

/// Add-ons send whatever they like, and one bad address must not lose the whole view. So it is only missing then.
pub(crate) mod lenient {
    use super::{Url, address};
    use serde::{Deserialize, Deserializer};
    use std::borrow::Cow;

    /// Borrows the text where it can: `Cow` alone always makes its own.
    #[derive(Deserialize)]
    struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

    pub fn one<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Url>, D::Error> {
        Ok(Option::<Text>::deserialize(from)?.and_then(|text| address(&text.0)))
    }

    pub fn all<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Url>, D::Error> {
        Ok(Vec::<Text>::deserialize(from)?.iter().filter_map(|text| address(&text.0)).collect())
    }
}
