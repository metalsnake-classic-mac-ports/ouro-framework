//! The command-line tool as the library's Actions run it: check against a
//! folder of catalogues, publish into the index, remove from it.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&vec![90; (width * height * 3) as usize]).unwrap();
    writer.finish().unwrap();
    out
}

/// A Sammy mod `id` at `version` for the ports in `port`.
fn pack(id: &str, version: &str, port: &str) -> Vec<u8> {
    let manifest = format!(
        "format = 1\nid = \"{id}\"\nname = \"Pack {id}\"\nversion = \"{version}\"\nkind = \"mod\"\nauthors = [\"Jane\"]\n\
         licence = \"CC-BY-4.0\"\ndescription = \"A test.\"\n[game]\nid = \"sammy\"\nport = \"{port}\"\n"
    );
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in [("pack.toml", manifest.into_bytes()), ("preview.png", png(64, 48)), ("frames/a.png", png(4, 3))] {
        writer.start_file(path, SimpleFileOptions::default()).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// A folder with catalogues of Sammy 0.1.0 and 0.2.0 (in 0.2.0 the frame is
/// larger) and of Harry 0.3.0.
fn library(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ouro-pack-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("catalogue")).unwrap();
    let catalogue = |game: &str, port: &str, frame: &str| {
        let text = format!("Ouro pack catalogue 1\ngame {game}\nport {port}\nscreen 64x48\npicture {frame} frames/a.png\n");
        std::fs::write(dir.join(format!("catalogue/{game}-{port}.txt")), text).unwrap();
    };
    catalogue("sammy", "0.1.0", "4x3");
    catalogue("sammy", "0.2.0", "8x6");
    catalogue("harry", "0.3.0", "4x3");
    dir
}

fn run(dir: &Path, arguments: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ouro-pack")).current_dir(dir).args(arguments).output().unwrap();
    (output.status.code().unwrap_or(-1), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn check_picks_the_newest_catalogue_in_range() {
    let dir = library("pick");
    // for 0.1 only: checked against 0.1.0, where the frame is 4x3
    std::fs::write(dir.join("old.zip"), pack("old", "1.0.0", "~0.1")).unwrap();
    let (code, out) = run(&dir, &["check", "--json", "old.zip", "catalogue"]);
    assert_eq!(code, 0, "{out}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["catalogue"], "sammy 0.1.0");
    assert_eq!(report["manifest"]["id"], "old");
    assert_eq!(report["replaced"][0], "frames/a.png");
    assert_eq!(report["sha256"].as_str().unwrap().len(), 64);
    // for every version: checked against 0.2.0, where the 4x3 frame is wrong
    std::fs::write(dir.join("any.zip"), pack("any", "1.0.0", "*")).unwrap();
    let (code, out) = run(&dir, &["check", "--json", "any.zip", "catalogue"]);
    assert_eq!(code, 1);
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["catalogue"], "sammy 0.2.0");
    assert!(report["problems"][0].as_str().unwrap().contains("frames/a.png"), "{out}");
    // no port in range
    std::fs::write(dir.join("future.zip"), pack("future", "1.0.0", ">=5")).unwrap();
    let (code, out) = run(&dir, &["check", "future.zip", "catalogue"]);
    assert_eq!(code, 1);
    assert!(out.contains("can load packs yet"), "{out}");
    // not a zip at all
    std::fs::write(dir.join("text.zip"), b"hello").unwrap();
    let (code, out) = run(&dir, &["check", "--json", "text.zip", "catalogue"]);
    assert_eq!(code, 1, "{out}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn publish_and_remove() {
    let dir = library("publish");
    std::fs::write(dir.join("v1.zip"), pack("smooth", "1.0.0", "~0.1")).unwrap();
    std::fs::write(dir.join("v2.zip"), pack("smooth", "1.1.0", "~0.1")).unwrap();
    let (code, out) = run(&dir, &["publish", "v1.zip", "index.json", "org/ouro-packs", "2026-12-10", "out"]);
    assert_eq!((code, out.trim()), (0, "sammy-smooth-1.0.0"));
    assert!(dir.join("out/smooth-1.0.0.zip").exists() && dir.join("out/smooth-1.0.0-preview.png").exists());
    let (code, out) = run(&dir, &["publish", "v2.zip", "index.json", "org/ouro-packs", "2026-12-11", "out"]);
    assert_eq!((code, out.trim()), (0, "sammy-smooth-1.1.0"));
    // the same version again is refused, the index unchanged
    let (code, out) = run(&dir, &["publish", "v2.zip", "index.json", "org/ouro-packs", "2026-12-12", "out"]);
    assert_eq!(code, 2, "{out}");
    let index = ouro_pack::Index::parse(&std::fs::read_to_string(dir.join("index.json")).unwrap()).unwrap();
    assert_eq!(index.packs[0].versions.len(), 2);
    assert_eq!(index.packs[0].versions[1].zip, "https://github.com/org/ouro-packs/releases/download/sammy-smooth-1.1.0/smooth-1.1.0.zip");
    assert_eq!(index.packs[0].versions[0].sha256, ouro_pack::sha256_hex(&std::fs::read(dir.join("v1.zip")).unwrap()));

    let (code, out) = run(&dir, &["remove", "index.json", "smooth"]);
    assert_eq!((code, out.as_str()), (0, "sammy-smooth-1.0.0\nsammy-smooth-1.1.0\n"));
    assert!(ouro_pack::Index::parse(&std::fs::read_to_string(dir.join("index.json")).unwrap()).unwrap().packs.is_empty());
    let (code, _) = run(&dir, &["remove", "index.json", "smooth"]);
    assert_eq!(code, 2, "no such pack any more");
    std::fs::remove_dir_all(&dir).unwrap();
}
