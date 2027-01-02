//! The translators of the viewer's shaders are C++. Their language's own library comes as a part of the program, so that no other file has to lie beside it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CXX_x86_64_pc_windows_gnullvm");
    // Microsoft's compiler does so anyway, and on Linux only tests are run.
    if std::env::var("TARGET").is_ok_and(|target| target == "x86_64-pc-windows-gnullvm") && let Err(why) = with_its_own_library() { println!("cargo:warning=The program will need libc++.dll beside it: {why}") }
}

/// The linker takes what it finds first. In the compiler's own folder that is the library as a file of its own, so a folder with nothing but the other form goes before it.
fn with_its_own_library() -> Result<(), String> {
    let compiler = std::env::var("CXX_x86_64_pc_windows_gnullvm").unwrap_or_else(|_| "x86_64-w64-mingw32-clang++".into());
    let to = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("There is no folder for it.")?).join("library");
    std::fs::create_dir_all(&to).map_err(|problem| problem.to_string())?;
    for name in ["libc++.a", "libunwind.a"] {
        let said = Command::new(&compiler).arg(format!("--print-file-name={name}")).output().map_err(|problem| format!("{compiler}: {problem}"))?;
        let from = String::from_utf8_lossy(&said.stdout).trim().to_string();
        // Only its name comes back where there is none.
        if !Path::new(&from).is_file() || from == name { return Err(format!("{name} isn't there.")) }
        std::fs::copy(&from, to.join(name)).map_err(|problem| problem.to_string())?;
    }
    println!("cargo:rustc-link-search=native={}", to.display());
    Ok(())
}
