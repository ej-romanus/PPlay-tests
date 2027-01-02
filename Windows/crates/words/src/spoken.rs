//! Which styles of ASS and SSA are for what people say, by their names and fonts. What can't be told for sure counts as something else, so openings, songs
//! and signs keep the look their makers gave them.

pub(crate) struct SpokenStyle { pub name: Vec<u8>, pub font: Vec<u8>, pub size: f64, /// Stands at the bottom.
    pub is_low: bool }

const OTHER: &[&str] = &["op", "ops", "ed", "eds", "ost", "ins", "jp", "jpn", "ts", "fx", "tl", "ep", "staff", "title", "titles", "next", "preview", "card",
    "cards", "screen",
    "logo", "note", "notes", "caption", "captions", "effect", "effects", "episode", "theme", "music", "vocals", "translation", "translations", "location",
        "letter", "phone"];
/// Written together with other words as well.
const OTHERS: &[&str] = &["opening", "ending", "song", "kara", "romaji", "kanji", "hiragana", "katakana", "lyric", "insert", "sign", "typeset", "credit",
    "eyecatch"];
const SPEECH: &[&str] = &["default", "main", "dialog", "dialogs", "dialogue", "dialogues", "regular", "normal", "standard", "italic", "italics", "alt",
    "alternate", "alternative",
    "flashback", "flashbacks", "thought", "thoughts", "thinking", "narration", "narrator", "narrative", "internal", "overlap", "sub", "subs", "subtitle",
        "subtitles", "speech", "talk"];

/// Whether one of the words in a name is in a list. "OPRomaji", "ED2" and "Main - top" have two each.
fn has(name: &[u8], list: &[&str]) -> bool {
    let letter = |at: usize| name.get(at).copied().unwrap_or(0);
    let mut word = Vec::with_capacity(32);
    for at in 0..=name.len() {
        let (now, before) = (letter(at), if at == 0 { 0 } else { letter(at - 1) });
        let is_letter = now.is_ascii_alphabetic() || now > 127;
        let ends = !is_letter || now.is_ascii_uppercase() && (before.is_ascii_lowercase() || before.is_ascii_uppercase() && letter(at + 1)
            .is_ascii_lowercase());
        if ends && !word.is_empty() {
            if list.iter().any(|one| one.as_bytes() == word) { return true }
            word.clear();
        }
        if is_letter && word.len() < 31 { word.push(now.to_ascii_lowercase()) }
    }
    false
}
/// The same for words that are written together with others.
fn holds(name: &[u8], list: &[&str]) -> bool { list.iter().any(|one| name.windows(one.len()).any(|part| part.eq_ignore_ascii_case(one.as_bytes()))) }

/// Says for each style whether it is for what people say.
pub(crate) fn find(all: &[SpokenStyle]) -> Vec<bool> {
    let is_other = |one: &SpokenStyle| has(&one.name, OTHER) || holds(&one.name, OTHERS);
    let alike = |a: &SpokenStyle, b: &SpokenStyle| a.font.eq_ignore_ascii_case(&b.font) && (a.size - b.size).abs() <= 0.15 * b.size;
    // Programs that write these files leave a style in them that nothing may use. It says nothing about the others.
    let is_leftover = |one: &SpokenStyle| one.name.eq_ignore_ascii_case(b"Default") && one.font.eq_ignore_ascii_case(b"Arial")
        && (one.size == 20.0 || one.size == 48.0);
    let mut is: Vec<bool> = all.iter().map(|one| !is_other(one) && has(&one.name, SPEECH)).collect();
    let is_named = all.iter().zip(&is).any(|(one, is)| *is && !is_leftover(one));
    // Some name them after who speaks, or after themselves.
    let left: Vec<usize> = (0..all.len()).filter(|place| !is[*place] && !is_other(&all[*place]) && all[*place].is_low).collect();
    let Some(first) = left.first().map(|place| &all[*place]) else { return is };
    let is_one = left.iter().all(|place| all[*place].font.eq_ignore_ascii_case(&first.font));      // all that is left has one font
    for place in &left {
        let one = &all[*place];
        is[*place] = if is_named { all.iter().any(|other| has(&other.name, SPEECH) && !is_other(other) && !is_leftover(other) && alike(one, other)) } else {
            is_one && alike(one, first) };
    }
    is
}

/// Whether a line with such a style is a sign or sung all the same: it has a place, a turn, a font or a rhythm of its own.
pub(crate) fn is_not(text: &[u8], effect: &[u8]) -> bool {
    if !effect.is_empty() { return true }
    let (mut inside, mut has_begun, mut at) = (false, false, 0);       // has_begun: some of its words came already
    while at < text.len() {
        match text[at] {
            b'{' if !inside => inside = true,
            _ if !inside => has_begun = true,
            b'}' => inside = false,
            b'\\' => {
                while text.get(at + 1) == Some(&b' ') { at += 1 }
                let code = &text[at + 1..];
                if ["pos", "move", "clip", "iclip", "org", "fr", "fax", "fay", "k", "K"].iter().any(|one| code.starts_with(one.as_bytes())) { return true }
                if code.len() > 1 && code[0] == b'p' && code[1].is_ascii_digit() && code[1] != b'0' { return true }
                if !has_begun && code.starts_with(b"fn") { return true }
            }
            _ => {}
        }
        at += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(styles: &[(&str, &str, f64, bool)]) -> Vec<String> {
        let all: Vec<SpokenStyle> = styles.iter().map(|(name, font, size, is_low)| SpokenStyle { name: name.as_bytes().to_vec(), font: font.as_bytes()
            .to_vec(), size: *size, is_low: *is_low }).collect();
        find(&all).iter().zip(styles).filter(|(is, _)| **is).map(|(_, style)| style.0.to_owned()).collect()
    }

    #[test]
    fn names_tell_what_is_said() {
        assert_eq!(found(&[("Default", "Arial", 20.0, true), ("Main", "Open Sans", 50.0, true), ("Main - top", "Open Sans", 50.0, false),
            ("OPRomaji", "Open Sans", 50.0, true),
            ("ED2", "Open Sans", 50.0, true), ("Sign_Shop", "Open Sans", 50.0, true), ("MainTitle", "Open Sans", 50.0, true)]),
                ["Default", "Main", "Main - top"]);
        // After who speaks, with the font and nearly the size of what is known.
        assert_eq!(found(&[("Dialogue", "Gandhi Sans", 70.0, true), ("Anna", "gandhi sans", 65.0, true), ("Huge", "Gandhi Sans", 130.0, true),
            ("Above", "Gandhi Sans", 70.0, false)]), ["Dialogue", "Anna"]);
        // Nothing but a leftover has a name that says it, so one font has to do.
        assert_eq!(found(&[("Default", "Arial", 20.0, true), ("Anna", "Cabin", 60.0, true), ("Tom", "Cabin", 60.0, true)]), ["Default", "Anna", "Tom"]);
        assert_eq!(found(&[("Default", "Arial", 20.0, true), ("Anna", "Cabin", 60.0, true), ("Tom", "Roboto", 60.0, true)]), ["Default"]);
    }

    #[test]
    fn signs_and_songs_in_a_style_for_speech() {
        for sign in ["{\\pos(1,2)}Shop", "{\\an8\\ move(1,2,3,4)}x", "{\\k20}la", "{\\p1}m 0 0", "{\\fnImpact}Loud",
            "{\\frz3}x"] { assert!(is_not(sign.as_bytes(), b""), "{sign}") }
        for said in ["Hello", "{\\i1}Hello{\\i0}", "{\\an8}Hello", "No {\\fnImpact}way", "{\\p0}Hello",
            "pos \\move"] { assert!(!is_not(said.as_bytes(), b""), "{said}") }
        assert!(is_not(b"Hello", b"Banner;50"));
    }
}
