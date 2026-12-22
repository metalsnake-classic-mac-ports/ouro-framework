//! The pack library online (feature `online`): its index, the previews and
//! the packs, fetched over HTTPS. A game calls these from a thread of its
//! own; they block until done.
//!
//! There is a library for the games of each machine ([`library_of`]). Its
//! index comes from its address, or from the one in the
//! environment variable [`INDEX_ENV`] (tests serve a library of their own
//! from `http://127.0.0.1`, so nothing has to be published). Plain HTTP is
//! refused for anything but this computer.

use std::io::Read;
use std::time::Duration;

use crate::index::{Index, Release};

/// A pack library: a repository `ouro-packs`.
#[derive(Debug, PartialEq, Eq)]
pub struct Library {
    /// Where its index lies (on the main branch)
    pub index_url: &'static str,
    /// The library, as the games name it to the players
    pub source: &'static str,
}

/// The library of the classic Mac games.
pub const MAC: Library = Library {
    index_url: "https://raw.githubusercontent.com/metalsnake-classic-mac-ports/ouro-packs/main/index.json",
    source: "github.com/metalsnake-classic-mac-ports/ouro-packs",
};

/// The library of the Atari ST games.
pub const ATARI_ST: Library = Library {
    index_url: "https://raw.githubusercontent.com/metalsnake-classic-atarist-ports/ouro-packs/main/index.json",
    source: "github.com/metalsnake-classic-atarist-ports/ouro-packs",
};

/// The library that has the packs of a game (by its id in `pack.toml`).
pub fn library_of(game: &str) -> &'static Library {
    match game {
        "thriller" => &ATARI_ST,
        _ => &MAC,
    }
}

/// The environment variable that replaces a library's index address.
pub const INDEX_ENV: &str = "OURO_PACKS_INDEX";

/// The most an index may be.
pub const MAX_INDEX: u64 = 4 << 20;

/// The most a preview may be (the largest the checks let through is a
/// picture of 16M pixels; a sensible one is far smaller).
pub const MAX_PREVIEW: u64 = 16 << 20;

/// The index's address: [`INDEX_ENV`] if it is set, else the library's.
pub fn index_url(library: &Library) -> String {
    std::env::var(INDEX_ENV).ok().filter(|url| !url.is_empty()).unwrap_or_else(|| library.index_url.to_string())
}

/// Whether `url` may be fetched: HTTPS, or HTTP to this computer.
fn allowed(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once(':').map_or(host, |(name, _port)| name);
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

/// Fetch `url`, at most `limit` bytes. `progress` hears the bytes read so
/// far and the whole size (when the server says it) as they come; it
/// returns false to stop.
pub fn fetch(url: &str, limit: u64, mut progress: impl FnMut(u64, Option<u64>) -> bool) -> Result<Vec<u8>, String> {
    if !allowed(url) {
        return Err(format!("not fetched, not HTTPS: {url}"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        // a redirect of an HTTPS address stays HTTPS (GitHub sends the
        // release downloads on to its storage)
        .https_only(url.starts_with("https://"))
        .user_agent(concat!("ouro-pack/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|error| match error {
        ureq::Error::StatusCode(404) => "not found in the pack library".to_string(),
        ureq::Error::StatusCode(code) => format!("the pack library answered {code}"),
        ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => "no connection to the pack library".to_string(),
        error => format!("the pack library could not be reached: {error}"),
    })?;
    let total = response.headers().get("content-length").and_then(|value| value.to_str().ok()).and_then(|text| text.parse::<u64>().ok());
    if total.is_some_and(|total| total > limit) {
        return Err(format!("too large ({} bytes, at most {limit})", total.unwrap_or(0)));
    }
    let mut reader = response.body_mut().with_config().limit(limit.saturating_add(1)).reader();
    let mut bytes = Vec::with_capacity(total.unwrap_or(0).min(limit) as usize);
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        let read = reader.read(&mut chunk).map_err(|error| format!("the download broke off: {error}"))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() as u64 > limit {
            return Err(format!("too large (more than {limit} bytes)"));
        }
        if !progress(bytes.len() as u64, total) {
            return Err("stopped".to_string());
        }
    }
    Ok(bytes)
}

/// A library's index.
pub fn fetch_index(library: &Library) -> Result<Index, String> {
    let bytes = fetch(&index_url(library), MAX_INDEX, |_, _| true)?;
    Index::parse(&String::from_utf8_lossy(&bytes))
}

/// A release's preview (a PNG; the caller decodes it).
pub fn fetch_preview(release: &Release) -> Result<Vec<u8>, String> {
    fetch(&release.preview, MAX_PREVIEW, |_, _| true)
}

/// A release's zip, checked against the index: its size and its SHA-256.
/// `progress` as for [`fetch`].
pub fn fetch_pack(release: &Release, progress: impl FnMut(u64, Option<u64>) -> bool) -> Result<Vec<u8>, String> {
    let bytes = fetch(&release.zip, release.size, progress)?;
    if bytes.len() as u64 != release.size {
        return Err(format!("the download has {} bytes, the library lists {}", bytes.len(), release.size));
    }
    if crate::sha256_hex(&bytes) != release.sha256 {
        return Err("the download is not the pack the library approved (its SHA-256 differs)".to_string());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// A server on 127.0.0.1 that answers each path from `files` (others
    /// with 404), for `requests` requests; returns its address.
    fn serve(files: Vec<(&'static str, Vec<u8>)>, requests: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().take(requests) {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                // the rest of the head
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = request.split_whitespace().nth(1).unwrap_or("");
                // the client may hang up early (a download too large or
                // stopped): errors in writing are its doing, not the test's
                let _ = match files.iter().find(|(name, _)| *name == path) {
                    Some((_, body)) => write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
                        .and_then(|_| stream.write_all(body)),
                    None => write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
            }
        });
        address
    }

    fn release(address: &str, bytes: &[u8]) -> Release {
        Release {
            version: "1.0.0".parse().unwrap(),
            port: "^0.1".parse().unwrap(),
            size: bytes.len() as u64,
            sha256: crate::sha256_hex(bytes),
            zip: format!("{address}/pack.zip"),
            preview: format!("{address}/preview.png"),
            approved: "2026-12-10".into(),
        }
    }

    #[test]
    fn every_game_has_its_library() {
        for game in crate::manifest::GAMES {
            let library = library_of(game);
            assert_eq!(library == &ATARI_ST, game == "thriller", "{game}");
            assert!(allowed(library.index_url));
        }
    }

    #[test]
    fn only_https_or_this_computer() {
        assert!(allowed("https://example.org/index.json"));
        assert!(allowed("http://127.0.0.1:8000/index.json"));
        assert!(allowed("http://localhost/index.json"));
        assert!(allowed("http://[::1]:80/x"));
        assert!(!allowed("http://example.org/index.json"));
        assert!(!allowed("http://localhost.example.org/x"));
        assert!(!allowed("ftp://localhost/x"));
        assert!(!allowed("file:///etc/passwd"));
        assert!(fetch("http://example.org/", 10, |_, _| true).unwrap_err().contains("not HTTPS"));
    }

    #[test]
    fn fetches_with_progress_and_limits() {
        let body = vec![7u8; 200_000];
        let address = serve(vec![("/big", body.clone())], 4);
        let mut heard = Vec::new();
        let got = fetch(&format!("{address}/big"), 1 << 20, |read, total| {
            heard.push((read, total));
            true
        })
        .unwrap();
        assert_eq!(got, body);
        assert_eq!(heard.last(), Some(&(200_000, Some(200_000))));
        assert!(fetch(&format!("{address}/big"), 1000, |_, _| true).unwrap_err().contains("too large"));
        assert_eq!(fetch(&format!("{address}/big"), 1 << 20, |_, _| false).unwrap_err(), "stopped");
        assert!(fetch(&format!("{address}/missing"), 1000, |_, _| true).unwrap_err().contains("not found"));
    }

    #[test]
    fn packs_are_checked_against_the_index() {
        let zip = b"PK not really a zip, but the bytes the index lists".to_vec();
        let address = serve(vec![("/pack.zip", zip.clone()), ("/preview.png", b"png".to_vec())], 3);
        let good = release(&address, &zip);
        assert_eq!(fetch_pack(&good, |_, _| true).unwrap(), zip);
        assert_eq!(fetch_preview(&good).unwrap(), b"png");
        let mut other = good.clone();
        other.sha256 = crate::sha256_hex(b"something else");
        assert!(fetch_pack(&other, |_, _| true).unwrap_err().contains("SHA-256"));
    }

    #[test]
    fn no_server() {
        // a port nobody listens on
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let error = fetch(&format!("http://127.0.0.1:{port}/index.json"), 1000, |_, _| true).unwrap_err();
        assert!(error.contains("no connection"), "{error}");
    }
}
