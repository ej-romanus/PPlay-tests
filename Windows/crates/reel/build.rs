//! Tells the linker where FFmpeg is. See the end of `docs/engine.md`.

fn main() {
    println!("cargo::rerun-if-env-changed=PPLAY_MEDIA");
    let media = std::env::var("PPLAY_MEDIA").unwrap_or_else(|_| format!("{}/media", std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default()));
    let system = if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") { "windows" } else { "linux" };
    println!("cargo::rustc-link-search=native={media}/{system}/lib");
    for library in ["avformat", "avcodec", "avutil", "swresample", "swscale"] { println!("cargo::rustc-link-lib=dylib={library}") }
}
