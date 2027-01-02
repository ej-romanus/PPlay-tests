//! Puts the icons of the Swift app's `Look.xcassets` into the program, as the texts that they are.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    let icons = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../../App/Look/Look.xcassets/Icons");
    println!("cargo::rerun-if-changed={}", icons.display());
    let mut sets: Vec<PathBuf> = fs::read_dir(&icons).expect("the icons are there").map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "imageset")).collect();
    // By name alone, as they are looked up: with the ending on, "icon-play-shade" would come before "icon-play".
    sets.sort_by_key(|set| set.file_stem().unwrap().to_owned());
    let mut table = String::from("static ICONS: &[(&str, bool, &[u8])] = &[\n");
    for set in sets {
        println!("cargo::rerun-if-changed={}", set.display());
        // The largest, where there is one for each scale.
        let file = fs::read_dir(&set).unwrap().map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ending| ending == "svg" || ending == "png")).max().expect("an icon has a file");
        println!("cargo::rerun-if-changed={}", file.display());
        let about = fs::read_to_string(set.join("Contents.json")).unwrap();
        // It takes the colour of the text around it.
        let is_shape = about.split("\"template-rendering-intent\"").nth(1).is_some_and(|rest| rest.trim_start_matches([' ', ':']).starts_with("\"template\""));
        let name = set.file_stem().unwrap().to_str().unwrap().to_owned();
        writeln!(table, "    ({name:?}, {is_shape}, include_bytes!({:?})),", file.canonicalize().unwrap()).unwrap();
    }
    table += "];\n";
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("icons.rs"), table).unwrap();
}
