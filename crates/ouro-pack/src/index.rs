//! The library's `index.json`: every approved pack with its versions. The
//! library's Actions add a version on every merge and take a pack out when
//! it is removed; a game reads it and offers, per pack, the newest version
//! its own port version fits.

use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

use crate::manifest::{Kind, Manifest};

/// The index format; a game refuses a larger one.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    pub format: u32,
    pub packs: Vec<Pack>,
}

/// A pack, as its newest version's manifest describes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub authors: Vec<String>,
    pub licence: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    pub game: String,
    /// Oldest first
    pub versions: Vec<Release>,
}

/// An approved version of a pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: Version,
    pub port: VersionReq,
    /// The zip's size in bytes
    pub size: u64,
    pub sha256: String,
    pub zip: String,
    pub preview: String,
    /// The day it was approved (YYYY-MM-DD)
    pub approved: String,
}

impl Default for Index {
    fn default() -> Self {
        Index { format: FORMAT, packs: Vec::new() }
    }
}

impl Index {
    pub fn parse(text: &str) -> Result<Index, String> {
        let index: Index = serde_json::from_str(text).map_err(|error| format!("index: {error}"))?;
        if index.format != FORMAT {
            return Err(format!("index format {} is not known (this version reads {FORMAT})", index.format));
        }
        Ok(index)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("an index is always JSON")
    }

    /// Add an approved version. The pack's description is taken from this
    /// version's manifest. Err: the version is not newer than the pack's
    /// newest, or the pack id is taken by another game.
    pub fn add(&mut self, manifest: &Manifest, release: Release) -> Result<(), String> {
        let described = Pack {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            kind: manifest.kind,
            authors: manifest.authors.clone(),
            licence: manifest.licence.clone(),
            description: manifest.description.clone(),
            homepage: manifest.homepage.clone(),
            game: manifest.game.clone(),
            versions: Vec::new(),
        };
        match self.packs.iter_mut().find(|pack| pack.id == manifest.id) {
            None => {
                self.packs.push(Pack { versions: vec![release], ..described });
                self.packs.sort_by(|a, b| a.id.cmp(&b.id));
            }
            Some(pack) => {
                if pack.game != manifest.game {
                    return Err(format!("the id {} is taken by a pack for {}", pack.id, pack.game));
                }
                if let Some(newest) = pack.versions.last()
                    && release.version <= newest.version
                {
                    return Err(format!("version {} is not newer than {}", release.version, newest.version));
                }
                let versions = std::mem::take(&mut pack.versions);
                *pack = Pack { versions, ..described };
                pack.versions.push(release);
            }
        }
        Ok(())
    }

    /// Take a pack out (removed from the library). Its releases, for the
    /// caller to delete. None when there is no such pack.
    pub fn remove(&mut self, id: &str) -> Option<Vec<Release>> {
        let position = self.packs.iter().position(|pack| pack.id == id)?;
        Some(self.packs.remove(position).versions)
    }

    /// The packs a game offers: per pack of `game`, the newest version
    /// whose port range holds `port`.
    pub fn offered(&self, game: &str, port: &Version) -> Vec<(&Pack, &Release)> {
        self.packs
            .iter()
            .filter(|pack| pack.game == game)
            .filter_map(|pack| pack.versions.iter().rev().find(|release| release.port.matches(port)).map(|release| (pack, release)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, game: &str, version: &str) -> Manifest {
        Manifest {
            format: 1,
            id: id.into(),
            name: format!("Name of {id}"),
            version: Version::parse(version).unwrap(),
            kind: Kind::Mod,
            authors: vec!["Jane Doe".into()],
            licence: "CC-BY-4.0".into(),
            description: "A pack.".into(),
            homepage: None,
            game: game.into(),
            port: VersionReq::STAR,
            scale: 1,
            limits: Default::default(),
        }
    }

    fn release(version: &str, port: &str) -> Release {
        Release {
            version: Version::parse(version).unwrap(),
            port: VersionReq::parse(port).unwrap(),
            size: 10,
            sha256: "00".into(),
            zip: format!("https://example.org/{version}.zip"),
            preview: "https://example.org/preview.png".into(),
            approved: "2026-12-10".into(),
        }
    }

    #[test]
    fn newest_fitting_version() {
        let mut index = Index::default();
        index.add(&manifest("smooth", "sammy", "1.0.0"), release("1.0.0", ">=0.1")).unwrap();
        index.add(&manifest("smooth", "sammy", "2.0.0"), release("2.0.0", ">=0.3")).unwrap();
        index.add(&manifest("tiles", "scout", "1.0.0"), release("1.0.0", "*")).unwrap();
        let old_port = index.offered("sammy", &Version::new(0, 2, 0));
        assert_eq!(old_port.len(), 1);
        assert_eq!(old_port[0].1.version, Version::new(1, 0, 0));
        assert_eq!(index.offered("sammy", &Version::new(0, 3, 1))[0].1.version, Version::new(2, 0, 0));
        assert!(index.offered("sammy", &Version::new(0, 0, 9)).is_empty());
    }

    #[test]
    fn refuses_older_versions_and_taken_ids() {
        let mut index = Index::default();
        index.add(&manifest("smooth", "sammy", "1.0.0"), release("1.0.0", "*")).unwrap();
        assert!(index.add(&manifest("smooth", "sammy", "1.0.0"), release("1.0.0", "*")).is_err());
        assert!(index.add(&manifest("smooth", "harry", "2.0.0"), release("2.0.0", "*")).is_err());
    }

    #[test]
    fn json_round_trip_and_remove() {
        let mut index = Index::default();
        index.add(&manifest("smooth", "sammy", "1.0.0"), release("1.0.0", ">=0.1")).unwrap();
        let read = Index::parse(&index.to_json()).unwrap();
        assert_eq!(read, index);
        assert_eq!(index.remove("smooth").unwrap().len(), 1);
        assert!(index.packs.is_empty() && index.remove("smooth").is_none());
    }
}
