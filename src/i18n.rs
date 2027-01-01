//! Sprache der Oberfläche. Im Code stehen die Texte auf Deutsch; die englischen kommen aus
//! `ui/en.json`. Ob dort etwas fehlt, prüft `tools/texte.mjs`.

use std::{
    collections::HashMap,
    fmt::Display,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
};

pub const ENGLISH: &str = include_str!("../ui/en.json");

static ON: AtomicBool = AtomicBool::new(false);
static TEXTS: LazyLock<HashMap<String, String>> = LazyLock::new(|| serde_json::from_str(ENGLISH).unwrap_or_default());

/// Stellt die Sprache ein. `german`: ob das System auf Deutsch läuft; zählt, wenn nichts gewählt ist.
pub fn set(wanted: &str, german: bool) {
    let english = match wanted {
        "en" => true,
        "de" => false,
        _ => !german,
    };
    ON.store(english, Ordering::Relaxed);
}

pub fn english() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Ein Text der Oberfläche in der eingestellten Sprache.
pub fn t(text: &'static str) -> &'static str {
    if english() { TEXTS.get(text).map_or(text, |s| s.as_str()) } else { text }
}

/// Wie `t`, mit Lücken `{0}`, `{1}` …
pub fn tf(text: &str, parts: &[&dyn Display]) -> String {
    parts.iter().enumerate().fold(text.to_string(), |s, (i, p)| s.replace(&format!("{{{i}}}"), &p.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_texts_are_complete() {
        assert!(TEXTS.len() > 200);
        assert!(TEXTS.iter().all(|(de, en)| !en.is_empty() && (0..3).all(|i| {
            let gap = format!("{{{i}}}");
            de.contains(&gap) == en.contains(&gap)
        })));
        assert_eq!(tf("{1} von {0}", &[&5, &"drei"]), "drei von 5");
    }
}
