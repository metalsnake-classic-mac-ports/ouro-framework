//! `pack.toml`, a pack's manifest. [`Manifest::parse`] reads it and checks
//! every field; it gives all problems at once, so a submitter can fix them
//! in one go.

use std::collections::BTreeMap;

use semver::{Version, VersionReq};
use serde::Deserialize;

/// The manifest format this crate reads; a larger one is refused.
pub const FORMAT: u32 = 1;

/// The manifest's file name in a pack.
pub const FILE: &str = "pack.toml";

/// The graphics scales a pack may have: each a multiple of the smaller
/// ones, so packs of any of them can be on together (the game draws at the
/// largest and enlarges the others by whole numbers), and at most 4 (the
/// games draw in software; 4 is 2048 x 1456 for Quagmire).
pub const SCALES: [u32; 3] = [1, 2, 4];

/// The games of the Ouro ports, by the ids the ports use.
pub const GAMES: [&str; 5] = ["quagmire", "sammy", "scout", "harry", "thriller"];

/// The largest manifest.
pub const MAX_BYTES: usize = 16 * 1024;
/// The longest description, in characters.
pub const MAX_DESCRIPTION: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Replaces graphics, sounds or music; the game stays the same
    Mod,
    /// Brings its own levels (and may bring graphics and sounds with them)
    Levels,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub version: Version,
    pub kind: Kind,
    pub authors: Vec<String>,
    /// An SPDX licence expression
    pub licence: String,
    pub description: String,
    pub homepage: Option<String>,
    /// The game's id, one of [`GAMES`]
    pub game: String,
    /// The port versions the pack works with
    pub port: VersionReq,
    /// Pictures at this whole multiple of the original's size
    /// One of [`SCALES`]
    pub scale: u32,
    /// What a level pack raises, by the game's names
    pub limits: BTreeMap<String, u32>,
}

/// The file as written, before the checks.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: u32,
    id: String,
    name: String,
    version: String,
    kind: Kind,
    authors: Vec<String>,
    licence: String,
    description: String,
    homepage: Option<String>,
    game: RawGame,
    #[serde(default)]
    graphics: RawGraphics,
    #[serde(default)]
    limits: BTreeMap<String, u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGame {
    id: String,
    port: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGraphics {
    #[serde(default = "one")]
    scale: u32,
}

impl Default for RawGraphics {
    fn default() -> Self {
        RawGraphics { scale: 1 }
    }
}

fn one() -> u32 {
    1
}

/// A pack id: a-z, 0-9 and '-', 3 to 40 characters, not starting or ending
/// with '-' (it becomes part of file names and URLs).
pub fn valid_id(id: &str) -> bool {
    (3..=40).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

impl Manifest {
    /// Read and check a manifest. Err: every problem found, one per entry.
    pub fn parse(bytes: &[u8]) -> Result<Manifest, Vec<String>> {
        if bytes.len() > MAX_BYTES {
            return Err(vec![format!("{FILE} is larger than {MAX_BYTES} bytes")]);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| vec![format!("{FILE} is not UTF-8")])?;
        let raw: Raw = toml::from_str(text).map_err(|error| vec![format!("{FILE}: {}", error.message())])?;

        let mut problems = Vec::new();
        if raw.format != FORMAT {
            problems.push(format!("format {} is not known (this version reads {FORMAT})", raw.format));
        }
        if !valid_id(&raw.id) {
            problems.push(format!("id \"{}\": use 3 to 40 of a-z, 0-9 and '-', not '-' at the start or end", raw.id));
        }
        if raw.name.trim().is_empty() || raw.name.chars().count() > 60 {
            problems.push("name: 1 to 60 characters".to_string());
        }
        let version = Version::parse(&raw.version);
        if version.is_err() {
            problems.push(format!("version \"{}\" is not a SemVer version like 1.0.0", raw.version));
        }
        if raw.authors.is_empty() || raw.authors.iter().any(|author| author.trim().is_empty()) {
            problems.push("authors: at least one, none empty".to_string());
        }
        if spdx::Expression::parse(&raw.licence).is_err() {
            problems.push(format!("licence \"{}\" is not an SPDX licence expression (e.g. CC-BY-4.0)", raw.licence));
        }
        if raw.description.trim().is_empty() || raw.description.chars().count() > MAX_DESCRIPTION {
            problems.push(format!("description: 1 to {MAX_DESCRIPTION} characters"));
        }
        if let Some(homepage) = &raw.homepage
            && !homepage.starts_with("https://")
        {
            problems.push("homepage: an https:// address".to_string());
        }
        if !GAMES.contains(&raw.game.id.as_str()) {
            problems.push(format!("game id \"{}\" is not one of {}", raw.game.id, GAMES.join(", ")));
        }
        let port = VersionReq::parse(&raw.game.port);
        if port.is_err() {
            problems.push(format!("game port \"{}\" is not a version range like >=0.2", raw.game.port));
        }
        if !SCALES.contains(&raw.graphics.scale) {
            problems.push("graphics scale: 1, 2 or 4".to_string());
        }
        if raw.kind == Kind::Mod && !raw.limits.is_empty() {
            problems.push("limits are for level packs; a mod has none".to_string());
        }
        match (version, port) {
            (Ok(version), Ok(port)) if problems.is_empty() => Ok(Manifest {
                format: raw.format,
                id: raw.id,
                name: raw.name.trim().to_string(),
                version,
                kind: raw.kind,
                authors: raw.authors,
                licence: raw.licence,
                description: raw.description.trim().to_string(),
                homepage: raw.homepage,
                game: raw.game.id,
                port,
                scale: raw.graphics.scale,
                limits: raw.limits,
            }),
            _ => Err(problems),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub const GOOD: &str = r#"
format = 1
id = "smooth-sammy"
name = "Smooth Sammy"
version = "1.0.0"
kind = "mod"
authors = ["Jane Doe"]
licence = "CC-BY-4.0"
description = "Sammy with more animation steps."

[game]
id = "sammy"
port = ">=0.1"

[graphics]
scale = 2
"#;

    #[test]
    fn reads_a_good_manifest() {
        let manifest = Manifest::parse(GOOD.as_bytes()).unwrap();
        assert_eq!(manifest.id, "smooth-sammy");
        assert_eq!(manifest.kind, Kind::Mod);
        assert_eq!(manifest.scale, 2);
        assert!(manifest.port.matches(&Version::new(0, 1, 0)));
    }

    #[test]
    fn gives_every_problem() {
        let bad = GOOD
            .replace("smooth-sammy", "Smooth Sammy!")
            .replace("\"1.0.0\"", "\"one\"")
            .replace("CC-BY-4.0", "free to use")
            .replace("id = \"sammy\"", "id = \"pong\"")
            .replace(">=0.1", "soon");
        let problems = Manifest::parse(bad.as_bytes()).unwrap_err();
        assert_eq!(problems.len(), 5, "{problems:?}");
    }

    #[test]
    fn refuses_unknown_fields_and_formats() {
        assert!(Manifest::parse(format!("{GOOD}\nextra = 1\n").as_bytes()).is_err());
        assert!(Manifest::parse(GOOD.replace("format = 1", "format = 2").as_bytes()).is_err());
    }

    #[test]
    fn a_mod_has_no_limits() {
        assert!(Manifest::parse(format!("{GOOD}\n[limits]\nplatforms = 20\n").as_bytes()).is_err());
        let levels = GOOD.replace("kind = \"mod\"", "kind = \"levels\"");
        assert_eq!(Manifest::parse(format!("{levels}\n[limits]\nplatforms = 20\n").as_bytes()).unwrap().limits["platforms"], 20);
    }

    #[test]
    fn scales_1_2_4() {
        for scale in [1, 2, 4] {
            assert_eq!(Manifest::parse(GOOD.replace("scale = 2", &format!("scale = {scale}")).as_bytes()).unwrap().scale, scale);
        }
        for scale in [0, 3, 8] {
            let problems = Manifest::parse(GOOD.replace("scale = 2", &format!("scale = {scale}")).as_bytes()).unwrap_err();
            assert_eq!(problems, ["graphics scale: 1, 2 or 4"], "scale {scale}");
        }
    }

    #[test]
    fn ids() {
        assert!(valid_id("abc") && valid_id("hi-res-2x"));
        assert!(!valid_id("ab") && !valid_id("-abc") && !valid_id("abc-") && !valid_id("ABC") && !valid_id("a_b_c") && !valid_id(&"a".repeat(41)));
    }
}
