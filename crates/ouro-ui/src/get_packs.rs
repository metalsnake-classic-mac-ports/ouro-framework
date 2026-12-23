//! "Get packs online...": the pack library's packs for one game, with the
//! [`Online`] screen in front of them (feature `get-packs`). Threads of
//! their own fetch, so the screen keeps drawing: the index when the screen
//! opens, a pack's preview when it is first chosen, a pack when the player
//! installs it (with progress; leaving the screen stops it). The port
//! installs a downloaded pack as it installs a file added by hand, and
//! says which packs it has ([`Here`]). Packs installed from the library
//! that it no longer has (the maintainer removed them) are listed as
//! withdrawn; they stay installed.
//!
//! Generic over the game's picture type `P` (the port decodes the
//! previews into it and draws them) and a tag `G` the port keeps with the
//! screen (which of its games it is for).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use ouro_pack::index::{Index, Pack, Release};
use ouro_pack::semver::Version;

use crate::language::tr;
use crate::online::{Contents, Entry, Installed, Online};
use crate::{Rect, Theme};

/// What a thread has to tell.
enum News<P> {
    Index(Result<Index, String>),
    /// A preview's address and the picture (None: it could not be had)
    Preview(String, Option<P>),
    /// Bytes downloaded so far, of how many
    Progress(u64, Option<u64>),
    Pack(Result<Vec<u8>, String>),
}

/// A size as the screen shows it.
pub fn size_text(bytes: u64) -> String {
    if bytes < 1 << 20 { format!("{} KB", bytes.div_ceil(1 << 10)) } else { format!("{:.1} MB", bytes as f64 / (1 << 20) as f64) }
}

/// A pack installed for the game, as the screen needs it.
pub struct Here {
    pub id: String,
    pub version: Version,
    /// Installed from the pack library (not added by hand)
    pub from_library: bool,
    /// What its own manifest says, shown when the library no longer has it
    pub entry: Entry,
    /// Its own preview (packs from the library only: shown when the
    /// library no longer has it)
    pub preview: Option<Vec<u8>>,
}

impl Here {
    /// An installed pack from its manifest: `size` is the zip's size in
    /// bytes, `preview` its own `preview.png`.
    pub fn of(manifest: &ouro_pack::Manifest, size: u64, from_library: bool, preview: Option<Vec<u8>>) -> Here {
        let entry = Entry {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.to_string(),
            kind: kind_text(manifest.kind),
            authors: manifest.authors.join(", "),
            licence: manifest.licence.clone(),
            size: size_text(size),
            description: manifest.description.clone(),
            installed: Installed::Yes,
        };
        Here { id: manifest.id.clone(), version: manifest.version.clone(), from_library, entry, preview }
    }
}

/// The packs of a [`Store`](ouro_pack::Store), as the screen needs them.
pub fn installed(store: &ouro_pack::Store) -> Vec<Here> {
    let from_library = store.from_library();
    let here = |pack: ouro_pack::Installed| {
        let size = std::fs::metadata(&pack.file).map_or(0, |file| file.len());
        let is_librarys = from_library.contains(&pack.manifest.id);
        Here::of(&pack.manifest, size, is_librarys, if is_librarys { pack.preview() } else { None })
    };
    store.installed().into_iter().map(here).collect()
}

fn kind_text(kind: ouro_pack::Kind) -> String {
    match kind {
        ouro_pack::Kind::Mod => "Mod".to_string(),
        ouro_pack::Kind::Levels => tr("Level pack", "Level-Paket").to_string(),
    }
}

/// What went wrong with the library, as `ouro_pack::online` says it, in the player's language. What is left in
/// English are details that help who made the pack or the port, not the player.
fn in_words(error: &str) -> String {
    const GERMAN: [(&str, &str); 6] = [
        ("no connection to the pack library", "keine Verbindung zur Paket-Bibliothek"),
        ("not found in the pack library", "nicht in der Paket-Bibliothek gefunden"),
        ("the pack library answered", "die Paket-Bibliothek antwortete mit"),
        ("the pack library could not be reached", "die Paket-Bibliothek ist nicht erreichbar"),
        ("the download broke off", "das Herunterladen brach ab"),
        ("too large", "zu groß"),
    ];
    let known = GERMAN.iter().find_map(|&(english, german)| Some((tr(english, german), error.strip_prefix(english)?)));
    known.map_or(error.to_string(), |(words, rest)| format!("{words}{rest}"))
}

/// The key of an installed pack's own preview among the previews (theirs
/// are keyed by address).
fn own_preview(id: &str) -> String {
    format!("installed:{id}")
}

/// The library's entries for `offered`, marked by what is installed
/// (`here`), then the packs from the library it no longer lists
/// (`listed`: the ids it has for the game); mods first, then by name.
fn entries(offered: &[(Pack, Release)], listed: &[String], here: &[Here]) -> Vec<Entry> {
    let mut list: Vec<Entry> = offered
        .iter()
        .map(|(pack, release)| {
            let here = here.iter().find(|pack_here| pack_here.id == pack.id).map(|pack_here| &pack_here.version);
            Entry {
                id: pack.id.clone(),
                name: pack.name.clone(),
                version: release.version.to_string(),
                kind: kind_text(pack.kind),
                authors: pack.authors.join(", "),
                licence: pack.licence.clone(),
                size: size_text(release.size),
                description: pack.description.clone(),
                installed: match here {
                    None => Installed::No,
                    Some(version) if *version < release.version => Installed::Older(version.to_string()),
                    // this one, or one newer than the library's (from a file)
                    Some(_) => Installed::Yes,
                },
            }
        })
        .collect();
    let withdrawn = here.iter().filter(|pack_here| pack_here.from_library && !listed.contains(&pack_here.id));
    list.extend(withdrawn.map(|pack_here| Entry { installed: Installed::Withdrawn, ..pack_here.entry.clone() }));
    list.sort_by_key(|entry| (entry.installed == Installed::Withdrawn, entry.kind != "Mod", entry.name.to_lowercase()));
    list
}

pub struct GetPacks<G, P> {
    pub screen: Online,
    /// The port's own tag for the game
    pub game: G,
    /// The game's id in the library (`pack.toml`'s `game`)
    game_id: String,
    /// The port's version: the library offers the releases whose port
    /// range holds it
    port: Version,
    /// The packs the library offers for this game and this port
    offered: Vec<(Pack, Release)>,
    /// The ids of all the library's packs for this game (any port version)
    listed: Vec<String>,
    /// The previews by address: None while one is fetched or when it
    /// could not be
    previews: BTreeMap<String, Option<P>>,
    /// The port's decoder of a preview's PNG bytes
    decode: fn(&[u8]) -> Option<P>,
    news: Receiver<News<P>>,
    sender: Sender<News<P>>,
    /// Set to stop the download
    stop: Arc<AtomicBool>,
    /// The pack being downloaded
    downloading: Option<String>,
    /// A pack downloaded, handed over on the next frame (once "Checking"
    /// is shown)
    downloaded: Option<Vec<u8>>,
}

impl<G, P: Send + 'static> GetPacks<G, P> {
    /// The screen for the game `game_id` (`game_name` in its title), the
    /// index on its way. `port` is the port's version
    /// (`env!("CARGO_PKG_VERSION")`), `decode` makes a preview's picture.
    pub fn open(game: G, game_id: &str, game_name: &str, port: &str, decode: fn(&[u8]) -> Option<P>) -> GetPacks<G, P> {
        let library = ouro_pack::online::library_of(game_id);
        let (sender, news) = channel();
        let to_screen = sender.clone();
        std::thread::spawn(move || {
            let _ = to_screen.send(News::Index(ouro_pack::online::fetch_index(library)));
        });
        GetPacks {
            screen: Online::new(game_name, library.source),
            game,
            game_id: game_id.to_string(),
            port: Version::parse(port).unwrap_or_else(|_| Version::new(0, 0, 0)),
            offered: Vec::new(),
            listed: Vec::new(),
            previews: BTreeMap::new(),
            decode,
            news,
            sender,
            stop: Arc::new(AtomicBool::new(false)),
            downloading: None,
            downloaded: None,
        }
    }

    /// The marks again, after an install (`here` as for [`Self::poll`]).
    pub fn refresh(&mut self, here: &[Here]) {
        if matches!(self.screen.contents, Contents::Packs(_)) {
            self.show(here);
        }
    }

    /// The list made, with the withdrawn packs' own previews.
    fn show(&mut self, here: &[Here]) {
        let list = entries(&self.offered, &self.listed, here);
        for entry in list.iter().filter(|entry| entry.installed == Installed::Withdrawn) {
            let key = own_preview(&entry.id);
            if !self.previews.contains_key(&key) {
                let png = here.iter().find(|pack_here| pack_here.id == entry.id).and_then(|pack_here| pack_here.preview.as_deref());
                self.previews.insert(key, png.and_then(self.decode));
            }
        }
        self.screen.set_packs(list);
    }

    /// What the threads have done since the last frame. Returns a pack
    /// downloaded, to be installed. `here` gives the packs installed, when
    /// the list is made.
    pub fn poll(&mut self, here: impl FnOnce() -> Vec<Here>) -> Option<Vec<u8>> {
        if let Some(bytes) = self.downloaded.take() {
            self.screen.busy = None;
            return Some(bytes);
        }
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Index(Ok(index)) => {
                    self.offered = index.offered(&self.game_id, &self.port).into_iter().map(|(pack, release)| (pack.clone(), release.clone())).collect();
                    self.listed = index.packs.iter().filter(|pack| pack.game == self.game_id).map(|pack| pack.id.clone()).collect();
                    self.show(&here());
                    // the index comes once, and `here` is used once: the
                    // rest of the news waits for the next frame
                    break;
                }
                News::Index(Err(error)) => {
                    eprintln!("pack library: {error}");
                    // "no connection to the pack library" -> "No connection to the pack library."
                    let error = in_words(&error);
                    let mut letters = error.chars();
                    let sentence = letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default();
                    self.screen.contents = Contents::Failed(format!("{sentence}."));
                }
                News::Preview(url, picture) => {
                    self.previews.insert(url, picture);
                }
                News::Progress(read, total) => {
                    let name = self.downloading.clone().unwrap_or_default();
                    self.screen.busy = Some(match total {
                        Some(total) if total > 0 => format!("{} {name}: {} %", tr("Downloading", "Lade"), read * 100 / total),
                        _ => format!("{} {name}: {}", tr("Downloading", "Lade"), size_text(read)),
                    });
                }
                News::Pack(result) => {
                    let name = self.downloading.take().unwrap_or_default();
                    match result {
                        Ok(bytes) => {
                            self.screen.busy = Some(format!("{} {name} ...", tr("Checking", "Prüfe")));
                            self.downloaded = Some(bytes);
                        }
                        Err(error) => {
                            eprintln!("downloading {name}: {error}");
                            self.screen.busy = None;
                            self.screen.message = Some(format!("{}: {}", tr("Not installed", "Nicht installiert"), in_words(&error)));
                        }
                    }
                }
            }
        }
        self.fetch_preview();
        None
    }

    fn release(&self, id: &str) -> Option<&(Pack, Release)> {
        self.offered.iter().find(|(pack, _)| pack.id == id)
    }

    /// Fetch the chosen pack's preview, if it has not been.
    fn fetch_preview(&mut self) {
        let Some(id) = self.screen.chosen().map(|entry| entry.id.clone()) else { return };
        let Some((_, release)) = self.release(&id).cloned() else { return };
        if self.previews.contains_key(&release.preview) {
            return;
        }
        self.previews.insert(release.preview.clone(), None);
        let (sender, decode) = (self.sender.clone(), self.decode);
        std::thread::spawn(move || {
            let shown = ouro_pack::online::fetch_preview(&release).ok().and_then(|png| decode(&png));
            let _ = sender.send(News::Preview(release.preview, shown));
        });
    }

    /// Download the pack `id`.
    pub fn download(&mut self, id: &str) {
        let Some((pack, release)) = self.release(id).cloned() else { return };
        self.screen.busy = Some(format!("{} {} ...", tr("Downloading", "Lade"), pack.name));
        self.screen.message = None;
        self.downloading = Some(pack.name);
        let (sender, stop) = (self.sender.clone(), self.stop.clone());
        std::thread::spawn(move || {
            let result = ouro_pack::online::fetch_pack(&release, |read, total| {
                let _ = sender.send(News::Progress(read, total));
                !stop.load(Ordering::Relaxed)
            });
            let _ = sender.send(News::Pack(result));
        });
    }

    /// Leaving the screen: a download stops.
    pub fn close(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Draw the screen with `theme`; `paint` shows the chosen pack's
    /// preview in its place (None until it has come, or without one).
    pub fn draw<T: Theme>(&mut self, theme: &T, surface: &mut T::Surface, screen: Rect, mut paint: impl FnMut(&mut T::Surface, Rect, Option<&P>)) -> Vec<T::Text> {
        let (offered, previews) = (&self.offered, &self.previews);
        self.screen.draw(theme, surface, screen, |surface, r, entry| {
            let key = entry.map(|entry| match offered.iter().find(|(pack, _)| pack.id == entry.id) {
                Some((_, release)) => release.preview.clone(),
                None => own_preview(&entry.id),
            });
            paint(surface, r, key.and_then(|key| previews.get(&key)?.as_ref()));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(id: &str, name: &str, kind: ouro_pack::Kind, version: &str) -> (Pack, Release) {
        let release = Release {
            version: version.parse().unwrap(),
            port: "^0.1".parse().unwrap(),
            size: 1500,
            sha256: String::new(),
            zip: String::new(),
            preview: format!("https://x/{id}.png"),
            approved: "2026-12-10".into(),
        };
        let pack = Pack {
            id: id.into(),
            name: name.into(),
            kind,
            authors: vec!["A".into(), "B".into()],
            licence: "CC0-1.0".into(),
            description: String::new(),
            homepage: None,
            game: "sammy".into(),
            versions: vec![release.clone()],
        };
        (pack, release)
    }

    fn here(id: &str, version: &str, from_library: bool) -> Here {
        let entry = Entry {
            id: id.into(),
            name: id.into(),
            version: version.into(),
            kind: "Mod".into(),
            authors: String::new(),
            licence: String::new(),
            size: String::new(),
            description: String::new(),
            installed: Installed::Yes,
        };
        Here { id: id.into(), version: version.parse().unwrap(), from_library, entry, preview: None }
    }

    #[test]
    fn entries_marked_and_sorted() {
        let list = [
            offered("levels", "A Level Pack", ouro_pack::Kind::Levels, "1.0.0"),
            offered("zeta", "Zeta", ouro_pack::Kind::Mod, "2.0.0"),
            offered("alpha", "alpha", ouro_pack::Kind::Mod, "1.0.0"),
        ];
        let listed: Vec<String> = ["levels", "zeta", "alpha", "too-new"].map(String::from).to_vec();
        let here = [
            here("zeta", "1.5.0", true),
            here("alpha", "1.0.0", false),
            // removed from the library
            here("gone", "1.0.0", true),
            // added by hand, never in the library
            here("own", "1.0.0", false),
            // in the library, but not for this port version: not withdrawn
            here("too-new", "1.0.0", true),
        ];
        let shown = entries(&list, &listed, &here);
        assert_eq!(shown.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["alpha", "zeta", "levels", "gone"]);
        assert_eq!(shown[3].installed, Installed::Withdrawn);
        assert_eq!(shown[0].installed, Installed::Yes);
        assert_eq!(shown[1].installed, Installed::Older("1.5.0".into()));
        assert_eq!(shown[2].installed, Installed::No);
        assert_eq!(shown[2].kind, "Level pack");
        assert_eq!(shown[1].authors, "A, B");
        assert_eq!(shown[1].size, "2 KB");
        assert_eq!(size_text(3 << 20), "3.0 MB");
    }
}
