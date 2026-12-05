//! One-time download of a text with `ureq` (a small blocking HTTP client, with rustls for
//! HTTPS): eBook #100 by default.
//!
//! Sources are tried in order. For eBook #100, the MIT OpenCourseWare copy is the 1994
//! Gutenberg edition (Etext #100); it is a fallback for when gutenberg.org is unavailable.
//! The URL actually used is recorded next to the text (`pg100.source.txt`). A pinned text
//! (see `texts`) must have its SHA-256, both when it is downloaded and when it is already there.
//!
//! Nothing is retried on purpose: during Gutenberg maintenance the server answers
//! 503 with a Retry-After long enough to look like a hang. Instead every attempt has
//! hard time limits, and once a host fails, its other URLs are skipped.

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};

const URLS: &[&str] = &[
    "https://www.gutenberg.org/cache/epub/100/pg100.txt",
    "https://www.gutenberg.org/ebooks/100.txt.utf-8",
    "https://ocw.mit.edu/ans7870/6/6.006/s08/lecturenotes/files/t8.shakespeare.txt",
];

const USER_AGENT: &str = "shakespeare-visualization/0.1 (personal project; one-time download)";

/// Smallest plausible size of the complete works; anything smaller is an error page.
const MIN_BYTES: u64 = 1_000_000;

/// What to download: the sources, in order, and how a complete file is recognized.
pub struct Wanted<'a> {
    pub urls: &'a [&'static str],
    /// Smallest plausible size; anything smaller is an error page.
    pub min_bytes: u64,
    /// The SHA-256 (lowercase hex) the file must have, if it is pinned.
    pub sha256: Option<&'a str>,
}

/// The complete works of Shakespeare (eBook #100).
pub const COMPLETE_WORKS: Wanted = Wanted { urls: URLS, min_bytes: MIN_BYTES, sha256: None };

/// Largest download accepted (the complete works are about 5.5 MB).
const MAX_BYTES: u64 = 50_000_000;

fn host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url)
}

/// Fetches a URL into a file. The outer error (writing the file) stops everything; the
/// inner one means that this source failed.
type Fetch<'a> = dyn FnMut(&str, &Path) -> std::io::Result<Result<(), String>> + 'a;

/// Downloads the `wanted` text to `path` unless it is already there (or `refresh` is set). A text
/// already there must match its pin.
pub fn ensure(path: &Path, wanted: &Wanted, refresh: bool) -> Result<()> {
    if !path.exists() || refresh {
        return download(path, wanted, &mut http_get);
    }
    if let Err(why) = check_pin(path, wanted) {
        bail!("{} {why}\nDelete it or run with --refresh to download it again.", path.display());
    }
    Ok(())
}

/// The SHA-256 of the file at `path`, in lowercase hex.
pub fn sha256_hex(path: &Path) -> io::Result<String> {
    let digest = Sha256::digest(fs::read(path)?);
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether the file at `path` has the `wanted` SHA-256 (any file does when nothing is pinned).
fn check_pin(path: &Path, wanted: &Wanted) -> std::result::Result<(), String> {
    let Some(pin) = wanted.sha256 else { return Ok(()) };
    let got = sha256_hex(path).map_err(|e| format!("could not be read: {e}"))?;
    if got != pin {
        return Err(format!(
            "has SHA-256 {got}, not the pinned {pin} (Gutenberg may have revised the text: update the pin and the tests)"
        ));
    }
    Ok(())
}

/// Downloads `url` into `out` with hard time limits (see the module docs). Redirects are
/// followed; an error status, a network error or a timeout fails this source.
fn http_get(url: &str, out: &Path) -> io::Result<Result<(), String>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        // Give up quickly on unreachable hosts and silent servers, and on the whole after 5 minutes.
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let body =
        agent.get(url).call().and_then(|mut response| response.body_mut().with_config().limit(MAX_BYTES).read_to_vec());
    match body {
        Ok(bytes) => fs::write(out, bytes).map(Ok),
        Err(e) => Ok(Err(e.to_string())),
    }
}

/// Tries each source in turn until one gives a plausible file; once a host fails, its
/// other URLs are skipped.
fn download(path: &Path, wanted: &Wanted, fetch: &mut Fetch) -> Result<()> {
    let tmp = temp_path(path)?;
    let mut sources = Sources { path, tmp: &tmp, wanted, fetch, errors: Vec::new(), failed_hosts: Vec::new() };
    if sources.try_all()? {
        return Ok(());
    }
    let errors = sources.errors;
    remove_part(&tmp)?;
    Err(anyhow!(
        "all download sources failed:\n  {}\nDownload {} by hand and save it as {}",
        errors.join("\n  "),
        manual_url(wanted),
        path.display()
    ))
}

/// The source to fetch by hand when every download fails: the last one.
fn manual_url(wanted: &Wanted) -> &'static str {
    wanted.urls.last().copied().unwrap_or("the text")
}

/// Where downloads are written until complete, next to `path` (its folder is created).
fn temp_path(path: &Path) -> Result<std::path::PathBuf> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    Ok(path.with_extension("txt.part"))
}

/// Deletes a partial download left at `tmp`; there being none is fine.
fn remove_part(tmp: &Path) -> Result<()> {
    match fs::remove_file(tmp) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other.with_context(|| format!("removing {}", tmp.display())),
    }
}

/// Fetches `url` into `tmp` and, if it looks complete, moves it to `path` and notes the
/// source next to it (`true`). A failed source is noted in `errors` (`false`); an error
/// stops everything.
/// The sources of one download: where it goes, how to fetch, and what failed so far.
struct Sources<'a, 'f> {
    path: &'a Path,
    tmp: &'a Path,
    wanted: &'a Wanted<'a>,
    fetch: &'a mut Fetch<'f>,
    /// One line per failed source.
    errors: Vec<String>,
    failed_hosts: Vec<&'static str>,
}

impl Sources<'_, '_> {
    /// Tries the URLs in order until one is saved; whether one was.
    fn try_all(&mut self) -> Result<bool> {
        for &url in self.wanted.urls {
            if self.try_source(url)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Tries `url` unless its host already failed; whether it was saved.
    fn try_source(&mut self, url: &'static str) -> Result<bool> {
        let h = host(url);
        if self.failed_hosts.contains(&h) {
            println!("Skipping {url} ({h} already failed)");
            return Ok(false);
        }
        let saved = self.attempt(url)?;
        if !saved {
            self.failed_hosts.push(h);
        }
        Ok(saved)
    }

    /// Downloads `url` and saves it as the text; `false` when this source failed.
    fn attempt(&mut self, url: &str) -> Result<bool> {
        // stdout is line-buffered, so this line shows before the download starts.
        println!("Downloading {url} ...");
        match fetch_part(url, self.path, self.tmp, self.wanted, self.fetch)? {
            Ok(size) => save(url, self.path, self.tmp, size).map(|()| true),
            Err(why) => {
                println!("  {why}; trying the next source");
                self.errors.push(format!("{url}: {why}"));
                Ok(false)
            }
        }
    }
}

/// Fetches `url` into `tmp`: its size, or why this source failed (an error, or too small to be the text).
fn fetch_part(url: &str, path: &Path, tmp: &Path, wanted: &Wanted, fetch: &mut Fetch) -> Result<Result<u64, String>> {
    remove_part(tmp)?;
    // The download can't be saved: no other source would do better. A partial file is
    // removed by the next run.
    let fetched = fetch(url, tmp).map_err(|e| {
        anyhow!(
            "could not save {}: {e}\nDownload {} by hand and save it as {}",
            tmp.display(),
            manual_url(wanted),
            path.display()
        )
    })?;
    Ok(fetched.and_then(|()| complete_size(tmp, wanted)).and_then(|size| check_pin(tmp, wanted).map(|()| size)))
}

/// The size of the downloaded file, or why it can't be the wanted text.
fn complete_size(tmp: &Path, wanted: &Wanted) -> std::result::Result<u64, String> {
    let size = fs::metadata(tmp).map(|m| m.len()).unwrap_or(0);
    if size < wanted.min_bytes {
        return Err(format!("got only {size} bytes, probably an error page"));
    }
    Ok(size)
}

/// Moves the download into place and notes where it came from.
fn save(url: &str, path: &Path, tmp: &Path, size: u64) -> Result<()> {
    fs::rename(tmp, path).with_context(|| format!("saving {}", path.display()))?;
    let note = path.with_extension("source.txt");
    fs::write(&note, format!("{url}\n")).with_context(|| format!("writing {}", note.display()))?;
    println!("Saved {} ({:.1} MB) from {url}", path.display(), size as f64 / 1e6);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;

    const URLS: &[&str] = &["https://a.test/1", "https://a.test/2", "https://b.test/3"];
    const WANTED: Wanted = Wanted { urls: URLS, min_bytes: MIN_BYTES, sha256: None };
    /// The SHA-256 of "abc".
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn a_pinned_download_must_have_its_hash() {
        let tmp = temp_dir("download-pin");
        let path = tmp.path().join("pg1.txt");
        let pinned = Wanted { urls: URLS, min_bytes: 3, sha256: Some(ABC) };
        let mut wrong_then_right =
            |url: &str, out: &Path| fs::write(out, if url.contains("a.test") { "abd" } else { "abc" }).map(Ok);
        download(&path, &pinned, &mut wrong_then_right).expect("the second host has the pinned file");
        assert_eq!(sha256_hex(&path).expect("saved"), ABC);
        ensure(&path, &pinned, false).expect("already there and pinned");
        fs::write(&path, "abd").unwrap();
        let err = ensure(&path, &pinned, false).unwrap_err().to_string();
        assert!(
            err.contains(
                "has SHA-256 a52d159f262b2c6ddb724a61840befc36eb30c88877a4030b65cbe86298449c9, not the pinned"
            ),
            "{err}"
        );
        assert!(err.ends_with("run with --refresh to download it again."), "{err}");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(check_pin(&path, &pinned).unwrap_err().starts_with("could not be read"));
    }

    /// A fetcher that answers from a list of outcomes (`Some(bytes)` writes a file of that
    /// size, `None` fails like an HTTP error) and records the URLs it was asked for.
    fn fake(
        outcomes: Vec<Option<usize>>,
        asked: &mut Vec<String>,
    ) -> impl FnMut(&str, &Path) -> std::io::Result<Result<(), String>> + '_ {
        let mut outcomes = outcomes.into_iter();
        move |url, out| {
            asked.push(url.to_string());
            match outcomes.next().flatten() {
                Some(size) => fs::write(out, vec![b'x'; size]).map(Ok),
                None => Ok(Err("http status: 404".into())),
            }
        }
    }

    #[test]
    fn a_failed_host_is_skipped_and_the_next_source_saved() {
        let tmp = temp_dir("download");
        let dir = tmp.path();
        let path = dir.join("pg100.txt");
        let mut asked = Vec::new();
        download(&path, &WANTED, &mut fake(vec![None, Some(MIN_BYTES as usize)], &mut asked)).expect("saved");
        assert_eq!(asked, ["https://a.test/1", "https://b.test/3"], "a.test/2 is skipped");
        assert_eq!(fs::metadata(&path).unwrap().len(), MIN_BYTES);
        assert_eq!(fs::read_to_string(dir.join("pg100.source.txt")).unwrap(), "https://b.test/3\n");
        assert!(!dir.join("pg100.txt.part").exists());
        // Already there: nothing to do.
        ensure(&path, &COMPLETE_WORKS, false).expect("present");
    }

    #[test]
    fn small_files_are_error_pages_and_all_failures_are_reported() {
        let tmp = temp_dir("download-fail");
        let dir = tmp.path();
        let path = dir.join("pg100.txt");
        let mut asked = Vec::new();
        let err = download(&path, &WANTED, &mut fake(vec![Some(10), Some(10)], &mut asked)).unwrap_err().to_string();
        assert!(err.starts_with("all download sources failed:\n  https://a.test/1: got only 10 bytes"), "{err}");
        assert!(err.contains("https://b.test/3: got only 10 bytes"));
        assert!(!path.exists() && !dir.join("pg100.txt.part").exists());
    }

    #[test]
    fn a_download_that_cannot_be_saved_stops_at_once() {
        let tmp = temp_dir("download-nosave");
        let dir = tmp.path();
        let path = dir.join("pg100.txt");
        let mut calls = 0;
        let mut broken = |_: &str, _: &Path| -> std::io::Result<Result<(), String>> {
            calls += 1;
            Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied"))
        };
        let err = download(&path, &WANTED, &mut broken).unwrap_err().to_string();
        assert!(err.starts_with("could not save ") && err.contains("access denied\nDownload "), "{err}");
        assert_eq!(calls, 1);
    }

    #[test]
    fn a_partial_download_that_cannot_be_removed_is_an_error() {
        let tmp = temp_dir("download-part");
        let dir = tmp.path();
        let part = dir.join("pg100.txt.part");
        remove_part(&part).expect("nothing to remove is fine");
        fs::create_dir_all(&part).unwrap();
        let err = remove_part(&part).unwrap_err().to_string();
        assert!(err.starts_with("removing ") && err.contains("pg100.txt.part"), "{err}");
    }

    #[test]
    fn a_source_note_that_cannot_be_written_is_an_error() {
        let tmp = temp_dir("download-note");
        let dir = tmp.path();
        let path = dir.join("pg100.txt");
        fs::create_dir_all(dir.join("pg100.source.txt")).unwrap();
        let mut asked = Vec::new();
        let err =
            download(&path, &WANTED, &mut fake(vec![Some(MIN_BYTES as usize)], &mut asked)).unwrap_err().to_string();
        assert!(err.starts_with("writing ") && err.contains("pg100.source.txt"), "{err}");
    }

    /// Serves one HTTP request on localhost with `response` (status line, headers and
    /// body) and returns the URL to ask for.
    fn serve_once(response: &'static str) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/pg100.txt", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0; 1024];
            while !request.ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut buf).unwrap();
                request.extend_from_slice(&buf[..n]);
            }
            stream.write_all(response.as_bytes()).unwrap();
        });
        url
    }

    #[test]
    fn http_get_saves_the_body() {
        let tmp = temp_dir("download-http");
        let dir = tmp.path();
        let out = dir.join("pg100.txt.part");
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        http_get(&url, &out).expect("can write").expect("served");
        assert_eq!(fs::read_to_string(&out).unwrap(), "hello");
    }

    #[test]
    fn http_get_fails_the_source_on_an_error_status_or_no_server() {
        let tmp = temp_dir("download-http-fail");
        let dir = tmp.path();
        let out = dir.join("pg100.txt.part");
        let url = serve_once("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let why = http_get(&url, &out).expect("nothing to write").unwrap_err();
        assert!(why.contains("404"), "{why}");
        // A port nobody listens on any more.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(http_get(&format!("http://{closed}/"), &out).expect("nothing to write").is_err());
        assert!(!out.exists());
    }

    #[test]
    fn http_get_reports_a_file_it_cannot_write() {
        let tmp = temp_dir("download-http-write");
        let dir = tmp.path();
        let out = dir.join("pg100.txt.part");
        fs::create_dir_all(&out).unwrap();
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(http_get(&url, &out).is_err());
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://www.gutenberg.org/cache/epub/100/pg100.txt"), "www.gutenberg.org");
        assert_eq!(host("plain"), "plain");
    }
}
