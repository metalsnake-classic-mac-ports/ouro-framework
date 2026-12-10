//! `ouro-pack`: the pack checks on the command line, for the library's
//! Actions and for pack makers.
//!
//! - `ouro-pack check PACK.zip CATALOGUE`: every problem, one per line;
//!   exit status 1 when there is one. CATALOGUE is a catalogue file, or a
//!   folder of them (`<game>-<port version>.txt`): then the pack is
//!   checked against the newest one of its game that its port range holds.
//!   With `--json`, the report as JSON on standard output (for the
//!   library's comment on a submission).
//! - `ouro-pack catalogue DATA-PACK.zip GAME PORT-VERSION WIDTHxHEIGHT`:
//!   the catalogue of a game's data pack, on standard output.
//! - `ouro-pack publish PACK.zip INDEX.json OWNER/REPOSITORY DATE OUT`: an
//!   approved pack into the index (made if missing): writes the zip and its
//!   preview into the folder OUT under the names the index gives them and
//!   prints the release tag they belong to.
//! - `ouro-pack remove INDEX.json ID`: a pack out of the index; prints the
//!   release tags of its versions, one per line, for deleting.

use std::path::Path;
use std::process::ExitCode;

use ouro_pack::index::{Index, Release};
use ouro_pack::manifest::Manifest;
use ouro_pack::{Catalogue, check, read_manifest, sha256_hex};

const USAGE: &str = "usage:
  ouro-pack check [--json] PACK.zip CATALOGUE.txt|CATALOGUE-FOLDER
  ouro-pack catalogue DATA-PACK.zip GAME PORT-VERSION WIDTHxHEIGHT
  ouro-pack publish PACK.zip INDEX.json OWNER/REPOSITORY YYYY-MM-DD OUT-FOLDER
  ouro-pack remove INDEX.json ID";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["check", "--json", pack, catalogue] => run_check(pack, catalogue, true),
        ["check", pack, catalogue] => run_check(pack, catalogue, false),
        ["catalogue", data_pack, game, port, screen] => run_catalogue(data_pack, game, port, screen),
        ["publish", pack, index, repository, date, out] => run_publish(pack, index, repository, date, out),
        ["remove", index, id] => run_remove(index, id),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

/// The catalogue to check a pack against: the file given, or from a
/// folder the newest catalogue of the pack's game in its port range.
/// Err for a folder: the problem to report (no manifest, no catalogue).
fn choose_catalogue(path: &str, manifest: Option<&Manifest>) -> Result<Catalogue, String> {
    if !Path::new(path).is_dir() {
        return Catalogue::parse(&String::from_utf8_lossy(&read(path)?));
    }
    let manifest = manifest.ok_or("pack.toml is missing or cannot be read, so the game it is for is not known")?;
    let entries = std::fs::read_dir(path).map_err(|error| format!("{path}: {error}"))?;
    let mut fitting: Vec<Catalogue> = Vec::new();
    for entry in entries.flatten() {
        if entry.path().extension().is_some_and(|extension| extension == "txt") {
            let text = std::fs::read_to_string(entry.path()).map_err(|error| format!("{}: {error}", entry.path().display()))?;
            let catalogue = Catalogue::parse(&text).map_err(|error| format!("{}: {error}", entry.path().display()))?;
            if catalogue.game == manifest.game && manifest.port.matches(&catalogue.port) {
                fitting.push(catalogue);
            }
        }
    }
    fitting.into_iter().max_by(|a, b| a.port.cmp(&b.port)).ok_or_else(|| {
        format!("no version of the port for {} in the range {} can load packs yet (no catalogue for it)", manifest.game, manifest.port)
    })
}

fn run_check(pack: &str, catalogue: &str, json: bool) -> Result<ExitCode, String> {
    let bytes = read(pack)?;
    let manifest = read_manifest(std::io::Cursor::new(&bytes)).ok();
    let (report, catalogue) = match choose_catalogue(catalogue, manifest.as_ref()) {
        Ok(chosen) => (check(&bytes, &chosen), Some(chosen)),
        // no catalogue to check against: the reason is the problem
        Err(problem) if Path::new(catalogue).is_dir() => {
            let mut report = ouro_pack::Report::default();
            match read_manifest(std::io::Cursor::new(&bytes)) {
                Ok(manifest) => {
                    report.manifest = Some(manifest);
                    report.problems.push(problem);
                }
                Err(problems) => report.problems = problems,
            }
            (report, None)
        }
        Err(error) => return Err(error),
    };
    if json {
        println!("{}", report_json(&report, catalogue.as_ref(), &bytes));
    } else {
        if let Some(manifest) = &report.manifest {
            println!("{} {} ({:?} for {}), replaces {} of the game's files", manifest.id, manifest.version, manifest.kind, manifest.game, report.replaced.len());
        }
        for path in &report.left_out {
            println!("left out: {path}");
        }
        for problem in &report.problems {
            println!("problem: {problem}");
        }
    }
    Ok(if report.ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// The report as JSON: what the library's comment on a submission shows.
fn report_json(report: &ouro_pack::Report, catalogue: Option<&Catalogue>, bytes: &[u8]) -> String {
    let manifest = report.manifest.as_ref().map(|manifest| {
        serde_json::json!({
            "id": manifest.id,
            "name": manifest.name,
            "version": manifest.version.to_string(),
            "kind": manifest.kind,
            "authors": manifest.authors,
            "licence": manifest.licence,
            "description": manifest.description,
            "game": manifest.game,
            "port": manifest.port.to_string(),
            "scale": manifest.scale,
        })
    });
    // files of the pack that are not the game's (a level pack's own)
    let added: Vec<&String> = report
        .files
        .keys()
        .filter(|path| !report.replaced.contains(path) && *path != ouro_pack::manifest::FILE && *path != ouro_pack::check::PREVIEW)
        .collect();
    let value = serde_json::json!({
        "ok": report.ok(),
        "sha256": sha256_hex(bytes),
        "size": bytes.len(),
        "manifest": manifest,
        "catalogue": catalogue.map(|catalogue| format!("{} {}", catalogue.game, catalogue.port)),
        "replaced": report.replaced,
        "added": added,
        "left_out": report.left_out,
        "problems": report.problems,
    });
    serde_json::to_string_pretty(&value).expect("a report is always JSON")
}

fn run_catalogue(data_pack: &str, game: &str, port: &str, screen: &str) -> Result<ExitCode, String> {
    let port = semver::Version::parse(port).map_err(|error| format!("port version: {error}"))?;
    let (width, height) = screen.split_once('x').ok_or("screen: WIDTHxHEIGHT")?;
    let screen = (width.parse().map_err(|_| "screen width")?, height.parse().map_err(|_| "screen height")?);
    let catalogue = Catalogue::from_data_pack(&read(data_pack)?, game, port, screen)?;
    print!("{}", catalogue.to_text());
    Ok(ExitCode::SUCCESS)
}

fn read_index(path: &str) -> Result<Index, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Index::parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Index::default()),
        Err(error) => Err(format!("{path}: {error}")),
    }
}

fn write_index(path: &str, index: &Index) -> Result<(), String> {
    std::fs::write(path, index.to_json() + "\n").map_err(|error| format!("{path}: {error}"))
}

/// The release tag of a pack's version.
fn tag(game: &str, id: &str, version: &semver::Version) -> String {
    format!("{game}-{id}-{version}")
}

fn run_publish(pack: &str, index_path: &str, repository: &str, date: &str, out: &str) -> Result<ExitCode, String> {
    let bytes = read(pack)?;
    // checked when submitted and again when approved; here only read
    let manifest = read_manifest(std::io::Cursor::new(&bytes)).map_err(|problems| problems.join("; "))?;
    let preview = {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).map_err(|error| error.to_string())?;
        let mut entry = zip.by_name(ouro_pack::check::PREVIEW).map_err(|_| "preview.png is missing".to_string())?;
        let mut preview = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut preview).map_err(|error| error.to_string())?;
        preview
    };
    let tag = tag(&manifest.game, &manifest.id, &manifest.version);
    let zip_name = format!("{}-{}.zip", manifest.id, manifest.version);
    let preview_name = format!("{}-{}-preview.png", manifest.id, manifest.version);
    let download = |name: &str| format!("https://github.com/{repository}/releases/download/{tag}/{name}");
    let release = Release {
        version: manifest.version.clone(),
        port: manifest.port.clone(),
        size: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
        zip: download(&zip_name),
        preview: download(&preview_name),
        approved: date.to_string(),
    };
    let mut index = read_index(index_path)?;
    index.add(&manifest, release)?;
    std::fs::create_dir_all(out).map_err(|error| format!("{out}: {error}"))?;
    std::fs::write(Path::new(out).join(&zip_name), &bytes).map_err(|error| error.to_string())?;
    std::fs::write(Path::new(out).join(&preview_name), &preview).map_err(|error| error.to_string())?;
    write_index(index_path, &index)?;
    println!("{tag}");
    Ok(ExitCode::SUCCESS)
}

fn run_remove(index_path: &str, id: &str) -> Result<ExitCode, String> {
    let mut index = read_index(index_path)?;
    let game = index.packs.iter().find(|pack| pack.id == id).map(|pack| pack.game.clone()).ok_or_else(|| format!("no pack {id} in the index"))?;
    let releases = index.remove(id).unwrap_or_default();
    write_index(index_path, &index)?;
    for release in releases {
        println!("{}", tag(&game, id, &release.version));
    }
    Ok(ExitCode::SUCCESS)
}
