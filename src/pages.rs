//! Eingebaute Seiten (`transit://localhost/...`).

use std::{borrow::Cow, path::PathBuf};

use wry::http::{Request, Response, header::CONTENT_TYPE};

use crate::i18n;

pub const SCHEME: &str = "transit";

/// WebView2 kennt keine eigenen Schemata; wry bildet sie dort auf `http://<name>.localhost` ab.
#[cfg(windows)]
const ORIGIN: &str = "http://transit.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "transit://localhost";

/// Adresse zum Laden einer eingebauten Seite.
pub fn url(page: &str) -> String {
    format!("{ORIGIN}/{page}")
}

/// Adressen eingebauter Seiten aus der Zeit, als Transit noch Russet oder Kontur hieß.
pub fn modernize(address: String) -> String {
    ["http://russet.localhost", "russet://localhost", "http://kontur.localhost", "kontur://localhost"]
        .iter()
        .find_map(|old| address.strip_prefix(old))
        .map(|rest| format!("{ORIGIN}{rest}"))
        .unwrap_or(address)
}

/// Nur Seiten mit dieser Herkunft dürfen den Browser steuern.
pub fn is_internal(url: &str) -> bool {
    url.strip_prefix(ORIGIN).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub fn is_page(address: &str, page: &str) -> bool {
    is_internal(address) && address[ORIGIN.len()..].split('?').next() == Some(&format!("/{page}"))
}

/// Eigene Fehlerseite für eine Adresse, die nicht geladen werden konnte.
pub fn error(address: &str, cause: &str) -> String {
    let query: String = ::url::form_urlencoded::byte_serialize(address.as_bytes()).collect();
    url(&format!("error?c={cause}&u={query}"))
}

/// Was die Adressleiste zeigt: Startseite leer, Einstellungen mit lesbarem Namen.
pub fn display(address: &str) -> &str {
    if is_page(address, "settings") {
        if i18n::english() { "transit://settings" } else { "transit://einstellungen" }
    } else if is_page(address, "history") {
        if i18n::english() { "transit://history" } else { "transit://verlauf" }
    } else if is_page(address, "bookmarks") {
        if i18n::english() { "transit://bookmarks" } else { "transit://lesezeichen" }
    } else if is_internal(address) || address == "about:blank" {
        ""
    } else {
        address
    }
}

pub fn from_display(text: &str) -> Option<String> {
    match text.trim_end_matches('/') {
        "transit://einstellungen" | "transit://settings" => Some(url("settings")),
        "transit://verlauf" | "transit://history" => Some(url("history")),
        "transit://lesezeichen" | "transit://bookmarks" => Some(url("bookmarks")),
        "transit://start" | "about:blank" => Some(url("home")),
        _ => None,
    }
}

fn picture(path: &str) -> Option<(&'static str, Cow<'static, [u8]>)> {
    macro_rules! photos {
        ($($name:literal)*) => {
            match path.strip_prefix("/foto/")? {
                $($name => include_bytes!(concat!("../assets/fotos/", $name, ".webp")) as &[u8],
                  concat!($name, "-klein") => include_bytes!(concat!("../assets/fotos/", $name, "-klein.webp")),)*
                _ => &[],
            }
        };
    }
    if path == "/background" {
        return Some(("image/jpeg", std::fs::read(background_file()).unwrap_or_default().into()));
    }
    let photo = photos!("halfdome" "valley" "dolomites" "canyon" "pier" "surf" "fern" "bloom" "earth");
    Some(("image/webp", photo.into()))
}

/// Die englischen Texte für die eingebauten Seiten.
static LANG: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| format!("window.LANG = {};", i18n::ENGLISH));

/// Das eigene Hintergrundbild des Nutzers.
pub fn background_file() -> PathBuf {
    crate::profile::Profile::default_dir().join("background.jpg")
}

/// Rechenmodul und Sprachmodelle des Übersetzers.
fn translator_file(path: &str) -> Option<Cow<'static, [u8]>> {
    if path == "/bergamot.wasm" {
        let mut out = Vec::new();
        let packed = include_bytes!("../assets/translator/bergamot.wasm.gz") as &[u8];
        let _ = std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(packed), &mut out);
        return Some(out.into());
    }
    let path = path.strip_prefix("/sprachen/")?;
    Some(crate::translate::read(&crate::profile::Profile::default_dir(), path).unwrap_or_default().into())
}

pub fn serve(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    macro_rules! file {
        ($name:literal, $mime:literal) => {
            (200, $mime, include_bytes!(concat!("../ui/", $name)) as &[u8])
        };
    }
    if let Some(data) = translator_file(request.uri().path()) {
        return Response::builder()
            .status(if data.is_empty() { 404 } else { 200 })
            .header(CONTENT_TYPE, "application/octet-stream")
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store")
            .body(data)
            .expect("gültige Antwort");
    }
    if let Some((mime, image)) = picture(request.uri().path()) {
        return Response::builder()
            .status(if image.is_empty() { 404 } else { 200 })
            .header(CONTENT_TYPE, mime)
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store")
            .body(image)
            .expect("gültige Antwort");
    }
    let (status, mime, body) = match request.uri().path() {
        "/bar" => file!("bar.html", "text/html"),
        "/popup" => file!("popup.html", "text/html"),
        "/logo.png" => file!("../assets/logo-tab.png", "image/png"),
        "/bridge" => (200, "text/html", b"<!doctype html><title>Br\xc3\xbccke</title>" as &[u8]),
        "/home" => file!("home.html", "text/html"),
        "/settings" => file!("settings.html", "text/html"),
        "/history" => file!("history.html", "text/html"),
        "/bookmarks" => file!("bookmarks.html", "text/html"),
        "/history.js" => file!("history.js", "text/javascript"),
        "/bookmarks.js" => file!("bookmarks.js", "text/javascript"),
        "/library.css" => file!("library.css", "text/css"),
        "/translator.js" => file!("translator.js", "text/javascript"),
        "/translator-worker.js" => file!("translator-worker.js", "text/javascript"),
        "/bergamot.js" => file!("../assets/translator/bergamot.js", "text/javascript"),
        "/error" => file!("error.html", "text/html"),
        "/error.js" => file!("error.js", "text/javascript"),
        "/blocked" => file!("blocked.html", "text/html"),
        "/common.css" => file!("common.css", "text/css"),
        "/bar.css" => file!("bar.css", "text/css"),
        "/popup.css" => file!("popup.css", "text/css"),
        "/home.css" => file!("home.css", "text/css"),
        "/settings.css" => file!("settings.css", "text/css"),
        // Deutsch steht schon in den Seiten.
        "/lang.js" if i18n::english() => (200, "text/javascript", LANG.as_bytes()),
        "/lang.js" => (200, "text/javascript", &[] as &[u8]),
        "/common.js" => file!("common.js", "text/javascript"),
        "/bar.js" => file!("bar.js", "text/javascript"),
        "/popup.js" => file!("popup.js", "text/javascript"),
        "/home.js" => file!("home.js", "text/javascript"),
        "/settings.js" => file!("settings.js", "text/javascript"),
        "/blocked.js" => file!("blocked.js", "text/javascript"),
        "/scenes.js" => file!("scenes.js", "text/javascript"),
        _ => (404, "text/plain", &[] as &[u8]),
    };
    // Nur die Brücke zum Blocker darf eingebettet werden, und nur von der eigenen Leiste.
    let embed = if request.uri().path() == "/bridge" { ORIGIN } else { "'none'" };
    // Nur die Leiste rechnet Übersetzungen, in einem Worker aus unseren eigenen Dateien.
    let compute = if request.uri().path() == "/bar" {
        format!("'wasm-unsafe-eval'; worker-src blob:; connect-src {ORIGIN}")
    } else {
        String::new()
    };
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, format!("{mime}; charset=utf-8"))
        .header(
            "Content-Security-Policy",
            format!(
                "default-src 'none'; script-src {ORIGIN} {compute}; style-src {ORIGIN} 'unsafe-inline'; \
                 frame-src {ORIGIN}; \
                 img-src {ORIGIN} https: http: data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors {embed}"
            ),
        )
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .body(Cow::Borrowed(body))
        .expect("gültige Antwort")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_own_origin_is_internal() {
        assert!(is_internal(&url("settings")) && is_page(&url("blocked?u=x"), "blocked"));
        for bad in [
            "https://transit.localhost.evil.com/settings", "http://transit.localhost.evil.com/",
            "transit://localhost.evil/settings", "https://evil.com/?transit://localhost/", "http://transit.localhost:81/",
        ] {
            assert!(!is_internal(bad), "{bad}");
        }
    }

    #[test]
    fn serves_every_referenced_file() {
        for page in ["bar", "popup", "home", "settings", "history", "bookmarks", "blocked", "error"] {
            let get = |p: &str| serve(&Request::builder().uri(format!("transit://localhost/{p}")).body(vec![]).unwrap());
            let html = get(page);
            assert_eq!(html.status(), 200);
            let html = String::from_utf8(html.body().to_vec()).unwrap();
            for part in html.split(['"']).filter(|s| s.ends_with(".js") || s.ends_with(".css")) {
                assert_eq!(get(part).status(), 200, "{page}: {part}");
            }
        }
    }

    #[test]
    fn old_addresses_still_open() {
        assert_eq!(modernize("http://kontur.localhost/settings".into()), url("settings"));
        assert_eq!(modernize("kontur://localhost/home".into()), url("home"));
        assert_eq!(modernize("http://russet.localhost/bookmarks".into()), url("bookmarks"));
        assert_eq!(modernize("https://kontur.de/".into()), "https://kontur.de/");
    }

    #[test]
    fn photos_match_the_list_in_the_ui() {
        let list = include_str!("../ui/scenes.js").split("const PHOTOS = {").nth(1).unwrap();
        let names: Vec<_> = list.lines().filter_map(|l| l.trim().split_once(": [").map(|(n, _)| n)).collect();
        assert_eq!(names.len(), 9);
        for name in names {
            for path in [format!("/foto/{name}"), format!("/foto/{name}-klein")] {
                assert!(picture(&path).unwrap().1.starts_with(b"RIFF"), "{path}");
            }
        }
        assert!(picture("/foto/../x").unwrap().1.is_empty() && picture("/home").is_none());
    }
}
