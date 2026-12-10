//! The pack checks on zips built here: a good mod and level pack, then one
//! broken thing at a time.

use std::io::{Cursor, Write};

use ouro_pack::{Catalogue, check};
use zip::write::SimpleFileOptions;

const MANIFEST: &str = r#"
format = 1
id = "smooth-sammy"
name = "Smooth Sammy"
version = "1.0.0"
kind = "mod"
authors = ["Jane Doe"]
licence = "CC-BY-4.0"
description = "Sammy at twice the size."

[game]
id = "sammy"
port = ">=0.1"

[graphics]
scale = 2
"#;

fn catalogue() -> Catalogue {
    Catalogue::parse(
        "Ouro pack catalogue 1\ngame sammy\nport 0.1.0\nscreen 64x48\npicture 4x3 frames/robot/roll-1.png\nfile sounds/128.wav\nfile texts/ending.txt\n",
    )
    .unwrap()
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&vec![200; (width * height * 4) as usize]).unwrap();
    writer.finish().unwrap();
    out
}

fn wav(samples: usize) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let spec = hound::WavSpec { channels: 1, sample_rate: 22050, bits_per_sample: 8, sample_format: hound::SampleFormat::Int };
    let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
    for index in 0..samples {
        writer.write_sample((index % 50) as i8).unwrap();
    }
    writer.finalize().unwrap();
    out.into_inner()
}

/// The files of a good mod: manifest, preview (the screen at scale 2),
/// a frame at scale 2, a sound.
fn good_files() -> Vec<(String, Vec<u8>)> {
    vec![
        ("pack.toml".into(), MANIFEST.as_bytes().to_vec()),
        ("preview.png".into(), png(128, 96)),
        ("frames/robot/roll-1.png".into(), png(8, 6)),
        ("sounds/128.wav".into(), wav(1000)),
    ]
}

fn zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in files {
        writer.start_file(path.as_str(), SimpleFileOptions::default()).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// The problems of the good mod with `change` made to its files.
fn problems(change: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> Vec<String> {
    let mut files = good_files();
    change(&mut files);
    check(&zip(&files), &catalogue()).problems
}

fn set(files: &mut Vec<(String, Vec<u8>)>, path: &str, bytes: Vec<u8>) {
    match files.iter_mut().find(|(name, _)| name == path) {
        Some(file) => file.1 = bytes,
        None => files.push((path.into(), bytes)),
    }
}

fn assert_one_problem(problems: Vec<String>, containing: &str) {
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains(containing), "{problems:?}");
}

#[test]
fn a_good_mod_passes() {
    let report = check(&zip(&good_files()), &catalogue());
    assert!(report.ok(), "{:?}", report.problems);
    assert_eq!(report.replaced, ["frames/robot/roll-1.png", "sounds/128.wav"]);
    assert_eq!(report.manifest.unwrap().id, "smooth-sammy");
    assert_eq!(report.files.len(), 4);
}

#[test]
fn clutter_is_left_out() {
    let mut files = good_files();
    files.push(("__MACOSX/frames/._roll-1.png".into(), vec![0; 10]));
    files.push(("frames/.DS_Store".into(), vec![0; 10]));
    let report = check(&zip(&files), &catalogue());
    assert!(report.ok(), "{:?}", report.problems);
    assert_eq!(report.left_out.len(), 2);
}

#[test]
fn manifest_and_preview_are_needed() {
    assert_one_problem(problems(|files| files.retain(|(path, _)| path != "pack.toml")), "pack.toml is missing");
    assert_one_problem(problems(|files| files.retain(|(path, _)| path != "preview.png")), "preview.png is missing");
    assert_one_problem(problems(|files| set(files, "preview.png", png(100, 96))), "whole multiple");
}

#[test]
fn a_mod_only_replaces_the_games_files() {
    assert_one_problem(problems(|files| set(files, "frames/robot/new.png", png(8, 6))), "not a file of the game");
}

#[test]
fn pictures_at_the_packs_scale() {
    assert_one_problem(problems(|files| set(files, "frames/robot/roll-1.png", png(4, 3))), "at scale 2");
}

#[test]
fn contents_are_what_their_names_say() {
    assert_one_problem(problems(|files| set(files, "frames/robot/roll-1.png", wav(10))), "not a PNG");
    assert_one_problem(problems(|files| set(files, "sounds/128.wav", png(8, 6))), "not a sound");
    let mut cut = wav(1000);
    cut.truncate(cut.len() - 400);
    assert_one_problem(problems(|files| set(files, "sounds/128.wav", cut)), "not a sound");
    assert_one_problem(problems(|files| set(files, "texts/ending.txt", vec![0xff, 0xfe, 0x00])), "not UTF-8");
}

#[test]
fn only_known_types() {
    let catalogue = Catalogue::parse("Ouro pack catalogue 1\ngame sammy\nport 0.1.0\nscreen 64x48\nfile tools/run.sh\n").unwrap();
    let mut files = good_files();
    files.retain(|(path, _)| !path.starts_with("frames/") && !path.starts_with("sounds/"));
    files.push(("tools/run.sh".into(), b"rm -rf ~".to_vec()));
    let mut problems = check(&zip(&files), &catalogue).problems;
    problems.retain(|problem| !problem.contains("preview.png"));
    assert_one_problem(problems, "not a type a pack may hold");
}

#[test]
fn unsafe_paths_are_refused() {
    for path in ["../evil.png", "/etc/evil.png", "frames/../../evil.png", "C:/evil.png", "frames\\evil.png", "frames//evil.png"] {
        assert_one_problem(problems(|files| set(files, path, png(8, 6))), "not a plain relative path");
    }
}

#[test]
fn links_are_refused() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in good_files() {
        writer.start_file(path.as_str(), SimpleFileOptions::default()).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.add_symlink("sounds/link.wav", "/etc/passwd", SimpleFileOptions::default()).unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    assert_one_problem(check(&bytes, &catalogue()).problems, "a link");
}

#[test]
fn names_that_differ_only_in_case() {
    let catalogue = Catalogue::parse(
        "Ouro pack catalogue 1\ngame sammy\nport 0.1.0\nscreen 64x48\npicture 4x3 frames/robot/roll-1.png\npicture 4x3 frames/robot/Roll-1.png\n",
    )
    .unwrap();
    let mut files = good_files();
    files.retain(|(path, _)| path != "sounds/128.wav");
    files.push(("frames/robot/Roll-1.png".into(), png(8, 6)));
    assert_one_problem(check(&zip(&files), &catalogue).problems, "upper and lower case");
}

#[test]
fn zip_bombs_and_size_limits() {
    // 2 MB of zeros pack to a few KB: more than 20 times smaller
    assert_one_problem(problems(|files| set(files, "texts/ending.txt", vec![b'0'; 2_000_000])), "times smaller");
    // a small file may pack well (a level of zeros)
    assert!(problems(|files| set(files, "texts/ending.txt", vec![b'0'; 100_000])).is_empty());
    // a picture that claims a huge size
    assert_one_problem(problems(|files| set(files, "frames/robot/roll-1.png", png(9000, 1))), "larger than");
    assert_one_problem(check(&vec![0; ouro_pack::check::MAX_ZIP + 1], &catalogue()).problems, "more than 50 MB");
}

#[test]
fn file_count_is_limited() {
    // the catalogue has 3 files: at most 12 in a pack
    let mut files = good_files();
    for number in 0..9 {
        files.push((format!("__MACOSX/{number}"), vec![1]));
        files.push((format!("texts/ending-{number}.txt"), vec![b'a']));
    }
    assert_one_problem(check(&zip(&files), &catalogue()).problems, "more than 12 files");
}

#[test]
fn not_a_zip() {
    assert_one_problem(check(b"hello", &catalogue()).problems, "not a zip");
}

#[test]
fn game_and_port_must_fit() {
    assert_one_problem(problems(|files| set(files, "pack.toml", MANIFEST.replace(">=0.1", ">=0.2").into_bytes())), "does not hold");
    let harry = MANIFEST.replace("id = \"sammy\"", "id = \"harry\"");
    assert_one_problem(problems(|files| set(files, "pack.toml", harry.into_bytes())), "the pack is for harry");
}

#[test]
fn a_level_pack_adds_files_in_the_games_folders() {
    let levels = MANIFEST.replace("kind = \"mod\"", "kind = \"levels\"");
    let ok = problems(|files| {
        set(files, "pack.toml", levels.clone().into_bytes());
        set(files, "texts/level-1.txt", b"a new level".to_vec());
        // a new picture of its own may have any size
        set(files, "frames/robot/boss.png", png(5, 5));
    });
    assert!(ok.is_empty(), "{ok:?}");
    let outside = problems(|files| {
        set(files, "pack.toml", levels.clone().into_bytes());
        set(files, "elsewhere/level-1.txt", b"a new level".to_vec());
    });
    assert_one_problem(outside, "not in one of the game's folders");
}

#[test]
fn a_picture_broken_after_its_header() {
    // the header reads; a byte of the picture data is changed (signature 8
    // bytes, IHDR chunk 25, then the IDAT chunk's length and name)
    let mut broken = png(8, 6);
    broken[8 + 25 + 8 + 3] ^= 0x55;
    assert_one_problem(problems(|files| set(files, "frames/robot/roll-1.png", broken)), "not a PNG");
}

#[test]
fn a_zip_that_says_a_file_is_smaller_than_it_is() {
    // stored (not compressed), so the sizes stand plainly in the headers
    let text = b"The end of the game.".to_vec();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (path, bytes) in good_files().into_iter().chain([("texts/ending.txt".to_string(), text.clone())]) {
        writer.start_file(path.as_str(), stored).unwrap();
        writer.write_all(&bytes).unwrap();
    }
    let mut bytes = writer.finish().unwrap().into_inner();
    // every header's uncompressed size 20 (the text's) becomes 5
    let (from, to) = ((text.len() as u32).to_le_bytes(), 5u32.to_le_bytes());
    let mut changed = 0;
    for position in 0..bytes.len() - 4 {
        // local header: size at +22; central directory: size at +24
        let at = match &bytes[position..position + 4] {
            b"PK\x03\x04" => position + 22,
            b"PK\x01\x02" => position + 24,
            _ => continue,
        };
        if bytes[at..at + 4] == from {
            bytes[at..at + 4].copy_from_slice(&to);
            changed += 1;
        }
    }
    assert_eq!(changed, 2);
    let problems = check(&bytes, &catalogue()).problems;
    assert_eq!(problems.len(), 1, "{problems:?}");
}

#[test]
fn sounds_are_at_most_20_minutes() {
    // noise, so the zip cannot pack it well and only the length can be the problem:
    // 21 minutes of 8-bit mono at 22050 Hz are about 28 MB
    let samples = 22050 * 60 * 21;
    let mut out = Cursor::new(Vec::new());
    let spec = hound::WavSpec { channels: 1, sample_rate: 22050, bits_per_sample: 8, sample_format: hound::SampleFormat::Int };
    let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
    let mut seed = 1u32;
    for _ in 0..samples {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        writer.write_sample((seed >> 24) as i8).unwrap();
    }
    writer.finalize().unwrap();
    assert_one_problem(problems(|files| set(files, "sounds/128.wav", out.into_inner())), "longer than 20 minutes");
}

#[test]
fn the_manifest_alone() {
    assert_eq!(ouro_pack::read_manifest(Cursor::new(zip(&good_files()))).unwrap().id, "smooth-sammy");
    let mut files = good_files();
    files.retain(|(path, _)| path != "pack.toml");
    assert!(ouro_pack::read_manifest(Cursor::new(zip(&files))).is_err());
}

#[test]
fn a_catalogue_from_files_already_read() {
    let frame = png(4, 3);
    let files = [("pack.txt", b"Quagmire data pack 1\n".as_slice()), ("frames/a.png", frame.as_slice()), ("sounds/1.wav", b"RIFF".as_slice())];
    let catalogue = Catalogue::from_files(files, "quagmire", semver::Version::new(0, 1, 0), (512, 364)).unwrap();
    assert_eq!(catalogue.files.len(), 2, "pack.txt is not a file a pack replaces");
    assert_eq!(catalogue.files["frames/a.png"], Some((4, 3)));
}
