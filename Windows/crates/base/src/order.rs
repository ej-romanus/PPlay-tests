//! How names are put in order, and how they are compared when it doesn't matter how someone writes them.

use std::cell::RefCell;
use std::cmp::Ordering;

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::Locale;
use icu_normalizer::DecomposingNormalizerBorrowed;

use crate::words::{AppLanguage, Language};

thread_local! { static COLLATOR: RefCell<Option<(Language, CollatorBorrowed<'static>)>> = const { RefCell::new(None) }; }

/// As the files in Explorer or Finder: "Part 2" comes before "Part 10", and large letters stand among the small ones. Swift's `localizedStandardCompare`.
pub fn standard_compare(one: &str, other: &str) -> Ordering {
    let language = AppLanguage::current();
    COLLATOR.with_borrow_mut(|known| {
        if known.as_ref().is_none_or(|(before, _)| *before != language) {
            let mut wishes = CollatorPreferences::from(language.code().parse::<Locale>().unwrap_or(Locale::UNKNOWN));
            wishes.numeric_ordering = Some(CollationNumericOrdering::True);
            let mut options = CollatorOptions::default();
            options.strength = Some(Strength::Tertiary);
            *known = Collator::try_new(wishes, options).ok().map(|collator| (language, collator));
        }
        match known { Some((_, collator)) => collator.compare(one, other), None => one.to_lowercase().cmp(&other.to_lowercase()) }
    })
}

/// A text without accents, large letters and wide forms: Swift's `folding(options: [.diacriticInsensitive, .caseInsensitive, .widthInsensitive])`. So "Amélie"
/// is "amelie".
pub fn folded(text: &str) -> String {
    if text.is_ascii() { return text.to_ascii_lowercase() }
    let mut result = String::with_capacity(text.len());
    for letter in DecomposingNormalizerBorrowed::new_nfd().normalize(text).chars().map(narrow) {
        // Japanese and Korean marks make another letter, and stay.
        if is_accent(letter) { continue }
        result.extend(letter.to_lowercase());
    }
    result
}

fn is_accent(letter: char) -> bool {
    matches!(letter, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{487}' | '\u{1ab0}'..='\u{1aff}'
        | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// "Ａ" is "A".
fn narrow(letter: char) -> char {
    match letter { '\u{ff01}'..='\u{ff5e}' => char::from_u32(letter as u32 - 0xfee0).unwrap_or(letter), '\u{3000}' => ' ', _ => letter }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(mut names: Vec<&str>) -> Vec<&str> { names.sort_by(|one, other| standard_compare(one, other)); names }

    #[test]
    fn numbers_count_and_large_letters_dont() {
        AppLanguage::set("en");
        assert_eq!(
            sorted(vec!["Part 10", "part 2", "Zoo", "Éclair", "apple", "Part 1", "Edam"]),
            ["apple", "Éclair", "Edam", "Part 1", "part 2", "Part 10", "Zoo"]
        );
        assert_eq!(standard_compare("a", "a"), Ordering::Equal);
    }

    #[test]
    fn each_language_has_its_own_order() {
        AppLanguage::set("es");
        assert_eq!(sorted(vec!["ñu", "oso", "nuez"]), ["nuez", "ñu", "oso"]);
        AppLanguage::set("tr");
        assert_eq!(sorted(vec!["ile", "ılık", "çay", "dal", "cam"]), ["cam", "çay", "dal", "ılık", "ile"]);
        AppLanguage::set("zh-Hans");
        assert_eq!(sorted(vec!["中文", "德语", "阿拉伯语"]), ["阿拉伯语", "德语", "中文"], "by how they are said");
        AppLanguage::set("ru");
        assert_eq!(sorted(vec!["немецкий", "английский", "русский"]), ["английский", "немецкий", "русский"]);
        AppLanguage::set("ja");
        assert_eq!(sorted(vec!["ドイツ語", "アラビア語", "英語"]), ["アラビア語", "ドイツ語", "英語"]);
    }

    #[test]
    fn names_are_the_same_however_they_are_written() {
        assert_eq!(folded("Amélie"), "amelie");
        assert_eq!(folded("ＰＰｌａｙ　１"), "pplay 1");
        assert_eq!(folded("Łódź"), "łodz");
        assert_eq!(folded("Ёлка"), "елка");
    }
}
