//! One-time download of eBook #100 with `ureq` (a small blocking HTTP client, with
//! rustls for HTTPS).
//!
//! Sources are tried in order. The MIT OpenCourseWare copy is the 1994 Gutenberg
//! edition (Etext #100); it is a fallback for when gutenberg.org is unavailable.
//! The URL actually used is recorded next to the text in `pg100.source.txt`.
//!
//! Nothing is retried on purpose: during Gutenberg maintenance the server answers
//! 503 with a Retry-After long enough to look like a hang. Instead every attempt has
//! hard time limits, and once a host fails, its other URLs are skipped.

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

const URLS: &[&str] = &[
    "https://www.gutenberg.org/cache/epub/100/pg100.txt",
    "https://www.gutenberg.org/ebooks/100.txt.utf-8",
    "https://ocw.mit.edu/ans7870/6/6.006/s08/lecturenotes/files/t8.shakespeare.txt",
];

const USER_AGENT: &str = "shakespeare-visualization/0.1 (personal project; one-time download)";

/// Smallest plausible size of the complete works; anything smaller is an error page.
const MIN_BYTES: u64 = 1_000_000;

/// Largest download accepted (the complete works are about 5.5 MB).
const MAX_BYTES: u64 = 50_000_000;

/// The source to fetch by hand when every download fails.
const MANUAL_URL: &str = URLS[URLS.len() - 1];

fn host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url)
}

/// Fetches a URL into a file. The outer error (writing the file) stops everything; the
/// inner one means that this source failed.
type Fetch<'a> = dyn FnMut(&str, &Path) -> std::io::Result<Result<(), String>> + 'a;

/// Downloads the text to `path` unless it is already there (or `refresh` is set).
pub fn ensure(path: &Path, refresh: bool) -> Result<(), String> {
    if path.exists() && !refresh {
        return Ok(());
    }
    download(path, URLS, &mut http_get)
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
fn download(path: &Path, urls: &[&'static str], fetch: &mut Fetch) -> Result<(), String> {
    let tmp = temp_path(path)?;
    let mut failed_hosts: Vec<&str> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for &url in urls {
        let h = host(url);
        if failed_hosts.contains(&h) {
            println!("Skipping {url} ({h} already failed)");
        } else if attempt(url, path, &tmp, fetch, &mut errors)? {
            return Ok(());
        } else {
            failed_hosts.push(h);
        }
    }
    remove_part(&tmp)?;
    Err(format!(
        "all download sources failed:\n  {}\nDownload {MANUAL_URL} by hand and save it as {}",
        errors.join("\n  "),
        path.display()
    ))
}

/// Where downloads are written until complete, next to `path` (its folder is created).
fn temp_path(path: &Path) -> Result<std::path::PathBuf, String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    }
    Ok(path.with_extension("txt.part"))
}

/// Deletes a partial download left at `tmp`; there being none is fine.
fn remove_part(tmp: &Path) -> Result<(), String> {
    match fs::remove_file(tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("removing {}: {e}", tmp.display())),
        _ => Ok(()),
    }
}

/// Fetches `url` into `tmp` and, if it looks complete, moves it to `path` and notes the
/// source next to it (`true`). A failed source is noted in `errors` (`false`); an error
/// stops everything.
fn attempt(url: &str, path: &Path, tmp: &Path, fetch: &mut Fetch, errors: &mut Vec<String>) -> Result<bool, String> {
    let mut fail = |why: String| {
        println!("  {why}; trying the next source");
        errors.push(format!("{url}: {why}"));
        Ok(false)
    };
    // stdout is line-buffered, so this line shows before the download starts.
    println!("Downloading {url} ...");
    remove_part(tmp)?;
    // The download can't be saved: no other source would do better. A partial file is
    // removed by the next run.
    let fetched = fetch(url, tmp).map_err(|e| {
        format!(
            "could not save {}: {e}\nDownload {MANUAL_URL} by hand and save it as {}",
            tmp.display(),
            path.display()
        )
    })?;
    if let Err(why) = fetched {
        return fail(why);
    }
    let size = fs::metadata(tmp).map(|m| m.len()).unwrap_or(0);
    if size < MIN_BYTES {
        return fail(format!("got only {size} bytes, probably an error page"));
    }
    fs::rename(tmp, path).map_err(|e| format!("saving {}: {e}", path.display()))?;
    let note = path.with_extension("source.txt");
    fs::write(&note, format!("{url}\n")).map_err(|e| format!("writing {}: {e}", note.display()))?;
    println!("Saved {} ({:.1} MB) from {url}", path.display(), size as f64 / 1e6);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::temp_dir;

    const URLS: &[&str] = &["https://a.test/1", "https://a.test/2", "https://b.test/3"];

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
        let dir = temp_dir("download");
        let path = dir.join("pg100.txt");
        let mut asked = Vec::new();
        download(&path, URLS, &mut fake(vec![None, Some(MIN_BYTES as usize)], &mut asked)).expect("saved");
        assert_eq!(asked, ["https://a.test/1", "https://b.test/3"], "a.test/2 is skipped");
        assert_eq!(fs::metadata(&path).unwrap().len(), MIN_BYTES);
        assert_eq!(fs::read_to_string(dir.join("pg100.source.txt")).unwrap(), "https://b.test/3\n");
        assert!(!dir.join("pg100.txt.part").exists());
        // Already there: nothing to do.
        ensure(&path, false).expect("present");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn small_files_are_error_pages_and_all_failures_are_reported() {
        let dir = temp_dir("download-fail");
        let path = dir.join("pg100.txt");
        let mut asked = Vec::new();
        let err = download(&path, URLS, &mut fake(vec![Some(10), Some(10)], &mut asked)).unwrap_err();
        assert!(err.starts_with("all download sources failed:\n  https://a.test/1: got only 10 bytes"), "{err}");
        assert!(err.contains("https://b.test/3: got only 10 bytes"));
        assert!(!path.exists() && !dir.join("pg100.txt.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_download_that_cannot_be_saved_stops_at_once() {
        let dir = temp_dir("download-nosave");
        let path = dir.join("pg100.txt");
        let mut calls = 0;
        let mut broken = |_: &str, _: &Path| -> std::io::Result<Result<(), String>> {
            calls += 1;
            Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied"))
        };
        let err = download(&path, URLS, &mut broken).unwrap_err();
        assert!(err.starts_with("could not save ") && err.contains("access denied\nDownload "), "{err}");
        assert_eq!(calls, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_partial_download_that_cannot_be_removed_is_an_error() {
        let dir = temp_dir("download-part");
        let part = dir.join("pg100.txt.part");
        remove_part(&part).expect("nothing to remove is fine");
        fs::create_dir_all(&part).unwrap();
        let err = remove_part(&part).unwrap_err();
        assert!(err.starts_with("removing ") && err.contains("pg100.txt.part"), "{err}");
        fs::remove_dir_all(&dir).expect("remove the test folder");
    }

    #[test]
    fn a_source_note_that_cannot_be_written_is_an_error() {
        let dir = temp_dir("download-note");
        let path = dir.join("pg100.txt");
        fs::create_dir_all(dir.join("pg100.source.txt")).unwrap();
        let mut asked = Vec::new();
        let err = download(&path, URLS, &mut fake(vec![Some(MIN_BYTES as usize)], &mut asked)).unwrap_err();
        assert!(err.starts_with("writing ") && err.contains("pg100.source.txt"), "{err}");
        fs::remove_dir_all(&dir).expect("remove the test folder");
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
        let dir = temp_dir("download-http");
        let out = dir.join("pg100.txt.part");
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        http_get(&url, &out).expect("can write").expect("served");
        assert_eq!(fs::read_to_string(&out).unwrap(), "hello");
        fs::remove_dir_all(&dir).expect("remove the test folder");
    }

    #[test]
    fn http_get_fails_the_source_on_an_error_status_or_no_server() {
        let dir = temp_dir("download-http-fail");
        let out = dir.join("pg100.txt.part");
        let url = serve_once("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let why = http_get(&url, &out).expect("nothing to write").unwrap_err();
        assert!(why.contains("404"), "{why}");
        // A port nobody listens on any more.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(http_get(&format!("http://{closed}/"), &out).expect("nothing to write").is_err());
        assert!(!out.exists());
        fs::remove_dir_all(&dir).expect("remove the test folder");
    }

    #[test]
    fn http_get_reports_a_file_it_cannot_write() {
        let dir = temp_dir("download-http-write");
        let out = dir.join("pg100.txt.part");
        fs::create_dir_all(&out).unwrap();
        let url = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(http_get(&url, &out).is_err());
        fs::remove_dir_all(&dir).expect("remove the test folder");
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://www.gutenberg.org/cache/epub/100/pg100.txt"), "www.gutenberg.org");
        assert_eq!(host("plain"), "plain");
    }
}
