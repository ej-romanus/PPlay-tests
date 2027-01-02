//! Puts the icon and the manifest into PPlay.exe.

fn main() {
    println!("cargo:rerun-if-changed=windows");
    println!("cargo:rerun-if-changed=../window/windows/pplay.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("windows/pplay.rc", ["pplay"], embed_resource::NONE).manifest_required().unwrap();
    }
}
