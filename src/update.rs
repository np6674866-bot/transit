//! Neue Versionen von Transit: nachsehen, laden, beim Beenden austauschen.

use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

use serde::Deserialize;

use crate::{lists::{agent, sha256}, translate::fetch};

/// Hier liegen die Veröffentlichungen.
pub const REPO: &str = "np6674866-bot/transit";
const ASSET: &str = "Transit-Windows.zip";
/// Dateien, die ein Update ersetzt. Das Programm kommt zuletzt.
const FILES: [&str; 2] = ["WebView2Loader.dll", "transit.exe"];
const FRESH: &str = "neu";
const OLD: &str = "alt";

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let version = [parts.next()??, parts.next()??, parts.next().unwrap_or(Some(0))?];
    parts.next().is_none().then_some(version)
}

/// Neuere Version samt Datei, falls die Antwort von GitHub eine nennt.
fn newer(release: &Release, current: &str) -> Option<(String, String, String)> {
    let (new, now) = (version(&release.tag_name)?, version(current)?);
    let asset = release.assets.iter().find(|a| a.name == ASSET)?;
    let own = format!("https://github.com/{REPO}/releases/download/").to_ascii_lowercase();
    let hash = asset.digest.as_deref()?.strip_prefix("sha256:")?;
    let fits = new > now && !release.draft && !release.prerelease
        && asset.browser_download_url.to_ascii_lowercase().starts_with(&own);
    fits.then(|| (format!("{}.{}.{}", new[0], new[1], new[2]), asset.browser_download_url.clone(), hash.into()))
}

/// Sucht nach einer neueren Version, lädt sie und legt sie neben das Programm.
/// Gibt deren Nummer zurück; `None`, wenn alles aktuell ist.
pub fn prepare(dir: &Path) -> Result<Option<String>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut response = match agent().get(&url).header("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        // Es gibt noch keine Veröffentlichung.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let text = response.body_mut().read_to_vec().map_err(|e| e.to_string())?;
    let release: Release = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
    let Some((version, url, hash)) = newer(&release, env!("CARGO_PKG_VERSION")) else { return Ok(None) };
    let data = fetch(&url, 200_000_000, &|_, _| ())?;
    if sha256(&data) != hash {
        return Err("Prüfsumme stimmt nicht".into());
    }
    stage(dir, &data)?;
    Ok(Some(version))
}

fn beside(dir: &Path, name: &str, mark: &str) -> PathBuf {
    dir.join(format!("{name}.{mark}"))
}

/// Packt die neuen Dateien unter einem Zwischennamen aus.
fn stage(dir: &Path, package: &[u8]) -> Result<(), String> {
    let say = |e: &dyn std::fmt::Display| e.to_string();
    let mut zip = zip::ZipArchive::new(Cursor::new(package)).map_err(|e| say(&e))?;
    let mut parts = Vec::new();
    for name in FILES {
        let mut data = Vec::new();
        let entry = zip.by_name(&format!("Transit/{name}")).map_err(|e| format!("{name}: {e}"))?;
        entry.take(200_000_000).read_to_end(&mut data).map_err(|e| say(&e))?;
        if !data.starts_with(b"MZ") {
            return Err(format!("{name} ist kein Programm"));
        }
        parts.push((beside(dir, name, FRESH), data));
    }
    for (path, data) in parts {
        fs::write(path, data).map_err(|e| say(&e))?;
    }
    Ok(())
}

/// Tauscht vorbereitete Dateien ein. Laufende Programme lassen sich unter Windows nicht
/// überschreiben, aber umbenennen. Geht etwas schief, bleibt alles beim Alten.
pub fn apply(dir: &Path) -> bool {
    if !FILES.iter().all(|n| beside(dir, n, FRESH).exists()) {
        return false;
    }
    let mut done: Vec<&str> = Vec::new();
    for name in FILES {
        let (now, old, new) = (dir.join(name), beside(dir, name, OLD), beside(dir, name, FRESH));
        let _ = fs::remove_file(&old);
        let moved = fs::rename(&now, &old).and_then(|()| {
            fs::rename(&new, &now).inspect_err(|_| {
                let _ = fs::rename(&old, &now);
            })
        });
        if let Err(e) = moved {
            eprintln!("Update: {name}: {e}");
            for name in done {
                let _ = fs::rename(dir.join(name), beside(dir, name, FRESH));
                let _ = fs::rename(beside(dir, name, OLD), dir.join(name));
            }
            return false;
        }
        done.push(name);
    }
    true
}

/// Räumt nach einem Austausch die alten Dateien weg.
pub fn clean(dir: &Path) {
    for name in FILES {
        let _ = fs::remove_file(beside(dir, name, OLD));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn release(tag: &str, url: &str) -> Release {
        serde_json::from_value(serde_json::json!({ "tag_name": tag, "assets": [
            { "name": ASSET, "browser_download_url": url, "digest": "sha256:ab" } ] })).unwrap()
    }

    #[test]
    fn only_newer_versions_from_our_place() {
        let good = format!("https://github.com/{REPO}/releases/download/v0.10.0/{ASSET}");
        assert_eq!(newer(&release("v0.10.0", &good), "0.9.1").unwrap().0, "0.10.0");
        for (tag, url) in [("v0.9.1", &*good), ("v0.9.0", &good), ("neu", &good), ("v1.0.0", "https://github.com/x/transit/releases/download/a")] {
            assert!(newer(&release(tag, url), "0.9.1").is_none(), "{tag} {url}");
        }
        let mut unsure = release("v1.0.0", &good);
        unsure.assets[0].digest = None;
        assert!(newer(&unsure, "0.9.1").is_none(), "ohne Prüfsumme");
    }

    fn package(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            zip.start_file(format!("Transit/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn swaps_files_or_leaves_everything() {
        let dir = std::env::temp_dir().join(format!("transit-update-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let read = |n: &str| fs::read(dir.join(n)).unwrap();
        for n in FILES {
            fs::write(dir.join(n), b"MZ alt").unwrap();
        }
        assert!(!apply(&dir), "nichts vorbereitet");
        assert!(stage(&dir, &package(&[("transit.exe", b"MZ neu")])).is_err(), "unvollständig");
        assert!(stage(&dir, &package(&[("transit.exe", b"MZ neu"), ("WebView2Loader.dll", b"<html>")])).is_err());
        assert!(!apply(&dir));
        stage(&dir, &package(&[("transit.exe", b"MZ neu"), ("WebView2Loader.dll", b"MZ neu")])).unwrap();
        assert!(apply(&dir));
        assert_eq!((read("transit.exe"), read("WebView2Loader.dll")), (b"MZ neu".to_vec(), b"MZ neu".to_vec()));
        clean(&dir);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        // Fehlt das Programm, muss auch die Bibliothek zurück auf den alten Stand.
        stage(&dir, &package(&[("transit.exe", b"MZ 3"), ("WebView2Loader.dll", b"MZ 3")])).unwrap();
        fs::remove_file(dir.join("transit.exe")).unwrap();
        assert!(!apply(&dir));
        assert_eq!(read("WebView2Loader.dll"), b"MZ neu");
        fs::remove_dir_all(dir).unwrap();
    }
}
