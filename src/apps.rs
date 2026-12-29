//! Websites als eigene Programme: was dazu gespeichert wird und woher Name und Symbol kommen.

use std::path::PathBuf;

use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::lists::{agent, sha256};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WebApp {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Letzte Größe des Fensters: Breite, Höhe, maximiert.
    #[serde(default)]
    pub window: Option<(f64, f64, bool)>,
    /// Angelegte Verknüpfungen; genau diese verschwinden beim Entfernen wieder.
    #[serde(default)]
    pub links: Vec<PathBuf>,
}

impl WebApp {
    pub fn new(name: &str, url: &str) -> Self {
        // Zeichen, die in Dateinamen verboten sind, fliegen raus; Punkte am Ende mag Windows nicht.
        let clean: String = name.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).take(60).collect();
        let clean = clean.trim().trim_end_matches('.').trim();
        let host = Url::parse(url).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()));
        Self {
            id: sha256(url.as_bytes())[..12].into(),
            name: if clean.is_empty() { host.unwrap_or_else(|| "App".into()) } else { clean.into() },
            url: url.into(),
            ..Self::default()
        }
    }
}

/// Vorschlag für eine App, bevor der Nutzer zustimmt.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Draft {
    pub name: String,
    pub url: String,
    /// Symbol als `data:`-Adresse; leer, wenn keins zu holen war.
    pub icon: String,
}

/// Fragt die Website nach Name, Startseite und Symbol. `page` ist die offene Seite.
pub fn draft(page: &str, title: &str, manifest: &str, icons: &[String]) -> Draft {
    let base = Url::parse(page).ok();
    let mut draft = Draft { name: title.trim().chars().take(60).collect(), url: page.into(), icon: String::new() };
    let mut candidates = Vec::new();
    if let (Some(base), Ok(at)) = (&base, Url::parse(manifest))
        && let Some(text) = get(manifest, 500_000).map(|(_, data)| data)
        && let Ok(info) = serde_json::from_slice::<Value>(&text)
    {
        candidates = read_manifest(&info, &at, base, &mut draft);
    }
    candidates.extend(icons.iter().cloned());
    for icon in candidates {
        if icon.starts_with("data:image/") && icon.len() < 3_000_000 {
            draft.icon = icon;
            break;
        }
        if let Some((mime, data)) = get(&icon, 3_000_000).filter(|(mime, _)| mime.starts_with("image/")) {
            draft.icon = format!("data:{mime};base64,{}", BASE64_STANDARD.encode(data));
            break;
        }
    }
    draft
}

/// Übernimmt Name und Startseite und gibt die Symbole zurück, das passendste zuerst.
fn read_manifest(info: &Value, at: &Url, page: &Url, draft: &mut Draft) -> Vec<String> {
    let text = |key: &str| info[key].as_str().map(str::trim).filter(|t| !t.is_empty());
    if let Some(name) = text("short_name").or_else(|| text("name")) {
        draft.name = name.chars().take(60).collect();
    }
    // Eine App darf nur auf ihre eigene Website zeigen.
    if let Some(start) = text("start_url").and_then(|s| at.join(s).ok()).filter(|u| u.origin() == page.origin()) {
        draft.url = start.into();
    }
    let mut icons: Vec<_> = info["icons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|icon| {
            let url = at.join(icon["src"].as_str()?).ok()?;
            let size = icon["sizes"].as_str().unwrap_or("").split_whitespace().map(|s| match s {
                "any" => 512,
                s => s.split(['x', 'X']).next().and_then(|n| n.parse::<u32>().ok()).unwrap_or(0),
            });
            let size = size.max().unwrap_or(0);
            let plain = icon["purpose"].as_str().is_none_or(|p| p.split_whitespace().any(|p| p == "any"));
            // Am besten das kleinste, das groß genug ist; sonst das größte.
            let fit = if size >= 192 { (0, size) } else { (1, u32::MAX - size) };
            Some(((!plain, fit), String::from(url)))
        })
        .collect();
    icons.sort();
    icons.into_iter().map(|i| i.1).collect()
}

fn get(url: &str, limit: u64) -> Option<(String, Vec<u8>)> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut response = agent().get(url).call().ok()?;
    let mime = response.body().mime_type().unwrap_or("").to_string();
    let data = response.body_mut().with_config().limit(limit).read_to_vec().ok()?;
    Some((mime, data))
}

/// Symbol einer App im Profil.
pub fn icon_file(id: &str) -> PathBuf {
    crate::profile::Profile::default_dir().join("apps").join(format!("{id}.ico"))
}

/// Packt PNG-Bilder (Kantenlänge und Inhalt) in eine Windows-Symboldatei.
pub fn ico(images: &[(u32, Vec<u8>)]) -> Option<Vec<u8>> {
    let good = |(size, data): &&(u32, Vec<u8>)| (1..=256).contains(size) && data.starts_with(b"\x89PNG");
    let images: Vec<_> = images.iter().filter(good).collect();
    if images.is_empty() {
        return None;
    }
    let mut head = vec![0, 0, 1, 0];
    head.extend((images.len() as u16).to_le_bytes());
    let mut at = 6 + 16 * images.len();
    for (size, data) in &images {
        let side = (size % 256) as u8; // 0 steht für 256
        head.extend([side, side, 0, 0, 1, 0, 32, 0]);
        head.extend((data.len() as u32).to_le_bytes());
        head.extend((at as u32).to_le_bytes());
        at += data.len();
    }
    images.iter().for_each(|(_, data)| head.extend(data));
    Some(head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn manifest_gives_name_start_and_best_icon() {
        let page = Url::parse("https://a.de/shop/item?id=3").unwrap();
        let at = Url::parse("https://cdn.a.de/m/app.json").unwrap();
        let mut d = Draft { name: "Titel".into(), url: page.to_string(), icon: String::new() };
        let info = json!({ "name": "Langer Name", "short_name": "Kurz", "start_url": "https://a.de/start", "icons": [
            { "src": "48.png", "sizes": "48x48" }, { "src": "/512.png", "sizes": "512x512" },
            { "src": "192.png", "sizes": "192x192" }, { "src": "mask.png", "sizes": "192x192", "purpose": "maskable" } ] });
        let icons = read_manifest(&info, &at, &page, &mut d);
        assert_eq!((d.name.as_str(), d.url.as_str()), ("Kurz", "https://a.de/start"));
        assert_eq!(icons, ["https://cdn.a.de/m/192.png", "https://cdn.a.de/512.png", "https://cdn.a.de/m/48.png", "https://cdn.a.de/m/mask.png"]);
        read_manifest(&json!({ "start_url": "https://boese.de/" }), &at, &page, &mut d);
        assert_eq!(d.url, "https://a.de/start", "fremde Startseite");
    }

    #[test]
    fn names_are_safe_for_files() {
        assert_eq!(WebApp::new(r#" a/b:c*"d"... "#, "https://a.de/").name, "abcd");
        assert_eq!(WebApp::new("...", "https://www.a.de/x").name, "a.de");
        assert_eq!(WebApp::new("A", "https://a.de/").id, WebApp::new("B", "https://a.de/").id);
    }

    #[test]
    fn ico_lists_every_png() {
        let png = |n: u8| [b"\x89PNG".as_slice(), &[n; 5]].concat();
        let file = ico(&[(256, png(1)), (16, png(2)), (32, b"kein png".to_vec())]).unwrap();
        assert_eq!(&file[..6], [0, 0, 1, 0, 2, 0]);
        assert_eq!((file[6], file[22]), (0, 16));
        let at = u32::from_le_bytes(file[34..38].try_into().unwrap()) as usize;
        assert_eq!(&file[at..], png(2));
        assert!(ico(&[(16, vec![])]).is_none());
    }
}
