//! The logo is optional at build time. When present, it is embedded for the tray and window
//! icons (`cfg(has_logo)`), and as the .exe icon that Explorer, shortcuts and the taskbar show.

use std::path::Path;
use std::process::Command;

#[path = "src/logo.rs"]
mod logo;

const LOGO: &str = "assets/logo/Litepen.png";
/// The sizes Windows picks from for Explorer views, shortcuts, the taskbar and Alt+Tab.
const ICON_SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];

fn main() {
    // Watch the folder, not just the file: a file restored with an old mtime (or added later)
    // changes the folder's mtime, whereas cargo would miss it on the file alone.
    println!("cargo:rerun-if-changed=assets/logo");
    println!("cargo:rerun-if-changed=src/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rustc-check-cfg=cfg(has_logo)");
    if !Path::new(LOGO).exists() {
        return;
    }
    println!("cargo:rustc-cfg=has_logo");

    if let Err(e) = embed_exe_icon() {
        // A release without its icon is a broken release; a dev build without one is fine.
        if std::env::var("PROFILE").as_deref() == Ok("release") {
            panic!("could not embed the .exe icon: {e}");
        }
        println!("cargo:warning=.exe icon not embedded: {e}");
    }
}

/// Write the icon as a compiled resource (.res), convert it to an object file with windres
/// (part of the GNU toolchain's binutils) and link it into the executable. Writing the .res
/// directly means windres needs no C preprocessor, unlike when it compiles an .rc script.
fn embed_exe_icon() -> Result<(), String> {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").map_err(|e| e.to_string())?);
    let png = std::fs::read(LOGO).map_err(|e| e.to_string())?;
    let res = out.join("litepen.res");
    std::fs::write(&res, icon_res(&png)?).map_err(|e| e.to_string())?;

    let obj = out.join("litepen-icon.o");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".into());
    let status = Command::new(&windres)
        .args([
            "--input-format",
            "res",
            "--output-format",
            "coff",
            "--input",
        ])
        .arg(&res)
        .arg("--output")
        .arg(&obj)
        .status()
        .map_err(|e| {
            format!("could not run {windres} ({e}); install MinGW-w64 binutils or set WINDRES")
        })?;
    if !status.success() {
        return Err(format!("{windres} failed with {status}"));
    }
    println!("cargo:rustc-link-arg-bins={}", obj.display());
    Ok(())
}

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// The group's resource ID. Explorer uses the first icon group, so the ID itself is arbitrary.
const ICON_GROUP_ID: u16 = 1;

/// A .res file with one icon group: one RT_ICON per size (PNG-compressed, which Windows supports
/// at every size) and the RT_GROUP_ICON directory that lists them.
fn icon_res(png: &[u8]) -> Result<Vec<u8>, String> {
    let images = ICON_SIZES
        .iter()
        .map(|&size| {
            logo::emblem(png, size)
                .ok_or("could not crop the logo")?
                .encode_png()
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, String>>()?;

    // A .res file starts with an empty entry that marks it as 32-bit.
    let mut res = Vec::new();
    push_resource(&mut res, 0, 0, &[]);

    // GRPICONDIR: reserved, type 1 (icon), image count; then one GRPICONDIRENTRY per image.
    let mut group = Vec::new();
    for v in [0u16, 1, images.len() as u16] {
        group.extend(v.to_le_bytes());
    }
    for (i, (&size, data)) in ICON_SIZES.iter().zip(&images).enumerate() {
        let id = i as u16 + 1;
        push_resource(&mut res, RT_ICON, id, data);
        // Width and height (0 means 256), palette size, reserved, color planes, bits per pixel,
        // data size, and the RT_ICON resource ID.
        let side = if size >= 256 { 0 } else { size as u8 };
        group.extend([side, side, 0, 0]);
        group.extend(1u16.to_le_bytes());
        group.extend(32u16.to_le_bytes());
        group.extend((data.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    push_resource(&mut res, RT_GROUP_ICON, ICON_GROUP_ID, &group);
    Ok(res)
}

/// Append one resource with a numeric type and ID: its 32-byte header, then its data padded to
/// a 4-byte boundary.
fn push_resource(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    const HEADER_SIZE: u32 = 32;
    // Moveable, pure and discardable, as resource compilers mark icons.
    const MEMORY_FLAGS: u16 = 0x1030;
    const LANG_NEUTRAL: u16 = 0;
    let flags = if kind == 0 { 0 } else { MEMORY_FLAGS };
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(HEADER_SIZE.to_le_bytes());
    for v in [0xFFFF, kind, 0xFFFF, id] {
        res.extend(v.to_le_bytes());
    }
    res.extend(0u32.to_le_bytes()); // data version
    res.extend(flags.to_le_bytes());
    res.extend(LANG_NEUTRAL.to_le_bytes());
    res.extend(0u32.to_le_bytes()); // version
    res.extend(0u32.to_le_bytes()); // characteristics
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
