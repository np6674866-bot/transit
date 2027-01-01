//! Gespeicherte Daten: Einstellungen, Favoriten, Verlauf und offene Tabs.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{LazyLock, mpsc},
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{apps::WebApp, downloads::Downloads, lists::write_atomic, pages, shield};

/// Stand der Einstellungen; ältere werden beim Laden angepasst.
const REVISION: u32 = 4;
const MAX_HISTORY: usize = 5000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Sprache der Oberfläche: "de", "en" oder "auto" wie das System.
    pub language: String,
    pub search_engine: String,
    pub restore_session: bool,
    pub shield: bool,
    pub twitch: bool,
    pub tracking: bool,
    pub cookies: bool,
    pub twitch_updates: bool,
    pub exceptions: Vec<String>,
    pub own_rules: String,
    pub background: String,
    pub show_tiles: bool,
    pub history: bool,
    pub passwords: bool,
    /// Minuten, nach denen ein Hintergrund-Tab entladen wird; 0 = nie.
    pub sleep_minutes: u64,
    /// Ab diesem Verbrauch in MB werden Hintergrund-Tabs sofort entladen; 0 = keine Grenze.
    pub memory_limit: u64,
    pub animations: bool,
    /// Öffentliche Seiten immer verschlüsselt öffnen.
    pub https: bool,
    /// Tracking-Anhängsel aus Adressen entfernen.
    pub clean_links: bool,
    /// Seiten im Voraus laden, sobald sich abzeichnet, dass sie gleich geöffnet werden.
    pub preload: bool,
    /// "lean", "balanced" oder "fast"; gilt ab dem nächsten Start.
    pub speed: String,
    /// Lesezeichenleiste zeigen, sobald es Lesezeichen gibt.
    pub bookmark_bar: bool,
    /// Bei fremdsprachigen Seiten das Übersetzen anbieten.
    pub translate: bool,
    /// Sprachen, die ohne Nachfrage übersetzt werden.
    pub always_translate: Vec<String>,
    /// Selbst nach neuen Versionen sehen.
    pub updates: bool,
    pub revision: u32,
    /// Letzte erfolgreiche Aktualisierung der Filter (Unix-Sekunden).
    pub updated_at: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "auto".into(),
            search_engine: "duckduckgo".into(),
            restore_session: true,
            shield: true,
            twitch: true,
            tracking: true,
            cookies: false,
            twitch_updates: false,
            exceptions: Vec::new(),
            own_rules: String::new(),
            background: "waves".into(),
            show_tiles: true,
            history: true,
            passwords: false,
            sleep_minutes: 15,
            memory_limit: 1000,
            animations: true,
            https: true,
            clean_links: true,
            preload: true,
            speed: "balanced".into(),
            bookmark_bar: true,
            translate: true,
            always_translate: Vec::new(),
            updates: true,
            revision: 0,
            updated_at: 0,
        }
    }
}

/// Gewählte Sprache, noch bevor das Profil geladen ist.
pub fn saved_language(dir: &Path) -> String {
    let text = fs::read(dir.join("settings.json")).unwrap_or_default();
    serde_json::from_slice::<Settings>(&text).map_or_else(|_| "auto".into(), |s| s.language)
}

impl Settings {
    /// Hebt frühere Vorgaben an und ersetzt Hintergründe, die es nicht mehr gibt.
    fn migrate(mut self) -> Self {
        if self.revision < 4 {
            if self.sleep_minutes == 5 {
                self.sleep_minutes = 15;
            }
            if self.memory_limit == 500 {
                self.memory_limit = 1000;
            }
        }
        if matches!(self.background.as_str(), "city" | "sea" | "dunes") {
            self.background = "waves".into();
        }
        self.revision = REVISION;
        self
    }

    pub fn shield_config(&self) -> shield::Config {
        shield::Config {
            enabled: self.shield,
            twitch: self.twitch,
            tracking: self.tracking,
            cookies: self.cookies,
            exceptions: self.exceptions.clone(),
            own_rules: self.own_rules.clone(),
            fade: self.animations,
            https: self.https,
            clean_links: self.clean_links,
            preload: self.preload,
            translate: self.translate,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tile {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub icon: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u64,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub icon: String,
    /// Name des Ordners; leer heißt: direkt in der Leiste.
    #[serde(default)]
    pub folder: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bookmarks {
    pub list: Vec<Bookmark>,
    /// Ordner in ihrer Reihenfolge, auch leere.
    pub folders: Vec<String>,
}

impl Bookmarks {
    pub fn find(&self, url: &str) -> Option<&Bookmark> {
        self.list.iter().find(|b| b.url == url)
    }

    pub fn add(&mut self, title: String, url: String) -> u64 {
        let id = self.list.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        self.list.push(Bookmark { id, title, url, icon: String::new(), folder: String::new() });
        id
    }

    /// Ändert ein Lesezeichen; ein noch unbekannter Ordner entsteht dabei.
    pub fn change(&mut self, id: u64, title: String, url: String, folder: String) {
        if !folder.is_empty() && !self.folders.contains(&folder) {
            self.folders.push(folder.clone());
        }
        if let Some(b) = self.list.iter_mut().find(|b| b.id == id) {
            if b.url != url {
                b.icon.clear();
            }
            (b.title, b.url, b.folder) = (title, url, folder);
        }
    }

    /// Verschiebt ein Lesezeichen innerhalb seines Ordners um eine Stelle.
    pub fn step(&mut self, id: u64, up: bool) {
        let Some(at) = self.list.iter().position(|b| b.id == id) else { return };
        let same = |b: &Bookmark| b.folder == self.list[at].folder;
        let other = if up {
            self.list[..at].iter().rposition(same)
        } else {
            self.list[at + 1..].iter().position(same).map(|i| at + 1 + i)
        };
        if let Some(other) = other {
            self.list.swap(at, other);
        }
    }

    pub fn rename_folder(&mut self, old: &str, new: &str) {
        if new.is_empty() || old == new {
            return;
        }
        let merged = self.folders.iter().any(|f| f == new);
        self.folders.retain(|f| f != old || !merged);
        for f in self.folders.iter_mut().filter(|f| *f == old) {
            *f = new.into();
        }
        for b in self.list.iter_mut().filter(|b| b.folder == old) {
            b.folder = new.into();
        }
    }

    /// Löscht einen Ordner samt Inhalt.
    pub fn remove_folder(&mut self, name: &str) {
        self.folders.retain(|f| f != name);
        self.list.retain(|b| name.is_empty() || b.folder != name);
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub count: u32,
    pub last: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<String>,
    pub active: usize,
    /// Breite, Höhe, maximiert.
    pub window: Option<(f64, f64, bool)>,
    /// Tabs nebeneinander: Stelle des linken und des rechten, Anteil des linken an der Breite.
    pub split: Option<(usize, usize, f64)>,
    /// Weitere Fenster neben dem ersten.
    pub more: Vec<SavedWindow>,
}

/// Ein weiteres Browserfenster der letzten Sitzung.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWindow {
    pub tabs: Vec<String>,
    pub active: usize,
    pub window: Option<(f64, f64, bool)>,
    pub split: Option<(usize, usize, f64)>,
}

/// Schreibt Dateien nacheinander in einem eigenen Thread. Virenscanner machen jeden
/// Schreibvorgang langsam, und darauf darf die Oberfläche nicht warten.
struct Writer {
    queue: Option<mpsc::Sender<(PathBuf, Vec<u8>)>>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    fn start() -> Self {
        let (queue, files) = mpsc::channel::<(PathBuf, Vec<u8>)>();
        let thread = std::thread::spawn(move || {
            for (path, data) in files {
                let dir = path.parent().unwrap_or(Path::new("."));
                if let Err(e) = fs::create_dir_all(dir).and_then(|()| write_atomic(&path, &data)) {
                    eprintln!("{}: {e}", path.display());
                }
            }
        });
        Self { queue: Some(queue), thread: Some(thread) }
    }

    /// Wartet, bis alles auf der Platte ist.
    fn finish(&mut self) {
        self.queue.take();
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.finish();
    }
}

pub struct Profile {
    writer: Writer,
    dir: PathBuf,
    pub settings: Settings,
    pub tiles: Vec<Tile>,
    pub bookmarks: Bookmarks,
    pub apps: Vec<WebApp>,
    pub history: Vec<Visit>,
    pub session: Session,
    pub downloads: Downloads,
    /// Hintergrundfarbe je Website, damit beim Laden nichts aufblitzt.
    pub tones: HashMap<String, (u8, u8, u8)>,
}

impl Profile {
    pub fn open(dir: PathBuf) -> Self {
        let tile = |title: &str, url: &str| Tile {
            title: title.into(),
            url: url.into(),
            icon: String::new(),
        };
        Self {
            writer: Writer::start(),
            settings: load::<Settings>(&dir, "settings.json").unwrap_or_default().migrate(),
            tiles: load(&dir, "tiles.json").unwrap_or_else(|| {
                vec![
                    tile("YouTube", "https://www.youtube.com/"),
                    tile("Twitch", "https://www.twitch.tv/"),
                    tile("Wikipedia", "https://de.wikipedia.org/"),
                ]
            }),
            bookmarks: load(&dir, "bookmarks.json").unwrap_or_default(),
            apps: load(&dir, "apps.json").unwrap_or_default(),
            history: clean_history(load(&dir, "history.json").unwrap_or_default()),
            session: load(&dir, "session.json").unwrap_or_default(),
            downloads: Downloads::restore(load(&dir, "downloads.json").unwrap_or_default()),
            tones: load(&dir, "tones.json").unwrap_or_default(),
            dir,
        }
    }

    pub fn default_dir() -> PathBuf {
        static DIR: LazyLock<PathBuf> = LazyLock::new(|| {
            std::env::var_os("TRANSIT_PROFILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| move_in(&dirs::data_local_dir().unwrap_or_else(std::env::temp_dir)))
        });
        DIR.clone()
    }

    pub fn save_settings(&self) {
        self.save("settings.json", &self.settings);
    }
    pub fn save_tiles(&self) {
        self.save("tiles.json", &self.tiles);
    }
    pub fn save_bookmarks(&self) {
        self.save("bookmarks.json", &self.bookmarks);
    }
    pub fn save_apps(&self) {
        self.save("apps.json", &self.apps);
    }
    pub fn save_history(&self) {
        self.save("history.json", &self.history);
    }
    pub fn save_downloads(&self) {
        self.save("downloads.json", &self.downloads.list);
    }
    pub fn save_tones(&mut self) {
        if self.tones.len() > 600 {
            self.tones.clear();
        }
        self.save("tones.json", &self.tones);
    }
    pub fn save_session(&self) {
        self.save("session.json", &self.session);
    }

    fn save<T: Serialize>(&self, name: &str, value: &T) {
        if let (Ok(data), Some(queue)) = (serde_json::to_vec(value), &self.writer.queue) {
            let _ = queue.send((self.dir.join(name), data));
        }
    }

    /// Schreibt alles Ausstehende und beendet den Schreib-Thread.
    pub fn finish(&mut self) {
        self.writer.finish();
    }

    pub fn visit(&mut self, url: &str, title: &str) {
        if !self.settings.history || !url.starts_with("http") || pages::is_internal(url) {
            return;
        }
        let last = now();
        if let Some(v) = self.history.iter_mut().find(|v| v.url == url) {
            // Mehrere Meldungen beim selben Laden zählen nicht als neuer Besuch.
            if last > v.last + 5 {
                v.count += 1;
            }
            v.last = last;
            if !title.is_empty() {
                v.title = title.into();
            }
        } else {
            self.history.push(Visit { url: url.into(), title: title.into(), count: 1, last });
            if self.history.len() > MAX_HISTORY {
                self.history.sort_by_key(|v| std::cmp::Reverse(v.last));
                self.history.truncate(MAX_HISTORY * 9 / 10);
            }
        }
    }

    /// Vergisst Besuche: einzelne Adressen oder alles seit einem Zeitpunkt.
    pub fn forget(&mut self, urls: &[String], since: Option<u64>) {
        self.history.retain(|v| !urls.contains(&v.url) && since.is_none_or(|s| v.last < s));
        self.save_history();
    }

    pub fn is_tile(&self, url: &str) -> bool {
        self.tiles.iter().any(|t| t.url == url)
    }
}

/// Transit hieß bis Version 0.8 "Russet" und davor "Kontur". Zieht die Daten samt Anmeldungen einmalig um.
fn move_in(base: &Path) -> PathBuf {
    let new = base.join("Transit");
    let old = ["Russet", "Kontur"].map(|name| base.join(name)).into_iter().find(|d| d.exists());
    let Some(old) = old else { return new };
    if new.exists() || fs::rename(&old, &new).is_ok() {
        return new;
    }
    // Läuft der Vorgänger noch, lässt sich der Ordner nicht umbenennen: dann beim nächsten Start.
    old
}

/// Entfernt, was frühere Versionen von eingebauten Seiten im Verlauf hinterlassen haben.
fn clean_history(mut history: Vec<Visit>) -> Vec<Visit> {
    history.retain(|v| !["http://kontur.localhost", "http://russet.localhost"].iter().any(|old| v.url.starts_with(old)) && !pages::is_internal(&v.url));
    history
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn load<T: DeserializeOwned>(dir: &Path, name: &str) -> Option<T> {
    let path = dir.join(name);
    let text = fs::read(&path).ok()?;
    match serde_json::from_slice(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            // Beschädigte Datei aufheben statt überschreiben.
            eprintln!("{name}: {e}");
            let _ = fs::rename(&path, path.with_extension("defekt"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_keep_their_order_and_folders() {
        let mut b = Bookmarks::default();
        let ids: Vec<_> = ["a", "b", "c"].iter().map(|n| b.add((*n).into(), format!("https://{n}.de/"))).collect();
        b.change(ids[1], "b".into(), "https://b.de/".into(), "Schach".into());
        assert_eq!(b.folders, ["Schach"]);
        b.step(ids[2], true); // überspringt b, das in einem Ordner liegt
        assert_eq!(b.list.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["c", "b", "a"]);
        b.step(ids[2], true);
        assert_eq!(b.list[0].id, ids[2]);
        b.rename_folder("Schach", "Spiele");
        assert_eq!((b.list[1].folder.as_str(), b.folders.len()), ("Spiele", 1));
        b.remove_folder("");
        assert_eq!(b.list.len(), 3);
        b.remove_folder("Spiele");
        assert_eq!((b.list.len(), b.folders.len()), (2, 0));
        assert!(b.find("https://a.de/").is_some());
    }

    #[test]
    fn roundtrip_and_recovery() {
        let dir = std::env::temp_dir().join(format!("transit-profile-{}", std::process::id()));
        let mut p = Profile::open(dir.clone());
        assert_eq!(p.tiles.len(), 3);
        p.settings.exceptions.push("a.de".into());
        p.visit("https://a.de/", "A");
        p.visit("https://a.de/", "");
        p.visit("transit://localhost/home", "x");
        p.save_settings();
        p.save_history();
        p.finish();
        fs::write(dir.join("tiles.json"), "{kaputt").unwrap();

        let p = Profile::open(dir.clone());
        assert_eq!(p.settings.exceptions, ["a.de"]);
        assert_eq!((p.history.len(), p.history[0].count, p.history[0].title.as_str()), (1, 1, "A"));
        assert_eq!(p.tiles.len(), 3);
        assert!(dir.join("tiles.defekt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn data_of_kontur_moves_in_once() {
        let base = std::env::temp_dir().join(format!("transit-umzug-{}", std::process::id()));
        fs::create_dir_all(base.join("Kontur")).unwrap();
        fs::write(base.join("Kontur/tiles.json"), "[]").unwrap();
        fs::write(
            base.join("Kontur/history.json"),
            r#"[{"url":"http://kontur.localhost/home","title":"Neuer Tab","count":9,"last":1},{"url":"https://a.de/","title":"A","count":1,"last":1}]"#,
        )
        .unwrap();
        let dir = move_in(&base);
        assert!(dir.ends_with("Transit") && !base.join("Kontur").exists());
        let p = Profile::open(dir.clone());
        assert_eq!((p.tiles.len(), p.history.len(), p.history[0].title.as_str()), (0, 1, "A"));
        // Ein später wieder angelegter Kontur-Ordner überschreibt nichts.
        fs::create_dir_all(base.join("Kontur")).unwrap();
        assert_eq!(move_in(&base), dir);
        assert!(dir.join("tiles.json").exists());
        drop(p);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn data_of_russet_wins_over_kontur() {
        let base = std::env::temp_dir().join(format!("transit-umzug2-{}", std::process::id()));
        for (name, tiles) in [("Kontur", "[]"), ("Russet", r#"[{"title":"A","url":"https://a.de/"}]"#)] {
            fs::create_dir_all(base.join(name)).unwrap();
            fs::write(base.join(name).join("tiles.json"), tiles).unwrap();
        }
        fs::write(base.join("Russet/bookmarks.json"), r#"{"list":[{"id":1,"title":"B","url":"https://b.de/"}]}"#).unwrap();
        let dir = move_in(&base);
        let p = Profile::open(dir.clone());
        assert_eq!((p.tiles.len(), p.bookmarks.list.len()), (1, 1));
        assert!(dir.ends_with("Transit") && !base.join("Russet").exists());
        drop(p);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn unknown_or_missing_settings_fall_back() {
        let s: Settings = serde_json::from_str(r#"{"twitch":false,"zukunft":1}"#).unwrap();
        assert!(!s.twitch && s.shield);
        let old: Settings = serde_json::from_str(r#"{"sleep_minutes":5,"memory_limit":500,"background":"dunes"}"#).unwrap();
        let new = old.migrate();
        assert_eq!((new.sleep_minutes, new.memory_limit, new.background.as_str()), (15, 1000, "waves"));
        // Wer die alten Werte danach bewusst wählt, behält sie.
        let chosen = Settings { sleep_minutes: 5, ..new }.migrate();
        assert_eq!(chosen.sleep_minutes, 5);
    }
}
