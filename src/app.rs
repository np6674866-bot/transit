//! Fenster, Tabs und die Reaktion auf alles, was darin passiert.

use std::{
    collections::HashSet,
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event_loop::{EventLoop, EventLoopProxy},
    window::{Fullscreen, Icon, Window, WindowBuilder},
};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

use crate::{
    Ev, Pane, SIDE, TabShared,
    downloads::{Download, State},
    lists, omnibox, pages,
    platform::{self, Shortcut},
    profile::{self, Profile, Tile},
    shield::{Shield, Verdict, host_of, site_of},
    protocol, translate, update,
};

const BAR_HEIGHT: f64 = 84.0;
/// Zusätzliche Zeile der Leiste für Lesezeichen.
const MARKS_HEIGHT: f64 = 32.0;
/// Freier Rand (seitlich und unten, oben), an dem sich das rahmenlose Fenster ziehen lässt.
/// Windows stellt die seitlichen Griffe selbst außerhalb der Fläche bereit.
const EDGES: (f64, f64) = if cfg!(windows) { (0.0, 4.0) } else { (4.0, 4.0) };
const GROUND: (u8, u8, u8, u8) = (11, 13, 19, 255);
/// Webseiten ohne eigenen Hintergrund erwarten Weiß.
const PAPER: (u8, u8, u8, u8) = (255, 255, 255, 255);
const STRIP: (u8, u8, u8, u8) = (16, 19, 27, 255);
const UPDATE_EVERY: u64 = 24 * 60 * 60;
const PANEL_WIDTH: f64 = 420.0;
const CLAUDE_URL: &str = "https://claude.ai/new";
/// Höchstens so oft geht der Zustand an die Leiste; eine Seite kann hunderte Anfragen je Sekunde stellen.
const PUSH_EVERY: Duration = Duration::from_millis(80);
/// Wie oft nach schlafreifen Tabs gesehen wird.
const SLEEP_CHECK: Duration = Duration::from_secs(20);
/// So lange bleibt ein Tab auch bei knappem Speicher wach, falls man gleich zurückkommt.
const SLEEP_GRACE: Duration = Duration::from_secs(120);
/// So lange darf ein Standbild auf seine Seite warten.
const COVER_TIME: Duration = Duration::from_secs(8);
/// So lange wartet eine vorausgeladene Seite darauf, geöffnet zu werden.
const WARM_TIME: Duration = Duration::from_secs(25);
/// Kurze Tipp-Pause, bevor eine ergänzte Adresse vorausgeladen wird.
const WARM_DELAY: Duration = Duration::from_millis(160);
const NOTICE_TIME: Duration = Duration::from_secs(6);
/// Anmeldefenster dieser Anbieter brauchen die Verbindung zur öffnenden Seite.
const LOGIN_HOSTS: &[&str] = &[
    "accounts.google.com", "appleid.apple.com", "www.facebook.com", "login.microsoftonline.com",
    "login.live.com", "id.twitch.tv", "discord.com", "github.com", "www.paypal.com",
    "steamcommunity.com", "api.twitter.com", "x.com",
];

enum Job {
    Rebuild,
    Update { twitch: bool },
}

struct Tab {
    id: u32,
    /// Erst beim ersten Anzeigen angelegt; wiederhergestellte Tabs kosten so nichts.
    view: Option<WebView>,
    scripts: platform::Scripts,
    shared: Arc<TabShared>,
    /// Adresse, die geladen werden soll, sobald es geht.
    pending: Option<String>,
    title: String,
    icon: String,
    loading: bool,
    exceptions: HashSet<String>,
    /// Hier wurde etwas eingegeben, das beim Entladen verloren ginge.
    edited: bool,
    /// Zuletzt sichtbar oder hörbar.
    used: Instant,
    /// Ziel, für das eine Navigation abgebrochen und neu begonnen wurde.
    restarted: Option<String>,
    /// Letzter Absturz, um Neuladen in Schleife zu vermeiden.
    crashed: Option<Instant>,
    /// Hat schon einmal ein Dokument gezeigt.
    loaded: bool,
    /// Seit wann die Seite lädt.
    since: Instant,
    /// Vom laufenden Laden ist schon etwas zu sehen.
    painted: bool,
    /// Die Seite malt ihren Hintergrund selbst.
    opaque: bool,
    /// Hinterlässt nichts: kein Verlauf, keine Sitzung, eigene Cookies bis zum Schließen.
    private: bool,
    muted: bool,
    playing: bool,
    /// Verdeckt und ganz angehalten.
    suspended: bool,
    /// Adresse, die nicht geladen werden konnte, solange die Fehlerseite steht.
    failed: Option<String>,
    /// Nummer des Tabs, dessen Platz diese vorausgeladene Seite eingenommen hat.
    was: Option<u32>,
    /// Auf der Seite läuft ein größeres Video; und ob es gerade im Mini-Player steckt.
    video: bool,
    mini: bool,
    /// Erkannte Fremdsprache.
    lang: Option<&'static str>,
    /// Die Seite wird gerade aus dieser Sprache übersetzt.
    translated: Option<&'static str>,
    /// Website und Sprache, für die der Nutzer das Übersetzen angestellt hat: gilt für Folgeseiten.
    keep: Option<(String, &'static str)>,
}

impl Tab {
    fn new(id: u32, url: String) -> Self {
        let shared = Arc::new(TabShared::default());
        shared.set_url(&url);
        Self {
            id,
            view: None,
            scripts: platform::Scripts::default(),
            shared,
            title: tab_title("", &url),
            icon: if pages::is_internal(&url) { pages::url("logo.png") } else { String::new() },
            pending: Some(url),
            loading: false,
            exceptions: HashSet::new(),
            edited: false,
            used: Instant::now(),
            restarted: None,
            crashed: None,
            loaded: false,
            since: Instant::now(),
            painted: false,
            opaque: false,
            private: false,
            muted: false,
            playing: false,
            suspended: false,
            failed: None,
            was: None,
            video: false,
            mini: false,
            lang: None,
            translated: None,
            keep: None,
        }
    }

    fn begin_loading(&mut self) {
        self.loading = true;
        self.painted = false;
        self.since = Instant::now();
    }

    fn address(&self) -> String {
        self.pending.clone().or_else(|| self.failed.clone()).unwrap_or_else(|| self.shared.url())
    }
}

struct PopupRequest {
    kind: String,
    left: f64,
    width: f64,
}

/// Eine unsichtbar vorausgeladene Seite.
struct Warm {
    tab: Tab,
    url: String,
    at: Instant,
}

/// Was ein Klick auf einen Hinweis bewirkt.
enum Act {
    None,
    Open(String),
    Reload(u32),
    Downloads,
    /// Neu starten und dabei das Update einspielen.
    Restart,
}

/// Womit es nach dem Beenden weitergeht; ein leerer Pfad meint dasselbe Programm.
#[derive(Default)]
pub struct Restart {
    pub exe: std::path::PathBuf,
    pub args: Vec<String>,
}

/// Stand der Suche nach neuen Versionen.
enum Update {
    Unknown,
    Checking,
    Current,
    Ready(String),
    Failed,
}

struct Notice {
    text: String,
    act: Act,
    until: Instant,
}

pub struct App {
    pub quit: bool,
    pub restart: Option<Restart>,
    began: Instant,
    update: Update,
    update_checked: Option<Instant>,
    /// Sprachmodell, das gerade geladen wird, und wie weit.
    model: Option<(&'static str, f64)>,
    /// Die Leiste kennt den neuesten Stand der Lesezeichen noch nicht.
    marks_dirty: bool,
    // Reihenfolge zählt: Ansichten müssen vor dem Fenster und dem Kontext verschwinden.
    tabs: Vec<Tab>,
    /// Claude-Seitenleiste; nur vorhanden, solange sie offen ist.
    side: Option<Tab>,
    side_url: String,
    /// Was Claude bekommen soll, sobald die Leiste bereit ist: Art und Inhalt.
    gift: Option<(&'static str, String)>,
    /// Geschlossene Tabs, deren Downloads noch laufen.
    parked: Vec<Tab>,
    bar: WebView,
    /// Erst beim ersten Menü oder Vorschlag angelegt.
    popup: Option<WebView>,
    popup_ready: bool,
    /// Kennung des Regelstands, den die Engine als Blocker installiert hat.
    blocker: Option<String>,
    /// Die Engine blockiert nachweislich selbst; unsere Prüfung je Anfrage ist abgemeldet.
    engine_blocks: bool,
    warm: Option<Warm>,
    /// Adresse, die gleich vorausgeladen wird, falls nicht weitergetippt wird.
    wish: Option<(String, Instant)>,
    /// Zeigt das Standbild eines entladenen Tabs, bis dessen Seite wieder da ist.
    cover: Option<WebView>,
    cover_ready: bool,
    cover_for: Option<(u32, Instant)>,
    /// Entladener Tab, der geweckt wird, sobald sein Standbild steht.
    waking: Option<(u32, Instant)>,
    /// Verlassene Tabs, von denen noch ein Standbild entsteht; so lange bleiben sie sichtbar.
    leaving: Vec<(u32, Instant)>,
    popup_script: Option<String>,
    host: platform::Host,
    context: WebContext,
    window: Window,
    proxy: EventLoopProxy<Ev>,
    shield: Arc<Shield>,
    profile: Profile,
    jobs: mpsc::Sender<Job>,
    active: u32,
    next_id: u32,
    closed: Vec<String>,
    popup_request: Option<PopupRequest>,
    popup_visible: bool,
    focus: Pane,
    minimized: bool,
    /// Fläche, auf der Seiten liegen.
    page_bounds: Rect,
    /// Seit wann ein anderes Programm vorn ist.
    unfocused: Option<Instant>,
    /// Die sichtbare Seite wurde gebeten, Speicher abzugeben.
    trimmed: bool,
    quit_warned: Option<Instant>,
    pushed: Instant,
    slept: Instant,
    page_fullscreen: bool,
    notice: Option<Notice>,
    updating: bool,
    /// Netzregeln sind wirksam (unter Windows ab dem Moment, in dem die Engine steht).
    rules_ready: bool,
    /// Seit der letzten Benutzung wurde schon Speicher zurückgegeben.
    rested: bool,
    dirty: bool,
    bar_ready: bool,
    focus_address: bool,
}

#[derive(Deserialize)]
struct Command {
    cmd: String,
    #[serde(flatten)]
    args: Value,
}

impl App {
    pub fn new(event_loop: &EventLoop<Ev>, args: Vec<String>) -> Result<Self, Box<dyn std::error::Error>> {
        let dir = Profile::default_dir();
        let profile = Profile::open(dir.clone());
        let (width, height, maximized) = profile.session.window.unwrap_or((1240.0, 800.0, false));
        let builder = WindowBuilder::new()
            .with_title("Transit")
            .with_inner_size(LogicalSize::new(width.max(560.0), height.max(360.0)))
            .with_min_inner_size(LogicalSize::new(560.0, 360.0))
            .with_maximized(maximized)
            .with_decorations(false)
            .with_background_color(STRIP)
            .with_window_icon(window_icon());
        #[cfg(windows)]
        let builder = {
            use tao::platform::windows::WindowBuilderExtWindows;
            builder.with_undecorated_shadow(true)
        };
        let window = builder.build(event_loop)?;

        let proxy = event_loop.create_proxy();
        let shield = Arc::new(Shield::new(dir.join("lists"), profile.settings.shield_config()));
        let jobs = start_worker(shield.clone(), proxy.clone());
        jobs.send(Job::Rebuild)?;

        let host = platform::Host::new(&window, &proxy, &profile.settings.speed);
        let mut context = WebContext::new(Some(dir.join("web")));
        let bar = build_ui(&host, &window, &mut context, &proxy, Pane::Bar, rect(0.0, 0.0, 300.0, BAR_HEIGHT))?;

        let mut app = Self {
            quit: false,
            restart: None,
            began: Instant::now(),
            update: Update::Unknown,
            update_checked: None,
            model: None,
            marks_dirty: true,
            tabs: Vec::new(),
            side: None,
            side_url: CLAUDE_URL.into(),
            gift: None,
            parked: Vec::new(),
            bar,
            popup: None,
            popup_ready: false,
            blocker: None,
            engine_blocks: false,
            warm: None,
            wish: None,
            cover: None,
            cover_ready: false,
            cover_for: None,
            waking: None,
            leaving: Vec::new(),
            popup_script: None,
            host,
            context,
            window,
            proxy,
            shield,
            profile,
            jobs,
            active: 0,
            next_id: 1,
            closed: Vec::new(),
            popup_request: None,
            popup_visible: false,
            focus: Pane::Bar,
            minimized: false,
            page_bounds: rect(0.0, BAR_HEIGHT, 800.0, 600.0),
            unfocused: None,
            trimmed: false,
            quit_warned: None,
            pushed: Instant::now(),
            slept: Instant::now(),
            page_fullscreen: false,
            notice: None,
            updating: false,
            rules_ready: cfg!(windows),
            rested: false,
            dirty: true,
            bar_ready: false,
            focus_address: false,
        };

        let mut active = 0;
        if app.profile.settings.restore_session {
            let saved = std::mem::take(&mut app.profile.session.tabs);
            active = app.profile.session.active;
            for url in saved {
                app.add_tab(pages::modernize(url), None);
            }
        }
        if args.iter().any(|a| a == "--standard") {
            platform::choose_default();
        }
        platform::listen(&dir, &app.proxy);
        for arg in args.iter().filter_map(|a| argument(a)) {
            active = app.tabs.len();
            app.add_tab(arg, None);
        }
        if app.tabs.is_empty() {
            app.add_tab(pages::url("home"), None);
        }
        let first = app.tabs[active.min(app.tabs.len() - 1)].id;
        app.select(first);
        app.tick();
        Ok(app)
    }

    // --- Zeit ----------------------------------------------------------------

    pub fn next_tick(&self) -> Instant {
        let mut next = Instant::now() + Duration::from_secs(3600);
        if let Some(notice) = &self.notice {
            next = next.min(notice.until);
        }
        if self.dirty {
            next = next.min(self.pushed + PUSH_EVERY);
        }
        for (at, after) in [
            (self.cover_for.map(|c| c.1), COVER_TIME),
            (self.waking.map(|w| w.1), Duration::from_millis(350)),
            (self.warm.as_ref().map(|w| w.at), WARM_TIME),
            (self.wish.as_ref().map(|w| w.1), WARM_DELAY),
            (self.leaving.iter().map(|l| l.1).min(), Duration::from_secs(1)),
        ] {
            if let Some(at) = at {
                next = next.min(at + after);
            }
        }
        if self.update_checked.is_none() && platform::CAN_INSTALL && self.profile.settings.updates {
            next = next.min(self.began + Duration::from_secs(61));
        }
        if self.tabs.iter().any(|t| t.view.is_some() && t.id != self.active)
            || (self.unfocused.is_some() && !self.trimmed)
            || (cfg!(windows) && !self.rested)
        {
            next = next.min(self.slept + SLEEP_CHECK);
        }
        next
    }

    pub fn tick(&mut self) {
        if self.waking.is_some() || self.cover_for.is_some() {
            protocol!("tick waking={:?} cover={:?}", self.waking.map(|w| w.0), self.cover_for.map(|c| c.0));
        }
        if self.notice.as_ref().is_some_and(|n| n.until <= Instant::now()) {
            self.notice = None;
            self.dirty = true;
        }
        if self.cover_for.is_some_and(|(_, at)| at.elapsed() >= COVER_TIME) {
            self.hide_cover();
        }
        if let Some((id, _)) = self.waking.take_if(|(_, at)| at.elapsed() >= Duration::from_millis(350)) {
            self.reveal(id);
        }
        if self.warm.as_ref().is_some_and(|w| w.at.elapsed() >= WARM_TIME) {
            self.warm = None;
        }
        if let Some((url, _)) = self.wish.take_if(|w| w.1.elapsed() >= WARM_DELAY) {
            self.warm_up(url);
        }
        let late: Vec<_> =
            self.leaving.iter().filter(|l| l.1.elapsed() >= Duration::from_secs(1)).map(|l| l.0).collect();
        late.into_iter().for_each(|id| self.retire(id));
        if self.slept.elapsed() >= SLEEP_CHECK {
            self.slept = Instant::now();
            self.sleep_tabs();
            self.rest();
        }
        // Der Start soll davon nichts merken: erst nach einer Minute nach Updates sehen.
        let due = match self.update_checked {
            None => self.began.elapsed() > Duration::from_secs(60),
            Some(at) => at.elapsed() > Duration::from_secs(UPDATE_EVERY),
        };
        if due && platform::CAN_INSTALL && self.profile.settings.updates {
            self.check_update();
        }
        let age = profile::now().saturating_sub(self.profile.settings.updated_at);
        if age > UPDATE_EVERY && !self.updating && self.shield.is_ready() {
            self.update_filters(self.profile.settings.twitch_updates);
        }
    }

    /// Hält verdeckte Tabs an und gibt nach kurzer Pause Arbeitsspeicher an Windows zurück.
    /// Die Idee und die Messungen dazu stammen aus Gunwale.
    fn rest(&mut self) {
        let active = self.active;
        let downloads = &self.profile.downloads;
        for tab in self.tabs.iter_mut().filter(|t| t.id != active && !t.suspended) {
            let Some(view) = &tab.view else { continue };
            let busy = tab.playing || tab.mini || (tab.loading && !tab.painted) || downloads.busy(tab.id);
            if !busy && tab.used.elapsed() > Duration::from_secs(60) {
                platform::suspend(view);
                protocol!("angehalten {}", tab.id);
                tab.suspended = true;
            }
        }
        // Zurückgegebener Speicher muss beim Weitermachen erst wieder geholt werden. Wer nur
        // kurz liest, soll das nicht merken.
        let rest_after = Duration::from_secs(if self.profile.settings.speed == "lean" { 20 } else { 300 });
        let quiet = !self.tabs.iter().chain(&self.side).any(|t| t.playing || (t.loading && !t.painted));
        if !self.rested && quiet && platform::since_use(&self.bar) >= rest_after {
            platform::rest(&self.bar);
            self.rested = true;
        }
    }

    /// Entlädt Tabs, die länger nicht zu sehen waren. Beim Anklicken laden sie neu.
    fn sleep_tabs(&mut self) {
        let (minutes, limit) = (self.profile.settings.sleep_minutes, self.profile.settings.memory_limit);
        if minutes > 0 {
            self.unload(Duration::from_secs(minutes * 60), usize::MAX);
        }
        if limit > 0 && self.memory().is_some_and(|mb| mb > limit) && self.unload(SLEEP_GRACE, 1) > 0 {
            // Bald nachsehen, ob das gereicht hat, statt gleich alles zu entladen.
            self.slept = Instant::now() + Duration::from_secs(4) - SLEEP_CHECK;
        }
        if self.unfocused.is_some_and(|since| since.elapsed() > SLEEP_CHECK) && !self.trimmed {
            self.trimmed = true;
            for view in self.visible_views() {
                if !platform::is_playing(&platform::raw(view)) {
                    platform::set_idle(view, true);
                }
            }
        }
    }

    /// Entlädt bis zu `count` Hintergrund-Tabs, die mindestens `age` unbenutzt sind, die ältesten zuerst.
    fn unload(&mut self, age: Duration, count: usize) -> usize {
        let mut ready = Vec::new();
        for tab in self.tabs.iter_mut().filter(|t| t.id != self.active) {
            let Some(view) = &tab.view else { continue };
            // Manche Seiten laden nie zu Ende; das darf sie nicht ewig wach halten.
            let loading = tab.loading && tab.since.elapsed() < Duration::from_secs(60);
            let busy = loading || tab.edited || tab.mini || self.profile.downloads.busy(tab.id);
            if busy || platform::is_playing(&platform::raw(view)) {
                tab.used = Instant::now();
            } else if tab.used.elapsed() >= age {
                ready.push((tab.used, tab.id));
            }
        }
        ready.sort();
        ready.truncate(count);
        for (_, id) in &ready {
            protocol!("entladen {id}");
            if let Some(tab) = self.tab(*id) {
                tab.pending = Some(tab.shared.url());
                tab.scripts = platform::Scripts::default();
                tab.view = None;
            }
        }
        if !ready.is_empty() {
            self.dirty = true;
            self.prepare_cover();
        }
        ready.len()
    }

    fn memory(&self) -> Option<u64> {
        platform::memory_mb(&self.bar)
    }

    fn visible_views(&self) -> impl Iterator<Item = &WebView> {
        [self.view(), self.side.as_ref().and_then(|t| t.view.as_ref())].into_iter().flatten()
    }

    pub fn window_focus(&mut self, on: bool) {
        if !on {
            self.unfocused = Some(Instant::now());
            return;
        }
        self.unfocused = None;
        self.rested = false;
        if std::mem::take(&mut self.trimmed) {
            for view in self.visible_views() {
                platform::set_idle(view, false);
            }
        }
        self.restore_focus();
    }

    /// Beendet das Programm; bei laufenden Downloads erst nach der zweiten Aufforderung.
    pub fn request_quit(&mut self) {
        let running = self.profile.downloads.list.iter().any(Download::running);
        if !running || self.quit_warned.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
            self.quit = true;
            return;
        }
        self.quit_warned = Some(Instant::now());
        self.notify("Ein Download läuft noch. Nochmal schließen bricht ihn ab", Act::Downloads);
    }

    fn update_filters(&mut self, twitch: bool) {
        self.updating = true;
        let _ = self.jobs.send(Job::Update { twitch });
    }

    fn notify(&mut self, text: impl Into<String>, act: Act) {
        self.notice = Some(Notice { text: text.into(), act, until: Instant::now() + NOTICE_TIME });
        self.dirty = true;
    }

    // --- Tabs ----------------------------------------------------------------

    fn index(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn tab(&mut self, id: u32) -> Option<&mut Tab> {
        if id == SIDE {
            return self.side.as_mut();
        }
        if self.is_warm(id) {
            return self.warm.as_mut().map(|w| &mut w.tab);
        }
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn is_warm(&self, id: u32) -> bool {
        self.warm.as_ref().is_some_and(|w| w.tab.id == id)
    }

    fn active_tab(&self) -> &Tab {
        self.tabs.iter().find(|t| t.id == self.active).unwrap_or(&self.tabs[0])
    }

    fn view(&self) -> Option<&WebView> {
        self.active_tab().view.as_ref()
    }

    fn add_tab(&mut self, url: String, after: Option<u32>) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let at = after.and_then(|a| self.index(a)).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, Tab::new(id, url));
        self.dirty = true;
        id
    }

    fn open_tab(&mut self, url: String, after: Option<u32>, background: bool) {
        // Links aus einem privaten Tab bleiben privat.
        let private = after.and_then(|id| self.tab(id)).is_some_and(|t| t.private)
            && !["settings", "history", "bookmarks"].iter().any(|p| pages::is_page(&url, p));
        self.open(url, after, background, private);
    }

    fn open(&mut self, url: String, after: Option<u32>, background: bool, private: bool) {
        let home = pages::is_page(&url, "home");
        let id = self.add_tab(url, after);
        if let Some(tab) = self.tab(id).filter(|_| private) {
            tab.private = true;
            tab.icon.clear(); // private Tabs tragen die Maske
            tab.title = tab_title("", &tab.shared.url());
        }
        if background {
            self.wake(id);
        } else {
            self.select(id);
            if home {
                self.focus_address = true;
            }
        }
    }

    fn select(&mut self, id: u32) {
        protocol!("select {id} (aktiv {}) schläft={:?} bild={} cover_ready={}", self.active,
            self.tabs.iter().find(|t| t.id == id).map(|t| t.view.is_none()),
            pages::SNAPSHOTS.lock().unwrap().contains_key(&id), self.cover_ready);
        if self.index(id).is_none() {
            return;
        }
        self.hide_popup();
        if self.page_fullscreen {
            self.set_page_fullscreen(false);
        }
        self.hide_cover();
        self.waking = None;
        self.warm = None;
        self.wish = None;
        self.rested = false;
        let old = std::mem::replace(&mut self.active, id);
        if old != id {
            self.leave(old);
        }
        self.leaving.retain(|l| l.0 != id);
        // Ein entladener Tab zeigt sofort sein letztes Bild und lädt dahinter.
        let asleep = self.tab(id).is_some_and(|t| t.view.is_none());
        let known = pages::SNAPSHOTS.lock().unwrap().contains_key(&id);
        if asleep && known && self.animated() && self.cover_ready
            && let Some(cover) = &self.cover
        {
            let _ = cover.evaluate_script(&format!("transit.cover({id})"));
            self.waking = Some((id, Instant::now()));
        } else {
            self.reveal(id);
        }
        let address = self.active_tab().shared.url();
        self.focus_address = pages::is_page(&address, "home");
        self.dirty = true;
    }

    /// Bringt den aktiven Tab auf den Bildschirm.
    fn reveal(&mut self, id: u32) {
        protocol!("reveal {id} (aktiv {})", self.active);
        if id != self.active {
            return;
        }
        self.wake(id);
        self.layout();
        let covered = self.cover_for.is_some();
        if let Some(tab) = self.tab(id) {
            tab.suspended = false;
        }
        if let Some(view) = self.view() {
            platform::set_idle(view, false);
            let _ = view.set_visible(true);
            // Über den alten Tab legen, der für sein Standbild noch kurz sichtbar ist. Unter
            // Linux müsste die Seite dafür neu eingehängt werden und bliebe erst einmal leer.
            if cfg!(windows) {
                platform::raise(view);
            }
            let _ = view.focus();
        }
        if covered && let Some(cover) = &self.cover {
            platform::raise(cover);
        }
    }

    fn animated(&self) -> bool {
        self.profile.settings.animations
    }

    /// Verabschiedet einen Tab. Er bleibt unter dem neuen liegen, bis sein Standbild gemacht
    /// ist: unsichtbare Seiten lassen sich nicht fotografieren.
    fn leave(&mut self, id: u32) {
        let wanted = self.animated();
        let proxy = self.proxy.clone();
        let Some(tab) = self.tab(id) else { return };
        tab.used = Instant::now();
        let url = tab.shared.url();
        let ready = tab.painted;
        let Some(view) = &tab.view else { return };
        if wanted && ready && !tab.private && url.starts_with("http") && !pages::is_internal(&url) {
            platform::capture(&platform::raw(view), move |shot| {
                let _ = proxy.send_event(Ev::Snapshot(id, shot));
            });
            self.leaving.push((id, Instant::now()));
        } else {
            self.retire(id);
        }
    }

    /// Blendet einen verlassenen Tab endgültig aus.
    fn retire(&mut self, id: u32) {
        protocol!("retire {id}");
        self.leaving.retain(|l| l.0 != id);
        if id != self.active
            && let Some(view) = self.tab(id).and_then(|t| t.view.as_ref())
        {
            let _ = view.set_visible(false);
            platform::set_idle(view, true);
        }
    }

    /// Legt die Standbild-Ansicht auf Vorrat an, sobald es entladene Tabs gibt.
    fn prepare_cover(&mut self) {
        if self.cover.is_none() && self.animated() {
            self.cover_ready = false;
            let bounds = self.page_bounds;
            let built = build_ui(&self.host, &self.window, &mut self.context, &self.proxy, Pane::Cover, bounds);
            self.cover = built.inspect_err(|e| eprintln!("Standbild: {e}")).ok();
        }
    }

    fn show_cover(&mut self, id: u32) {
        protocol!("show_cover {id} waking={:?}", self.waking.map(|w| w.0));
        // Eine verspätete Antwort für einen früheren Tab darf den Auftrag des jetzigen nicht löschen.
        if self.waking.is_none_or(|w| w.0 != id) || id != self.active {
            return;
        }
        self.waking = None;
        self.cover_for = Some((id, Instant::now()));
        if cfg!(windows) {
            self.layout();
        }
        if let Some(cover) = &self.cover {
            let _ = cover.set_visible(true);
            platform::raise(cover);
        }
        self.layout();
        self.reveal(id);
    }

    fn hide_cover(&mut self) {
        if self.cover_for.take().is_some()
            && let Some(cover) = &self.cover
        {
            let _ = cover.set_visible(false);
            let _ = cover.evaluate_script("transit.clear()");
        }
    }

    /// Farbe hinter der Seite, bis sie selbst malt.
    fn tone(&self, url: &str) -> (u8, u8, u8, u8) {
        if pages::is_internal(url) {
            return GROUND;
        }
        site_of(url).and_then(|s| self.profile.tones.get(&s)).map_or(PAPER, |&(r, g, b)| (r, g, b, 255))
    }

    fn apply_tone(&mut self, id: u32, url: &str) {
        let tone = self.tone(url);
        if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
            let _ = view.set_background_color(tone);
        }
    }

    /// Legt die Ansicht eines Tabs an, falls nötig, und lädt seine Adresse.
    fn wake(&mut self, id: u32) {
        protocol!("wake {id}");
        if let Some(tab) = self.tab(id).filter(|t| t.view.is_none()) {
            let (shared, scripts, private) = (tab.shared.clone(), tab.scripts.clone(), tab.private);
            match self.build_page(id, shared, scripts, private) {
                Ok(view) => {
                    if let Some(tab) = self.tab(id) {
                        if tab.muted {
                            platform::set_muted(&platform::raw(&view), true);
                        }
                        tab.suspended = false;
                        tab.view = Some(view);
                    }
                }
                Err(e) => {
                    eprintln!("Tab: {e}");
                    self.notify("Der Tab konnte nicht geöffnet werden", Act::None);
                }
            }
        }
        self.load_pending(id);
    }

    fn load_pending(&mut self, id: u32) {
        protocol!("load_pending {id} offen={:?}", self.tab(id).map(|t| (t.view.is_some(), t.pending.is_some())));
        let ready = (self.shield.is_ready() && self.rules_ready) || !self.profile.settings.shield;
        let shield = self.shield.clone();
        let tone = self.tab(id).and_then(|t| t.pending.clone()).map(|url| self.tone(&url));
        let Some(tab) = self.tab(id) else { return };
        let Some(view) = &tab.view else { return };
        // Webseiten warten, bis der Blocker bereit ist; eigene Seiten nicht.
        if let Some(url) = tab.pending.take_if(|url| ready || pages::is_internal(url)) {
            let url = shield.improve(&url, !tab.shared.may_upgrade(&url)).unwrap_or(url);
            if let Some(tone) = tone.filter(|_| tab.opaque || !tab.loaded) {
                let _ = view.set_background_color(tone);
            }
            (tab.loading, tab.painted, tab.since) = (true, false, Instant::now());
            if let Some(key) = shield.site_key(&url).filter(|k| !tab.scripts.has_site(k)) {
                let code = shield.site_script(key).unwrap_or_default();
                tab.scripts.add_site(&platform::raw(view), key, &code);
            }
            if let Err(e) = view.load_url(&url) {
                eprintln!("{url}: {e}");
                tab.loading = false;
            }
        }
        self.dirty = true;
    }

    fn load_all_pending(&mut self) {
        let ids: Vec<_> =
            self.tabs.iter().chain(&self.side).filter(|t| t.view.is_some()).map(|t| t.id).collect();
        ids.into_iter().for_each(|id| self.load_pending(id));
    }

    // --- Vorausladen ---------------------------------------------------------------

    /// Lädt eine Seite unsichtbar und stumm, die der Nutzer wahrscheinlich gleich öffnet:
    /// eine Kachel unter dem Mauszeiger oder eine ergänzte Adresse.
    fn warm_up(&mut self, url: String) {
        let url = self.shield.improve(&url, false).unwrap_or(url);
        if let Some(warm) = self.warm.as_mut().filter(|w| w.url == url) {
            warm.at = Instant::now();
            return;
        }
        // Nur von der Startseite aus: dort gibt es kein "Zurück", das verloren ginge.
        let home = self.active_tab();
        let fits = !home.private && !home.loading && pages::is_page(&home.shared.url(), "home");
        if !self.profile.settings.preload || !fits || !url.starts_with("http") || pages::is_internal(&url) {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let tab = Tab::new(id, url.clone());
        self.warm = Some(Warm { tab, url, at: Instant::now() });
        self.wake(id);
        let bounds = self.page_bounds;
        if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
            platform::set_muted(&platform::raw(view), true);
            let _ = view.set_bounds(bounds);
        }
    }

    /// Setzt die vorausgeladene Seite an die Stelle der Startseite. `false`, wenn sie nicht passt.
    fn adopt_warm(&mut self, id: u32, url: &str) -> bool {
        let url = self.shield.improve(url, false).unwrap_or_else(|| url.to_string());
        let Some(index) = self.index(id) else { return false };
        let at_home = !self.tabs[index].private && pages::is_page(&self.tabs[index].shared.url(), "home");
        if !at_home || id != self.active {
            return false;
        }
        let Some(warm) = self.warm.take_if(|w| w.url == url && w.tab.view.is_some()) else { return false };
        let mut tab = warm.tab;
        tab.was = Some(id);
        if let Some(view) = &tab.view {
            platform::set_muted(&platform::raw(view), false);
        }
        self.active = tab.id;
        self.profile.visit(&tab.shared.url(), if tab.loaded { &tab.title } else { "" });
        let new = tab.id;
        let old = std::mem::replace(&mut self.tabs[index], tab);
        self.reveal(new);
        drop(old);
        self.dirty = true;
        self.save_session();
        true
    }

    // --- Blocker in der Engine -------------------------------------------------------

    /// Gibt dem Blocker in der Engine die Einstellungen und lässt ihn beweisen, dass er wirkt.
    fn connect_blocker(&self) {
        if self.blocker.is_some() && self.bar_ready {
            let _ = self.bar.evaluate_script(&format!("transit.blocker({})", self.shield.extension_config()));
        }
    }

    fn blocker_answered(&mut self, working: bool) {
        if working && let Some(revision) = &self.blocker {
            platform::drop_old_blockers(revision, &self.bar);
        }
        if working == self.engine_blocks {
            return;
        }
        self.engine_blocks = working;
        for tab in self.tabs.iter().chain(&self.side).chain(self.warm.as_ref().map(|w| &w.tab)).filter(|t| !t.private) {
            if let Some(view) = &tab.view {
                platform::check_requests(&platform::raw(view), !working);
            }
        }
        self.dirty = true;
        self.refresh_settings_pages();
    }

    fn navigate(&mut self, id: u32, url: String) {
        self.wish = None;
        if self.adopt_warm(id, &url) {
            return;
        }
        if let Some(tab) = self.tab(id) {
            tab.pending = Some(url);
            self.wake(id);
            if id == self.active
                && let Some(view) = self.view()
            {
                let _ = view.focus();
            }
        }
    }

    fn build_page(
        &mut self,
        id: u32,
        shared: Arc<TabShared>,
        scripts: platform::Scripts,
        private: bool,
    ) -> wry::Result<WebView> {
        let send = |p: &EventLoopProxy<Ev>| {
            let p = p.clone();
            move |ev| {
                let _ = p.send_event(ev);
            }
        };
        let raw: std::rc::Rc<std::cell::OnceCell<platform::Raw>> = Default::default();

        let message = send(&self.proxy);
        let title = send(&self.proxy);
        let load = send(&self.proxy);
        let navigate = send(&self.proxy);
        let popup = send(&self.proxy);

        let builder = if private {
            WebViewBuilder::new().with_incognito(true)
        } else {
            WebViewBuilder::new_with_web_context(&mut self.context)
        };
        let builder = builder
            .with_background_color(GROUND)
            .with_visible(false)
            .with_focused(false)
            .with_devtools(true)
            .with_hotkeys_zoom(true)
            .with_back_forward_navigation_gestures(true)
            .with_ipc_handler(move |r| message(Ev::Message(Pane::Tab(id), r.uri().to_string(), r.into_body())))
            .with_document_title_changed_handler(move |t| title(Ev::Title(id, t)))
            .with_on_page_load_handler({
                let shared = shared.clone();
                move |event, url| match event {
                    PageLoadEvent::Started => {
                        shared.set_url(&url);
                        shared.set_target(None);
                        load(Ev::Started(id, url));
                    }
                    PageLoadEvent::Finished => load(Ev::Finished(id, url)),
                }
            })
            .with_navigation_handler({
                let (shared, shield, raw) = (shared.clone(), self.shield.clone(), raw.clone());
                let scripts = scripts.clone();
                move |url| {
                    if !url.starts_with("http") || pages::is_internal(&url) {
                        shared.set_target(None);
                        return true;
                    }
                    if !shared.is_allowed(&url)
                        && shield.check(&url, &url, &url, "document", "GET") != Verdict::Allow
                    {
                        navigate(Ev::BlockedPage(id, url));
                        return false;
                    }
                    // Unter Linux kommen hier auch Frames an, die nicht umgeleitet werden dürfen.
                    if !platform::INSTANT_SCRIPTS
                        && let Some(better) = shield.improve(&url, !shared.may_upgrade(&url))
                    {
                        navigate(Ev::Prepare(id, better));
                        return false;
                    }
                    if let Some(web) = raw.get() {
                        if let Some(key) = shield.site_key(&url).filter(|k| !scripts.has_site(k)) {
                            if !platform::INSTANT_SCRIPTS {
                                // Erst das Skript, dann die Seite: sonst liefe es womöglich zu spät.
                                navigate(Ev::Prepare(id, url));
                                return false;
                            }
                            if let Some(code) = shield.site_script(key) {
                                scripts.add_site(web, key, &code);
                            }
                        }
                        scripts.set_late(web, shield.late_script(&url));
                        platform::apply_rules(web, shield.active_for(&url));
                    }
                    // Unter Linux kommen hier auch Frames an; dort gilt weiter die angezeigte Seite.
                    if cfg!(windows) {
                        shared.set_target(Some(url));
                        shared.blocked.store(0, Ordering::Relaxed);
                        navigate(Ev::Loading(id));
                    }
                    true
                }
            })
            .with_new_window_req_handler({
                let (shared, shield) = (shared.clone(), self.shield.clone());
                move |url, features| {
                    let page = shared.url();
                    if url.starts_with("http") && shield.check(&url, &page, &page, "popup", "GET") != Verdict::Allow {
                        popup(Ev::BlockedPopup(url));
                        return NewWindowResponse::Deny;
                    }
                    if features.size.is_some() && needs_opener(&url, &page) {
                        return NewWindowResponse::Allow;
                    }
                    if url.starts_with("http") {
                        popup(Ev::OpenTab { url, opener: id });
                    }
                    NewWindowResponse::Deny
                }
            });
        let builder = with_pages(builder, private);

        let view = self.host.build(&self.window, builder, Pane::Tab(id))?;
        let web = platform::raw(&view);
        // Private Tabs haben ein eigenes Profil, in dem der Blocker der Engine nicht läuft.
        let check = private || !self.engine_blocks;
        let attached = platform::attach_common(&view, Pane::Tab(id), &self.proxy)
            .and_then(|()| platform::attach_tab(&view, id, &shared, &self.shield, &scripts, check, &self.proxy));
        if let Err(e) = attached {
            eprintln!("Ereignisse: {e}");
        }
        platform::set_passwords(&web, self.profile.settings.passwords);
        scripts.reset(&web, &self.shield.base_script());
        if id == SIDE {
            scripts.add_site(&web, "claude.ai", &self.shield.panel_script());
        }
        platform::apply_rules(&web, self.shield.config().enabled);
        let _ = raw.set(web);
        Ok(view)
    }

    fn close_tab(&mut self, id: u32) {
        if id == SIDE {
            return self.close_side();
        }
        let Some(i) = self.index(id) else { return };
        let tab = self.tabs.remove(i);
        let url = tab.address();
        if url.starts_with("http") && !tab.private && !pages::is_internal(&url) {
            self.closed.push(url);
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        if self.active == id && self.page_fullscreen {
            self.set_page_fullscreen(false);
        }
        pages::SNAPSHOTS.lock().unwrap().remove(&id);
        self.leaving.retain(|l| l.0 != id);
        self.park(tab);
        if self.tabs.is_empty() {
            if self.parked.is_empty() {
                self.quit = true;
            } else {
                self.open_tab(pages::url("home"), None, false);
            }
            return;
        }
        if self.active == id {
            self.select(self.tabs[i.min(self.tabs.len() - 1)].id);
        }
        self.dirty = true;
        self.save_session();
    }

    /// Verwirft einen Tab, oder hält ihn unsichtbar am Leben, bis seine Downloads fertig sind.
    fn park(&mut self, tab: Tab) {
        if !self.profile.downloads.busy(tab.id) {
            return;
        }
        if let Some(view) = &tab.view {
            let _ = view.set_visible(false);
            if tab.loaded {
                let _ = view.load_url("about:blank");
            }
            self.parked.push(tab);
        }
    }

    fn download_started(&mut self, item: Download) {
        let id = item.tab;
        self.profile.downloads.add(item);
        self.profile.save_downloads();
        self.dirty = true;
        // Ein Tab, der nur für den Download aufging, bliebe sonst leer stehen.
        if id != SIDE && self.tab(id).is_some_and(|t| !t.loaded) {
            self.close_tab(id);
        }
    }

    fn step_tab(&mut self, by: isize) {
        let n = self.tabs.len() as isize;
        let i = self.index(self.active).unwrap_or(0) as isize;
        self.select(self.tabs[(i + by).rem_euclid(n) as usize].id);
    }

    // --- Fläche ----------------------------------------------------------------

    fn edges(&self) -> (f64, f64) {
        let covering = self.window.is_maximized() || self.window.fullscreen().is_some();
        if covering { (0.0, 0.0) } else { EDGES }
    }

    /// Höhe der Leiste; mit Lesezeichen kommt eine Zeile dazu.
    fn bar_height(&self) -> f64 {
        let marks = &self.profile.bookmarks;
        let shown = self.profile.settings.bookmark_bar && !(marks.list.is_empty() && marks.folders.is_empty());
        if shown { BAR_HEIGHT + MARKS_HEIGHT } else { BAR_HEIGHT }
    }

    pub fn layout(&mut self) {
        let minimized = self.window.is_minimized();
        if minimized != self.minimized {
            self.minimized = minimized;
            for view in self.visible_views() {
                let _ = view.set_visible(!minimized);
                platform::set_idle(view, minimized);
            }
        }
        if minimized {
            return;
        }
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        let (side, top) = self.edges();
        let bar = if self.page_fullscreen { 0.0 } else { self.bar_height() };
        let width = (size.width - 2.0 * side).max(1.0);
        if !self.page_fullscreen {
            let _ = self.bar.set_bounds(rect(side, top, width, bar));
        }
        let height = (size.height - top - side - bar).max(1.0);
        let panel = match &self.side {
            Some(_) if !self.page_fullscreen => PANEL_WIDTH.min(width * 0.5),
            _ => 0.0,
        };
        let page = rect(side, top + bar, width - panel, height);
        self.page_bounds = page;
        // Das Standbild nur anpassen, während es zu sehen ist: GTK behält sonst die alte Höhe.
        let cover = self.cover.as_ref().filter(|_| self.cover_for.is_some());
        for view in [self.view(), cover].into_iter().flatten() {
            let _ = view.set_bounds(page);
        }
        if let Some(view) = self.side.as_ref().and_then(|t| t.view.as_ref()) {
            let _ = view.set_visible(panel > 0.0);
            // Ein Punkt Abstand wirkt als Trennlinie.
            let _ = view.set_bounds(rect(side + width - panel + 1.0, top + bar, (panel - 1.0).max(1.0), height));
        }
        if self.popup_visible {
            self.hide_popup();
        }
        self.dirty = true;
    }

    fn set_page_fullscreen(&mut self, on: bool) {
        self.page_fullscreen = on;
        let _ = self.bar.set_visible(!on);
        self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        self.layout();
    }

    fn hide_popup(&mut self) {
        if self.popup_request.take().is_some() || self.popup_visible {
            self.popup_visible = false;
            if let Some(popup) = &self.popup {
                let _ = popup.set_visible(false);
            }
            let _ = self.bar.evaluate_script("transit.popupClosed()");
        }
    }

    fn show_popup(&mut self, height: f64) {
        let (Some(req), Some(popup)) = (&self.popup_request, &self.popup) else { return };
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let (side, edge) = self.edges();
        let top = edge + if req.kind == "folder" { self.bar_height() } else { BAR_HEIGHT };
        let height = height.clamp(1.0, (size.height - top - side).max(1.0));
        let _ = popup.set_bounds(rect(side + req.left, top, req.width, height));
        let takes_focus = req.kind != "suggest" && !self.popup_visible;
        if !self.popup_visible {
            self.popup_visible = true;
            let _ = popup.set_visible(true);
            if self.profile.settings.animations {
                let _ = popup.evaluate_script("transit.enter()");
            }
        }
        platform::raise(popup);
        if takes_focus {
            let _ = popup.focus();
        }
    }

    pub fn restore_focus(&mut self) {
        let _ = match self.focus {
            Pane::Tab(SIDE) if self.side.is_some() => {
                self.tab(SIDE).and_then(|t| t.view.as_ref()).map(WebView::focus).transpose().map(|_| ())
            }
            Pane::Tab(_) => self.view().map(WebView::focus).transpose().map(|_| ()),
            _ => self.bar.focus(),
        };
    }

    // --- Ereignisse ------------------------------------------------------------

    pub fn handle(&mut self, event: Ev) {
        // Eine vorausgeladene Seite darf nichts tun, was der Nutzer bemerken würde.
        match &event {
            Ev::DownloadStarted(item) if self.is_warm(item.tab) => {
                platform::cancel_download(item.id);
                self.warm = None;
                return;
            }
            Ev::Failed(id, ..) | Ev::BlockedPage(id, _) | Ev::Trouble(id, _) | Ev::PageClosed(id) if self.is_warm(*id) => {
                self.warm = None;
                return;
            }
            Ev::OpenTab { opener, .. } if self.is_warm(*opener) => return,
            _ => {}
        }
        match event {
            Ev::Message(pane, from, body) => self.message(pane, &from, &body),
            Ev::Key(shortcut) => self.shortcut(shortcut),
            Ev::Focused(pane) => {
                if !matches!(pane, Pane::Popup | Pane::Cover) {
                    self.focus = pane;
                }
                if matches!(pane, Pane::Tab(_)) {
                    self.hide_popup();
                }
            }
            Ev::Title(id, title) => {
                let warm = self.is_warm(id);
                if let Some(tab) = self.tab(id) {
                    let url = tab.shared.url();
                    tab.title = tab_title(&title, &url);
                    if !title.is_empty() && id != SIDE && !warm && !tab.private && tab.failed.is_none() {
                        self.profile.visit(&url, &title);
                    }
                    self.dirty = true;
                }
            }
            Ev::Loading(id) => {
                if let Some(tab) = self.tab(id) {
                    tab.begin_loading();
                    let (target, opaque) = (tab.shared.request_page(), tab.opaque);
                    // Liegt die alte Seite noch offen auf dieser Farbe, erst beim Wechsel umfärben.
                    if opaque {
                        self.apply_tone(id, &target);
                    }
                    self.dirty = true;
                }
            }
            Ev::Url(id, url) => {
                let warm = self.is_warm(id);
                if id == SIDE {
                    if site_of(&url).is_some_and(|s| s == "claude.ai") {
                        self.side_url = url;
                    }
                } else if let Some(tab) = self.tab(id) {
                    if !tab.private && !warm {
                        self.profile.visit(&url, "");
                    }
                    self.dirty = true;
                }
            }
            Ev::Started(id, url) => {
                protocol!("started {id}");
                self.rested = false;
                if let Some(tab) = self.tab(id) {
                    tab.begin_loading();
                    if !pages::is_page(&url, "error") {
                        tab.failed = None;
                    }
                    (tab.video, tab.mini, tab.lang, tab.translated) = (false, false, None, None);
                    tab.opaque = pages::is_internal(&url);
                    tab.icon.clear();
                    if tab.opaque && !tab.private {
                        tab.icon = pages::url("logo.png");
                    }
                    tab.edited = false;
                    tab.loaded = true;
                    tab.exceptions.clear();
                    tab.title = tab_title("", &url);
                    self.apply_tone(id, &url);
                    self.dirty = true;
                }
            }
            Ev::Finished(id, url) => {
                protocol!("finished {id}");
                if let Some(tab) = self.tab(id) {
                    if tab.restarted.take().is_some_and(|target| target != url) {
                        return; // Ende der abgebrochenen Navigation, die neue läuft schon
                    }
                    tab.loading = false;
                    tab.shared.set_target(None);
                    self.dirty = true;
                    if self.cover_for.is_some_and(|c| c.0 == id) {
                        self.hide_cover();
                    }
                    if id == SIDE {
                        self.deliver();
                    }
                    self.save_session();
                    self.profile.save_history();
                    self.profile.save_tones();
                }
            }
            Ev::Blocked(id) => {
                if let Some(tab) = self.tab(id) {
                    tab.shared.reported.store(false, Ordering::Relaxed);
                }
                self.dirty |= id == self.active;
            }
            Ev::Prepare(id, url) => {
                protocol!("prepare {id}");
                if let Some(tab) = self.tab(id) {
                    tab.restarted = Some(url.clone());
                    tab.pending = Some(url);
                    self.load_pending(id);
                }
            }
            Ev::Trouble(id, crashed) => {
                let Some(tab) = self.tab(id) else { return };
                let again = tab.crashed.is_some_and(|at| at.elapsed() < Duration::from_secs(60));
                if crashed && !again {
                    tab.crashed = Some(Instant::now());
                    if let Some(view) = &tab.view {
                        let _ = view.reload();
                    }
                } else {
                    self.notify("Die Seite reagiert nicht · Neu laden", Act::Reload(id));
                }
            }
            Ev::EngineLost => {
                // Nicht in einer Schleife neu starten, falls es gleich beim Start passiert.
                if self.began.elapsed() > Duration::from_secs(30) {
                    self.restart = Some(Restart::default());
                }
                self.quit = true;
            }
            Ev::PageText(text) if text.is_empty() => {
                self.notify("Diese Seite lässt sich nicht auslesen", Act::None);
            }
            Ev::PageText(text) => {
                self.gift = Some(("text", format!("Seite aus meinem Browser:\n{text}\n\n")));
                self.deliver();
            }
            Ev::Screenshot(Some(picture)) => {
                self.gift = Some(("image", BASE64_STANDARD.encode(picture)));
                self.notify("Bild wird an Claude übergeben …", Act::None);
                self.deliver();
            }
            Ev::Snapshot(id, shot) => {
                if let (Some(shot), true) = (shot, self.index(id).is_some()) {
                    pages::SNAPSHOTS.lock().unwrap().insert(id, shot);
                }
                self.retire(id);
            }
            Ev::Screenshot(None) => self.notify("Das Bildschirmfoto hat nicht geklappt", Act::None),
            Ev::BlockedPage(id, url) => {
                let query: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
                self.navigate(id, pages::url(&format!("blocked?u={query}")));
            }
            Ev::BlockedPopup(url) => self.notify("Pop-up blockiert · Trotzdem öffnen", Act::Open(url)),
            Ev::OpenTab { url, opener } => {
                let background = self.tab(opener).is_some_and(|t| t.shared.take_background());
                self.open_tab(url, Some(opener), background);
            }
            Ev::PageFullscreen(id, on) => {
                if id == self.active && on != self.page_fullscreen {
                    self.set_page_fullscreen(on);
                }
            }
            Ev::PageClosed(id) => self.close_tab(id),
            Ev::DownloadStarted(item) => self.download_started(item),
            Ev::DownloadProgress(id, received, total) => {
                if let Some(d) = self.profile.downloads.get(id) {
                    (d.received, d.total) = (received, total);
                    self.dirty = true;
                }
            }
            Ev::Audio(id, on) => {
                if let Some(tab) = self.tab(id) {
                    tab.playing = on;
                    self.dirty = true;
                }
            }
            Ev::Failed(id, url, cause) => {
                protocol!("failed {id} {cause}");
                let Some(tab) = self.tab(id) else { return };
                let upgraded = url.starts_with("https://") && !tab.shared.may_upgrade(&url);
                let page = pages::error(&url, cause) + if upgraded { "&http=1" } else { "" };
                tab.failed = Some(url.clone());
                if let Some(view) = &tab.view {
                    let _ = view.set_background_color(GROUND);
                    let _ = view.load_url(&page);
                }
                // Eine Adresse, die nie geladen hat, gehört nicht in die Vorschläge.
                self.profile.history.retain(|v| v.url != url || !v.title.is_empty());
                self.dirty = true;
            }
            Ev::DownloadState(id, state, note, resumable) => {
                let text = match self.profile.downloads.update(id, state, note, resumable) {
                    Some(d) if state == State::Done => Some(format!("{} ist fertig", d.name)),
                    Some(d) if state == State::Failed => Some(format!("{}: {}", d.name, d.note)),
                    _ => None,
                };
                if let Some(text) = text {
                    self.notify(text, Act::Downloads);
                }
                let downloads = &self.profile.downloads;
                self.parked.retain(|t| downloads.busy(t.id));
                self.profile.save_downloads();
                self.dirty = true;
            }
            Ev::TileIcon(url, icon) => {
                if let Some(tile) = self.profile.tiles.iter_mut().find(|t| t.url == url) {
                    tile.icon = icon.clone();
                    self.profile.save_tiles();
                }
                // Lesezeichen stehen alle zugleich in der Leiste: große Symbole blieben im Speicher.
                let marks = &mut self.profile.bookmarks.list;
                if icon.len() < 40_000
                    && let Some(mark) = marks.iter_mut().find(|b| b.url == url)
                {
                    mark.icon = icon;
                    self.marks_changed();
                }
            }
            Ev::EngineReady(rules) => {
                self.blocker = Some(self.shield.revision());
                platform::install_blocker(&rules, &self.bar, &self.proxy);
                platform::install_rules(rules, &self.proxy);
                self.refresh_scripts();
                self.load_all_pending();
                self.tick();
                self.refresh_settings_pages();
            }
            Ev::BlockerInstalled(true) => self.connect_blocker(),
            Ev::BlockerInstalled(false) => self.blocker_answered(false),
            Ev::RulesReady => {
                self.rules_ready = true;
                for tab in self.tabs.iter().chain(&self.side) {
                    if let Some(view) = &tab.view {
                        platform::apply_rules(&platform::raw(view), self.shield.active_for(&tab.shared.url()));
                    }
                }
                self.load_all_pending();
            }
            Ev::Handover(lines) => {
                self.window.set_minimized(false);
                self.window.set_focus();
                for url in lines.iter().filter_map(|l| argument(l)) {
                    self.open_tab(url, None, false);
                }
            }
            Ev::ModelProgress(lang, part) => {
                self.model = Some((lang, part));
                self.refresh_translate_popup();
                self.dirty = true;
            }
            Ev::ModelReady(lang, result) => {
                self.model = None;
                let waiting: Vec<_> = self.tabs.iter().filter(|t| t.translated == Some(lang)).map(|t| t.id).collect();
                match result {
                    Ok(()) => waiting.into_iter().for_each(|id| self.run_translation(id)),
                    Err(e) => {
                        eprintln!("Sprachmodell: {e}");
                        for id in waiting {
                            if let Some(tab) = self.tab(id) {
                                (tab.translated, tab.keep) = (None, None);
                            }
                        }
                        self.notify(format!("{} konnte nicht geladen werden", translate::name(lang)), Act::None);
                    }
                }
                self.refresh_translate_popup();
                self.refresh_settings_pages();
                self.dirty = true;
            }
            Ev::UpdateChecked(result) => {
                self.update = match result {
                    Ok(Some(version)) => {
                        self.notify(format!("Transit {version} ist bereit · Neu starten"), Act::Restart);
                        Update::Ready(version)
                    }
                    Ok(None) => Update::Current,
                    Err(e) => {
                        eprintln!("Update: {e}");
                        Update::Failed
                    }
                };
                self.refresh_settings_pages();
            }
            Ev::FiltersUpdated(result) => {
                self.updating = false;
                match result {
                    Ok(()) => self.profile.settings.updated_at = profile::now(),
                    Err(e) => {
                        eprintln!("Filter: {e}");
                        // In einer Stunde erneut versuchen statt sofort wieder.
                        self.profile.settings.updated_at = profile::now().saturating_sub(UPDATE_EVERY - 3600);
                        self.notify("Filterlisten konnten nicht ganz aktualisiert werden", Act::None);
                    }
                }
                self.profile.save_settings();
                self.refresh_settings_pages();
            }
        }
    }

    fn shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::NewTab => self.open_tab(pages::url("home"), None, false),
            Shortcut::PrivateTab => self.open(pages::url("home"), None, false, true),
            Shortcut::FindTab => self.find_tab(),
            Shortcut::CloseTab if self.focus == Pane::Tab(SIDE) => self.close_side(),
            Shortcut::CloseTab => self.close_tab(self.active),
            Shortcut::Claude => self.toggle_side(),
            Shortcut::Screen => self.take_screenshot(),
            Shortcut::Downloads => self.show_downloads(),
            Shortcut::Reopen => {
                if let Some(url) = self.closed.pop() {
                    self.open_tab(url, None, false);
                }
            }
            Shortcut::NextTab => self.step_tab(1),
            Shortcut::PrevTab => self.step_tab(-1),
            Shortcut::Tab(n) => {
                if let Some(tab) = self.tabs.get(n) {
                    self.select(tab.id);
                }
            }
            Shortcut::LastTab => self.select(self.tabs[self.tabs.len() - 1].id),
            Shortcut::Address => self.focus_address = true,
            Shortcut::Reload => self.reload(),
            Shortcut::Back => self.history_step(false),
            Shortcut::Forward => self.history_step(true),
            Shortcut::Fullscreen => {
                let on = self.window.fullscreen().is_none();
                self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                self.layout();
            }
            Shortcut::Settings => self.open_settings(),
            Shortcut::Star => self.star(),
            Shortcut::History => self.open_page("history"),
            Shortcut::Bookmarks => self.open_page("bookmarks"),
            Shortcut::BookmarkBar => {
                let on = !self.profile.settings.bookmark_bar;
                self.set("bookmark_bar", &json!(on));
            }
            Shortcut::Mini => self.mini_player(),
            Shortcut::Home => self.navigate(self.active, pages::url("home")),
        }
    }

    fn reload(&mut self) {
        let active = self.active;
        if let Some(url) = self.tab(active).and_then(|t| t.failed.clone()) {
            return self.navigate(active, url);
        }
        if let Some(view) = self.view() {
            let _ = view.reload();
        }
    }

    fn history_step(&mut self, forward: bool) {
        // Hinter der Fehlerseite liegt der gescheiterte Versuch; der soll nicht noch einmal laden.
        if cfg!(windows) && !forward && self.active_tab().failed.is_some() {
            if let Some(view) = self.view() {
                let _ = view.evaluate_script("history.length > 2 ? history.go(-2) : history.back()");
            }
            return;
        }
        let Some(view) = self.view() else { return };
        // Eine vorausgeladene Seite kennt die Startseite nicht, von der aus sie geöffnet wurde.
        if !forward && self.active_tab().was.is_some() && !view.can_go_back().unwrap_or(false) {
            let id = self.active;
            if let Some(tab) = self.tab(id) {
                tab.was = None;
            }
            self.navigate(id, pages::url("home"));
            return;
        }
        let _ = if forward { view.go_forward() } else { view.go_back() };
    }

    /// Öffnet eine eingebaute Seite oder zeigt den Tab, in dem sie schon offen ist.
    fn open_page(&mut self, page: &str) {
        let open = self.tabs.iter().find(|t| pages::is_page(&t.address(), page)).map(|t| t.id);
        match open {
            Some(id) => self.select(id),
            None => self.open_tab(pages::url(page), Some(self.active), false),
        }
    }

    fn open_settings(&mut self) {
        self.open_page("settings");
    }

    // --- Mini-Player ----------------------------------------------------------------

    /// Holt das Video der Seite in ein kleines Fenster, das über allen anderen bleibt.
    fn mini_player(&mut self) {
        if !platform::HAS_MINI {
            return;
        }
        // Läuft schon eins, schließt der Knopf es, auch von einem anderen Tab aus.
        let id = self.tabs.iter().find(|t| t.mini).map_or(self.active, |t| t.id);
        let handle = self.shield.content_handle();
        if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
            platform::run_as_user(&platform::raw(view), &format!("{handle}&&{handle}.mini()"));
        }
    }

    // --- Übersetzen -------------------------------------------------------------------

    /// Stellt das Übersetzen eines Tabs an und lädt vorher, falls nötig, die Sprache.
    fn start_translation(&mut self, id: u32, from: &'static str) {
        let Some(tab) = self.tab(id) else { return };
        let site = site_of(&tab.shared.url());
        let again = tab.translated.is_some();
        tab.translated = Some(from);
        tab.keep = site.map(|s| (s, from));
        self.dirty = true;
        if again {
            self.stop_page_translation(id);
        }
        let dir = Profile::default_dir();
        if translate::is_ready(&dir, from) {
            return self.run_translation(id);
        }
        if self.model.is_some() {
            return; // läuft schon; die Tabs warten gemeinsam
        }
        self.model = Some((from, 0.0));
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let shown = std::cell::Cell::new(-1.0);
            let result = translate::download(&dir, from, &|part| {
                if part - shown.get() >= 0.01 {
                    shown.set(part);
                    let _ = proxy.send_event(Ev::ModelProgress(from, part));
                }
            });
            let _ = proxy.send_event(Ev::ModelReady(from, result));
        });
    }

    fn run_translation(&mut self, id: u32) {
        let script = self.shield.translate_script();
        let Some(tab) = self.tab(id) else { return };
        let Some(from) = tab.translated else { return };
        if !translate::is_ready(&Profile::default_dir(), from) {
            return self.start_translation(id, from); // inzwischen eine andere Sprache gewählt
        }
        if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
            let _ = view.evaluate_script(&script);
        }
    }

    fn stop_page_translation(&mut self, id: u32) {
        let handle = self.shield.translate_handle();
        if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
            let _ = view.evaluate_script(&format!("{handle}&&{handle}.stop()"));
        }
    }

    fn stop_translation(&mut self, id: u32) {
        self.stop_page_translation(id);
        if let Some(tab) = self.tab(id) {
            (tab.translated, tab.keep) = (None, None);
        }
        self.dirty = true;
    }

    fn translate_popup(&self) -> String {
        let tab = self.active_tab();
        let lang = tab.translated.or(tab.lang);
        let languages: Vec<_> = translate::languages().collect();
        format!("transit.translate({})", json!({
            "lang": lang, "languages": languages, "on": tab.translated.is_some(),
            "ready": lang.is_some_and(|l| translate::is_ready(&Profile::default_dir(), l)),
            "always": lang.is_some_and(|l| self.profile.settings.always_translate.iter().any(|a| a == l)),
            "loading": self.model.map(|m| m.1),
        }))
    }

    fn refresh_translate_popup(&self) {
        if let Some(popup) = &self.popup
            && self.popup_request.as_ref().is_some_and(|r| r.kind == "translate")
        {
            let _ = popup.evaluate_script(&self.translate_popup());
        }
    }

    // --- Neue Versionen ----------------------------------------------------------------

    fn check_update(&mut self) {
        self.update_checked = Some(Instant::now());
        if matches!(self.update, Update::Checking | Update::Ready(_)) {
            return;
        }
        self.update = Update::Checking;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let home = std::env::current_exe().ok().and_then(|e| e.parent().map(std::path::Path::to_path_buf));
            let result = home.ok_or_else(|| "kein Programmordner".to_string()).and_then(|h| update::prepare(&h));
            let _ = proxy.send_event(Ev::UpdateChecked(result));
        });
    }

    /// Richtet Transit auf dem PC ein und startet von dort neu. Mit `default` führt der neue
    /// Start gleich zur Windows-Seite für den Standardbrowser.
    fn install(&mut self, default: bool) {
        let was_installed = platform::is_installed();
        match platform::install() {
            Ok(_) if was_installed => {
                if default {
                    platform::choose_default();
                } else {
                    self.notify("Verknüpfungen erneuert", Act::None);
                }
                self.refresh_settings_pages();
            }
            Ok(exe) => {
                self.restart = Some(Restart { exe, args: default.then(|| "--standard".into()).into_iter().collect() });
                self.quit = true;
            }
            Err(e) => {
                eprintln!("Einrichten: {e}");
                self.notify(format!("Einrichten hat nicht geklappt: {e}"), Act::None);
            }
        }
    }

    // --- Claude-Seitenleiste -----------------------------------------------------

    fn toggle_side(&mut self) {
        if self.side.is_some() {
            return self.close_side();
        }
        self.side = Some(Tab::new(SIDE, self.side_url.clone()));
        self.wake(SIDE);
        self.layout();
        if let Some(view) = self.tab(SIDE).and_then(|t| t.view.as_ref()) {
            let _ = view.focus();
        }
        self.dirty = true;
    }

    /// Gibt den ganzen Speicher der Leiste frei; das Gespräch liegt bei Claude.
    fn close_side(&mut self) {
        self.gift = None;
        if let Some(tab) = self.side.take() {
            self.park(tab);
        }
        self.focus = Pane::Tab(self.active);
        self.layout();
        self.restore_focus();
        self.dirty = true;
    }

    /// Liest den Text der offenen Seite (oder die Markierung), um ihn Claude zu geben.
    fn read_page(&mut self) {
        if self.side.is_none() {
            self.toggle_side();
        }
        let web = self.active_tab().shared.url();
        if !web.starts_with("http") || pages::is_internal(&web) {
            return self.notify("Hier gibt es keine Seite zum Übergeben", Act::None);
        }
        let proxy = self.proxy.clone();
        let script = "(() => { const s = String(getSelection()).trim(); \
                      const t = s || (document.body ? document.body.innerText : ''); \
                      return document.title + '\\n' + location.href + '\\n\\n' + \
                      t.replace(/\\n{3,}/g, '\\n\\n').slice(0, 20000); })()";
        if let Some(view) = self.view() {
            let _ = view.evaluate_script_with_callback(script, move |json| {
                let text = serde_json::from_str::<String>(&json).unwrap_or_default();
                let _ = proxy.send_event(Ev::PageText(text));
            });
        }
    }

    /// Fotografiert die offene Seite für Claude. Geschieht nur auf Wunsch des Nutzers:
    /// über den Knopf, das Tastenkürzel oder "@bildschirm" in der Seitenleiste.
    fn take_screenshot(&mut self) {
        if self.side.is_none() {
            self.toggle_side();
        }
        let proxy = self.proxy.clone();
        if let Some(view) = self.view() {
            platform::capture(&platform::raw(view), move |picture| {
                let _ = proxy.send_event(Ev::Screenshot(picture));
            });
        }
    }

    /// Reicht Text oder Bild an die Leiste weiter, sobald dort Claude geladen ist.
    fn deliver(&mut self) {
        let Some(tab) = &self.side else { return };
        let ready = !tab.loading && site_of(&tab.shared.url()).as_deref() == Some("claude.ai");
        let Some(view) = tab.view.as_ref().filter(|_| ready) else { return };
        if let Some((kind, content)) = &self.gift {
            let panel = self.shield.panel_handle();
            let _ = view.evaluate_script(&format!("{panel}&&{panel}.give({},{})", json!(kind), json!(content)));
        }
    }

    fn delivered(&mut self, ok: bool) {
        let text = match self.gift.take() {
            _ if ok => None,
            Some(("text", content)) => {
                let copied = arboard::Clipboard::new().and_then(|mut c| c.set_text(content)).is_ok();
                copied.then_some("Seite kopiert · Mit Strg+V bei Claude einfügen")
            }
            _ => None,
        };
        if ok {
            self.notify("An Claude übergeben · Jetzt Frage dazu stellen", Act::None);
        } else {
            self.notify(text.unwrap_or("Claude hat das nicht angenommen. Bist du angemeldet?"), Act::None);
        }
        if let Some(view) = self.tab(SIDE).and_then(|t| t.view.as_ref()) {
            let _ = view.focus();
        }
    }

    /// Merkt die offene Seite als Lesezeichen und zeigt gleich, wo es liegt.
    fn star(&mut self) {
        let tab = self.active_tab();
        let (url, title, icon) = (tab.shared.url(), tab.title.clone(), tab.icon.clone());
        if !url.starts_with("http") || pages::is_internal(&url) {
            return;
        }
        if self.profile.bookmarks.find(&url).is_none() {
            self.profile.bookmarks.add(title, url.clone());
            self.fetch_tile_icon(url, icon);
            self.marks_changed();
        }
        let _ = self.bar.evaluate_script("transit.ask('bookmark')");
    }

    fn marks_changed(&mut self) {
        self.profile.save_bookmarks();
        self.marks_dirty = true;
        self.dirty = true;
        for tab in self.tabs.iter().filter(|t| pages::is_page(&t.shared.url(), "bookmarks")) {
            self.send_bookmarks(tab.id);
        }
    }

    fn send_bookmarks(&self, id: u32) {
        self.show(id, &format!("window.transit&&transit.bookmarks({})", json!(self.profile.bookmarks)));
    }

    fn send_history(&self, id: u32) {
        let mut list: Vec<_> = self.profile.history.iter().collect();
        list.sort_by_key(|v| std::cmp::Reverse(v.last));
        let data = json!({ "list": list, "on": self.profile.settings.history });
        self.show(id, &format!("window.transit&&transit.history({data})"));
    }

    /// Setzt oder entfernt die Kachel einer Seite auf der Startseite.
    fn set_tile(&mut self, url: &str, title: String, on: bool) {
        if on == self.profile.is_tile(url) {
            return;
        }
        if on {
            let icon = self.profile.bookmarks.find(url).map(|b| b.icon.clone()).unwrap_or_default();
            self.profile.tiles.push(Tile { title, url: url.into(), icon });
        } else {
            self.profile.tiles.retain(|t| t.url != url);
        }
        self.tiles_changed();
    }

    fn fetch_tile_icon(&self, tile: String, href: String) {
        if !href.starts_with("https://") {
            if href.starts_with("data:image/") {
                let _ = self.proxy.send_event(Ev::TileIcon(tile, href));
            }
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let Ok(mut response) = lists::agent().get(&href).call() else { return };
            let mime = response.body().mime_type().unwrap_or("").to_string();
            if !mime.starts_with("image/") {
                return;
            }
            if let Ok(data) = response.body_mut().with_config().limit(200_000).read_to_vec() {
                let icon = format!("data:{mime};base64,{}", BASE64_STANDARD.encode(data));
                let _ = proxy.send_event(Ev::TileIcon(tile, icon));
            }
        });
    }

    // --- Nachrichten aus den Ansichten --------------------------------------------

    fn message(&mut self, pane: Pane, from: &str, body: &str) {
        if pages::is_internal(from) {
            match serde_json::from_str::<Command>(body) {
                Ok(c) => self.command(pane, &c.cmd, &c.args),
                Err(e) => eprintln!("Befehl: {e}"),
            }
        } else if let Pane::Tab(id) = pane {
            // Ab hier spricht eine fremde Seite: nur Dinge, die ihr selbst dienen.
            if body.len() < 1_000_000
                && let Ok(message) = serde_json::from_str(body)
            {
                self.page_message(id, &message);
            }
        }
    }

    fn page_message(&mut self, id: u32, message: &Value) {
        let shield = self.shield.clone();
        let handle = shield.content_handle();
        let tab = if id == SIDE { self.side.as_mut() } else if self.is_warm(id) { self.warm.as_mut().map(|w| &mut w.tab) } else { self.tabs.iter_mut().find(|t| t.id == id) };
        let Some(tab) = tab else { return };
        let Some(view) = &tab.view else { return };
        let url = tab.shared.url();
        if id == SIDE && shield.is_own_message(message) {
            match message["t"].as_str() {
                Some("screen") => self.take_screenshot(),
                Some("given") => self.delivered(message["ok"] == true),
                _ => {}
            }
            return;
        }
        match message["t"].as_str() {
            Some("hello") => {
                let Some(c) = shield.cosmetics(&url) else { return };
                let late = shield.late_script(&url).unwrap_or_default();
                let _ = view.evaluate_script(&format!(
                    "{late}\n{handle}&&{handle}.rules({},{},{})",
                    json!(c.css), json!(c.procedural), c.generic
                ));
                tab.exceptions = c.exceptions;
            }
            Some("names") if shield.active_for(&url) => {
                let css = shield.generic_css(&strings(&message["c"]), &strings(&message["i"]), &tab.exceptions);
                if !css.is_empty() {
                    let _ = view.evaluate_script(&format!("{handle}&&{handle}.css({})", json!(css)));
                }
            }
            Some("edited") => tab.edited = message["on"] == true,
            Some(kind @ ("painted" | "tone")) => {
                let color = message["color"].as_array().map(|c| {
                    let part = |i: usize| c.get(i).and_then(Value::as_u64).unwrap_or(255).min(255) as u8;
                    (part(0), part(1), part(2))
                });
                tab.opaque = message["own"] == true;
                let private = tab.private;
                // Bis hierher lag die gemerkte Farbe der Website dahinter. Ohne eigenen
                // Hintergrund bliebe sie stehen, womöglich dunkel unter schwarzer Schrift.
                if !tab.opaque && let Some((r, g, b)) = color {
                    let _ = view.set_background_color((r, g, b, 255));
                }
                if kind == "painted" {
                    protocol!("painted {id}");
                    tab.painted = true;
                    tab.shared.upgrade_worked(&url);
                    self.dirty = true;
                    if self.cover_for.is_some_and(|c| c.0 == id) {
                        self.hide_cover();
                    }
                }
                if let (Some(color), Some(site), false) = (color, site_of(&url), private) {
                    self.profile.tones.insert(site, color);
                }
            }
            Some("background") => tab.shared.expect_background(),
            Some("video") => {
                (tab.video, tab.mini) = (message["on"] == true, message["mini"] == true);
                self.dirty = true;
            }
            Some("mini_failed") => {
                let text = match message["why"].as_str() {
                    Some("none") => "Hier läuft kein Video",
                    Some("NotSupportedError") => "Der Mini-Player wird auf diesem PC nicht unterstützt",
                    _ => "Dieses Video lässt keinen Mini-Player zu",
                };
                self.notify(text, Act::None);
            }
            Some("lang") => {
                let found = translate::detect(message["lang"].as_str().unwrap_or(""), message["sample"].as_str().unwrap_or(""));
                if tab.translated.is_some() || (found.is_none() && tab.lang.is_some()) {
                    return;
                }
                tab.lang = found;
                self.dirty = true;
                let Some(found) = found else { return };
                // Wer auf einer Website übersetzt, will das auch auf der nächsten Seite dort.
                let site = site_of(&url);
                let goes_on = tab.keep.as_ref().is_some_and(|(s, l)| Some(s) == site.as_ref() && *l == found);
                if goes_on || self.profile.settings.always_translate.iter().any(|a| a == found) {
                    self.start_translation(id, found);
                }
            }
            Some("tr") if id != SIDE => {
                let Some(from) = tab.translated else { return };
                let job = json!({ "tab": id, "run": message["run"], "seq": message["seq"],
                    "pairs": translate::pairs(from), "texts": strings(&message["texts"]) });
                let _ = self.bar.evaluate_script(&format!("transit.compute({job})"));
            }
            Some("icon") => {
                let href = message["href"].as_str().unwrap_or("");
                let ok = href.starts_with("https://") || href.starts_with("http://") || href.starts_with("data:image/");
                if !ok || href.len() > 200_000 {
                    return;
                }
                tab.icon = href.into();
                self.dirty = true;
                if tab.private {
                    return;
                }
                let site = site_of(&url);
                let tile = self.profile.tiles.iter().find(|t| t.icon.is_empty() && site_of(&t.url) == site);
                if let Some(tile) = tile {
                    self.fetch_tile_icon(tile.url.clone(), href.into());
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, pane: Pane, cmd: &str, args: &Value) {
        let text = |key: &str| args[key].as_str().unwrap_or("").to_string();
        let id = args["id"].as_u64().unwrap_or(0) as u32;
        let here = if let Pane::Tab(id) = pane { id } else { self.active };
        match cmd {
            "ready" if pane == Pane::Bar => {
                self.bar_ready = true;
                self.connect_blocker();
                self.dirty = true;
            }
            "ready" if pane == Pane::Popup => {
                self.popup_ready = true;
                if let (Some(script), Some(popup)) = (self.popup_script.take(), &self.popup) {
                    let _ = popup.evaluate_script(&script);
                }
            }
            "ready" if pane == Pane::Cover => self.cover_ready = true,
            "cover_ready" => self.show_cover(id),
            "blocker" if pane == Pane::Bar => self.blocker_answered(args["working"] == true),
            "warm" => self.warm_up(text("url")),
            "claude" => self.toggle_side(),
            "claude_page" => self.read_page(),
            "claude_screen" => self.take_screenshot(),
            "tab_popup" => self.tab_popup(id, args["left"].as_f64().unwrap_or(0.0)),
            "tab_action" => self.tab_action(id, &text("action")),
            "move_tab" => {
                let to = (args["to"].as_u64().unwrap_or(0) as usize).min(self.tabs.len() - 1);
                if let Some(from) = self.index(id).filter(|from| *from != to) {
                    let tab = self.tabs.remove(from);
                    self.tabs.insert(to, tab);
                    self.dirty = true;
                }
            }
            "insecure" => {
                let url = text("url");
                if let (Some(tab), Some(rest)) = (self.tab(here), url.strip_prefix("https://")) {
                    tab.shared.allow_http(&url);
                    self.navigate(here, format!("http://{rest}"));
                }
            }
            "retry" => self.reload(),
            "download" => self.download_action(args["file"].as_u64().unwrap_or(0), &text("action")),
            "new_tab" => self.open_tab(pages::url("home"), None, false),
            "select_tab" => {
                self.hide_popup();
                self.select(id);
            }
            "close_tab" => self.close_tab(id),
            "go" => {
                self.hide_popup();
                let url = omnibox::resolve(&text("text"), &self.profile.settings.search_engine);
                if args["new_tab"] == true {
                    self.open_tab(url, Some(here), false);
                } else {
                    self.navigate(here, url);
                }
            }
            "back" => self.history_step(false),
            "forward" => self.history_step(true),
            "reload" => self.reload(),
            "stop" => {
                if let Some(view) = self.view() {
                    platform::stop(&platform::raw(view));
                }
                let active = self.active;
                if let Some(tab) = self.tab(active) {
                    tab.loading = false;
                }
                self.dirty = true;
            }
            "star" => self.star(),
            "mini" => self.mini_player(),
            "computed" if pane == Pane::Bar => {
                let handle = self.shield.translate_handle();
                if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
                    let _ = view.evaluate_script(&format!(
                        "{handle}&&{handle}.result({},{},{})",
                        args["run"], args["seq"], args["texts"]
                    ));
                }
            }
            "translate" => {
                let active = self.active;
                match translate::known(&text("lang")) {
                    Some(from) if args["on"] == true => self.start_translation(active, from),
                    _ => self.stop_translation(active),
                }
                if self.model.is_some() { self.refresh_translate_popup() } else { self.hide_popup() }
            }
            "translate_always" => {
                let lang = text("lang");
                let list = &mut self.profile.settings.always_translate;
                list.retain(|l| *l != lang);
                if args["on"] == true && translate::known(&lang).is_some() {
                    list.push(lang);
                }
                self.profile.save_settings();
                self.refresh_settings_pages();
            }
            "translate_forget" => {
                translate::forget(&Profile::default_dir());
                self.refresh_settings_pages();
            }
            "history" => self.send_history(here),
            "history_forget" => {
                let since = args["hours"].as_u64().map(|h| profile::now().saturating_sub(h * 3600));
                let since = if args["all"] == true { Some(0) } else { since };
                let urls = strings(&args["urls"]);
                if since.is_some() || !urls.is_empty() {
                    self.profile.forget(&urls, since);
                }
                self.send_history(here);
            }
            "bookmarks" => self.send_bookmarks(here),
            "bookmark_save" => {
                let title = Some(text("title").trim().to_string()).filter(|t| !t.is_empty());
                let Some(url) = omnibox::as_url(&text("url")) else {
                    return self.notify("Das ist keine gültige Adresse", Act::None);
                };
                let title = title.unwrap_or_else(|| tab_title("", &url));
                let key = match args["id"].as_u64() {
                    Some(key) => key,
                    None => self.profile.bookmarks.add(title.clone(), url.clone()),
                };
                self.profile.bookmarks.change(key, title.clone(), url.clone(), text("folder").trim().into());
                if let Some(on) = args["tile"].as_bool() {
                    self.set_tile(&url, title, on);
                }
                self.marks_changed();
            }
            "bookmark_remove" => {
                let key = args["id"].as_u64();
                self.profile.bookmarks.list.retain(|b| Some(b.id) != key);
                if pane == Pane::Popup {
                    self.hide_popup();
                }
                self.marks_changed();
            }
            "bookmark_step" => {
                self.profile.bookmarks.step(args["id"].as_u64().unwrap_or(0), args["up"] == true);
                self.marks_changed();
            }
            "folder_rename" => {
                self.profile.bookmarks.rename_folder(&text("old"), text("new").trim());
                self.marks_changed();
            }
            "folder_remove" => {
                self.profile.bookmarks.remove_folder(&text("name"));
                self.marks_changed();
            }
            "folder_popup" => {
                let ids: Vec<u64> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                let list: Vec<_> = ids.iter().filter_map(|id| self.profile.bookmarks.list.iter().find(|b| b.id == *id)).collect();
                let script = format!("transit.folder({})", json!(list));
                self.request_popup("folder", args["left"].as_f64().unwrap_or(0.0), 280.0, &script);
            }
            "update_check" => {
                self.check_update();
                self.refresh_settings_pages();
            }
            "update_restart" => self.act(Act::Restart),
            "install" => self.install(args["default"] == true),
            "window" => match args["action"].as_str() {
                Some("drag") => {
                    self.hide_popup();
                    let _ = self.window.drag_window();
                }
                Some("min") => self.window.set_minimized(true),
                Some("max") => self.window.set_maximized(!self.window.is_maximized()),
                Some("close") => self.request_quit(),
                _ => {}
            },
            "suggest" => self.suggest(&text("text"), args),
            "popup" => self.open_popup(&text("kind"), args["right"].as_f64().unwrap_or(0.0)),
            "popup_size" => self.show_popup(args["height"].as_f64().unwrap_or(0.0)),
            "popup_pick" => {
                if let Some(popup) = &self.popup {
                    let _ = popup.evaluate_script(&format!("transit.pick({})", args["index"]));
                }
            }
            "popup_hide" => {
                self.hide_popup();
                if pane == Pane::Popup {
                    self.restore_focus();
                }
            }
            "menu" => {
                self.hide_popup();
                match args["action"].as_str() {
                    Some("new_tab") => self.shortcut(Shortcut::NewTab),
                    Some("reopen") => self.shortcut(Shortcut::Reopen),
                    Some("fullscreen") => self.shortcut(Shortcut::Fullscreen),
                    Some("settings") => self.open_settings(),
                    Some("claude") => self.toggle_side(),
                    Some("private") => self.shortcut(Shortcut::PrivateTab),
                    Some("find") => self.find_tab(),
                    Some("print") => {
                        let _ = self.view().map(WebView::print);
                    }
                    Some("free") => {
                        let n = self.unload(Duration::ZERO, usize::MAX);
                        self.notify(
                            match n {
                                0 => "Kein Tab, der sich entladen ließe".to_string(),
                                1 => "1 Tab entladen".to_string(),
                                n => format!("{n} Tabs entladen"),
                            },
                            Act::None,
                        );
                    }
                    Some("downloads") => self.show_downloads(),
                    Some("history") => self.open_page("history"),
                    Some("bookmarks") => self.open_page("bookmarks"),
                    Some("translate") => {
                        let _ = self.bar.evaluate_script("transit.ask('translate')");
                    }
                    Some("quit") => self.request_quit(),
                    _ => {}
                }
            }
            "site_shield" => {
                if let Some(site) = site_of(&self.active_tab().shared.url()) {
                    let list = &mut self.profile.settings.exceptions;
                    if args["on"] == true {
                        // Die Ausnahme kann auch für die übergeordnete Domain eingetragen sein.
                        list.retain(|e| site != *e && !site.ends_with(&format!(".{e}")));
                    } else if !list.contains(&site) {
                        list.push(site);
                    }
                    self.hide_popup();
                    self.shield_changed();
                    self.reload();
                }
            }
            "exception_remove" => {
                let site = text("site");
                self.profile.settings.exceptions.retain(|e| *e != site);
                self.shield_changed();
            }
            "notice" => {
                if let Some(notice) = self.notice.take() {
                    self.act(notice.act);
                }
                self.dirty = true;
            }
            "proceed" => {
                let url = text("url");
                if url.starts_with("http") {
                    if let Some(tab) = self.tab(here) {
                        tab.shared.allow(&url);
                    }
                    self.navigate(here, url);
                }
            }
            "home" => self.send_home(here),
            "settings" => self.send_settings(here),
            "tile_save" => {
                let Some(url) = omnibox::as_url(&text("url")) else {
                    return self.notify("Das ist keine gültige Adresse", Act::None);
                };
                let title = Some(text("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| tab_title("", &url));
                let tiles = &mut self.profile.tiles;
                match args["old"].as_str().and_then(|old| tiles.iter_mut().find(|t| t.url == old)) {
                    Some(tile) => {
                        if tile.url != url {
                            tile.icon.clear();
                        }
                        (tile.title, tile.url) = (title, url);
                    }
                    None => tiles.push(Tile { title, url, icon: String::new() }),
                }
                self.tiles_changed();
            }
            "tile_remove" => {
                let url = text("url");
                self.profile.tiles.retain(|t| t.url != url);
                self.tiles_changed();
            }
            "set_image" => {
                let data = BASE64_STANDARD.decode(args["data"].as_str().unwrap_or("")).unwrap_or_default();
                // Die Einstellungsseite liefert immer ein verkleinertes JPEG.
                let saved = data.starts_with(&[0xFF, 0xD8, 0xFF])
                    && lists::write_atomic(&pages::background_file(), &data).is_ok();
                if saved {
                    self.set("background", &json!("image"));
                } else {
                    self.notify("Das Bild konnte nicht übernommen werden", Act::None);
                }
            }
            "set" => self.set(&text("key"), &args["value"]),
            "update_filters" => {
                self.update_filters(true);
                self.refresh_settings_pages();
            }
            "clear_data" => {
                self.profile.history.clear();
                self.profile.save_history();
                self.profile.tones.clear();
                self.profile.save_tones();
                self.profile.downloads.clear();
                self.profile.save_downloads();
                self.closed.clear();
                let done = self.view().map(WebView::clear_all_browsing_data);
                self.notify(
                    if matches!(done, Some(Ok(()))) { "Browserdaten gelöscht" } else { "Löschen fehlgeschlagen" },
                    Act::None,
                );
            }
            _ => {}
        }
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::Open(url) => self.open_tab(url, Some(self.active), false),
            Act::Reload(id) => {
                if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
                    let _ = view.reload();
                }
            }
            Act::Downloads => self.show_downloads(),
            Act::Restart => {
                self.restart = Some(Restart::default());
                self.request_quit();
                if !self.quit {
                    self.restart = None; // ein Download läuft noch
                }
            }
            Act::None => {}
        }
    }

    fn set(&mut self, key: &str, value: &Value) {
        // Über JSON gehen: unbekannte Schlüssel und falsche Typen ändern dann nichts.
        let Ok(mut all) = serde_json::to_value(&self.profile.settings) else { return };
        if all.get(key).is_none() || key == "exceptions" || key == "updated_at" {
            return;
        }
        all[key] = value.clone();
        let Ok(settings) = serde_json::from_value(all) else { return };
        self.profile.settings = settings;
        self.profile.save_settings();
        match key {
            "shield" | "twitch" | "https" | "clean_links" => self.shield_changed(),
            "bookmark_bar" => {
                self.marks_dirty = true;
                self.layout();
            }
            "translate" => self.shield_changed(),
            "updates" if value == true => self.check_update(),
            "preload" => {
                self.warm = None;
                self.shield_changed();
            }
            "speed" => self.notify("Gilt ab dem nächsten Start von Transit", Act::None),
            "tracking" | "own_rules" => {
                self.shield_changed();
                let _ = self.jobs.send(Job::Rebuild);
            }
            "cookies" => {
                self.shield_changed();
                let settings = &self.profile.settings;
                if lists::sources(settings.tracking, settings.cookies).all(|s| s.is_available(self.shield.dir())) {
                    let _ = self.jobs.send(Job::Rebuild);
                } else {
                    self.update_filters(false);
                }
            }
            "twitch_updates" if value == true => self.update_filters(true),
            "history" if value == false => {
                self.profile.history.clear();
                self.profile.save_history();
            }
            "passwords" => {
                for view in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
                    platform::set_passwords(&platform::raw(view), value == true);
                }
            }
            "background" | "show_tiles" => self.refresh_home_pages(),
            "animations" => {
                self.shield_changed();
                self.refresh_home_pages();
                if value == false {
                    self.hide_cover();
                    self.cover = None;
                    self.cover_ready = false;
                    pages::SNAPSHOTS.lock().unwrap().clear();
                }
            }
            _ => {}
        }
        self.refresh_settings_pages();
    }

    fn shield_changed(&mut self) {
        self.profile.save_settings();
        self.shield.set_config(self.profile.settings.shield_config());
        self.connect_blocker();
        self.refresh_scripts();
        self.refresh_settings_pages();
        self.dirty = true;
    }

    fn tiles_changed(&mut self) {
        self.profile.save_tiles();
        self.refresh_home_pages();
        self.dirty = true;
    }

    fn refresh_scripts(&mut self) {
        // Angehaltene Seiten erst aufwecken: auf ihre Antwort würde sonst vergeblich gewartet.
        for tab in self.tabs.iter_mut().filter(|t| t.suspended) {
            tab.suspended = false;
            tab.used = Instant::now();
            if let Some(view) = &tab.view {
                platform::set_idle(view, false);
            }
        }
        let base = self.shield.base_script();
        for tab in self.tabs.iter().chain(&self.side) {
            let Some(view) = &tab.view else { continue };
            let web = platform::raw(view);
            tab.scripts.reset(&web, &base);
            if tab.id == SIDE {
                tab.scripts.add_site(&web, "claude.ai", &self.shield.panel_script());
            }
            // Für die offene Seite gleich wieder bereitstellen, damit Neuladen genügt.
            if let Some(key) = self.shield.site_key(&tab.shared.url())
                && let Some(code) = self.shield.site_script(key)
            {
                tab.scripts.add_site(&web, key, &code);
            }
        }
    }

    // --- Ausgaben an die Ansichten -------------------------------------------------

    /// Merkt sich, wo die Auswahl erscheinen soll. Sichtbar wird sie, sobald ihr Inhalt
    /// die nötige Höhe gemeldet hat; dafür muss die Breite vorher stimmen.
    fn request_popup(&mut self, kind: &str, left: f64, width: f64, script: &str) {
        if self.popup.is_none() {
            let bounds = rect(left, BAR_HEIGHT, width, BAR_HEIGHT);
            let built = build_ui(&self.host, &self.window, &mut self.context, &self.proxy, Pane::Popup, bounds);
            self.popup = built.inspect_err(|e| eprintln!("Auswahl: {e}")).ok();
            self.popup_ready = false;
        }
        let Some(popup) = &self.popup else { return };
        if !self.popup_visible {
            let _ = popup.set_bounds(rect(left, BAR_HEIGHT, width, BAR_HEIGHT));
        }
        self.popup_request = Some(PopupRequest { kind: kind.into(), left, width });
        if self.popup_ready {
            let _ = popup.evaluate_script(script);
        } else {
            self.popup_script = Some(script.into());
        }
    }

    fn suggest(&mut self, input: &str, args: &Value) {
        let mut items = omnibox::suggest(input, &self.profile);
        // Nur beim Weitertippen ergänzen, nicht beim Löschen.
        let complete = if args["typed"] == true { omnibox::complete(input, &self.profile) } else { None };
        // Steht fest, wohin es geht, darf die Seite schon laden.
        let known = complete.as_ref().map(|c| c.1.clone()).or_else(|| {
            let url = omnibox::as_url(input)?;
            let site = site_of(&url)?;
            let seen = self.profile.tiles.iter().map(|t| &t.url).chain(self.profile.history.iter().map(|v| &v.url));
            seen.into_iter().any(|u| site_of(u).as_ref() == Some(&site)).then_some(url)
        });
        self.wish = known.map(|url| (url, Instant::now()));
        if let Some((text, go)) = &complete {
            // Was Enter öffnet, steht auch in der Liste oben.
            items.retain(|i| i.go != *go);
            items.insert(0, omnibox::Suggestion {
                kind: "open",
                title: text.clone(),
                detail: "Öffnen".into(),
                go: go.clone(),
            });
        }
        let _ = self.bar.evaluate_script(&format!(
            "transit.suggestions({},{},{})",
            json!(input), json!(items), json!(complete)
        ));
        if items.is_empty() {
            return self.hide_popup();
        }
        let (left, right) = (args["left"].as_f64().unwrap_or(0.0), args["right"].as_f64().unwrap_or(400.0));
        let script = format!("transit.suggest({})", json!(items));
        self.request_popup("suggest", left, (right - left).max(200.0), &script);
    }

    fn open_popup(&mut self, kind: &str, right: f64) {
        let width: f64 = match kind {
            "downloads" => 380.0,
            "menu" => 330.0,
            _ => 300.0,
        };
        let script = match kind {
            "menu" => format!("transit.menu({})", json!(self.memory())),
            "downloads" => {
                self.profile.downloads.fresh = false;
                self.dirty = true;
                self.downloads_script()
            }
            "translate" => self.translate_popup(),
            "bookmark" => {
                let url = self.active_tab().shared.url();
                let Some(mark) = self.profile.bookmarks.find(&url) else { return };
                format!("transit.bookmark({})", json!({ "mark": mark, "folders": self.profile.bookmarks.folders,
                    "tile": self.profile.is_tile(&url) }))
            }
            "shield" => {
                let tab = self.active_tab();
                let url = tab.shared.url();
                let counted = platform::COUNTS_REQUESTS && (tab.private || !self.engine_blocks);
                let count = counted.then(|| tab.shared.blocked.load(Ordering::Relaxed));
                format!("transit.shield({})", json!({
                    "site": site_of(&url).filter(|_| !pages::is_internal(&url)),
                    "on": self.shield.active_for(&url),
                    "master": self.profile.settings.shield,
                    "count": count,
                }))
            }
            _ => return,
        };
        self.request_popup(kind, (right - width).max(0.0), width, &script);
    }

    /// Menü eines Tabs in der Leiste.
    fn tab_popup(&mut self, id: u32, left: f64) {
        let Some(index) = self.index(id) else { return };
        let tab = &self.tabs[index];
        let data = json!({
            "id": id, "muted": tab.muted, "web": tab.address().starts_with("http") && !pages::is_internal(&tab.address()),
            "others": self.tabs.len() > 1, "right": index + 1 < self.tabs.len(),
        });
        self.request_popup("tab", left, 250.0, &format!("transit.tab({data})"));
    }

    fn tab_action(&mut self, id: u32, action: &str) {
        self.hide_popup();
        let Some(index) = self.index(id) else { return };
        match action {
            "reload" => {
                self.select(id);
                self.reload();
            }
            "duplicate" => self.open_tab(self.tabs[index].address(), Some(id), false),
            "mute" => {
                let tab = &mut self.tabs[index];
                tab.muted = !tab.muted;
                if let Some(view) = &tab.view {
                    platform::set_muted(&platform::raw(view), tab.muted);
                }
                self.dirty = true;
            }
            "close" => self.close_tab(id),
            "others" | "right" => {
                let gone: Vec<_> = self
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| if action == "right" { *i > index } else { t.id != id })
                    .map(|(_, t)| t.id)
                    .collect();
                self.select(id);
                gone.into_iter().for_each(|id| self.close_tab(id));
            }
            _ => {}
        }
    }

    /// Offene Tabs nach Titel oder Adresse durchsuchen.
    fn find_tab(&mut self) {
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .map(|t| {
                json!({ "id": t.id, "title": t.title, "icon": t.icon, "asleep": t.view.is_none(),
                    "url": pages::display(&t.address()), "on": t.id == self.active })
            })
            .collect();
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let _ = self.bar.evaluate_script("transit.popupOpened('find')");
        self.request_popup("find", ((size.width - 460.0) / 2.0).max(0.0), 460.0, &format!("transit.find({})", json!(tabs)));
    }

    fn show_downloads(&mut self) {
        // Unter dem Knopf: rechts davon liegen nur noch Claude und Menü.
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let right = size.width - 2.0 * self.edges().0 - 8.0;
        let _ = self.bar.evaluate_script("transit.popupOpened('downloads')");
        self.open_popup("downloads", right);
    }

    fn downloads_script(&self) -> String {
        let list: Vec<_> = self
            .profile
            .downloads
            .list
            .iter()
            .map(|d| {
                json!({ "id": d.id, "name": d.name, "site": d.site, "received": d.received, "total": d.total,
                    "state": d.state, "note": d.note, "at": d.at,
                    "resumable": d.resumable, "pausable": platform::CAN_PAUSE, "retry": !d.url.is_empty(),
                    "gone": d.state == State::Done && !d.path.exists() })
            })
            .collect();
        format!("transit.downloads({})", json!(list))
    }

    fn download_action(&mut self, id: u64, action: &str) {
        if action == "clear" {
            self.profile.downloads.clear();
        } else if action == "folder" {
            let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_default();
            return platform::open_file(&dir);
        }
        if let Some(d) = self.profile.downloads.get(id).cloned() {
            match action {
                "open" if d.state == State::Done => return platform::open_file(&d.path),
                "reveal" if d.state == State::Done => return platform::show_in_folder(&d.path),
                "cancel" => return platform::cancel_download(id),
                "pause" => return platform::pause_download(id),
                "resume" if d.resumable => return platform::resume_download(id),
                "retry" if !d.running() && d.url.starts_with("http") => {
                    self.profile.downloads.list.retain(|x| x.id != id);
                    if let Some(view) = self.view() {
                        let _ = view.load_url(&d.url);
                    }
                }
                "check" => {
                    self.hide_popup();
                    let tab = self.tabs.iter().find(|t| t.id == d.tab).unwrap_or(self.active_tab());
                    if let Some(view) = &tab.view {
                        platform::show_download_check(&platform::raw(view));
                    }
                    return;
                }
                "remove" if !d.running() => {
                    platform::cancel_download(id);
                    self.profile.downloads.list.retain(|x| x.id != id);
                }
                _ => {}
            }
        }
        self.profile.save_downloads();
        self.dirty = true;
    }

    fn show(&self, id: u32, script: &str) {
        let tab = self.tabs.iter().find(|t| t.id == id);
        if let Some(tab) = tab.filter(|t| pages::is_internal(&t.shared.url()))
            && let Some(view) = &tab.view
        {
            let _ = view.evaluate_script(script);
        }
    }

    fn send_home(&self, id: u32) {
        let s = &self.profile.settings;
        let data = json!({ "tiles": self.profile.tiles, "background": s.background, "show_tiles": s.show_tiles, "animated": s.animations,
            "private": self.tabs.iter().any(|t| t.id == id && t.private) });
        self.show(id, &format!("window.transit&&transit.home&&transit.home({data})"));
    }

    fn send_settings(&self, id: u32) {
        let s = &self.profile.settings;
        let age = profile::now().saturating_sub(s.updated_at);
        let when = match age {
            _ if s.updated_at == 0 => "Eingebauter Stand".to_string(),
            0..120 => "Gerade aktualisiert".to_string(),
            120..7200 => format!("Vor {} Minuten aktualisiert", age / 60),
            7200..172_800 => format!("Vor {} Stunden aktualisiert", age / 3600),
            _ => format!("Vor {} Tagen aktualisiert", age / 86_400),
        };
        // Daran lässt sich ablesen, ob der Blocker in der Engine auf diesem PC läuft.
        let mode = match (platform::COUNTS_REQUESTS, self.engine_blocks) {
            (true, true) => " · Schnellmodus aktiv",
            (true, false) => " · Schnellmodus nicht aktiv",
            _ => "",
        };
        let version = env!("CARGO_PKG_VERSION");
        let (news, ready) = match &self.update {
            Update::Unknown => (format!("Version {version}"), false),
            Update::Checking => (format!("Version {version} · Suche läuft …"), false),
            Update::Current => (format!("Version {version} ist aktuell"), false),
            Update::Ready(new) => (format!("Version {new} ist geladen und startet beim nächsten Mal"), true),
            Update::Failed => (format!("Version {version} · Suche hat nicht geklappt"), false),
        };
        let always: Vec<_> = s.always_translate.iter().map(|l| (l, translate::name(l))).collect();
        let engines: Vec<_> = omnibox::ENGINES.iter().map(|e| (e.0, e.1)).collect();
        let data = json!({
            "settings": s,
            "engines": engines,
            "updating": self.updating,
            "has_passwords": platform::HAS_PASSWORDS,
            "can_install": platform::CAN_INSTALL,
            "installed": platform::is_installed(),
            "is_default": platform::is_default(),
            "news": news,
            "update_ready": ready,
            "always": always,
            "languages_mb": translate::stored(&Profile::default_dir()),
            "filter_info": format!("{when} · Twitch-Skript {}{mode}", self.shield.twitch_version()),
            "about": format!("Transit {} · Freie Software unter GPL-3.0", env!("CARGO_PKG_VERSION")),
        });
        self.show(id, &format!("window.transit&&transit.settings&&transit.settings({data})"));
    }

    fn refresh_settings_pages(&self) {
        for tab in self.tabs.iter().filter(|t| pages::is_page(&t.shared.url(), "settings")) {
            self.send_settings(tab.id);
        }
    }

    fn refresh_home_pages(&self) {
        for tab in self.tabs.iter().filter(|t| pages::is_page(&t.shared.url(), "home")) {
            self.send_home(tab.id);
        }
    }

    /// Überträgt den Zustand in die Leiste, höchstens einmal je Runde der Hauptschleife.
    pub fn push_state(&mut self) {
        if !self.bar_ready || self.tabs.is_empty() {
            return;
        }
        if self.dirty && self.pushed.elapsed() >= PUSH_EVERY {
            self.dirty = false;
            self.pushed = Instant::now();
            let tab = self.active_tab();
            let url = tab.address();
            let view = tab.view.as_ref();
            let web = !pages::is_internal(&url) && url.starts_with("http");
            let tabs: Vec<_> = self
                .tabs
                .iter()
                .map(|t| json!({ "id": t.id, "title": t.title, "icon": t.icon, "loading": t.loading && !t.painted, "asleep": t.view.is_none(), "was": t.was,
                    "private": t.private, "muted": t.muted, "playing": t.playing }))
                .collect();
            let state = json!({
                "tabs": tabs,
                "active": self.active,
                "url": pages::display(&url),
                "site": web,
                "back": view.is_some_and(|v| tab.was.is_some() || v.can_go_back().unwrap_or(false)),
                "forward": view.is_some_and(|v| v.can_go_forward().unwrap_or(false)),
                "loading": tab.loading,
                "waiting": (tab.loading && !tab.painted) || self.waking.is_some(),
                "animated": self.profile.settings.animations,
                "starred": web && self.profile.bookmarks.find(&url).is_some(),
                "video": platform::HAS_MINI && (tab.video || self.tabs.iter().any(|t| t.mini)),
                "mini": self.tabs.iter().any(|t| t.mini),
                "lang": tab.lang.map(translate::name),
                "translated": tab.translated.is_some(),
                "translating": tab.translated.is_some() && self.model.is_some(),
                "shield": self.shield.active_for(&url),
                "blocked": tab.shared.blocked.load(Ordering::Relaxed),
                "claude": self.side.is_some(),
                "private": tab.private,
                "downloads": {
                    "active": self.profile.downloads.active(),
                    "progress": self.profile.downloads.progress(),
                    "fresh": self.profile.downloads.fresh,
                },
                "maximized": self.window.is_maximized(),
                "notice": self.notice.as_ref().map(|n| &n.text),
            });
            self.window.set_title(&format!("{} – Transit", tab.title));
            let _ = self.bar.evaluate_script(&format!("transit.state({state})"));
            if let Some(popup) = &self.popup
                && self.popup_visible
                && self.popup_request.as_ref().is_some_and(|r| r.kind == "downloads")
            {
                let _ = popup.evaluate_script(&self.downloads_script());
            }
        }
        if std::mem::take(&mut self.marks_dirty) {
            let shown = self.bar_height() > BAR_HEIGHT;
            let data = json!({ "shown": shown, "list": if shown { json!(self.profile.bookmarks.list) } else { json!([]) },
                "folders": self.profile.bookmarks.folders });
            let _ = self.bar.evaluate_script(&format!("transit.marks({data})"));
            // Die erste oder letzte Zeile verschiebt die Seite darunter.
            self.layout();
        }
        if std::mem::take(&mut self.focus_address) && !self.page_fullscreen {
            let _ = self.bar.focus();
            let _ = self.bar.evaluate_script("transit.focus()");
        }
    }

    // --- Sichern ---------------------------------------------------------------

    fn save_session(&mut self) {
        let kept: Vec<_> = self
            .tabs
            .iter()
            .filter(|t| !t.private)
            .map(|t| (t.id, t.address()))
            .filter(|(_, url)| !pages::is_page(url, "blocked"))
            .collect();
        let session = &mut self.profile.session;
        if self.profile.settings.restore_session {
            session.active = kept.iter().position(|(id, _)| *id == self.active).unwrap_or(0);
            session.tabs = kept.into_iter().map(|(_, url)| url).collect();
        } else {
            session.tabs.clear();
        }
        if self.window.fullscreen().is_none() {
            let maximized = self.window.is_maximized();
            let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
            session.window = match session.window {
                // Die Größe vor dem Maximieren behalten.
                Some((w, h, _)) if maximized => Some((w, h, true)),
                _ => Some((size.width, size.height, maximized)),
            };
        }
        self.profile.save_session();
    }

    pub fn save(&mut self) {
        self.save_session();
        self.profile.save_history();
        self.profile.save_settings();
        self.profile.save_tones();
        self.profile.finish();
    }
}

fn start_worker(shield: Arc<Shield>, proxy: EventLoopProxy<Ev>) -> mpsc::Sender<Job> {
    let (jobs, queue) = mpsc::channel();
    std::thread::spawn(move || {
        for job in queue {
            let updated = match job {
                Job::Rebuild => None,
                Job::Update { twitch } => {
                    let cfg = shield.config();
                    let lists = lists::update(shield.dir(), cfg.tracking, cfg.cookies);
                    let script = if twitch { lists::update_twitch(shield.dir()) } else { Ok(()) };
                    Some(lists.and(script))
                }
            };
            shield.rebuild();
            let _ = proxy.send_event(Ev::EngineReady(platform::prepare_rules(&shield)));
            if let Some(result) = updated {
                let _ = proxy.send_event(Ev::FiltersUpdated(result));
            }
        }
    });
    jobs
}

fn build_ui(
    host: &platform::Host,
    window: &Window,
    context: &mut WebContext,
    proxy: &EventLoopProxy<Ev>,
    pane: Pane,
    bounds: Rect,
) -> Result<WebView, Box<dyn std::error::Error>> {
    let messages = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(context)
        .with_background_color(STRIP)
        .with_visible(pane == Pane::Bar)
        .with_focused(false)
        .with_bounds(bounds)
        .with_ipc_handler(move |r| {
            let _ = messages.send_event(Ev::Message(pane, r.uri().to_string(), r.into_body()));
        })
        // Die Bedienoberfläche verlässt ihre eigene Seite nie.
        .with_navigation_handler(|url| pages::is_internal(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_url(pages::url(match pane {
            Pane::Bar => "bar",
            Pane::Cover => "cover",
            _ => "popup",
        }));
    let view = host.build(window, with_pages(builder, pane == Pane::Bar), pane)?;
    platform::attach_common(&view, pane, proxy)?;
    Ok(view)
}

/// Meldet die eingebauten Seiten an. Unter Linux gilt das je Kontext, sonst je Ansicht.
fn with_pages(builder: WebViewBuilder<'_>, first: bool) -> WebViewBuilder<'_> {
    if cfg!(target_os = "linux") && !first {
        return builder;
    }
    builder.with_custom_protocol(pages::SCHEME.into(), |_, request| pages::serve(&request))
}

fn needs_opener(url: &str, page: &str) -> bool {
    url == "about:blank"
        || url.is_empty()
        || site_of(url).is_some_and(|s| Some(s) == site_of(page))
        || host_of(url).is_some_and(|h| LOGIN_HOSTS.contains(&h.as_str()))
}

fn tab_title(title: &str, url: &str) -> String {
    if !title.is_empty() && !title.starts_with(pages::SCHEME) {
        title.into()
    } else if pages::is_page(url, "settings") {
        "Einstellungen".into()
    } else if pages::is_page(url, "history") {
        "Verlauf".into()
    } else if pages::is_page(url, "bookmarks") {
        "Lesezeichen".into()
    } else if pages::is_page(url, "error") {
        "Nicht erreichbar".into()
    } else if pages::is_internal(url) {
        "Neuer Tab".into()
    } else {
        site_of(url).unwrap_or_else(|| url.into())
    }
}

/// Adresse aus der Befehlszeile: ein Link oder eine lokale HTML-Datei.
fn argument(text: &str) -> Option<String> {
    let path = std::path::Path::new(text);
    let page = path.extension().is_some_and(|e| ["htm", "html"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    if text.starts_with("--") {
        None
    } else if page && path.is_absolute() && path.is_file() {
        url::Url::from_file_path(path).ok().map(Into::into)
    } else {
        omnibox::as_url(text)
    }
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(Into::into)).collect()
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(width, height).into() }
}

fn window_icon() -> Option<Icon> {
    let rgba = include_bytes!("../assets/icon-64.rgba");
    Icon::from_rgba(rgba.to_vec(), 64, 64).ok()
}
