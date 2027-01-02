//! Turns what the Swift app has as lists and files into what the app carries: one small table of sentences for each language, and the
//! files of its bundle.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

use serde_json::Value;

/// In the order that `words.rs` has them.
const LANGUAGES: [&str; 11] = ["en", "es", "pt-BR", "fr", "de", "it", "ru", "tr", "ja", "ko", "zh-Hans"];

/// What the Swift app has in its bundle, from the repository's own folder.
const BUNDLE: [&str; 11] = ["People/People.tsv", "Search/Facts.tsv", "Search/SearchNames.tsv", "Player/Tracks/Speech.bin", "Player/Tracks/Lines.bin",
    "Player/Look/HDRRecipes.json", "Taste/Taste.bin", "Taste/TasteCollections.json", "Taste/TasteGuess.json", "Taste/TasteStart.json", "Taste/TasteTitles.tsv"];

fn main() {
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let app = here.join("../../../App");
    println!("cargo:rerun-if-changed=build.rs");
    words(&here, &app, &out);
    resources(&here, &app, &out);
}

fn read(path: &Path) -> String {
    println!("cargo:rerun-if-changed={}", path.display());
    fs::read_to_string(path).unwrap_or_else(|problem| panic!("{}: {problem}", path.display()))
}

/// As `words.rs` does it.
fn hash(text: &str) -> u64 { text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3)) }

/// For each language one file: a number of four bytes for each key, and then all sentences. The keys are in the order of their hashes, the same in
/// every language. What a language lacks is in there in English, so nobody has to look twice.
fn words(here: &Path, app: &Path, out: &Path) {
    let mut list: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let swift: Value = serde_json::from_str(&read(&app.join("Languages/Localizable.xcstrings"))).expect("the list of sentences is JSON");
    for (key, entry) in swift["strings"].as_object().expect("the list has sentences") {
        let said = entry["localizations"].as_object().into_iter().flatten();
        list.insert(key.clone(), said.filter_map(|(language, said)| Some((language.clone(), said["stringUnit"]["value"].as_str()?.to_owned()))).collect());
    }
    // What only PPlay for Windows says, and what Foundation says by itself on Apple's systems.
    let own: BTreeMap<String, BTreeMap<String, String>> =
        serde_json::from_str(&read(&here.join("data/windows.json"))).expect("data/windows.json is a list of sentences");
    for (key, said) in own {
        for language in &LANGUAGES[1..] { assert!(said.contains_key(*language), "data/windows.json: “{key}” isn't there in {language}") }
        assert!(list.insert(key.clone(), said).is_none(), "data/windows.json: “{key}” is in the Swift app's list already");
    }
    for key in read(&here.join("data/english.txt")).lines().filter(|line| !line.is_empty() && !line.starts_with("# ")) {
        list.entry(key.to_owned()).or_default();
    }

    let mut keys: Vec<(u64, &String)> = list.keys().map(|key| (hash(key), key)).collect();
    keys.sort();
    for pair in keys.windows(2) { assert!(pair[0].0 != pair[1].0, "“{}” and “{}” have the same hash", pair[0].1, pair[1].1) }
    assert!(keys.len() < u16::MAX as usize);

    for language in LANGUAGES {
        let (mut places, mut text, mut known) = (Vec::with_capacity(keys.len() * 4), String::new(), BTreeMap::<&str, u32>::new());
        for (_, key) in &keys {
            // "%lld seasons#one" without a sentence of its own is "%lld seasons", and "%@ left#side" is "%@ left".
            let plain = match key.rsplit_once('#') { Some((plain, _)) if !plain.is_empty() => plain, _ => key };
            let of = |key: &str, language: &str| list.get(key).and_then(|said| said.get(language));
            let said: &str =
                of(key, language).or_else(|| of(plain, language)).or_else(|| of(key, "en")).or_else(|| of(plain, "en")).map_or(plain, String::as_str);
            let place = *known.entry(said).or_insert_with(|| {
                assert!(text.len() < 1 << 20 && said.len() < 1 << 12, "“{key}” is too long for the table");
                let place = (text.len() as u32) << 12 | said.len() as u32;
                text.push_str(said);
                place
            });
            places.extend(place.to_le_bytes());
        }
        places.extend(text.as_bytes());
        fs::write(out.join(format!("words-{language}.bin")), places).unwrap();
    }
    let mut code = format!("static HASHES: [u64; {}] = [", keys.len());
    for (hash, _) in &keys { write!(code, "{hash},").unwrap() }
    code.push_str("];\nstatic TABLES: [&[u8]; 11] = [");
    for language in LANGUAGES { write!(code, "include_bytes!(concat!(env!(\"OUT_DIR\"), \"/words-{language}.bin\")),").unwrap() }
    code.push_str("];\n");
    fs::write(out.join("words.rs"), code).unwrap();
}

/// The files lie in the program as they are, so Windows only loads what is read.
fn resources(here: &Path, app: &Path, out: &Path) {
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for file in BUNDLE {
        let path = app.join(file);
        // The recipes never go to the public tests, see `snapshot` in `scripts/cloud.sh`. Films then go without, as on the Mac there.
        if file.ends_with("HDRRecipes.json") && !path.exists() { println!("cargo:rerun-if-changed={}", path.display()); continue }
        files.insert(file.rsplit('/').next().unwrap().to_owned(), path);
    }
    // Who made what PPlay uses.
    for folder in ["Look", "Look/Fonts", "Player/Tracks", "Taste"] {
        println!("cargo:rerun-if-changed={}", app.join(folder).display());
        for file in fs::read_dir(app.join(folder))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|kind| kind == "txt"))
        {
            files.insert(file.file_name().unwrap().to_string_lossy().into_owned(), file);
        }
    }
    for (name, relative) in [
        ("Licences/Core.txt", "../../../Libraries/Core/LICENSES.txt"),
        ("Licences/Atmos.txt", "../../../Libraries/Atmos/CREDITS.txt"),
        ("Licences/DTSX.txt", "../../../Libraries/DTSX/CREDITS.txt"),
        ("Licences/Torrents.txt", "../../../Libraries/Torrents/LICENSES.txt"),
        ("Licences/Window.txt", "../window/NOTICE"),
    ] {
        let path = here.join(relative);
        println!("cargo:rerun-if-changed={}", path.display());
        if path.exists() { files.insert(name.to_owned(), path); }
    }
    let own = here.join("../../resources");
    walk(&own, &own, &mut files);
    let mut code = String::from("static FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &files {
        let path = path.canonicalize().unwrap_or_else(|problem| panic!("{}: {problem}", path.display()));
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(code, "({name:?}, include_bytes!({path:?})),").unwrap();
    }
    code.push_str("];\n");
    fs::write(out.join("resources.rs"), code).unwrap();
}

fn walk(folder: &Path, root: &Path, files: &mut BTreeMap<String, PathBuf>) {
    println!("cargo:rerun-if-changed={}", folder.display());
    for path in fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        // Such as the one that makes git keep the folder.
        if path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')) { continue }
        if path.is_dir() { walk(&path, root, files) }
        else { files.insert(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), path); }
    }
}
