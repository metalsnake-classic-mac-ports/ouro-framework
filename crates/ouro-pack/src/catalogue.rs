//! A catalogue: the files of a game's data pack, their paths and the size
//! of every picture, without their content. The library checks a mod
//! against it (the originals' data must not be in its public repository);
//! a port makes one from its own data pack ([`Catalogue::from_data_pack`])
//! to check a pack on install.
//!
//! As text, one entry per line:
//!
//! ```text
//! Ouro pack catalogue 1
//! game sammy
//! port 0.1.0
//! screen 640x480
//! picture 32x32 frames/robot/roll-1.png
//! file sounds/128.wav
//! ```
//!
//! A picture's size comes before its path, so a path may hold spaces.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use semver::Version;

/// The first line.
pub const FORMAT: &str = "Ouro pack catalogue 1";

/// The data pack's own marker, not a file a pack replaces.
const DATA_PACK_MARKER: &str = "pack.txt";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalogue {
    pub game: String,
    pub port: Version,
    /// The game's screen (width, height): a preview is a whole multiple of it
    pub screen: (u32, u32),
    /// Path → picture size (width, height), `None` for other files
    pub files: BTreeMap<String, Option<(u32, u32)>>,
}

fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once('x')?;
    Some((width.parse().ok()?, height.parse().ok()?))
}

impl Catalogue {
    pub fn parse(text: &str) -> Result<Catalogue, String> {
        let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        if lines.next() != Some(FORMAT) {
            return Err(format!("not a catalogue: the first line is not \"{FORMAT}\""));
        }
        let (mut game, mut port, mut screen) = (None, None, None);
        let mut files = BTreeMap::new();
        for line in lines {
            let (key, value) = line.split_once(' ').ok_or_else(|| format!("catalogue line \"{line}\""))?;
            match key {
                "game" => game = Some(value.to_string()),
                "port" => port = Some(Version::parse(value).map_err(|error| format!("catalogue port: {error}"))?),
                "screen" => screen = Some(parse_size(value).ok_or_else(|| format!("catalogue screen \"{value}\""))?),
                "file" => {
                    files.insert(value.to_string(), None);
                }
                "picture" => {
                    let (size, path) = value.split_once(' ').ok_or_else(|| format!("catalogue line \"{line}\""))?;
                    files.insert(path.to_string(), Some(parse_size(size).ok_or_else(|| format!("catalogue size \"{size}\""))?));
                }
                _ => return Err(format!("catalogue line \"{line}\"")),
            }
        }
        Ok(Catalogue {
            game: game.ok_or("catalogue without game")?,
            port: port.ok_or("catalogue without port")?,
            screen: screen.ok_or("catalogue without screen")?,
            files,
        })
    }

    pub fn to_text(&self) -> String {
        let mut text = format!("{FORMAT}\ngame {}\nport {}\nscreen {}x{}\n", self.game, self.port, self.screen.0, self.screen.1);
        for (path, size) in &self.files {
            match size {
                Some((width, height)) => text += &format!("picture {width}x{height} {path}\n"),
                None => text += &format!("file {path}\n"),
            }
        }
        text
    }

    /// The catalogue of a game's data pack (the zip the extract tool
    /// writes).
    pub fn from_data_pack(zip_bytes: &[u8], game: &str, port: Version, screen: (u32, u32)) -> Result<Catalogue, String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|error| format!("data pack: {error}"))?;
        let mut files = Vec::new();
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index).map_err(|error| format!("data pack: {error}"))?;
            if entry.is_dir() {
                continue;
            }
            let path = entry.name().map_err(|error| format!("data pack: {error}"))?.to_string();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|error| format!("{path}: {error}"))?;
            files.push((path, bytes));
        }
        Catalogue::from_files(files.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())), game, port, screen)
    }

    /// The catalogue of a game's data pack already read (a port's files
    /// by path).
    pub fn from_files<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>, game: &str, port: Version, screen: (u32, u32)) -> Result<Catalogue, String> {
        let mut catalogue = Catalogue { game: game.to_string(), port, screen, files: BTreeMap::new() };
        for (path, bytes) in files {
            if path == DATA_PACK_MARKER {
                continue;
            }
            let size = if path.ends_with(".png") {
                let decoder = png::Decoder::new(Cursor::new(bytes));
                let reader = decoder.read_info().map_err(|error| format!("{path}: {error}"))?;
                Some((reader.info().width, reader.info().height))
            } else {
                None
            };
            catalogue.files.insert(path.to_string(), size);
        }
        Ok(catalogue)
    }

    /// The top-level folders of the game's files (where a level pack may
    /// put new files).
    pub fn folders(&self) -> Vec<&str> {
        let mut folders: Vec<&str> = self.files.keys().filter_map(|path| path.split_once('/').map(|(folder, _)| folder)).collect();
        folders.dedup();
        folders
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trip() {
        let text = "Ouro pack catalogue 1\ngame sammy\nport 0.1.0\nscreen 640x480\npicture 32x32 frames/robot/roll-1.png\nfile sounds/128.wav\n";
        let catalogue = Catalogue::parse(text).unwrap();
        assert_eq!(catalogue.files["frames/robot/roll-1.png"], Some((32, 32)));
        assert_eq!(catalogue.files["sounds/128.wav"], None);
        assert_eq!(catalogue.folders(), ["frames", "sounds"]);
        assert_eq!(catalogue.to_text(), text);
    }

    #[test]
    fn paths_with_spaces() {
        let catalogue = Catalogue::parse("Ouro pack catalogue 1\ngame harry\nport 0.3.0\nscreen 512x384\nfile music/a b.wav\npicture 2x3 x y.png\n").unwrap();
        assert_eq!(catalogue.files["x y.png"], Some((2, 3)));
        assert_eq!(catalogue.files["music/a b.wav"], None);
    }
}
