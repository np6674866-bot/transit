//! Adressleiste: Eingaben deuten und Vorschläge machen.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use url::{Host, Url};

use crate::{i18n::{t, tf}, pages, profile::{Profile, now}};

/// Kennung, Anzeigename, Such-Adresse.
pub const ENGINES: &[(&str, &str, &str)] = &[
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
    ("google", "Google", "https://www.google.com/search?q="),
    ("brave", "Brave Search", "https://search.brave.com/search?q="),
    ("startpage", "Startpage", "https://www.startpage.com/do/search?q="),
    ("ecosia", "Ecosia", "https://www.ecosia.org/search?q="),
    ("bing", "Bing", "https://www.bing.com/search?q="),
];
/// Gezielt auf einer Seite suchen: "yt katzen".
pub const KEYWORDS: &[(&str, &str, &str)] = &[
    ("yt", "YouTube", "https://www.youtube.com/results?search_query="),
    ("tw", "Twitch", "https://www.twitch.tv/search?term="),
    ("wiki", "Wikipedia", "https://de.wikipedia.org/w/index.php?search="),
    ("maps", "Google Maps", "https://www.google.com/maps/search/"),
    ("ama", "Amazon", "https://www.amazon.de/s?k="),
    ("gh", "GitHub", "https://github.com/search?q="),
    ("steam", "Steam", "https://store.steampowered.com/search/?term="),
];
const QUERY: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

/// Macht aus einer Eingabe eine Adresse: direkt, ergänzt oder als Suche.
pub fn resolve(input: &str, engine: &str) -> String {
    as_url(input).or_else(|| keyword(input).map(|k| k.1)).unwrap_or_else(|| search_url(input, engine))
}

/// Name der Seite und Such-Adresse, wenn die Eingabe mit einem Kürzel beginnt.
fn keyword(input: &str) -> Option<(&'static str, String)> {
    let (key, rest) = input.trim().split_once(char::is_whitespace)?;
    let (_, name, base) = KEYWORDS.iter().find(|k| k.0.eq_ignore_ascii_case(key))?;
    Some((name, format!("{base}{}", utf8_percent_encode(rest.trim(), QUERY))))
}

/// Ergänzt eine angefangene Adresse aus Favoriten und Verlauf: "tw" → "twitch.tv".
/// Liefert den ganzen Text, der im Feld stehen soll, und die Adresse dazu.
pub fn complete(input: &str, profile: &Profile) -> Option<(String, String)> {
    if input.is_empty() || input.len() > 200 || input.contains(|c: char| c.is_whitespace() || c == '\\') {
        return None;
    }
    let typed = input.to_lowercase();
    let typed = typed.strip_prefix("https://").unwrap_or(&typed);
    let typed = typed.strip_prefix("www.").unwrap_or(typed);
    if typed.is_empty() {
        return None;
    }
    let today = now();
    let visits = profile.history.iter().map(|v| {
        let weeks = today.saturating_sub(v.last) as f64 / (7.0 * 86_400.0);
        (v.url.as_str(), f64::from(v.count) / (1.0 + weeks))
    });
    // Ein Favorit wiegt so viel wie drei frische Besuche.
    let pages = profile.tiles.iter().map(|t| (t.url.as_str(), 3.0));
    let pages = pages.chain(profile.bookmarks.list.iter().map(|b| (b.url.as_str(), 3.0))).chain(visits);
    let whole = typed.contains('/');
    let mut scores: std::collections::HashMap<&str, (f64, &str)> = Default::default();
    for (url, score) in pages {
        let text = short(url);
        // Bis zum ersten Schrägstrich zählt nur die Website, danach die genaue Seite.
        let text = if whole { text } else { text.split(['/', '?', '#']).next().unwrap_or(text) };
        if text.len() > typed.len() && text.to_lowercase().starts_with(typed) {
            let entry = scores.entry(text).or_insert((0.0, url));
            entry.0 += score;
        }
    }
    let (text, (score, url)) = scores.into_iter().max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(b.0.cmp(a.0)))?;
    if score < 1.0 {
        return None;
    }
    let target = if whole {
        url.to_string()
    } else {
        Url::parse(url).ok().map(|u| format!("{}/", u.origin().ascii_serialization()))?
    };
    // Das Getippte bleibt Zeichen für Zeichen stehen, nur der Rest kommt dazu.
    Some((format!("{input}{}", text.get(typed.len()..)?), target))
}

pub fn search_url(input: &str, engine: &str) -> String {
    let base = ENGINES.iter().find(|e| e.0 == engine).unwrap_or(&ENGINES[0]).2;
    format!("{base}{}", utf8_percent_encode(input.trim(), QUERY))
}

/// `None`, wenn die Eingabe keine Adresse ist.
pub fn as_url(input: &str) -> Option<String> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(page) = pages::from_display(text) {
        return Some(page);
    }
    if let Ok(url) = Url::parse(text)
        && matches!(url.scheme(), "http" | "https" | "file")
    {
        return Some(url.into());
    }
    if text.contains(char::is_whitespace) || text.contains("://") {
        return None;
    }
    let url = Url::parse(&format!("https://{text}")).ok()?;
    if !url.username().is_empty() {
        return None; // name@beispiel.de ist eher eine Suche
    }
    let typed_host = text.split(['/', '?', '#', ':']).next().unwrap_or("");
    let local = match url.host()? {
        Host::Domain("localhost") => true,
        Host::Domain(d) => {
            let (name, tld) = d.trim_end_matches('.').rsplit_once('.')?;
            let plausible = !name.is_empty()
                && tld.len() >= 2
                && (tld.starts_with("xn--") || tld.bytes().all(|b| b.is_ascii_alphabetic()));
            if !plausible {
                return None;
            }
            false
        }
        // "3.14" gilt der URL-Regel nach als IP-Adresse; gemeint ist es nie so.
        Host::Ipv4(ip) if typed_host.split('.').count() == 4 => {
            ip.is_private() || ip.is_loopback() || ip.is_link_local()
        }
        Host::Ipv4(_) => return None,
        Host::Ipv6(ip) => ip.is_loopback(),
    };
    // Geräte im eigenen Netz sprechen selten HTTPS.
    Some(if local { Url::parse(&format!("http://{text}")).ok()?.into() } else { url.into() })
}

#[derive(Serialize)]
pub struct Suggestion {
    pub kind: &'static str,
    pub title: String,
    pub detail: String,
    /// Was beim Auswählen geöffnet wird.
    pub go: String,
}

pub fn suggest(input: &str, profile: &Profile) -> Vec<Suggestion> {
    let text = input.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let engine = &profile.settings.search_engine;
    let engine_name = ENGINES.iter().find(|e| e.0 == engine.as_str()).unwrap_or(&ENGINES[0]).1;
    let first = match as_url(text) {
        Some(url) => Suggestion { kind: "open", title: text.into(), detail: t("Öffnen").into(), go: url },
        None => Suggestion {
            kind: "search",
            title: text.into(),
            detail: tf(t("Mit {0} suchen"), &[&engine_name]),
            go: search_url(text, engine),
        },
    };
    let special = keyword(text).map(|(name, go)| Suggestion {
        kind: "search",
        title: text.split_once(char::is_whitespace).map_or("", |p| p.1).trim().into(),
        detail: tf(t("Auf {0} suchen"), &[&name]),
        go,
    });

    let words: Vec<String> = text.to_lowercase().split_whitespace().map(Into::into).collect();
    let matches = |title: &str, url: &str| {
        let hay = format!("{} {}", title.to_lowercase(), short(url).to_lowercase());
        words.iter().all(|w| hay.contains(w.as_str()))
    };
    let prefix = |url: &str| short(url).to_lowercase().starts_with(&words[0]);
    let today = now();
    let mut found: Vec<(f64, Suggestion)> = profile
        .tiles
        .iter()
        .filter(|t| matches(&t.title, &t.url))
        .map(|t| (1000.0, "star", &t.title, &t.url))
        .chain(
            profile.bookmarks.list.iter().filter(|b| matches(&b.title, &b.url)).map(|b| (900.0, "star", &b.title, &b.url)),
        )
        .chain(profile.history.iter().filter(|v| matches(&v.title, &v.url)).map(|v| {
            let days = today.saturating_sub(v.last) as f64 / 86_400.0;
            (f64::from(v.count) / (1.0 + days / 7.0), "history", &v.title, &v.url)
        }))
        .map(|(score, kind, title, url)| {
            let score = if prefix(url) { score * 8.0 } else { score };
            let title = if title.is_empty() { short(url).to_string() } else { title.clone() };
            (score, Suggestion { kind, title, detail: short(url).into(), go: url.clone() })
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut out: Vec<_> = special.into_iter().chain([first]).collect();
    for (_, s) in found {
        if out.len() == 7 {
            break;
        }
        if !out.iter().any(|o| o.go == s.go) {
            out.push(s);
        }
    }
    out
}

/// Adresse ohne Beiwerk, wie sie in Listen steht.
fn short(url: &str) -> &str {
    let s = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    let s = s.strip_prefix("www.").unwrap_or(s);
    s.strip_suffix('/').unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_addresses() {
        for (input, want) in [
            ("twitch.tv", "https://twitch.tv/"),
            (" youtube.com/watch?v=1 ", "https://youtube.com/watch?v=1"),
            ("http://example.org", "http://example.org/"),
            ("localhost:8080/x", "http://localhost:8080/x"),
            ("192.168.178.1", "http://192.168.178.1/"),
            ("müller.de", "https://xn--mller-kva.de/"),
        ] {
            assert_eq!(as_url(input).as_deref(), Some(want), "{input}");
        }
        assert_eq!(as_url("transit://einstellungen"), Some(pages::url("settings")));
    }

    #[test]
    fn everything_else_is_a_search() {
        for input in [
            "wetter berlin", "rust", "3.14", "was ist 1.5?", "javascript:alert(1)", "ich@mail.de",
            "data:text/html,x", "ende.", "", "v1.2", "chrome://settings",
        ] {
            assert_eq!(as_url(input), None, "{input}");
        }
        assert_eq!(resolve("c++ & rust", "google"), "https://www.google.com/search?q=c%2B%2B%20%26%20rust");
        assert!(resolve("x", "gibtsnicht").starts_with("https://duckduckgo.com/"));
    }

    #[test]
    fn keywords_search_one_site() {
        assert_eq!(resolve("yt lo fi", "google"), "https://www.youtube.com/results?search_query=lo%20fi");
        assert!(resolve("yt", "google").starts_with("https://www.google.com/"));
        assert!(resolve("ytt x", "google").starts_with("https://www.google.com/"));
        let s = suggest("wiki rust", &Profile::open("/nonexistent".into()));
        assert_eq!((s[0].title.as_str(), s[0].detail.as_str()), ("rust", "Auf Wikipedia suchen"));
        assert_eq!(s[1].detail, "Mit DuckDuckGo suchen");
    }

    #[test]
    fn completes_known_addresses() {
        let mut p = Profile::open("/nonexistent".into());
        let got = |p: &Profile, s: &str| complete(s, p);
        assert_eq!(got(&p, "tw"), Some(("twitch.tv".into(), "https://www.twitch.tv/".into())));
        assert_eq!(got(&p, "You"), Some(("Youtube.com".into(), "https://www.youtube.com/".into())));
        for none in ["", "twitch.tv", "tw x", "xyz", "https://"] {
            assert_eq!(got(&p, none), None, "{none}");
        }
        p.visit("https://www.chess.com/play/online", "Schach");
        assert_eq!(got(&p, "ch").unwrap().1, "https://www.chess.com/");
        assert_eq!(got(&p, "chess.com/pl"), Some(("chess.com/play/online".into(), "https://www.chess.com/play/online".into())));
    }

    #[test]
    fn suggestions_rank_and_deduplicate() {
        let mut p = Profile::open("/nonexistent".into());
        p.visit("https://www.twitch.tv/", "Twitch");
        p.visit("https://de.wikipedia.org/wiki/Twitch", "Twitch – Wikipedia");
        let s = suggest("twi", &p);
        assert_eq!(s[0].kind, "search");
        assert_eq!((s[1].kind, s[1].go.as_str()), ("star", "https://www.twitch.tv/"));
        assert_eq!(s.len(), 3);
        assert!(suggest("  ", &p).is_empty());
    }
}
