//! Installing, updating and removing packs in a folder of the test's own.

use std::io::{Cursor, Write};

use ouro_pack::{Catalogue, Store};
use zip::write::SimpleFileOptions;

fn catalogue() -> Catalogue {
    Catalogue::parse("Ouro pack catalogue 1\ngame thriller\nport 0.1.0\nscreen 4x3\nfile texts/a.txt\nfile levels/001.txt\n").unwrap()
}

fn pack(game: &str, kind: &str, id: &str, version: &str) -> Vec<u8> {
    let manifest = format!(
        "format = 1\nid = \"{id}\"\nname = \"Name of {id}\"\nversion = \"{version}\"\nkind = \"{kind}\"\nauthors = [\"A\"]\nlicence = \"CC0-1.0\"\ndescription = \"Test\"\n[game]\nid = \"{game}\"\nport = \">=0.1\"\n"
    );
    let mut preview = Vec::new();
    let mut encoder = png::Encoder::new(&mut preview, 4, 3);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.write_header().unwrap().write_image_data(&[9; 12]).unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in [("pack.toml", manifest.into_bytes()), ("preview.png", preview), ("texts/a.txt", version.into())] {
        zip.start_file(path, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn packs_come_are_replaced_and_go() {
    let folder = std::env::temp_dir().join(format!("ouro-pack-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let store = Store::new(folder.clone(), "thriller");
    let add = |bytes: Vec<u8>| store.add(&bytes, &catalogue(), |_| Ok(()));
    let versions = || store.installed().iter().map(|pack| (pack.manifest.id.clone(), pack.manifest.version.to_string())).collect::<Vec<_>>();
    assert!(store.installed().is_empty());

    let first = add(pack("thriller", "mod", "a-mod", "1.0.0")).unwrap();
    store.mark_from_library("a-mod");
    store.mark_from_library("a-mod");
    assert!(first.is_mod() && first.preview().is_some());
    add(pack("thriller", "levels", "z-levels", "0.1.0")).unwrap();
    assert_eq!(versions(), [("z-levels".into(), "0.1.0".into()), ("a-mod".into(), "1.0.0".into())], "level packs first");

    // what is refused leaves the folder as it was
    assert!(add(pack("harry", "mod", "a-mod", "2.0.0")).unwrap_err().contains("another game"));
    assert!(add(b"no zip".to_vec()).unwrap_err().contains("not a zip"));
    let refused = store.add(&pack("thriller", "mod", "a-mod", "2.0.0"), &catalogue(), |report| Err(format!("{} files", report.files.len())));
    assert_eq!(refused.unwrap_err(), "3 files");
    assert_eq!(store.get("a-mod").unwrap(), first);

    let update = add(pack("thriller", "mod", "a-mod", "2.0.0")).unwrap();
    assert_eq!(versions()[1], ("a-mod".into(), "2.0.0".into()));
    assert!(!first.file.exists());
    add(pack("thriller", "mod", "a-mod", "2.0.0")).unwrap();
    assert!(update.file.exists(), "the same version again");
    assert_eq!(store.from_library(), ["a-mod"]);
    store.remove(&update).unwrap();
    assert!(store.get("a-mod").is_none() && store.from_library().is_empty());
    std::fs::remove_dir_all(&folder).unwrap();
}
