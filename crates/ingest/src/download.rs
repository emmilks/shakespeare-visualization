//! One-time download of eBook #100. Uses the `curl` that ships with Windows 10+,
//! macOS and most Linux distributions, so the project needs no HTTP crate.
//!
//! Sources are tried in order. The MIT OpenCourseWare copy is the 1994 Gutenberg
//! edition (Etext #100); it is a fallback for when gutenberg.org is unavailable.
//! The URL actually used is recorded next to the text in `pg100.source.txt`.
//!
//! curl is run without `--retry` on purpose: curl treats 503 as retryable and
//! honours the server's Retry-After header, which during Gutenberg maintenance
//! can be long enough to look like a hang. Instead every attempt has hard time
//! limits, and once a host fails, its other URLs are skipped.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

const URLS: &[&str] = &[
    "https://www.gutenberg.org/cache/epub/100/pg100.txt",
    "https://www.gutenberg.org/ebooks/100.txt.utf-8",
    "https://ocw.mit.edu/ans7870/6/6.006/s08/lecturenotes/files/t8.shakespeare.txt",
];

const USER_AGENT: &str = "shakespeare-visualization/0.1 (personal project; one-time download)";

/// Smallest plausible size of the complete works; anything smaller is an error page.
const MIN_BYTES: u64 = 1_000_000;

/// The source to fetch by hand when every download fails.
const MANUAL_URL: &str = URLS[URLS.len() - 1];

fn host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url)
}

/// Fetches a URL into a file. The outer error means the fetcher could not run at all;
/// the inner one that this source failed.
type Fetch<'a> = dyn FnMut(&str, &Path) -> std::io::Result<Result<(), String>> + 'a;

/// Downloads the text to `path` unless it is already there (or `refresh` is set).
pub fn ensure(path: &Path, refresh: bool) -> Result<(), String> {
    if path.exists() && !refresh {
        return Ok(());
    }
    download(path, URLS, &mut curl)
}

/// Runs curl with hard time limits (see the module docs).
fn curl(url: &str, out: &Path) -> std::io::Result<Result<(), String>> {
    let status = Command::new("curl")
        .args(["--location", "--fail", "--silent", "--show-error"])
        // Give up quickly on unreachable hosts and stalled transfers.
        .args(["--connect-timeout", "15", "--max-time", "300"])
        .args(["--speed-limit", "1000", "--speed-time", "30"])
        .args(["--user-agent", USER_AGENT, "--output"])
        .arg(out)
        .arg(url)
        .status()?;
    Ok(status.success().then_some(()).ok_or(format!("curl failed ({status})")))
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
    // stdout is line-buffered, so this line shows before curl starts.
    println!("Downloading {url} ...");
    remove_part(tmp)?;
    // A fetcher that can't run (no curl) has written nothing, so there is no partial file to remove.
    let fetched = fetch(url, tmp).map_err(|e| {
        format!("could not run curl: {e}\nDownload {MANUAL_URL} by hand and save it as {}", path.display())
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
    /// size, `None` fails like curl) and records the URLs it was asked for.
    fn fake(
        outcomes: Vec<Option<usize>>,
        asked: &mut Vec<String>,
    ) -> impl FnMut(&str, &Path) -> std::io::Result<Result<(), String>> + '_ {
        let mut outcomes = outcomes.into_iter();
        move |url, out| {
            asked.push(url.to_string());
            match outcomes.next().flatten() {
                Some(size) => fs::write(out, vec![b'x'; size]).map(Ok),
                None => Ok(Err("curl failed (exit code: 22)".into())),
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
    fn a_fetcher_that_cannot_run_stops_at_once() {
        let dir = temp_dir("download-nocurl");
        let path = dir.join("pg100.txt");
        let mut calls = 0;
        let mut broken = |_: &str, _: &Path| -> std::io::Result<Result<(), String>> {
            calls += 1;
            Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no curl"))
        };
        let err = download(&path, URLS, &mut broken).unwrap_err();
        assert!(err.starts_with("could not run curl: no curl\nDownload "), "{err}");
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

    #[test]
    fn hosts() {
        assert_eq!(host("https://www.gutenberg.org/cache/epub/100/pg100.txt"), "www.gutenberg.org");
        assert_eq!(host("plain"), "plain");
    }
}
