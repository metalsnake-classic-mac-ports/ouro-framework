//! Every check of a pack's zip, against the catalogue of the game it is
//! for. The library runs it on every submission, a game on every install.
//! It reads the zip from memory and decodes every picture and sound once;
//! nothing in the pack is run or written anywhere.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use crate::catalogue::Catalogue;
use crate::manifest::{self, Kind, Manifest};

/// The largest pack, as a zip.
pub const MAX_ZIP: usize = 50 * 1000 * 1000;
/// The most a pack may hold unpacked.
pub const MAX_UNPACKED: u64 = 150 * 1000 * 1000;
/// A file larger than [`RATIO_FROM`] unpacked may not be packed more than
/// this many times smaller (zip bombs).
pub const MAX_RATIO: u64 = 20;
pub const RATIO_FROM: u64 = 1000 * 1000;
/// A pack holds at most this many times as many files as the game's data
/// pack (a first guess, FORMAT.md).
pub const FILES_PER_GAME_FILE: usize = 4;
/// The largest picture: per side, and in pixels.
pub const MAX_SIDE: u32 = 8192;
pub const MAX_PIXELS: u64 = 16 * 1024 * 1024;
/// The longest sound, in seconds.
pub const MAX_SECONDS: u64 = 20 * 60;

/// The preview picture's file name.
pub const PREVIEW: &str = "preview.png";

/// What the zip tools of the systems add, left out of a pack without a
/// word against it.
fn is_clutter(path: &str) -> bool {
    path.starts_with("__MACOSX/") || path.rsplit('/').next().is_some_and(|name| name == ".DS_Store" || name == "Thumbs.db" || name == "desktop.ini")
}

/// What the checks found.
#[derive(Debug, Default)]
pub struct Report {
    /// The manifest, when it could be read
    pub manifest: Option<Manifest>,
    /// The pack's files with their bytes (clutter left out), when there
    /// was no problem reading them
    pub files: BTreeMap<String, Vec<u8>>,
    /// The game's files the pack replaces
    pub replaced: Vec<String>,
    /// Clutter left out (`__MACOSX/`, `.DS_Store`)
    pub left_out: Vec<String>,
    /// Every problem; none means the pack is good
    pub problems: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Check a pack's zip for the game of `catalogue`.
pub fn check(zip_bytes: &[u8], catalogue: &Catalogue) -> Report {
    let mut report = Report::default();
    if zip_bytes.len() > MAX_ZIP {
        report.problems.push(format!("the zip is {} MB, more than {} MB", zip_bytes.len() / 1_000_000, MAX_ZIP / 1_000_000));
        return report;
    }
    let files = match unpack(zip_bytes, catalogue.files.len() * FILES_PER_GAME_FILE, &mut report) {
        Some(files) => files,
        None => return report,
    };

    // the manifest first: the other checks need its kind and scale
    let manifest = match files.get(manifest::FILE) {
        None => {
            report.problems.push(format!("{} is missing (at the top of the zip, not in a folder)", manifest::FILE));
            None
        }
        Some(bytes) => match Manifest::parse(bytes) {
            Ok(manifest) => Some(manifest),
            Err(problems) => {
                report.problems.extend(problems);
                None
            }
        },
    };
    if let Some(manifest) = &manifest {
        if manifest.game != catalogue.game {
            report.problems.push(format!("the pack is for {}, the catalogue for {}", manifest.game, catalogue.game));
        }
        if !manifest.port.matches(&catalogue.port) {
            report.problems.push(format!("the pack's port range {} does not hold {}'s port {}", manifest.port, catalogue.game, catalogue.port));
        }
    }
    // without a manifest the kind and scale are not known: the checks that
    // need them are left out, so the report is not full of follow-ups
    let scale = manifest.as_ref().map(|manifest| manifest.scale);
    let kind = manifest.as_ref().map(|manifest| manifest.kind);

    match files.get(PREVIEW) {
        None => report.problems.push(format!("{PREVIEW} is missing (at the top of the zip)")),
        Some(bytes) => {
            if let Ok((width, height)) = check_picture(PREVIEW, bytes, &mut report) {
                let (screen_width, screen_height) = catalogue.screen;
                let whole = width % screen_width == 0 && height % screen_height == 0 && width / screen_width == height / screen_height;
                if !whole {
                    report.problems.push(format!("{PREVIEW} is {width}x{height}, not the game's screen {screen_width}x{screen_height} or a whole multiple of it"));
                }
            }
        }
    }

    let folders = catalogue.folders();
    for (path, bytes) in &files {
        if path == manifest::FILE || path == PREVIEW {
            continue;
        }
        let in_game = catalogue.files.get(path);
        match (kind, in_game) {
            (_, Some(_)) => report.replaced.push(path.clone()),
            (None, None) => {}
            (Some(Kind::Mod), None) => {
                report.problems.push(format!("{path}: not a file of the game (a mod only replaces the game's files)"));
                continue;
            }
            (Some(Kind::Levels), None) => {
                if !path.split_once('/').is_some_and(|(folder, _)| folders.contains(&folder)) {
                    report.problems.push(format!("{path}: not in one of the game's folders ({})", folders.join(", ")));
                    continue;
                }
            }
        }
        let Ok(size) = check_content(path, bytes, &mut report) else { continue };
        if let (Some(Some((width, height))), Some((pack_width, pack_height)), Some(scale)) = (in_game, size, scale)
            && (pack_width, pack_height) != (width * scale, height * scale)
        {
            report.problems.push(format!("{path} is {pack_width}x{pack_height}, not {}x{} (the game's {width}x{height} at scale {scale})", width * scale, height * scale));
        }
    }

    report.manifest = manifest;
    if report.ok() {
        report.files = files;
    }
    report
}

/// Only the manifest of a pack's zip, for listing packs already installed
/// (checked when they were added) or files in a file browser: from a file
/// it reads only the zip's directory and the manifest. Err: why it cannot
/// be read.
pub fn read_manifest(zip_file: impl Read + std::io::Seek) -> Result<Manifest, Vec<String>> {
    let mut zip = zip::ZipArchive::new(zip_file).map_err(|error| vec![format!("not a zip file that can be read: {error}")])?;
    let entry = zip.by_name(manifest::FILE).map_err(|_| vec![format!("{} is missing", manifest::FILE)])?;
    let mut bytes = Vec::new();
    // one byte more than a manifest may have, so Manifest::parse says it is too large
    entry.take(manifest::MAX_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|error| vec![format!("{}: {error}", manifest::FILE)])?;
    Manifest::parse(&bytes)
}

/// A path as it may stand in a pack: relative, '/' between its parts, no
/// part empty, "." or "..", no backslash or colon (Windows), no control
/// characters.
fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Read every file of the zip, with the limits on size, ratio, count and
/// paths. None when the zip cannot be read at all or breaks a limit (the
/// problem is in the report).
fn unpack(zip_bytes: &[u8], max_files: usize, report: &mut Report) -> Option<BTreeMap<String, Vec<u8>>> {
    let mut zip = match zip::ZipArchive::new(Cursor::new(zip_bytes)) {
        Ok(zip) => zip,
        Err(error) => {
            report.problems.push(format!("not a zip file that can be read: {error}"));
            return None;
        }
    };
    let mut files = BTreeMap::new();
    // lower-case path → path: two files that differ only in case are one
    // file on macOS and Windows
    let mut folded = BTreeMap::new();
    let mut unpacked = 0u64;
    for index in 0..zip.len() {
        let mut entry = match zip.by_index(index) {
            Ok(entry) => entry,
            Err(error) => {
                report.problems.push(format!("file {index} of the zip cannot be read: {error}"));
                return None;
            }
        };
        let path = match entry.name() {
            Ok(path) => path.to_string(),
            Err(_) => {
                report.problems.push(format!("file {index} of the zip: its name is not UTF-8"));
                return None;
            }
        };
        if !safe_path(path.trim_end_matches('/')) {
            report.problems.push(format!("\"{path}\": not a plain relative path"));
            return None;
        }
        if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            report.problems.push(format!("{path}: a link; a pack holds only files"));
            return None;
        }
        if entry.is_dir() {
            continue;
        }
        if is_clutter(&path) {
            report.left_out.push(path);
            continue;
        }
        if files.len() == max_files {
            report.problems.push(format!("more than {max_files} files (4 times the game's)"));
            return None;
        }
        let declared = entry.size();
        if declared > RATIO_FROM && declared > entry.compressed_size().saturating_mul(MAX_RATIO) {
            report.problems.push(format!("{path}: packed more than {MAX_RATIO} times smaller than it is"));
            return None;
        }
        if unpacked + declared > MAX_UNPACKED {
            report.problems.push(format!("more than {} MB unpacked", MAX_UNPACKED / 1_000_000));
            return None;
        }
        // read one byte more than declared, so a file larger than it says
        // is caught without reading all of it
        let mut bytes = Vec::new();
        if let Err(error) = (&mut entry).take(declared + 1).read_to_end(&mut bytes) {
            report.problems.push(format!("{path}: {error}"));
            return None;
        }
        if bytes.len() as u64 != declared {
            report.problems.push(format!("{path}: its size is not the one the zip gives"));
            return None;
        }
        unpacked += declared;
        if let Some(other) = folded.insert(path.to_lowercase(), path.clone()) {
            report.problems.push(format!("{path} and {other} differ only in upper and lower case"));
            return None;
        }
        files.insert(path, bytes);
    }
    Some(files)
}

/// Check a file's content by its type. Ok: its picture size for a
/// picture, else None. Err: the problem is in the report.
fn check_content(path: &str, bytes: &[u8], report: &mut Report) -> Result<Option<(u32, u32)>, ()> {
    let extension = path.rsplit_once('.').map(|(_, extension)| extension).unwrap_or("");
    match extension {
        "png" => check_picture(path, bytes, report).map(Some),
        "wav" => check_sound(path, report, || {
            let reader = hound::WavReader::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
            let spec = reader.spec();
            let seconds = u64::from(reader.duration()) / u64::from(spec.sample_rate.max(1));
            if seconds > MAX_SECONDS {
                return Err(TOO_LONG.to_string());
            }
            let mut reader = reader;
            match spec.sample_format {
                hound::SampleFormat::Int => reader.samples::<i32>().try_for_each(|sample| sample.map(drop)),
                hound::SampleFormat::Float => reader.samples::<f32>().try_for_each(|sample| sample.map(drop)),
            }
            .map_err(|error| error.to_string())
        }),
        "flac" => check_sound(path, report, || {
            let mut reader = claxon::FlacReader::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
            let info = reader.streaminfo();
            let seconds = info.samples.unwrap_or(0) / u64::from(info.sample_rate.max(1));
            if seconds > MAX_SECONDS {
                return Err(TOO_LONG.to_string());
            }
            reader.samples().try_for_each(|sample| sample.map(drop)).map_err(|error| error.to_string())
        }),
        "ogg" => check_sound(path, report, || {
            let mut reader = lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)).map_err(|error| error.to_string())?;
            let rate = u64::from(reader.ident_hdr.audio_sample_rate.max(1));
            let channels = u64::from(reader.ident_hdr.audio_channels.max(1));
            // an Ogg file does not say its length: count while decoding
            let mut samples = 0u64;
            while let Some(packet) = reader.read_dec_packet_itl().map_err(|error| error.to_string())? {
                samples += packet.len() as u64 / channels;
                if samples / rate > MAX_SECONDS {
                    return Err(TOO_LONG.to_string());
                }
            }
            Ok(())
        }),
        "txt" | "gpl" | "toml" => match std::str::from_utf8(bytes) {
            Ok(_) => Ok(None),
            Err(_) => {
                report.problems.push(format!("{path}: not UTF-8 text"));
                Err(())
            }
        },
        _ => {
            report.problems.push(format!("{path}: not a type a pack may hold (png, wav, flac, ogg, txt)"));
            Err(())
        }
    }
}

/// What the decoders give for a sound over [`MAX_SECONDS`].
const TOO_LONG: &str = "too long";

/// Decode a sound with `decode`, which reads it whole.
fn check_sound(path: &str, report: &mut Report, decode: impl FnOnce() -> Result<(), String>) -> Result<Option<(u32, u32)>, ()> {
    match decode() {
        Ok(()) => Ok(None),
        Err(error) if error == TOO_LONG => {
            report.problems.push(format!("{path}: longer than {} minutes", MAX_SECONDS / 60));
            Err(())
        }
        Err(error) => {
            report.problems.push(format!("{path}: not a sound that can be read ({error})"));
            Err(())
        }
    }
}

/// Decode a PNG whole. Ok: its size.
fn check_picture(path: &str, bytes: &[u8], report: &mut Report) -> Result<(u32, u32), ()> {
    let mut problem = |text: String| {
        report.problems.push(format!("{path}: {text}"));
        Err(())
    };
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = match decoder.read_info() {
        Ok(reader) => reader,
        Err(error) => return problem(format!("not a PNG picture that can be read ({error})")),
    };
    let (width, height) = (reader.info().width, reader.info().height);
    // the size first: a small file may claim a huge picture
    if width > MAX_SIDE || height > MAX_SIDE || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return problem(format!("{width}x{height} is larger than a pack's pictures may be"));
    }
    let Some(buffer_size) = reader.output_buffer_size() else { return problem("too large".to_string()) };
    let mut buffer = vec![0; buffer_size];
    if let Err(error) = reader.next_frame(&mut buffer) {
        return problem(format!("not a PNG picture that can be read ({error})"));
    }
    Ok((width, height))
}
