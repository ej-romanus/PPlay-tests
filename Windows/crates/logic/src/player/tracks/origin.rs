//! Which languages a film was most likely made in, from the countries that its catalogue names.

use pplay_base::dates::region_name_in;
use pplay_base::words::Language;

pub struct Origin;

impl Origin {
    /// What is made in these is hardly ever shot in English, even when a file starts in English.
    pub const OWN: [&'static str; 13] = ["ja", "ko", "zh", "hi", "ta", "te", "ml", "kn", "th", "tr", "fa", "id", "vi"];
    /// Files hardly ever start in one of these unless the film was made in it.
    pub const NEVER_DUBS: [&'static str; 3] = ["ja", "ko", "zh"];

    /// In the order of the countries, and nothing for those that say little.
    pub fn languages(countries: &[impl AsRef<str>]) -> Vec<&'static str> {
        let mut found = Vec::new();
        for language in countries.iter().flat_map(|country| of(country.as_ref())) { if !found.contains(language) { found.push(*language) } }
        found
    }

    /// Of a flag, by its country's two small letters.
    pub(crate) fn of_flag(letters: &str) -> &'static [&'static str] { of(letters) }
}

fn of(country: &str) -> &'static [&'static str] {
    let name = country.trim().to_lowercase();
    if let Some(known) = spoken(&name) { return known }
    // Some catalogues only give the two letters.
    if name.chars().count() != 2 { return &[] }
    region_name_in(Language::English, &name.to_uppercase()).and_then(|long| spoken(&long.to_lowercase())).unwrap_or_default()
}

fn spoken(country: &str) -> Option<&'static [&'static str]> {
    Some(match country {
        "us" | "usa" | "united states" | "united states of america" | "uk" | "united kingdom" | "australia" | "new zealand" | "canada" | "ireland" => &["en"],
        "japan" => &["ja"],
        "south korea" | "korea" | "republic of korea" => &["ko"],
        "china" | "china mainland" | "hong kong" | "hong kong sar china" | "taiwan" => &["zh"],
        "france" => &["fr"],
        "belgium" => &["fr", "nl"],
        "germany" | "west germany" | "austria" => &["de"],
        "switzerland" => &["de", "fr"],
        "spain" | "mexico" | "argentina" | "chile" | "colombia" => &["es"],
        "italy" => &["it"],
        "brazil" | "portugal" => &["pt"],
        "russia" | "soviet union" => &["ru"],
        "ukraine" => &["uk"],
        "india" => &["hi", "ta", "te", "ml", "kn"],
        "turkey" | "türkiye" => &["tr"],
        "denmark" => &["da"],
        "sweden" => &["sv"],
        "norway" => &["no"],
        "finland" => &["fi"],
        "iceland" => &["is"],
        "netherlands" => &["nl"],
        "poland" => &["pl"],
        "czech republic" | "czechia" => &["cs"],
        "hungary" => &["hu"],
        "romania" => &["ro"],
        "greece" => &["el"],
        "israel" => &["he"],
        "iran" => &["fa"],
        "thailand" => &["th"],
        "indonesia" => &["id"],
        "vietnam" => &["vi"],
        _ => return None,
    })
}
