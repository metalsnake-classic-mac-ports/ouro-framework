//! The packs installed for a game: a folder `packs` in the game's
//! preferences with a file `<id>-<version>.zip` for each. A pack is checked
//! when it is added; later only its manifest is read to list it.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use crate::check::{PREVIEW, Report, check, read_manifest};
use crate::{Catalogue, Kind, Manifest};

/// The ids of the packs installed from the pack library, one a line: its
/// screen lists those the library no longer has as withdrawn.
const FROM_LIBRARY: &str = "from-library.txt";

/// A pack in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub file: PathBuf,
    pub manifest: Manifest,
}

impl Installed {
    pub fn is_mod(&self) -> bool {
        self.manifest.kind == Kind::Mod
    }

    /// The pack's `preview.png`.
    pub fn preview(&self) -> Option<Vec<u8>> {
        let mut zip = zip::ZipArchive::new(File::open(&self.file).ok()?).ok()?;
        let mut png = Vec::new();
        zip.by_name(PREVIEW).ok()?.read_to_end(&mut png).ok()?;
        Some(png)
    }
}

/// The manifest of the file at `path`, if it is a pack for the game.
pub fn manifest_of(path: &Path, game: &str) -> Option<Manifest> {
    read_manifest(File::open(path).ok()?).ok().filter(|manifest| manifest.game == game)
}

#[derive(Clone, Debug)]
pub struct Store {
    folder: PathBuf,
    game: String,
}

impl Store {
    /// The packs of `game` in `folder`, which need not be there yet.
    pub fn new(folder: PathBuf, game: &str) -> Store {
        Store { folder, game: game.to_string() }
    }

    /// The packs installed: level packs first, each kind by name.
    pub fn installed(&self) -> Vec<Installed> {
        let Ok(entries) = std::fs::read_dir(&self.folder) else { return Vec::new() };
        let zips = entries.flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|extension| extension == "zip"));
        let mut packs: Vec<Installed> = zips.filter_map(|file| Some(Installed { manifest: manifest_of(&file, &self.game)?, file })).collect();
        packs.sort_by_key(|pack| (pack.is_mod(), pack.manifest.name.to_lowercase(), pack.manifest.id.clone()));
        packs
    }

    pub fn get(&self, id: &str) -> Option<Installed> {
        self.installed().into_iter().find(|pack| pack.manifest.id == id)
    }

    /// Checks a pack and installs it in place of any other version of it.
    /// `accept` is asked last, with a report without problems: what only the
    /// game itself can say. Err: the first problem (all go to stderr).
    pub fn add(&self, bytes: &[u8], catalogue: &Catalogue, accept: impl FnOnce(&Report) -> Result<(), String>) -> Result<Installed, String> {
        // said first and plainly: a player may well pick another game's pack
        let manifest = read_manifest(Cursor::new(bytes)).map_err(|problems| problems.join("; "))?;
        if manifest.game != self.game {
            return Err(format!("it is a pack for another game ({})", manifest.game));
        }
        let report = check(bytes, catalogue);
        if let Some(first) = report.problems.first() {
            report.problems.iter().for_each(|problem| eprintln!("{}: {problem}", manifest.name));
            return Err(first.clone());
        }
        accept(&report)?;

        let failed = |error: std::io::Error| format!("it cannot be kept: {error}");
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        let others: Vec<Installed> = self.installed().into_iter().filter(|pack| pack.manifest.id == manifest.id).collect();
        let file = self.folder.join(format!("{}-{}.zip", manifest.id, manifest.version));
        // written under another name first, so that a full disk leaves the old version as it is
        let unfinished = file.with_extension("part");
        std::fs::write(&unfinished, bytes).and_then(|()| std::fs::rename(&unfinished, &file)).map_err(|error| {
            let _ = std::fs::remove_file(&unfinished);
            failed(error)
        })?;
        for other in others.iter().filter(|other| other.file != file) {
            if let Err(error) = std::fs::remove_file(&other.file) {
                eprintln!("{}: {error}", other.file.display());
            }
        }
        Ok(Installed { file, manifest })
    }

    pub fn remove(&self, pack: &Installed) -> Result<(), String> {
        std::fs::remove_file(&pack.file).map_err(|error| error.to_string())?;
        let mut ids = self.from_library();
        if ids.contains(&pack.manifest.id) {
            ids.retain(|id| *id != pack.manifest.id);
            self.write_from_library(&ids);
        }
        Ok(())
    }

    /// The ids of the packs installed from the pack library.
    pub fn from_library(&self) -> Vec<String> {
        let text = std::fs::read_to_string(self.folder.join(FROM_LIBRARY)).unwrap_or_default();
        text.lines().map(str::trim).filter(|id| !id.is_empty()).map(String::from).collect()
    }

    /// Notes that an installed pack came from the pack library.
    pub fn mark_from_library(&self, id: &str) {
        let mut ids = self.from_library();
        if !ids.iter().any(|known| known == id) {
            ids.push(id.to_string());
            self.write_from_library(&ids);
        }
    }

    fn write_from_library(&self, ids: &[String]) {
        let text: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let file = self.folder.join(FROM_LIBRARY);
        if let Err(error) = std::fs::write(&file, text) {
            eprintln!("{}: {error}", file.display());
        }
    }
}
