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
use std::io::Write;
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

fn host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url)
}

pub fn ensure(path: &Path, refresh: bool) -> Result<(), String> {
    if path.exists() && !refresh {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("txt.part");
    let mut failed_hosts: Vec<&str> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for &url in URLS {
        let h = host(url);
        if failed_hosts.contains(&h) {
            println!("Skipping {url} ({h} already failed)");
            continue;
        }
        println!("Downloading {url} ...");
        let _ = std::io::stdout().flush();
        let _ = fs::remove_file(&tmp);

        let status = Command::new("curl")
            .args(["--location", "--fail", "--silent", "--show-error"])
            // Give up quickly on unreachable hosts and stalled transfers.
            .args(["--connect-timeout", "15", "--max-time", "300"])
            .args(["--speed-limit", "1000", "--speed-time", "30"])
            .args(["--user-agent", USER_AGENT, "--output"])
            .arg(&tmp)
            .arg(url)
            .status();

        let outcome = match status {
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(format!(
                    "could not run curl: {e}\nDownload {} by hand and save it as {}",
                    URLS.last().unwrap(),
                    path.display()
                ));
            }
            Ok(s) if !s.success() => Err(format!("curl failed ({s})")),
            Ok(_) => {
                let size = fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
                if size < MIN_BYTES {
                    Err(format!("got only {size} bytes, probably an error page"))
                } else {
                    Ok(size)
                }
            }
        };

        match outcome {
            Ok(size) => {
                fs::rename(&tmp, path).map_err(|e| format!("saving {}: {e}", path.display()))?;
                let _ = fs::write(path.with_extension("source.txt"), format!("{url}\n"));
                println!("Saved {} ({:.1} MB) from {url}", path.display(), size as f64 / 1e6);
                return Ok(());
            }
            Err(why) => {
                println!("  {why}; trying the next source");
                errors.push(format!("{url}: {why}"));
                failed_hosts.push(h);
            }
        }
    }

    let _ = fs::remove_file(&tmp);
    Err(format!(
        "all download sources failed:\n  {}\nDownload {} by hand and save it as {}",
        errors.join("\n  "),
        URLS.last().unwrap(),
        path.display()
    ))
}
