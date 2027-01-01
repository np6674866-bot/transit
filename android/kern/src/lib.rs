//! Der Werbeblocker von Transit für Android. Listen, Regeln und Seitenskripte sind dieselben
//! Dateien wie im Programm für Windows; hier kommt nur die Brücke zu Java dazu.

#![allow(dead_code)] // Einiges aus den gemeinsamen Dateien braucht nur Windows.

#[path = "../../../src/address.rs"]
mod address;
#[path = "../../../src/i18n.rs"]
mod i18n;
#[path = "../../../src/lists.rs"]
mod lists;
#[path = "../../../src/rules.rs"]
mod rules;
#[path = "../../../src/shield.rs"]
mod shield;
#[path = "../../../src/translate.rs"]
mod translate;

use std::{
    collections::{HashSet, VecDeque},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicI32, Ordering},
    },
};

use jni::{
    JNIEnv,
    objects::{JByteArray, JClass, JString},
    sys::{jboolean, jbyteArray, jstring},
};
use serde_json::{Value, json};
use shield::{Config, Shield, Verdict};

static SHIELD: OnceLock<Arc<Shield>> = OnceLock::new();
/// Ausnahmen der zuletzt geöffneten Seiten; ihre Klassennamen kommen in vielen kleinen Portionen.
static EXCEPTIONS: Mutex<VecDeque<(String, Arc<HashSet<String>>)>> = Mutex::new(VecDeque::new());

fn config(text: &str) -> Config {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    // Java hat "auto" schon aufgelöst.
    i18n::set(v["language"].as_str().unwrap_or("de"), true);
    let on = |key: &str, standard: bool| v[key].as_bool().unwrap_or(standard);
    Config {
        enabled: on("shield", true),
        twitch: on("twitch", true),
        tracking: on("tracking", true),
        cookies: on("cookies", false),
        exceptions: strings(&v["exceptions"]),
        own_rules: String::new(),
        fade: false,
        https: on("https", true),
        clean_links: on("clean_links", true),
        preload: false,
        translate: on("translate", true),
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(Into::into)).collect()
}

/// Android sagt nicht, wofür eine Anfrage ist. Adresse und `Accept` verraten es meistens.
fn kinds(url: &str, accept: &str, frame: bool) -> &'static [&'static str] {
    if frame || accept.starts_with("text/html") {
        return &["subdocument"];
    }
    if accept.starts_with("image/") {
        return &["image"];
    }
    if accept.starts_with("text/css") {
        return &["stylesheet"];
    }
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    let ends = |list: &[&str]| list.iter().any(|e| path.ends_with(e));
    if ends(&[".js", ".mjs"]) {
        &["script"]
    } else if ends(&[".css"]) {
        &["stylesheet"]
    } else if ends(&[".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".avif", ".ico"]) {
        &["image"]
    } else if ends(&[".woff", ".woff2", ".ttf", ".otf"]) {
        &["font"]
    } else if ends(&[".mp4", ".webm", ".m4s", ".ts", ".mp3", ".aac"]) {
        &["media", "xmlhttprequest"]
    } else {
        // Skripte ohne Endung und Datenabfragen sehen gleich aus.
        &["xmlhttprequest", "script"]
    }
}

/// Antwort auf eine Anfrage: `None` durchlassen, leer sperren, sonst "Typ\nInhalt".
fn answer(s: &Shield, url: &str, page: &str, source: &str, accept: &str, frame: bool, method: &str) -> Option<Vec<u8>> {
    kinds(url, accept, frame).iter().find_map(|kind| match s.check(url, page, source, kind, method) {
        Verdict::Allow => None,
        Verdict::Block => Some(Vec::new()),
        Verdict::Replace { mime, body } => Some([mime.as_bytes(), b"\n", &body].concat()),
    })
}

/// Skript, mit dem der Browser auf das "hello" einer Seite antwortet.
fn hello(s: &Shield, url: &str) -> String {
    let Some(c) = s.cosmetics(url) else { return String::new() };
    let handle = s.content_handle();
    let late = s.late_script(url).unwrap_or_default();
    let mut known = EXCEPTIONS.lock().unwrap();
    known.retain(|k| k.0 != url);
    known.push_back((url.into(), Arc::new(c.exceptions)));
    if known.len() > 12 {
        known.pop_front();
    }
    format!("{late}\n{handle}&&{handle}.rules({},{},{})", json!(c.css), json!(c.procedural), c.generic)
}

fn names(s: &Shield, url: &str, message: &str) -> String {
    if !s.active_for(url) {
        return String::new();
    }
    let v: Value = serde_json::from_str(message).unwrap_or_default();
    let found = EXCEPTIONS.lock().unwrap().iter().find(|k| k.0 == url).map(|k| k.1.clone());
    let css = s.generic_css(&strings(&v["c"]), &strings(&v["i"]), &found.unwrap_or_default());
    if css.is_empty() {
        return css;
    }
    let handle = s.content_handle();
    format!("{handle}&&{handle}.css({})", json!(css))
}

// --- Brücke zu Java: app.transit.browser.Kern ------------------------------------------------

fn read(env: &mut JNIEnv, text: &JString) -> String {
    if text.is_null() { String::new() } else { env.get_string(text).map(Into::into).unwrap_or_default() }
}

// --- Übersetzen ---------------------------------------------------------------------------

/// Wie weit das Sprachpaket geladen ist, in Prozent.
static LOADED: AtomicI32 = AtomicI32::new(0);

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_language(mut env: JNIEnv, _: JClass, declared: JString, sample: JString) -> jstring {
    let (declared, sample) = (read(&mut env, &declared), read(&mut env, &sample));
    give(&env, translate::detect(&declared, &sample).map(Into::into))
}

/// Alle Sprachen als JSON: `[["en", "Englisch"], …]`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_languages(env: JNIEnv, _: JClass) -> jstring {
    give(&env, Some(json!(translate::languages().collect::<Vec<_>>()).to_string()))
}

/// Nötige Sprachmodelle als JSON, in der Reihenfolge ihrer Anwendung.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_pairs(mut env: JNIEnv, _: JClass, from: JString) -> jstring {
    let from = read(&mut env, &from);
    give(&env, Some(json!(translate::pairs(&from)).to_string()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_speaks(mut env: JNIEnv, _: JClass, dir: JString, from: JString) -> jboolean {
    let (dir, from) = (read(&mut env, &dir), read(&mut env, &from));
    translate::is_ready(dir.as_ref(), &from).into()
}

/// Lädt ein Sprachpaket. Läuft lange und gehört in einen eigenen Thread. Gibt einen Fehler zurück.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_learn(mut env: JNIEnv, _: JClass, dir: JString, from: JString) -> jstring {
    let (dir, from) = (read(&mut env, &dir), read(&mut env, &from));
    LOADED.store(0, Ordering::Relaxed);
    let show = |part: f64| LOADED.store((part * 100.0) as i32, Ordering::Relaxed);
    give(&env, translate::download(dir.as_ref(), &from, &show).err())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_learned(_: JNIEnv, _: JClass) -> i32 {
    LOADED.load(Ordering::Relaxed)
}

/// Platz, den die Sprachpakete belegen, in MB.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_stored(mut env: JNIEnv, _: JClass, dir: JString) -> i32 {
    let dir = read(&mut env, &dir);
    translate::stored(dir.as_ref()) as i32
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_forget(mut env: JNIEnv, _: JClass, dir: JString) {
    let dir = read(&mut env, &dir);
    translate::forget(dir.as_ref());
}

/// Skript, das eine Seite übersetzt.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_translator(env: JNIEnv, _: JClass) -> jstring {
    give(&env, SHIELD.get().map(|s| s.translate_script()))
}

/// Zugang zu diesem Skript, sobald es in einer Seite steckt.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_handle(env: JNIEnv, _: JClass) -> jstring {
    give(&env, SHIELD.get().map(|s| s.translate_handle()))
}

/// Leere Texte werden zu `null`.
fn give(env: &JNIEnv, text: Option<String>) -> jstring {
    let text = text.filter(|t| !t.is_empty());
    text.and_then(|t| env.new_string(t).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_start(mut env: JNIEnv, _: JClass, dir: JString, settings: JString) {
    let (dir, settings) = (read(&mut env, &dir), read(&mut env, &settings));
    let mut first = false;
    let shield = SHIELD.get_or_init(|| {
        first = true;
        Arc::new(Shield::new(dir.into(), config(&settings)))
    });
    if first {
        let shield = shield.clone();
        std::thread::spawn(move || shield.rebuild());
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_ready(_: JNIEnv, _: JClass) -> jboolean {
    SHIELD.get().is_some_and(|s| s.is_ready()).into()
}

/// Übernimmt Einstellungen. Ändert sich, welche Listen gelten, baut das die Engine neu.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_configure(mut env: JNIEnv, _: JClass, settings: JString) {
    let settings = config(&read(&mut env, &settings));
    let Some(s) = SHIELD.get() else { return };
    let old = s.config();
    let lists = (old.tracking, old.cookies) != (settings.tracking, settings.cookies);
    s.set_config(settings);
    if lists {
        let s = s.clone();
        std::thread::spawn(move || s.rebuild());
    }
}

/// Lädt neue Listen und auf Wunsch das Twitch-Skript. Läuft lange und gehört in einen eigenen
/// Thread. Gibt einen Fehler zurück.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_update(env: JNIEnv, _: JClass, twitch: jboolean) -> jstring {
    let result = SHIELD.get().map(|s| {
        let c = s.config();
        let lists = lists::update(s.dir(), c.tracking, c.cookies);
        let script = if twitch != 0 { lists::update_twitch(s.dir()) } else { Ok(()) };
        s.rebuild();
        lists.and(script)
    });
    give(&env, result.and_then(Result::err))
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_app_transit_browser_Kern_check<'l>(
    mut env: JNIEnv<'l>, _: JClass<'l>, url: JString<'l>, page: JString<'l>, source: JString<'l>, accept: JString<'l>,
    frame: jboolean, method: JString<'l>,
) -> jbyteArray {
    let nothing = std::ptr::null_mut();
    let Some(s) = SHIELD.get() else { return nothing };
    let (url, page, source) = (read(&mut env, &url), read(&mut env, &page), read(&mut env, &source));
    let (accept, method) = (read(&mut env, &accept), read(&mut env, &method));
    let source = if source.starts_with("http") { &source } else { &page };
    let found = answer(s, &url, &page, source, &accept, frame != 0, &method);
    found.and_then(|data| env.byte_array_from_slice(&data).ok()).map_or(nothing, JByteArray::into_raw)
}

/// Steht die Seite selbst auf einer Sperrliste?
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_blocked(mut env: JNIEnv, _: JClass, url: JString) -> jboolean {
    let url = read(&mut env, &url);
    SHIELD.get().is_some_and(|s| s.check(&url, &url, &url, "document", "GET") != Verdict::Allow).into()
}

/// Bessere Adresse: verschlüsselt und ohne Tracking-Anhängsel; `null`, wenn sie schon gut ist.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_improve(mut env: JNIEnv, _: JClass, url: JString, insecure: jboolean) -> jstring {
    let url = read(&mut env, &url);
    give(&env, SHIELD.get().and_then(|s| s.improve(&url, insecure != 0)))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_active(mut env: JNIEnv, _: JClass, url: JString) -> jboolean {
    let url = read(&mut env, &url);
    SHIELD.get().is_some_and(|s| s.active_for(&url)).into()
}

/// Skript für jede Seite.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_base(env: JNIEnv, _: JClass) -> jstring {
    give(&env, SHIELD.get().map(|s| s.base_script()))
}

/// Großes Skript für eine einzelne Website, etwa `m.youtube.com` oder `twitch.tv`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_site(mut env: JNIEnv, _: JClass, host: JString) -> jstring {
    let host = read(&mut env, &host);
    let script = SHIELD.get().and_then(|s| s.site_key(&format!("https://{host}/")).and_then(|key| s.site_script(key)));
    give(&env, script)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_hello(mut env: JNIEnv, _: JClass, url: JString) -> jstring {
    let url = read(&mut env, &url);
    give(&env, SHIELD.get().map(|s| hello(s, &url)))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_transit_browser_Kern_names(mut env: JNIEnv, _: JClass, url: JString, message: JString) -> jstring {
    let (url, message) = (read(&mut env, &url), read(&mut env, &message));
    give(&env, SHIELD.get().map(|s| names(s, &url, &message)))
}

#[cfg(test)]
mod bridge_tests {
    use super::*;

    #[test]
    fn requests_without_a_kind_are_judged_by_address() {
        let dir = std::env::temp_dir().join(format!("transit-kern-{}", std::process::id()));
        let s = Shield::new(dir.clone(), config("{}"));
        s.rebuild();
        let page = "https://m.youtube.com/";
        let ask = |url: &str, accept: &str| answer(&s, url, page, page, accept, false, "GET");
        assert_eq!(ask("https://ad.doubleclick.net/ddm/ad.js", "*/*"), Some(Vec::new()));
        assert_eq!(ask("https://www.google-analytics.com/g/collect?v=2", "*/*"), Some(Vec::new()));
        for url in ["https://i.ytimg.com/vi/x/hq720.jpg", "https://m.youtube.com/youtubei/v1/browse", "https://m.youtube.com/s/player/a/base.js"] {
            assert_eq!(ask(url, "*/*"), None, "{url}");
        }
        let page = "https://m.twitch.tv/";
        for url in ["https://usher.ttvnw.net/api/channel/hls/x.m3u8", "https://gql.twitch.tv/gql", "https://assets.twitch.tv/a.js"] {
            assert_eq!(answer(&s, url, page, page, "*/*", false, "POST"), None, "{url}");
        }
        let gpt = answer(&s, "https://www.googletagservices.com/tag/js/gpt.js", "https://www.spiegel.de/", "https://www.spiegel.de/", "*/*", false, "GET").unwrap();
        assert!(gpt.windows(9).any(|w| w == b"googletag"), "Ersatzdatei fehlt");
        // YouTube fürs Handy bekommt die Skripte gegen Werbung in Videos.
        let key = s.site_key("https://m.youtube.com/watch?v=1").unwrap();
        assert!(s.site_script(key).unwrap().contains("adPlacements"));
        assert!(hello(&s, "https://www.spiegel.de/").contains(".rules("));
        assert_eq!(hello(&s, "https://claude.ai/"), "");
        // Werbeflächen verschwinden, sobald die Seite ihre Klassennamen meldet.
        for page in ["https://www.spiegel.de/", "http://10.0.2.2:8123/blocker.html"] {
            hello(&s, page);
            assert!(names(&s, page, r#"{"t":"names","c":["ad-slot","ad-banner","text"],"i":[]}"#).contains("ad-"), "{page}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
