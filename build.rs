//! The tray/window logo is optional (kept out of git); embed it only when present.
fn main() {
    // Watch the folder, not just the file: a file restored with an old mtime (or added later)
    // changes the folder's mtime, whereas cargo would miss it on the file alone.
    println!("cargo:rerun-if-changed=assets/logo");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(has_logo)");
    if std::path::Path::new("assets/logo/Litepen.png").exists() {
        println!("cargo:rustc-cfg=has_logo");
    }
}
