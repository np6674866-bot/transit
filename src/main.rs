#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Transit: ein kleiner Browser mit eingebautem Werbeblocker.

mod address;
mod app;
mod apps;
mod downloads;
mod i18n;
mod lists;
mod omnibox;
mod pages;
mod platform;
mod profile;
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod rules;
mod shield;
mod translate;
mod update;

/// Schreibt mit, was mit den Tabs geschieht, wenn `TRANSIT_PROTOKOLL` gesetzt ist. Ohne Adressen.
#[macro_export]
macro_rules! protocol {
    ($($text:tt)*) => {
        if *$crate::PROTOCOL {
            eprintln!("{:>9.3} {}", $crate::BEGAN.elapsed().as_secs_f64(), format!($($text)*));
        }
    };
}
pub static PROTOCOL: LazyLock<bool> = LazyLock::new(|| std::env::var_os("TRANSIT_PROTOKOLL").is_some());
pub static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);

use std::{
    collections::{HashMap, HashSet},
    sync::{LazyLock, Mutex, atomic::{AtomicBool, AtomicU32}},
    time::{Duration, Instant},
};

use tao::{
    event::{Event, StartCause},
    event_loop::{ControlFlow, EventLoopBuilder},
};

/// Eine der Ansichten im Fenster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pane {
    /// Leiste und Menü tragen die Nummer ihres Fensters.
    Bar(u32),
    Popup(u32),
    Tab(u32),
}

/// Die Claude-Seitenleiste wird wie ein Tab mit dieser Nummer behandelt; echte beginnen bei 1.
pub const SIDE: u32 = 0;

/// Ereignisse aus Ansichten und Hintergrundarbeit, abgearbeitet in der Hauptschleife.
pub enum Ev {
    /// Nachricht einer Seite: woher, von welcher Adresse, Inhalt.
    Message(Pane, String, String),
    Key(Pane, platform::Shortcut),
    Focused(Pane),
    Title(u32, String),
    Url(u32, String),
    Started(u32, String),
    Finished(u32, String),
    Loading(u32),
    Blocked(u32),
    BlockedPage(u32, String),
    BlockedPopup(String),
    OpenTab { url: String, opener: u32 },
    PageFullscreen(u32, bool),
    PageClosed(u32),
    /// Die Seite braucht erst ihr eigenes Skript; danach diese Adresse laden.
    Prepare(u32, String),
    /// Der Prozess der Seite ist abgestürzt (`true`) oder reagiert nicht mehr.
    Trouble(u32, bool),
    /// Der Kern der Engine ist weg; nur ein Neustart hilft.
    EngineLost,
    PageText(String),
    Screenshot(Option<Vec<u8>>),
    DownloadStarted(downloads::Download),
    /// Kennung, geladene Bytes, Gesamtgröße.
    DownloadProgress(u64, u64, u64),
    /// Kennung, neuer Zustand, Erklärung, fortsetzbar.
    DownloadState(u64, downloads::State, String, bool),
    /// Tab spielt Ton ab oder hört damit auf.
    Audio(u32, bool),
    /// Laden fehlgeschlagen: Adresse und Ursache.
    Failed(u32, String, &'static str),
    TileIcon(String, String),
    EngineReady(platform::Rules),
    RulesReady,
    /// Der Blocker ist in der Engine installiert (oder nicht); ob er wirkt, zeigt die Probe.
    BlockerInstalled(bool),
    FiltersUpdated(Result<(), String>),
    /// Was sich über eine Website für eine App herausfinden ließ; dazu der Tab.
    AppDraft(u32, apps::Draft),
    /// Ein weiterer Start von Transit gibt seine Adressen ab.
    Handover(Vec<String>),
    /// Sprache, Anteil des Downloads.
    ModelProgress(&'static str, f64),
    ModelReady(&'static str, Result<(), String>),
    /// Suche nach einer neuen Version ist fertig; `Some`, wenn eine bereitliegt.
    UpdateChecked(Result<Option<String>, String>),
}

/// Zustand eines Tabs, den auch die Netz-Rückrufe lesen.
#[derive(Default)]
pub struct TabShared {
    /// Adresse des angezeigten Dokuments.
    url: Mutex<String>,
    /// Ziel der laufenden Navigation, solange das Dokument noch nicht da ist.
    target: Mutex<Option<String>>,
    pub blocked: AtomicU32,
    /// Eine Meldung über blockierte Anfragen ist schon unterwegs.
    pub reported: AtomicBool,
    /// Vom Nutzer trotz Sperrliste freigegebene Adressen.
    allowed: Mutex<HashSet<String>>,
    /// Websites, die auf HTTPS umgestellt wurden, und wann. Leitet eine davon zurück auf HTTP,
    /// wird sie kein zweites Mal umgestellt; sonst ginge das endlos hin und her.
    upgraded: Mutex<HashMap<String, Instant>>,
    /// Websites, die der Nutzer ohne Verschlüsselung geöffnet hat.
    insecure: Mutex<HashSet<String>>,
    /// Der nächste neue Tab soll im Hintergrund öffnen (Strg- oder Mittelklick).
    background: Mutex<Option<Instant>>,
}

impl TabShared {
    pub fn url(&self) -> String {
        self.url.lock().unwrap().clone()
    }
    pub fn set_url(&self, url: &str) {
        *self.url.lock().unwrap() = url.into();
    }
    pub fn set_target(&self, url: Option<String>) {
        *self.target.lock().unwrap() = url;
    }
    /// Seite, der eine Anfrage zugerechnet wird.
    pub fn request_page(&self) -> String {
        self.target.lock().unwrap().clone().unwrap_or_else(|| self.url())
    }
    pub fn allow(&self, url: &str) {
        self.allowed.lock().unwrap().insert(url.into());
    }
    pub fn is_allowed(&self, url: &str) -> bool {
        self.allowed.lock().unwrap().contains(url)
    }
    /// Darf diese Adresse (noch) auf HTTPS umgestellt werden? Merkt sich jeden Versuch.
    pub fn may_upgrade(&self, url: &str) -> bool {
        let Some(host) = shield::host_of(url) else { return false };
        if self.insecure.lock().unwrap().contains(&host) {
            return false;
        }
        let mut upgraded = self.upgraded.lock().unwrap();
        if upgraded.get(&host).is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
            return false;
        }
        if url.starts_with("http://") {
            upgraded.insert(host, Instant::now());
        }
        true
    }
    /// Die Seite ist verschlüsselt angekommen; künftige HTTP-Links dürfen wieder umgestellt werden.
    pub fn upgrade_worked(&self, url: &str) {
        if let Some(host) = shield::host_of(url).filter(|_| url.starts_with("https://")) {
            self.upgraded.lock().unwrap().remove(&host);
        }
    }
    pub fn allow_http(&self, url: &str) {
        self.insecure.lock().unwrap().extend(shield::host_of(url));
    }
    pub fn expect_background(&self) {
        *self.background.lock().unwrap() = Some(Instant::now());
    }
    pub fn take_background(&self) -> bool {
        let at = self.background.lock().unwrap().take();
        at.is_some_and(|at| at.elapsed() < Duration::from_secs(1))
    }
}

fn main() {
    if !platform::check_runtime() {
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let dir = profile::Profile::default_dir();
    i18n::set(&profile::saved_language(&dir), platform::system_german());
    if flag("--entfernen") {
        return platform::uninstall(&dir);
    }
    if args.iter().any(|a| a.starts_with("--app=")) && !flag("--direkt") && platform::start_plain(&args) {
        return;
    }
    if !platform::claim(&dir, &args, flag("--neustart")) {
        return;
    }
    // Vor einem Update merken: danach heißt die laufende Datei anders.
    let exe = std::env::current_exe().unwrap_or_default();
    let home = exe.parent().map(std::path::Path::to_path_buf).unwrap_or_default();
    platform::before_start();
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let mut app = match app::App::new(&event_loop, event_loop.create_proxy(), args) {
        Ok(app) => app,
        Err(e) => {
            eprintln!("Start fehlgeschlagen: {e}");
            platform::show_error(
                i18n::t("Transit konnte nicht starten. Läuft vielleicht noch die alte Version (Russet) oder ein zweites Transit? Bitte alle Fenster schließen und noch einmal versuchen."),
            );
            std::process::exit(1);
        }
    };
    platform::guard_event_loop();
    if platform::CAN_INSTALL {
        let home = home.clone();
        std::thread::spawn(move || {
            platform::refresh_install();
            std::thread::sleep(Duration::from_secs(10)); // bis der Vorgänger sicher beendet ist
            update::clean(&home);
        });
    }
    event_loop.run(move |event, target, flow| {
        let _handling = platform::Handling::start();
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => app.tick(),
            Event::UserEvent(ev) => app.handle(ev),
            Event::WindowEvent { window_id, event, .. } => app.window_event(window_id, &event),
            _ => {}
        }
        app.open_windows(target);
        if app.quit {
            app.save();
            if platform::CAN_INSTALL {
                update::apply(&home);
            }
            if let Some(other) = app.restart.take() {
                let exe = if other.exe.as_os_str().is_empty() { &exe } else { &other.exe };
                let _ = std::process::Command::new(exe).arg("--neustart").args(other.args).spawn();
            }
            *flow = ControlFlow::Exit;
            return;
        }
        app.push_state();
        *flow = ControlFlow::WaitUntil(app.next_tick());
    });
}
