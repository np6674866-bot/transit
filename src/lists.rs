//! Filterlisten: eingebauter Stand, Aktualisierung aus dem Netz und
//! Auswertung der uBlock-Direktiven (`!#if`, `!#include`).

use std::{fs, io::Read, path::Path, time::Duration};

use flate2::read::GzDecoder;

const UASSETS: &str = "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master";
const GERMANY: &str = "https://raw.githubusercontent.com/easylist/easylistgermany/master";
const TWITCH_URL: &str =
    "https://raw.githubusercontent.com/ryanbr/TwitchAdSolutions/master/vaft/vaft.user.js";
const MAX_DOWNLOAD: u64 = 16 * 1024 * 1024;

pub struct Source {
    pub id: &'static str,
    /// Pfad unterhalb von `UASSETS`; leer bei EasyList Germany (eigenes Repository).
    path: &'static str,
    bundled: Option<&'static [u8]>,
    /// Listen des uBlock-Teams dürfen auch "trusted" Scriptlets verwenden.
    pub trusted: bool,
}

macro_rules! bundled {
    ($name:literal) => {
        Some(include_bytes!(concat!("../assets/", $name, ".txt.gz")) as &[u8])
    };
}

const BASE: &[Source] = &[
    Source { id: "ubo-filters", path: "filters/filters.txt", bundled: bundled!("ubo-filters"), trusted: true },
    Source { id: "ubo-quick-fixes", path: "filters/quick-fixes.txt", bundled: bundled!("ubo-quick-fixes"), trusted: true },
    Source { id: "ubo-unbreak", path: "filters/unbreak.txt", bundled: bundled!("ubo-unbreak"), trusted: true },
    Source { id: "ubo-badware", path: "filters/badware.txt", bundled: bundled!("ubo-badware"), trusted: true },
    Source { id: "easylist", path: "thirdparties/easylist/easylist.txt", bundled: bundled!("easylist"), trusted: false },
    Source { id: "easylist-germany", path: "", bundled: bundled!("easylist-germany"), trusted: false },
];
const TRACKING: &[Source] = &[
    Source { id: "ubo-privacy", path: "filters/privacy.txt", bundled: bundled!("ubo-privacy"), trusted: true },
    Source { id: "easyprivacy", path: "thirdparties/easylist/easyprivacy.txt", bundled: bundled!("easyprivacy"), trusted: false },
];
/// Nicht eingebaut; wird beim Einschalten geladen.
const COOKIES: &[Source] = &[
    Source { id: "easylist-cookies", path: "thirdparties/easylist/easylist-cookies.txt", bundled: None, trusted: false },
    Source { id: "ubo-cookies", path: "filters/annoyances-cookies.txt", bundled: None, trusted: true },
];

pub fn sources(tracking: bool, cookies: bool) -> impl Iterator<Item = &'static Source> {
    BASE.iter()
        .chain(TRACKING.iter().filter(move |_| tracking))
        .chain(COOKIES.iter().filter(move |_| cookies))
}

impl Source {
    /// Der zuletzt geladene Stand, sonst der eingebaute.
    pub fn text(&self, dir: &Path) -> Option<String> {
        fs::read_to_string(dir.join(self.id).with_extension("txt"))
            .ok()
            .filter(|t| looks_like_list(t))
            .or_else(|| self.bundled.map(gunzip))
    }

    pub fn is_available(&self, dir: &Path) -> bool {
        self.bundled.is_some() || dir.join(self.id).with_extension("txt").exists()
    }

    fn download(&self, dir: &Path) -> Result<(), String> {
        let text = if self.path.is_empty() {
            let template = fetch(&format!("{GERMANY}/easylistgermany.template"))?;
            let mut out = String::new();
            for part in template.lines().filter_map(|l| {
                l.strip_prefix("%include easylistgermany:")?.strip_suffix('%')
            }) {
                out += &fetch(&format!("{GERMANY}/{part}"))?;
                out.push('\n');
            }
            out
        } else {
            let url = format!("{UASSETS}/{}", self.path);
            let base = url.rsplit_once('/').map_or("", |(b, _)| b).to_string();
            let mut out = String::new();
            for line in fetch(&url)?.lines() {
                match line.strip_prefix("!#include ") {
                    // Nur Dateinamen, keine Pfade: eine Liste darf nichts Fremdes nachladen.
                    Some(name) if !name.contains(['/', ':', '\\']) => {
                        out += &fetch(&format!("{base}/{}", name.trim()))?;
                    }
                    Some(_) => {}
                    None => out += line,
                }
                out.push('\n');
            }
            out
        };
        if !looks_like_list(&text) {
            return Err(format!("{}: unerwarteter Inhalt", self.id));
        }
        write_atomic(&dir.join(self.id).with_extension("txt"), text.as_bytes())
            .map_err(|e| e.to_string())
    }
}

/// Lädt alle gewünschten Listen neu. Fehlgeschlagene Listen behalten ihren alten Stand.
pub fn update(dir: &Path, tracking: bool, cookies: bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let errors: Vec<String> = std::thread::scope(|s| {
        let jobs: Vec<_> = sources(tracking, cookies)
            .map(|src| s.spawn(move || src.download(dir)))
            .collect();
        jobs.into_iter()
            .filter_map(|j| j.join().unwrap_or_else(|_| Err("Abbruch".into())).err())
            .collect()
    });
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

fn looks_like_list(text: &str) -> bool {
    text.len() > 200 && !text.trim_start().starts_with('<')
}

// --- Twitch -----------------------------------------------------------------

pub fn twitch_script(dir: &Path) -> String {
    fs::read_to_string(dir.join("twitch.js"))
        .ok()
        .filter(|t| looks_like_twitch_script(t))
        .unwrap_or_else(|| gunzip(include_bytes!("../assets/twitch.js.gz")))
}

pub fn update_twitch(dir: &Path) -> Result<(), String> {
    let text = fetch(TWITCH_URL)?;
    if !looks_like_twitch_script(&text) {
        return Err("Twitch-Skript: unerwarteter Inhalt".into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("twitch.js"), text.as_bytes()).map_err(|e| e.to_string())
}

fn looks_like_twitch_script(text: &str) -> bool {
    text.starts_with("// ==UserScript==")
        && text.contains("@match        *://*.twitch.tv/*")
        && text.trim_end().ends_with("})();")
}

pub fn twitch_version(script: &str) -> &str {
    script
        .lines()
        .take(20)
        .find_map(|l| l.strip_prefix("// @version"))
        .map_or("?", str::trim)
}

// --- Hilfen -----------------------------------------------------------------

pub fn resources_json() -> String {
    gunzip(include_bytes!("../assets/resources.json.gz"))
}

fn gunzip(data: &[u8]) -> String {
    let mut out = String::new();
    GzDecoder::new(data)
        .read_to_string(&mut out)
        .expect("eingebaute Daten sind gültig");
    out
}

pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

pub fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .https_only(true)
        .user_agent("Mozilla/5.0")
        .tls_config(
            if cfg!(target_os = "android") {
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::Rustls)
                    .root_certs(ureq::tls::RootCerts::WebPki)
                    .build()
            } else {
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build()
            },
        )
        .build()
        .into()
}

fn fetch(url: &str) -> Result<String, String> {
    agent()
        .get(url)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(MAX_DOWNLOAD).read_to_string())
        .map(|t| t.replace('\r', ""))
        .map_err(|e| format!("{url}: {e}"))
}

/// Entfernt die Zweige von `!#if`, die für uns nicht gelten. Die Engine selbst
/// hält die Direktiven für Kommentare und würde sonst alle Zweige laden.
pub fn preprocess(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // (dieser Zweig aktiv, umgebender Block aktiv)
    let mut stack: Vec<(bool, bool)> = Vec::new();
    for line in text.lines() {
        let active = stack.last().is_none_or(|s| s.0);
        if let Some(cond) = line.strip_prefix("!#if ") {
            stack.push((active && condition(cond), active));
        } else if line.starts_with("!#else") {
            if let Some(top) = stack.last_mut() {
                top.0 = top.1 && !top.0;
            }
        } else if line.starts_with("!#endif") {
            stack.pop();
        } else if active && !line.starts_with("! ") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// `||` bindet schwächer als `&&`; Klammern kommen in den Listen nur außen vor.
fn condition(expr: &str) -> bool {
    let expr = expr.trim().trim_start_matches('(').trim_end_matches(')');
    expr.split("||").any(|any| {
        any.split("&&").all(|term| {
            let term = term.trim();
            let (negated, name) = term.strip_prefix('!').map_or((false, term), |t| (true, t));
            matches!(name.trim(), "ext_ublock" | "env_chromium" | "true") != negated
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preprocess_keeps_only_matching_branches() {
        let t = "a\n!#if cap_html_filtering\nb\n!#if env_chromium\nx\n!#endif\n!#else\nc\n!#endif\n\
                 !#if (ext_ublock || adguard)\nd\n!#endif\n!#if env_firefox && !env_mobile\ne\n!#endif\n! note\nf";
        assert_eq!(preprocess(t), "a\nc\nd\nf\n");
    }

    #[test]
    fn bundled_data_is_intact() {
        let none = Path::new("/nonexistent");
        for s in sources(true, false) {
            assert!(looks_like_list(&s.text(none).unwrap()), "{}", s.id);
        }
        let twitch = twitch_script(none);
        assert!(looks_like_twitch_script(&twitch));
        assert!(twitch_version(&twitch).starts_with(|c: char| c.is_ascii_digit()));
    }

    #[test]
    #[ignore = "braucht Netz"]
    fn update_from_network() {
        let dir = std::env::temp_dir().join(format!("transit-lists-{}", std::process::id()));
        update(&dir, true, true).unwrap();
        update_twitch(&dir).unwrap();
        for s in sources(true, true) {
            assert!(s.text(&dir).unwrap().len() > 1000, "{}", s.id);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
