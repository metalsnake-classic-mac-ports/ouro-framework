//! `ouro-pack`: the pack checks on the command line, for the library's
//! Actions and for pack makers.
//!
//! - `ouro-pack check PACK.zip CATALOGUE.txt`: every problem, one per line;
//!   exit status 1 when there is one.
//! - `ouro-pack catalogue DATA-PACK.zip GAME PORT-VERSION WIDTHxHEIGHT`:
//!   the catalogue of a game's data pack, on standard output.

use std::process::ExitCode;

use ouro_pack::{Catalogue, check};

const USAGE: &str = "usage:\n  ouro-pack check PACK.zip CATALOGUE.txt\n  ouro-pack catalogue DATA-PACK.zip GAME PORT-VERSION WIDTHxHEIGHT";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments.as_slice() {
        ["check", pack, catalogue] => run_check(pack, catalogue),
        ["catalogue", data_pack, game, port, screen] => run_catalogue(data_pack, game, port, screen),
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

fn run_check(pack: &str, catalogue: &str) -> Result<ExitCode, String> {
    let catalogue = Catalogue::parse(&String::from_utf8_lossy(&read(catalogue)?))?;
    let report = check(&read(pack)?, &catalogue);
    if let Some(manifest) = &report.manifest {
        println!("{} {} ({:?} for {}), replaces {} of the game's files", manifest.id, manifest.version, manifest.kind, manifest.game, report.replaced.len());
    }
    for path in &report.left_out {
        println!("left out: {path}");
    }
    for problem in &report.problems {
        println!("problem: {problem}");
    }
    Ok(if report.ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn run_catalogue(data_pack: &str, game: &str, port: &str, screen: &str) -> Result<ExitCode, String> {
    let port = semver::Version::parse(port).map_err(|error| format!("port version: {error}"))?;
    let (width, height) = screen.split_once('x').ok_or("screen: WIDTHxHEIGHT")?;
    let screen = (width.parse().map_err(|_| "screen width")?, height.parse().map_err(|_| "screen height")?);
    let catalogue = Catalogue::from_data_pack(&read(data_pack)?, game, port, screen)?;
    print!("{}", catalogue.to_text());
    Ok(ExitCode::SUCCESS)
}
