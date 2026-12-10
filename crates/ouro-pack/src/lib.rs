//! Fan datasets ("packs") of the Ouro ports (rule 8 of the ports) and the
//! pack library's index. The format is described in `ouro-packs/FORMAT.md`;
//! this crate is that description in code, used by the library's checks on
//! every submission and by the games on every install, so both agree on
//! what a valid pack is.
//!
//! - [`manifest`]: `pack.toml`, read and checked.
//! - [`catalogue`]: the files of a game's data pack (paths and picture
//!   sizes, no content), to check a mod without the game's data.
//! - [`check`]: every check of a pack's zip.
//! - [`index`]: the library's `index.json`.
//! - `online` (feature `online`): the index, previews and packs fetched.

pub mod catalogue;
pub mod check;
pub mod index;
pub mod manifest;
#[cfg(feature = "online")]
pub mod online;

// the version types of the manifest and the index, for the ports
pub use semver;

pub use catalogue::Catalogue;
pub use check::{Report, check, read_manifest};
pub use index::Index;
pub use manifest::{Kind, Manifest};

/// The SHA-256 of `bytes` in lower-case hex, as the index lists it.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}
