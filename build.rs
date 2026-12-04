// ReBFCM Skate - licensed under the GNU General Public License v3.0 (see LICENSE.txt).
// The bundled Firefox runtime (assets/firefox.tar.xz) is Mozilla Firefox, licensed under the
// Mozilla Public License 2.0 (see LICENSE-Firefox.txt).

// Builds the game into the exe: unpacks assets/game.tar.xz (the game files, not playable on their
// own) and embeds every file, plus the trimmed Firefox runtime in assets/firefox.tar.xz.
use std::{env, fs, path::{Path, PathBuf}};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() { walk(&p, out) } else { out.push(p) }
    }
}

fn main() {
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());

    // Game files: unpacked from the pack at build time, then embedded.
    let pack = here.join("assets").join("game.tar.xz");
    let root = out.join("game");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let f = fs::File::open(&pack).expect("assets/game.tar.xz not found");
    tar::Archive::new(xz2::read::XzDecoder::new(f)).unpack(&root).expect("could not unpack assets/game.tar.xz");
    let mut files = vec![root.join("index.html")];
    walk(&root.join("cdn"), &mut files);
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for f in &files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
        code += &format!("    (\"/{rel}\", include_bytes!({:?})),\n", f.to_string_lossy());
    }
    code += "];\n";

    // Bundled trimmed Firefox runtime (tar.xz).
    let firefox = here.join("assets").join("firefox.tar.xz").canonicalize().expect("assets/firefox.tar.xz not found");
    // Named by a fingerprint of its bytes, so a changed runtime always replaces the unpacked copy.
    let len = format!("{:016x}", fs::read(&firefox).unwrap().iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3)));
    code += &format!("pub static FIREFOX: &[u8] = include_bytes!({:?});\n", firefox.to_string_lossy());
    code += &format!("pub const FIREFOX_ID: &str = \"{len}\";\n");

    fs::write(out.join("files.rs"), code).unwrap();
    println!("cargo:rerun-if-changed={}", pack.display());
    println!("cargo:rerun-if-changed={}", firefox.display());

    // Exe icon: the game's own tab globe.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=globe.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("globe.ico");
        res.set("FileDescription", "ReBFCM Skate");
        res.set("ProductName", "ReBFCM Skate");
        res.compile().expect("could not embed the exe icon");
    }
}
