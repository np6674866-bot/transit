//! Der Werbeblocker: entscheidet über Anfragen und liefert Skripte und
//! Stilregeln für Seiten. Wird von allen Tabs geteilt.

use std::{
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::RwLock,
};

use adblock::{
    Engine, FilterSet,
    lists::ParseOptions,
    request::Request,
    resources::{PermissionMask, Resource},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use url::Url;

use crate::{address, lists, rules};

/// Seiten, deren Scriptlets garantiert vor dem ersten Seitenskript laufen müssen.
/// Sie sind groß und werden deshalb erst registriert, wenn ein Tab dorthin will.
const EARLY_HOSTS: &[&str] = &[
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "www.youtube-nocookie.com",
];
/// Hier wird nie etwas blockiert: Claude und die Prüfung „Sind Sie ein Mensch?“.
const NEVER: &[&str] = &["claude.ai", "challenges.cloudflare.com"];
/// Werbeauslieferung von Twitch, die den Livestream selbst nicht betrifft.
const OWN_RULES: &str = "\
||edge.ads.twitch.tv^$important
||ads.twitch.tv^$important
";

#[derive(Clone, Default, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub twitch: bool,
    pub tracking: bool,
    pub cookies: bool,
    /// Hosts, auf denen nichts blockiert wird (gilt auch für Unterdomains).
    pub exceptions: Vec<String>,
    pub own_rules: String,
    /// Seiten beim Öffnen sanft einblenden.
    pub fade: bool,
    pub https: bool,
    pub clean_links: bool,
    /// Seiten und Inhalte im Voraus laden.
    pub preload: bool,
    /// Sprache fremder Seiten melden.
    pub translate: bool,
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    Block,
    /// Statt der Anfrage einen harmlosen Ersatz ausliefern.
    Replace { mime: String, body: Vec<u8> },
}

/// Alles, was der Inhaltsteil einer Seite zum Verstecken braucht.
pub struct Cosmetics {
    pub css: String,
    pub procedural: Vec<String>,
    pub exceptions: HashSet<String>,
    pub generic: bool,
}

pub struct Shield {
    dir: PathBuf,
    config: RwLock<Config>,
    engine: RwLock<Option<Engine>>,
    twitch: RwLock<String>,
    /// Kennung des Regelstands, aus dem die Engine gebaut ist.
    revision: RwLock<String>,
    /// Zufälliger Name, mit dem Seitenskripte doppelte Ausführung erkennen.
    marker: String,
}

impl Shield {
    pub fn new(dir: PathBuf, config: Config) -> Self {
        let mut h = DefaultHasher::new();
        (std::process::id(), std::time::SystemTime::now()).hash(&mut h);
        Self {
            twitch: RwLock::new(lists::twitch_script(&dir)),
            dir,
            config: RwLock::new(config),
            engine: RwLock::new(None),
            revision: RwLock::default(),
            marker: format!("_{:x}", h.finish()),
        }
    }

    pub fn set_config(&self, config: Config) {
        *self.config.write().unwrap() = config;
    }

    pub fn config(&self) -> Config {
        self.config.read().unwrap().clone()
    }

    pub fn is_ready(&self) -> bool {
        self.engine.read().unwrap().is_some()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Baut die Engine aus den aktuellen Listen (oder lädt sie aus dem Zwischenspeicher).
    pub fn rebuild(&self) {
        let cfg = self.config();
        let texts: Vec<_> = lists::sources(cfg.tracking, cfg.cookies)
            .filter_map(|s| Some((s.text(&self.dir)?, s.trusted)))
            .chain([(format!("{OWN_RULES}{}", cfg.own_rules), false)])
            .collect();

        let mut h = DefaultHasher::new();
        // Die Zahl erhöhen, wenn sich ändert, wie die Engine gebaut wird.
        (env!("CARGO_PKG_VERSION"), 2, &texts).hash(&mut h);
        let revision = format!("{:016x}", h.finish());
        let cache = self.dir.join(format!("engine-{revision}.bin"));

        let mut engine = fs::read(&cache)
            .ok()
            .and_then(|data| {
                let mut e = Engine::new_with_list_text("");
                e.deserialize(&data).ok().map(|_| e)
            })
            .unwrap_or_else(|| {
                let e = Engine::new_with_filter_set(filter_set(&texts, false));
                self.store_cache(&cache, &e.serialize());
                e
            });
        let resources: Vec<Resource> =
            serde_json::from_str(&lists::resources_json()).expect("eingebaute Ressourcen sind gültig");
        engine.use_resources(resources);

        *self.twitch.write().unwrap() = lists::twitch_script(&self.dir);
        *self.revision.write().unwrap() = revision;
        *self.engine.write().unwrap() = Some(engine);
    }

    fn store_cache(&self, path: &Path, data: &[u8]) {
        let _ = fs::create_dir_all(&self.dir);
        for old in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = old.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("engine-") && name.ends_with(".bin") {
                let _ = fs::remove_file(old.path());
            }
        }
        let _ = lists::write_atomic(path, data);
    }

    pub fn revision(&self) -> String {
        self.revision.read().unwrap().clone()
    }

    /// Regeln im Format von WebKits Inhaltsblocker (nur Linux).
    #[cfg(target_os = "linux")]
    pub fn webkit_rules(&self) -> Option<String> {
        let cfg = self.config();
        let texts: Vec<_> = lists::sources(cfg.tracking, false)
            .filter_map(|s| Some((s.text(&self.dir)?, s.trusted)))
            .chain([(format!("{OWN_RULES}{}", cfg.own_rules), false)])
            .collect();
        let (mut rules, _) = filter_set(&texts, true).into_content_blocking().ok()?;
        rules.retain(|r| !matches!(r.action.typ, adblock::content_blocking::CbType::CssDisplayNone));
        serde_json::to_string(&rules).ok()
    }

    /// Eine bessere Fassung der Adresse, falls es eine gibt. `insecure`: der Nutzer hat HTTP erlaubt.
    pub fn improve(&self, url: &str, insecure: bool) -> Option<String> {
        let (https, clean) = {
            let cfg = self.config.read().unwrap();
            (cfg.https && !insecure, cfg.clean_links)
        };
        let cleaned = if clean { address::without_tracking(url) } else { None };
        let base = cleaned.as_deref().unwrap_or(url);
        if https { address::with_https(base).or(cleaned) } else { cleaned }
    }

    /// Schreibt den Blocker als Erweiterung für die Engine und gibt Ordner und Kennung zurück.
    /// Vorhandene Fassungen desselben Regelstands werden wiederverwendet.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn write_extension(&self) -> std::io::Result<(PathBuf, String)> {
        let revision = self.revision.read().unwrap().clone();
        let base = self.dir.join("blocker");
        let dir = base.join(&revision);
        if dir.join("manifest.json").exists() {
            return Ok((dir, revision));
        }
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(dir.join("ersatz"))?;

        let resources: Vec<Resource> =
            serde_json::from_str(&lists::resources_json()).expect("eingebaute Ressourcen sind gültig");
        // Haupt- und Zweitnamen, wie sie in den Listen stehen, und die Datei dazu.
        let mut names = HashMap::new();
        for r in resources.iter().filter(|r| r.permission.to_bits() == 0 && is_file_name(&r.name)) {
            let Ok(data) = BASE64_STANDARD.decode(&r.content) else { continue };
            // Scriptlets sind Funktionen und taugen nicht als Ersatzdatei.
            if data.starts_with(b"function ") || r.name.ends_with(".fn") {
                continue;
            }
            fs::write(dir.join("ersatz").join(&r.name), &data)?;
            for name in r.aliases.iter().chain([&r.name]) {
                names.insert(name.clone(), r.name.clone());
            }
        }

        let cfg = self.config();
        let texts: Vec<String> = lists::sources(cfg.tracking, cfg.cookies)
            .filter_map(|s| s.text(&self.dir))
            .chain([format!("{OWN_RULES}{}", cfg.own_rules)])
            .map(|t| lists::preprocess(&t))
            .collect();
        let guard = self.engine.read().unwrap();
        let blocked = |url: &str, kind: &str| {
            guard.as_ref().is_some_and(|e| {
                Request::new(url, "https://beispiel.de/", kind, "GET")
                    .is_ok_and(|r| e.check_network_request(&r).should_block())
            })
        };
        let rules = rules::convert(&texts, &names, blocked);
        fs::write(dir.join("rules.json"), serde_json::to_vec(&rules)?)?;
        fs::write(dir.join("worker.js"), include_str!("../ui/blocker/worker.js"))?;
        fs::write(dir.join("bridge.js"), include_str!("../ui/blocker/bridge.js"))?;
        // Zuletzt: erst mit dem Manifest gilt der Ordner als vollständig.
        fs::write(dir.join("manifest.json"), include_str!("../ui/blocker/manifest.json").replace("$REVISION", &revision))?;
        Ok((dir, revision))
    }

    /// Einstellungen für den Blocker in der Engine.
    pub fn extension_config(&self) -> serde_json::Value {
        let cfg = self.config.read().unwrap();
        let free: Vec<&str> = NEVER.iter().copied().chain(cfg.exceptions.iter().map(String::as_str)).collect();
        serde_json::json!({ "enabled": cfg.enabled, "exceptions": free })
    }

    pub fn active_for(&self, page: &str) -> bool {
        let cfg = self.config.read().unwrap();
        cfg.enabled
            && !host_of(page).is_some_and(|h| {
                is_exception(&cfg.exceptions, &h) || NEVER.iter().any(|n| h == *n || h.ends_with(&format!(".{n}")))
            })
    }

    /// Prüft eine Anfrage. `page` ist die Adresse im Tab, `source` das Dokument,
    /// das die Anfrage auslöst (bei Frames verschieden).
    pub fn check(&self, url: &str, page: &str, source: &str, kind: &str, method: &str) -> Verdict {
        if !self.active_for(page) {
            return Verdict::Allow;
        }
        let guard = self.engine.read().unwrap();
        let Some(engine) = guard.as_ref() else { return Verdict::Allow };
        let Ok(req) = Request::new(url, source, kind, method) else { return Verdict::Allow };
        let hit = engine.check_network_request(&req);
        if !hit.should_block() {
            return Verdict::Allow;
        }
        hit.redirect
            .as_deref()
            .and_then(parse_data_url)
            .map_or(Verdict::Block, |(mime, body)| Verdict::Replace { mime, body })
    }

    /// Das kleine Skript, das jeder Tab von Anfang an bekommt.
    pub fn base_script(&self) -> String {
        let fade = if self.config.read().unwrap().fade { "true" } else { "false" };
        let preload = if self.config.read().unwrap().preload { "true" } else { "false" };
        let translate = if self.config.read().unwrap().translate { "true" } else { "false" };
        // Jede Seite und jeder Frame behält das Skript im Speicher: ohne Kommentare und Einrückung.
        let lines = include_str!("content.js").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//"));
        lines.collect::<Vec<_>>().join("\n").replace("$MARKER", &self.marker).replace("'$FADE'", fade).replace("'$PRELOAD'", preload).replace("'$TRANSLATE'", translate)
    }

    /// Skript für die Claude-Seitenleiste.
    pub fn panel_script(&self) -> String {
        include_str!("panel.js").replace("$MARKER", &self.marker)
    }

    /// Beweist, dass eine Nachricht aus unserem Skript stammt und nicht von der Seite selbst.
    pub fn is_own_message(&self, message: &serde_json::Value) -> bool {
        message["key"].as_str() == Some(&self.marker)
    }

    /// Skript, das eine Seite übersetzt, und sein Zugang.
    pub fn translate_script(&self) -> String {
        include_str!("translate-page.js").replace("$MARKER", &self.marker)
    }
    pub fn translate_handle(&self) -> String {
        format!("window[\"{}t\"]", self.marker)
    }

    pub fn panel_handle(&self) -> String {
        format!("window[\"{}p\"]", self.marker)
    }

    /// Kennung der Seite, falls sie ein eigenes großes Skript hat (siehe `site_script`).
    pub fn site_key(&self, url: &str) -> Option<&'static str> {
        let host = host_of(url)?;
        let key = if host == "twitch.tv" || host.ends_with(".twitch.tv") {
            "twitch.tv"
        } else {
            EARLY_HOSTS.iter().find(|h| **h == host)?
        };
        let cfg = self.config.read().unwrap();
        if key != "twitch.tv" && cfg.preload {
            return Some(key); // das frühere Nachladen hilft auch ohne Blocker
        }
        let on = cfg.enabled && (key != "twitch.tv" || cfg.twitch) && !is_exception(&cfg.exceptions, &host);
        on.then_some(key)
    }

    pub fn site_script(&self, key: &str) -> Option<String> {
        if key == "twitch.tv" {
            return Some(format!(
                "if(/(^|\\.)twitch\\.tv$/.test(location.hostname)){{\n{}\n}}",
                self.twitch.read().unwrap()
            ));
        }
        let url = format!("https://{key}/");
        let ahead = if self.config.read().unwrap().preload {
            format!("if(location.hostname==={}){{\n{}\n}}\n", serde_json::json!(key), include_str!("youtube.js"))
        } else {
            String::new()
        };
        let blocker = if self.active_for(&url) { self.page_script(&url) } else { None };
        Some(ahead + &blocker.unwrap_or_default())
    }

    /// Scriptlets für eine Seite, falls es welche gibt und sie nicht schon früh registriert sind.
    pub fn late_script(&self, url: &str) -> Option<String> {
        let host = host_of(url)?;
        if EARLY_HOSTS.contains(&host.as_str()) || !self.active_for(url) {
            return None;
        }
        self.page_script(url)
    }

    fn page_script(&self, url: &str) -> Option<String> {
        let host = host_of(url)?;
        let guard = self.engine.read().unwrap();
        let code = guard.as_ref()?.url_cosmetic_resources(url).injected_script;
        if code.trim().is_empty() {
            return None;
        }
        let (host, marker) = (serde_json::to_string(&host).ok()?, &self.marker);
        Some(format!(
            "(function(){{\
if(location.hostname!=={host}||Object.prototype.hasOwnProperty.call(window,'{marker}'))return;\
Object.defineProperty(window,'{marker}',{{value:1}});\
const scriptletGlobals={{}};\n{code}\n}})();"
        ))
    }

    /// Ausdruck, über den der Browser den Inhaltsteil (`content.js`) in der Seite anspricht.
    pub fn content_handle(&self) -> String {
        format!("window[\"{}c\"]", self.marker)
    }

    pub fn cosmetics(&self, url: &str) -> Option<Cosmetics> {
        if !self.active_for(url) {
            return None;
        }
        let guard = self.engine.read().unwrap();
        let r = guard.as_ref()?.url_cosmetic_resources(url);
        Some(Cosmetics {
            css: hide_css(r.hide_selectors.iter()),
            procedural: r.procedural_actions.into_iter().collect(),
            exceptions: r.exceptions,
            generic: !r.generichide,
        })
    }

    pub fn generic_css(&self, classes: &[String], ids: &[String], exceptions: &HashSet<String>) -> String {
        let guard = self.engine.read().unwrap();
        let Some(engine) = guard.as_ref() else { return String::new() };
        hide_css(engine.hidden_class_id_selectors(classes, ids, exceptions).iter())
    }

    pub fn twitch_version(&self) -> String {
        lists::twitch_version(&self.twitch.read().unwrap()).to_string()
    }
}

/// Taugt auch unter Windows als Dateiname; "abp-resource:blank-js" tut es nicht.
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn is_file_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Eine Regel je Selektor: ein ungültiger Selektor macht so nur sich selbst unwirksam.
fn hide_css<'a>(selectors: impl Iterator<Item = &'a String>) -> String {
    selectors.fold(String::new(), |css, s| css + s + "{display:none!important}\n")
}

fn filter_set(texts: &[(String, bool)], debug: bool) -> FilterSet {
    let mut set = FilterSet::new(debug);
    for (text, trusted) in texts {
        set.add_filter_list(
            lists::preprocess(text),
            ParseOptions {
                permissions: PermissionMask::from_bits(u8::from(*trusted)),
                ..Default::default()
            },
        );
    }
    set
}

fn parse_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let (mime, body) = url.strip_prefix("data:")?.split_once(";base64,")?;
    Some((mime.to_string(), BASE64_STANDARD.decode(body).ok()?))
}

pub fn host_of(url: &str) -> Option<String> {
    Url::parse(url).ok()?.host_str().map(str::to_ascii_lowercase)
}

/// Schlüssel für Ausnahmen: der Host ohne `www.`.
pub fn site_of(url: &str) -> Option<String> {
    let url = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let host = url.host_str()?.to_ascii_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

fn is_exception(exceptions: &[String], host: &str) -> bool {
    exceptions
        .iter()
        .any(|e| host == e || host.strip_suffix(e.as_str()).is_some_and(|p| p.ends_with('.')))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::LazyLock;

    static SHIELD: LazyLock<Shield> = LazyLock::new(|| {
        let dir = std::env::temp_dir().join(format!("transit-shield-{}", std::process::id()));
        let s = Shield::new(dir, config());
        s.rebuild();
        s
    });

    fn config() -> Config {
        Config {
            enabled: true,
            twitch: true,
            tracking: true,
            exceptions: vec!["example.org".into()],
            ..Default::default()
        }
    }

    fn check(url: &str, page: &str, kind: &str) -> Verdict {
        SHIELD.check(url, page, page, kind, "GET")
    }

    #[test]
    fn blocks_ads_and_trackers() {
        let page = "https://www.spiegel.de/";
        for (url, kind) in [
            ("https://securepubads.g.doubleclick.net/pagead/ppub_config", "xmlhttprequest"),
            ("https://ad.doubleclick.net/ddm/ad.js", "script"),
            ("https://cdn.taboola.com/libtrc/x/loader.js", "script"),
            ("https://script.ioam.de/iam.js", "script"),
        ] {
            assert_ne!(check(url, page, kind), Verdict::Allow, "{url}");
        }
    }

    #[test]
    fn leaves_normal_requests_alone() {
        for (url, page, kind) in [
            ("https://www.spiegel.de/public/app.js", "https://www.spiegel.de/", "script"),
            ("https://usher.ttvnw.net/api/channel/hls/x.m3u8", "https://www.twitch.tv/x", "xmlhttprequest"),
            ("https://gql.twitch.tv/gql", "https://www.twitch.tv/x", "xmlhttprequest"),
            ("https://assets.twitch.tv/assets/core.js", "https://www.twitch.tv/x", "script"),
            ("https://passport.twitch.tv/login", "https://www.twitch.tv/x", "xmlhttprequest"),
            ("https://static-cdn.jtvnw.net/a.png", "https://www.twitch.tv/x", "image"),
            ("https://static.twitchcdn.net/assets/core.js", "https://www.twitch.tv/x", "script"),
            ("https://www.youtube.com/youtubei/v1/player", "https://www.youtube.com/watch?v=1", "xmlhttprequest"),
            ("https://de.wikipedia.org/wiki/Rust", "https://de.wikipedia.org/", "document"),
        ] {
            assert_eq!(check(url, page, kind), Verdict::Allow, "{url}");
        }
    }

    #[test]
    fn blocks_twitch_ad_endpoints() {
        assert_eq!(
            check("https://edge.ads.twitch.tv/ads", "https://www.twitch.tv/x", "xmlhttprequest"),
            Verdict::Block
        );
    }

    #[test]
    fn replaces_known_scripts() {
        let v = check(
            "https://www.googletagservices.com/tag/js/gpt.js",
            "https://www.spiegel.de/",
            "script",
        );
        assert!(matches!(&v, Verdict::Replace { mime, body } if mime.contains("javascript") && !body.is_empty()), "{v:?}");
    }

    #[test]
    fn exceptions_cover_subdomains_only() {
        let ad = "https://ad.doubleclick.net/ddm/ad.js";
        assert_eq!(check(ad, "https://sub.example.org/", "script"), Verdict::Allow);
        assert_ne!(check(ad, "https://notexample.org/", "script"), Verdict::Allow);
        assert_eq!(check(ad, "https://claude.ai/new", "script"), Verdict::Allow);
        assert_ne!(check(ad, "https://notclaude.ai/", "script"), Verdict::Allow);
    }

    #[test]
    fn youtube_scriptlets_are_early_and_trusted() {
        let key = SHIELD.site_key("https://www.youtube.com/watch?v=1").unwrap();
        let yt = SHIELD.site_script(key).expect("YouTube-Skript");
        assert!(yt.contains("jsonPrune") && yt.contains("adPlacements"));
        assert!(yt.contains("trustedReplaceXhrResponse"), "trusted Scriptlets fehlen");
        for url in ["https://www.twitch.tv/x", "https://player.twitch.tv/?channel=x"] {
            assert_eq!(SHIELD.site_key(url), Some("twitch.tv"));
        }
        for url in ["https://nottwitch.tv/", "https://www.spiegel.de/", "https://example.org/"] {
            assert_eq!(SHIELD.site_key(url), None);
        }
        assert!(SHIELD.site_script("twitch.tv").unwrap().contains("twitchAdSolutionsVersion"));
        // Was jede Seite bekommt, muss klein bleiben: es zählt je Tab und je Frame.
        assert!(SHIELD.base_script().len() < 16_000);
        assert!(SHIELD.late_script("https://www.youtube.com/watch?v=1").is_none());
    }

    #[test]
    fn untrusted_lists_cannot_use_trusted_scriptlets() {
        let dir = std::env::temp_dir().join(format!("transit-shield-own-{}", std::process::id()));
        let rules = "a.test##+js(trusted-set-cookie, a, b)\nb.test##+js(set, x, true)\nc.test###p:has-text(Anzeige:)";
        let s = Shield::new(dir.clone(), Config { own_rules: rules.into(), ..config() });
        s.rebuild();
        assert!(!s.late_script("https://a.test/").unwrap_or_default().contains("trustedSetCookie("));
        assert!(s.late_script("https://b.test/").unwrap().contains("setConstant("));
        let procedural = s.cosmetics("https://c.test/").unwrap().procedural;
        assert_eq!(procedural, [r##"{"selector":[{"type":"css-selector","arg":"#p"},{"type":"has-text","arg":"Anzeige:"}]}"##]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn hides_generic_and_specific_elements() {
        let c = SHIELD.cosmetics("https://www.twitch.tv/x").unwrap();
        assert!(c.css.contains(".stream-display-ad__wrapper{display:none!important}"));
        assert!(!c.generic, "EasyList nimmt Twitch vom generischen Verstecken aus");
        assert!(SHIELD.cosmetics("https://www.spiegel.de/").unwrap().css.contains("ins.adsbygoogle[data-ad-slot]"));
        let css = SHIELD.generic_css(&["ad-banner-top".into(), "content".into()], &[], &HashSet::new());
        assert_eq!(css, ".ad-banner-top{display:none!important}\n");
        assert!(SHIELD.cosmetics("https://example.org/").is_none());
    }

    /// `cargo test --release costs -- --ignored --nocapture`
    #[test]
    #[ignore = "Messung"]
    fn costs() {
        let rss = || {
            let s = fs::read_to_string("/proc/self/status").unwrap();
            s.lines().find_map(|l| l.strip_prefix("VmRSS:")).unwrap().trim().to_string()
        };
        let time = |name: &str, n: u32, f: &mut dyn FnMut()| {
            let t = std::time::Instant::now();
            (0..n).for_each(|_| f());
            println!("{name}: {:?}", t.elapsed() / n);
        };
        println!("Start {}", rss());
        let dir = std::env::temp_dir().join(format!("transit-costs-{}", std::process::id()));
        Shield::new(dir.clone(), config()).rebuild();
        println!("nach Bau (wieder frei) {}", rss());
        let s = Shield::new(dir.clone(), config());
        time("aus Zwischenspeicher", 1, &mut || s.rebuild());
        println!("geladen {}", rss());
        let page = "https://www.spiegel.de/";
        time("Anfrage", 2000, &mut || {
            s.check("https://cdn.example.com/a/b/c/app.min.js?v=12", page, page, "script", "GET");
        });
        time("Stilregeln", 50, &mut || drop(s.cosmetics(page)));
        time("Scriptlets", 50, &mut || drop(s.late_script(page)));
        time("Twitch-Skript", 20, &mut || drop(s.site_script("twitch.tv")));
        println!("Ende {}", rss());
        let _ = fs::remove_dir_all(dir);
    }

    /// Legt die Erweiterung für `tests/blocker.mjs` an und nennt ihren Ordner.
    #[test]
    #[ignore = "Hilfsmittel für tests/blocker.mjs"]
    fn dump_extension() {
        let s = Shield::new(std::env::var("TRANSIT_DUMP_DIR").unwrap().into(), config());
        s.rebuild();
        let t = std::time::Instant::now();
        let (dir, _) = s.write_extension().unwrap();
        let rules: Vec<serde_json::Value> = serde_json::from_slice(&fs::read(dir.join("rules.json")).unwrap()).unwrap();
        println!("ORDNER {} REGELN {} ZEIT {:?}", dir.display(), rules.len(), t.elapsed());
    }

    /// Schreibt die Seitenskripte für den Browsertest in `tests/pages.mjs`.
    #[test]
    #[ignore = "Hilfsmittel für tests/pages.mjs"]
    fn dump_scripts() {
        let c = SHIELD.cosmetics("https://www.spiegel.de/").unwrap();
        let out = serde_json::json!({
            "early": [SHIELD.base_script(), SHIELD.site_script("twitch.tv").unwrap(),
                SHIELD.site_script("www.youtube.com").unwrap()],
            "handle": SHIELD.content_handle(),
            "panel": SHIELD.panel_script(),
            "panelHandle": SHIELD.panel_handle(),
            "css": c.css,
        });
        fs::write(std::env::var("TRANSIT_DUMP").unwrap(), out.to_string()).unwrap();
    }

    #[test]
    fn cached_engine_behaves_the_same() {
        let dir = std::env::temp_dir().join(format!("transit-shield-cache-{}", std::process::id()));
        let first = Shield::new(dir.clone(), config());
        first.rebuild();
        let second = Shield::new(dir.clone(), config());
        let t = std::time::Instant::now();
        second.rebuild();
        println!("aus Zwischenspeicher: {:?}", t.elapsed());
        for s in [&first, &second] {
            let page = "https://www.spiegel.de/";
            assert_ne!(s.check("https://ad.doubleclick.net/ddm/ad.js", page, page, "script", "GET"), Verdict::Allow);
        }
        let _ = fs::remove_dir_all(dir);
    }
}
