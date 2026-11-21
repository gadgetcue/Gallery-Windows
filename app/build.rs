// Embeds the icon, manifest and version info. windres chokes on spaces and '#' in paths,
// so the resource is compiled in the temp dir.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=icon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let work = env::temp_dir().join("gallery-native-res");
    let _ = fs::create_dir_all(&work);
    if fs::copy(manifest.join("icon.ico"), work.join("app.ico")).is_err() {
        return;
    }
    let _ = fs::copy(manifest.join("assets").join("app.manifest"), work.join("app.manifest"));
    let ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut n = ver.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    let (a, b, c) = (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0));
    let rc = format!(
        "1 ICON \"app.ico\"\n1 24 \"app.manifest\"\n1 VERSIONINFO\nFILEVERSION {a},{b},{c},0\nPRODUCTVERSION {a},{b},{c},0\nFILEOS 0x40004\nFILETYPE 0x1\n{{\n BLOCK \"StringFileInfo\"\n {{\n  BLOCK \"040904B0\"\n  {{\n   VALUE \"CompanyName\", \"GadgetCue\"\n   VALUE \"FileDescription\", \"Gallery\"\n   VALUE \"FileVersion\", \"{ver}\"\n   VALUE \"InternalName\", \"gallery\"\n   VALUE \"LegalCopyright\", \"Copyright (C) GadgetCue\"\n   VALUE \"OriginalFilename\", \"Gallery.exe\"\n   VALUE \"ProductName\", \"Gallery\"\n   VALUE \"ProductVersion\", \"{ver}\"\n  }}\n }}\n BLOCK \"VarFileInfo\"\n {{\n  VALUE \"Translation\", 0x409, 1200\n }}\n}}\n"
    );
    fs::write(work.join("app.rc"), rc).unwrap();
    let ok = Command::new("windres").current_dir(&work).args(["app.rc", "-O", "coff", "-o", "app_res.o"]).status().map(|s| s.success()).unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", work.join("app_res.o").display());
    } else {
        println!("cargo:warning=windres failed; exe icon not embedded");
    }
}
