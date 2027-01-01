//! Übersetzen auf dem eigenen Rechner: Sprache erkennen und die Sprachmodelle holen.
//!
//! Die Modelle sind die aus Firefox (Mozilla). Übersetzt wird in `ui/translator.js`; der Text
//! einer Seite verlässt den PC dabei nicht. Aus dem Netz kommt je Sprache einmal das Modell.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;

use crate::i18n;
use crate::lists::{agent, sha256, write_atomic};

const BASE: &str = "https://storage.googleapis.com/moz-fx-translations-data--303e-prod-translations-data";
/// Übersetzt wird in die Sprache der Oberfläche. Ins Deutsche geht es, außer bei englischen Seiten,
/// über das Englische.
fn target() -> (&'static str, L) {
    if i18n::english() { ("en", L::Eng) } else { ("de", L::Deu) }
}

/// So heißen die Dateien im Verzeichnis und bei uns.
const FILES: [(&str, &str); 3] = [("lexicalShortlist", "lex"), ("vocab", "vocab"), ("model", "model")];

/// Kürzel, Name, Modell (falls abweichend), Kennung der Spracherkennung.
type Language = (&'static str, &'static str, &'static str, whatlang::Lang);
use whatlang::Lang as L;
const LANGUAGES: &[Language] = &[
    ("en", "Englisch", "en", L::Eng),
    ("de", "Deutsch", "de", L::Deu),
    ("fr", "Französisch", "fr", L::Fra),
    ("es", "Spanisch", "es", L::Spa),
    ("it", "Italienisch", "it", L::Ita),
    ("nl", "Niederländisch", "nl", L::Nld),
    ("pl", "Polnisch", "pl", L::Pol),
    ("pt", "Portugiesisch", "pt", L::Por),
    ("tr", "Türkisch", "tr", L::Tur),
    ("ru", "Russisch", "ru", L::Rus),
    ("uk", "Ukrainisch", "uk", L::Ukr),
    ("ar", "Arabisch", "ar", L::Ara),
    ("bg", "Bulgarisch", "bg", L::Bul),
    ("zh", "Chinesisch", "zh", L::Cmn),
    ("da", "Dänisch", "da", L::Dan),
    ("et", "Estnisch", "et", L::Est),
    ("fi", "Finnisch", "fi", L::Fin),
    ("el", "Griechisch", "el", L::Ell),
    ("he", "Hebräisch", "he", L::Heb),
    ("hi", "Hindi", "hi", L::Hin),
    ("ja", "Japanisch", "ja", L::Jpn),
    ("ko", "Koreanisch", "ko", L::Kor),
    ("hr", "Kroatisch", "hbs", L::Hrv),
    ("lv", "Lettisch", "lv", L::Lav),
    ("lt", "Litauisch", "lt", L::Lit),
    ("no", "Norwegisch", "nb", L::Nob),
    ("fa", "Persisch", "fa", L::Pes),
    ("ro", "Rumänisch", "ro", L::Ron),
    ("sv", "Schwedisch", "sv", L::Swe),
    ("sr", "Serbisch", "hbs", L::Srp),
    ("sk", "Slowakisch", "sk", L::Slk),
    ("sl", "Slowenisch", "sl", L::Slv),
    ("cs", "Tschechisch", "cs", L::Ces),
    ("hu", "Ungarisch", "hu", L::Hun),
    ("vi", "Vietnamesisch", "vi", L::Vie),
];

pub fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    LANGUAGES.iter().filter(|l| l.0 != target().0).map(|l| (l.0, i18n::t(l.1)))
}

fn find(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.0 == code)
}

pub fn known(code: &str) -> Option<&'static str> {
    find(code).map(|l| l.0).filter(|c| *c != target().0)
}

pub fn name(code: &str) -> &'static str {
    find(code).map_or("", |l| i18n::t(l.1))
}

/// Sucht nur unter Sprachen, die in Frage kommen; das macht kurze Texte viel sicherer.
fn detector() -> whatlang::Detector {
    whatlang::Detector::with_allowlist(LANGUAGES.iter().map(|l| l.3).collect())
}

/// Fremdsprache einer Seite, falls sie sicher genug erkannt ist und übersetzt werden kann.
/// `declared` ist die Angabe der Seite; der Text selbst wiegt schwerer, denn sie stimmt oft nicht.
pub fn detect(declared: &str, sample: &str) -> Option<&'static str> {
    let declared = declared.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    let declared = if matches!(declared.as_str(), "nb" | "nn") { "no".into() } else { declared };
    let letters = sample.chars().filter(|c| c.is_alphabetic()).count();
    if letters >= 40
        && let Some(info) = detector().detect(sample)
    {
        if info.lang() == target().1 && info.confidence() > 0.3 {
            return None;
        }
        let guess = LANGUAGES.iter().find(|l| l.3 == info.lang()).map(|l| l.0).filter(|c| *c != target().0);
        if info.is_reliable() || guess.is_some_and(|g| g == declared) {
            return guess;
        }
    }
    // Zu wenig Text oder unklar: nur anbieten, was die Seite selbst angibt.
    if letters < 12 { None } else { known(&declared) }
}

/// Nötige Modelle in der Reihenfolge, in der sie angewendet werden.
pub fn pairs(from: &str) -> Vec<String> {
    let model = find(from).map_or(from, |l| l.2);
    let to = target().0;
    if model == "en" || to == "en" { vec![format!("{model}-{to}")] } else { vec![format!("{model}-en"), format!("en-{to}")] }
}

fn file(dir: &Path, pair: &str, name: &str) -> PathBuf {
    dir.join("sprachen").join(pair).join(name)
}

pub fn is_ready(dir: &Path, from: &str) -> bool {
    // Das Modell wird zuletzt geschrieben; ist es da, ist alles da.
    pairs(from).iter().all(|p| file(dir, p, "model").exists())
}

/// Heruntergeladene Sprachen und ihr Platzbedarf in MB.
pub fn stored(dir: &Path) -> u64 {
    let size = |p: &Path| -> u64 {
        fs::read_dir(p).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum()
    };
    let pairs = fs::read_dir(dir.join("sprachen")).into_iter().flatten().flatten();
    pairs.map(|p| size(&p.path())).sum::<u64>().div_ceil(1_000_000)
}

pub fn forget(dir: &Path) {
    let _ = fs::remove_dir_all(dir.join("sprachen"));
}

/// Datei für die eingebaute Übersetzerseite, etwa `en-de/model`.
pub fn read(dir: &Path, path: &str) -> Option<Vec<u8>> {
    let (pair, name) = path.split_once('/')?;
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
    (plain(pair) && plain(name)).then(|| fs::read(file(dir, pair, name)).ok())?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Remote {
    path: String,
    uncompressed_hash: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Model {
    architecture: String,
    release_status: Option<String>,
    files: std::collections::HashMap<String, Remote>,
}

#[derive(Deserialize)]
struct Catalog {
    models: std::collections::HashMap<String, Vec<Model>>,
}

impl Catalog {
    /// Das beste freigegebene Modell, das unser Übersetzer lesen kann.
    fn pick(&self, pair: &str) -> Option<&Model> {
        let rank = |m: &&Model| {
            let release = match m.release_status.as_deref() {
                Some("Release") => 0,
                Some("Release Desktop") => 1,
                _ => 2,
            };
            (release, ["base-memory", "base", "tiny"].iter().position(|a| *a == m.architecture).unwrap_or(9))
        };
        let usable = |m: &&Model| {
            m.release_status.as_deref().is_some_and(|s| s.starts_with("Release"))
                && FILES.iter().all(|f| m.files.get(f.0).is_some_and(|r| !r.path.contains("..")))
        };
        self.models.get(pair)?.iter().filter(usable).min_by_key(rank)
    }
}

/// Lädt, was für eine Sprache noch fehlt. `progress` bekommt den Anteil von 0 bis 1.
pub fn download(dir: &Path, from: &str, progress: &dyn Fn(f64)) -> Result<(), String> {
    let missing: Vec<_> = pairs(from).into_iter().filter(|p| !file(dir, p, "model").exists()).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let say = |e: &dyn std::fmt::Display| e.to_string();
    let text = fetch(&format!("{BASE}/db/models.json"), 8_000_000, &|_, _| ())?;
    let catalog: Catalog = serde_json::from_slice(&text).map_err(|e| say(&e))?;
    for (i, pair) in missing.iter().enumerate() {
        let model = catalog.pick(pair).ok_or_else(|| format!("kein Modell für {pair}"))?;
        for (remote, local) in FILES {
            let r = &model.files[remote];
            // Fast alles steckt im Modell; der Rest zählt für die Anzeige nicht.
            let data = fetch(&format!("{BASE}/{}", r.path), 200_000_000, &|got, all| {
                if local == "model" && all > 0 {
                    progress((i as f64 + got as f64 / all as f64) / missing.len() as f64);
                }
            })?;
            let data = unpack(data)?;
            if r.uncompressed_hash.as_ref().is_some_and(|h| *h != sha256(&data)) {
                return Err(format!("{pair}: Prüfsumme stimmt nicht"));
            }
            let path = file(dir, pair, local);
            fs::create_dir_all(path.parent().unwrap_or(dir)).map_err(|e| say(&e))?;
            write_atomic(&path, &data).map_err(|e| say(&e))?;
        }
    }
    Ok(())
}

fn unpack(data: Vec<u8>) -> Result<Vec<u8>, String> {
    if !data.starts_with(&[0x1F, 0x8B]) {
        return Ok(data);
    }
    let mut out = Vec::new();
    let mut reader = flate2::read::GzDecoder::new(&data[..]).take(400_000_000);
    reader.read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Holt eine Datei und meldet unterwegs geladene und erwartete Bytes.
pub fn fetch(url: &str, limit: u64, progress: &dyn Fn(u64, u64)) -> Result<Vec<u8>, String> {
    let slow = Duration::from_secs(30 * 60);
    let mut response =
        agent().get(url).config().timeout_global(Some(slow)).build().call().map_err(|e| e.to_string())?;
    let total = response.body().content_length().unwrap_or(0);
    let mut reader = response.body_mut().with_config().limit(limit).reader();
    let mut data = Vec::with_capacity(total.min(limit) as usize);
    let mut chunk = vec![0; 256 * 1024];
    loop {
        match reader.read(&mut chunk).map_err(|e| e.to_string())? {
            0 => return Ok(data),
            n => data.extend_from_slice(&chunk[..n]),
        }
        progress(data.len() as u64, total);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_foreign_pages_only() {
        let en = "The browser opens quickly and stays out of your way while you read the news of the day. \
                  It was built by a small team who wanted something simple that works on older computers.";
        let de = "Der Browser öffnet sich schnell und bleibt dir aus dem Weg, während du die Nachrichten liest.";
        let fr = "Le gouvernement a annoncé hier de nouvelles mesures pour aider les jeunes à trouver un emploi.";
        assert_eq!(detect("en-US", en), Some("en"));
        assert_eq!(detect("de", en), Some("en"), "falsche Angabe der Seite");
        assert_eq!(detect("en", de), None, "deutsche Seite mit falscher Angabe");
        assert_eq!(detect("", fr), Some("fr"));
        assert_eq!(detect("en", "Sign in to continue"), Some("en"));
        assert_eq!(detect("en", ""), None);
        assert_eq!(detect("de", "Anmelden und weiter"), None);
    }

    #[test]
    fn goes_through_english() {
        assert_eq!(pairs("en"), ["en-de"]);
        assert_eq!(pairs("fr"), ["fr-en", "en-de"]);
        assert_eq!(pairs("hr"), ["hbs-en", "en-de"]);
    }

    #[test]
    fn serves_only_model_files() {
        let dir = std::env::temp_dir().join(format!("transit-sprachen-{}", std::process::id()));
        fs::create_dir_all(dir.join("sprachen/en-de")).unwrap();
        fs::write(dir.join("sprachen/en-de/model"), b"m").unwrap();
        fs::write(dir.join("settings.json"), b"{}").unwrap();
        assert!(is_ready(&dir, "en") && !is_ready(&dir, "fr"));
        assert_eq!(read(&dir, "en-de/model").as_deref(), Some(&b"m"[..]));
        assert!(read(&dir, "../settings.json").is_none() && read(&dir, "en-de/../../settings.json").is_none());
        forget(&dir);
        assert!(!is_ready(&dir, "en"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "braucht Netz"]
    fn every_language_has_a_model() {
        let text = fetch(&format!("{BASE}/db/models.json"), 8_000_000, &|_, _| ()).unwrap();
        let catalog: Catalog = serde_json::from_slice(&text).unwrap();
        for (code, _) in languages() {
            for pair in pairs(code) {
                assert!(catalog.pick(&pair).is_some(), "{pair}");
            }
        }
        // Ist die Oberfläche englisch, geht es aus jeder Sprache direkt ins Englische.
        for l in LANGUAGES.iter().filter(|l| l.0 != "en") {
            assert!(catalog.pick(&format!("{}-en", l.2)).is_some(), "{}", l.0);
        }
    }

    #[test]
    #[ignore = "braucht Netz"]
    fn downloads_models() {
        let dir = PathBuf::from(std::env::var("TRANSIT_DUMP_DIR").unwrap());
        download(&dir, "fr", &|p| assert!((0.0..=1.0).contains(&p))).unwrap();
        assert!(is_ready(&dir, "fr") && is_ready(&dir, "en") && stored(&dir) > 50);
    }
}
