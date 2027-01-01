//! Linux: WebKitGTK. Anfragen filtert WebKits eingebauter Inhaltsblocker.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    ffi::{CString, c_char},
    path::{Path, PathBuf},
    ptr,
    rc::Rc,
    sync::Arc,
};

use gtk::{gdk, glib, prelude::*};
use tao::{event_loop::EventLoopProxy, platform::unix::WindowExtUnix, window::Window};
use webkit2gtk::{
    DownloadExt, PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt, URIRequestExt, URIResponseExt, WebContextExt,
    UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript,
    UserScriptInjectionTime, WebViewExt, ffi,
    glib::translate::{ToGlibPtr, from_glib_none},
};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

use super::{Shortcut, key};
use crate::{
    Ev, Pane, TabShared,
    downloads::{Download, State},
    profile::Profile,
    shield::Shield,
};

pub type Raw = webkit2gtk::WebView;

/// WebKit meldet blockierte Anfragen nicht zurück.
pub const COUNTS_REQUESTS: bool = false;
pub const HAS_PASSWORDS: bool = false;
pub const CAN_PAUSE: bool = false;
pub const HAS_MINI: bool = false;
pub const CAN_INSTALL: bool = false;
/// Skripte gelten sofort, auch wenn sie erst während der Navigation dazukommen.
pub const INSTANT_SCRIPTS: bool = true;

pub fn before_start() {}
pub fn guard_event_loop() {}

pub struct Handling;
impl Handling {
    pub fn start() -> Self {
        Self
    }
}

pub struct Host {
    fixed: gtk::Fixed,
}

impl Host {
    pub fn new(window: &Window, proxy: &EventLoopProxy<Ev>, _speed: &str, no: u32, _sibling: Option<&Self>) -> Self {
        let fixed = gtk::Fixed::new();
        // Der Rahmen verhindert, dass die Ansichten eine Mindestgröße des Fensters erzwingen.
        let frame = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        frame.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
        frame.add(&fixed);
        window.default_vbox().expect("tao legt eine Box an").pack_start(&frame, true, true, 0);
        frame.show_all();

        let proxy = proxy.clone();
        window.gtk_window().connect_key_press_event(move |_, event| {
            let mods = event.state();
            let code = match event.keyval() {
                gdk::keys::constants::Tab | gdk::keys::constants::ISO_Left_Tab => key::TAB,
                gdk::keys::constants::Page_Up => key::PAGE_UP,
                gdk::keys::constants::Page_Down => key::PAGE_DOWN,
                gdk::keys::constants::Home => key::HOME,
                gdk::keys::constants::Left => key::LEFT,
                gdk::keys::constants::Right => key::RIGHT,
                gdk::keys::constants::F5 => key::F5,
                gdk::keys::constants::F6 => key::F6,
                gdk::keys::constants::F11 => key::F11,
                gdk::keys::constants::comma => key::COMMA,
                k => k.to_unicode().map_or(0, |c| c.to_ascii_uppercase() as u32),
            };
            let hit = Shortcut::from_key(
                code,
                mods.contains(gdk::ModifierType::CONTROL_MASK),
                mods.contains(gdk::ModifierType::SHIFT_MASK),
                mods.contains(gdk::ModifierType::MOD1_MASK),
            );
            if let Some(shortcut) = hit {
                let _ = proxy.send_event(Ev::Key(Pane::Bar(no), shortcut));
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        Self { fixed }
    }

    /// Hängt eine Ansicht aus einem anderen Fenster hierher um; die Seite läuft dabei weiter.
    pub fn adopt(&self, _window: &Window, view: &WebView) -> wry::Result<()> {
        view.reparent(&self.fixed)
    }

    pub fn build(&self, _window: &Window, builder: WebViewBuilder, _pane: Pane) -> wry::Result<WebView> {
        builder.build_gtk(&self.fixed)
    }
}

pub fn raw(view: &WebView) -> Raw {
    view.webview()
}

pub fn check_runtime() -> bool {
    true
}

pub fn attach_common(view: &WebView, pane: Pane, proxy: &EventLoopProxy<Ev>) -> Result<(), String> {
    let proxy = proxy.clone();
    view.webview().connect_focus_in_event(move |_, _| {
        let _ = proxy.send_event(Ev::Focused(pane));
        glib::Propagation::Proceed
    });
    Ok(())
}

pub fn attach_tab(
    view: &WebView,
    id: u32,
    shared: &Arc<TabShared>,
    _shield: &Arc<Shield>,
    _scripts: &Scripts,
    _check: bool,
    proxy: &EventLoopProxy<Ev>,
) -> Result<(), String> {
    let web = view.webview();
    let (shared, proxy_) = (shared.clone(), proxy.clone());
    web.connect_uri_notify(move |web| {
        let url = web.uri().map(String::from).unwrap_or_default();
        shared.set_url(&url);
        let _ = proxy_.send_event(Ev::Url(id, url));
    });
    let proxy_ = proxy.clone();
    web.connect_enter_fullscreen(move |_| {
        let _ = proxy_.send_event(Ev::PageFullscreen(id, true));
        true
    });
    let proxy_ = proxy.clone();
    web.connect_leave_fullscreen(move |_| {
        let _ = proxy_.send_event(Ev::PageFullscreen(id, false));
        true
    });
    watch_downloads(&web, id, proxy);
    // Was WebKit nicht anzeigen kann oder der Server als Datei schickt, wird gespeichert.
    web.connect_decide_policy(|_, decision, kind| {
        let Some(answer) = decision.downcast_ref::<ResponsePolicyDecision>() else { return false };
        let attached = answer.response().and_then(|r| r.http_headers()).is_some_and(|h| {
            h.one("Content-Disposition").is_some_and(|v| v.to_lowercase().starts_with("attachment"))
        });
        if kind != PolicyDecisionType::Response || (!attached && answer.is_mime_type_supported()) {
            return false;
        }
        decision.download();
        true
    });
    let proxy_ = proxy.clone();
    web.connect_is_playing_audio_notify(move |web| {
        let _ = proxy_.send_event(Ev::Audio(id, web.is_playing_audio()));
    });
    let proxy_ = proxy.clone();
    web.connect_load_failed(move |_, _, url, error| {
        // Abgebrochen (auch durch einen Download) ist kein Fehler.
        if !error.matches(webkit2gtk::NetworkError::Cancelled) && !error.matches(webkit2gtk::PolicyError::FrameLoadInterruptedByPolicyChange) {
            let cause = if error.matches(gtk::gio::ResolverError::NotFound) || error.message().contains("resolv") {
                "dns"
            } else if error.message().contains("TLS") {
                "tls"
            } else if error.message().contains("timed out") {
                "timeout"
            } else {
                "connect"
            };
            let _ = proxy_.send_event(Ev::Failed(id, url.to_string(), cause));
        }
        true
    });
    let proxy_ = proxy.clone();
    web.connect_web_process_terminated(move |_, _| {
        let _ = proxy_.send_event(Ev::Trouble(id, true));
    });
    let proxy_ = proxy.clone();
    web.connect_close(move |_| {
        let _ = proxy_.send_event(Ev::PageClosed(id));
    });
    Ok(())
}

thread_local! {
    static VIEWS: RefCell<Vec<(glib::WeakRef<Raw>, u32)>> = RefCell::default();
    static DOWNLOADS: RefCell<HashMap<u64, webkit2gtk::Download>> = RefCell::default();
}

/// WebKit meldet Downloads am gemeinsamen Kontext, nicht je Ansicht.
fn watch_downloads(web: &Raw, id: u32, proxy: &EventLoopProxy<Ev>) {
    let first = VIEWS.with_borrow_mut(|views| {
        let first = views.is_empty();
        views.retain(|(view, _)| view.upgrade().is_some());
        views.push((web.downgrade(), id));
        first
    });
    let Some(context) = web.context().filter(|_| first) else { return };
    let proxy = proxy.clone();
    context.connect_download_started(move |_, download| {
        let tab = VIEWS.with_borrow(|views| {
            let source = download.web_view();
            views.iter().find(|(v, _)| v.upgrade() == source).map_or(0, |(_, id)| *id)
        });
        let started = Rc::new(Cell::new(None));
        let (proxy_, id) = (proxy.clone(), started.clone());
        // Den Zielort wählt wry (freier Name im Download-Ordner); hier erfahren wir ihn.
        download.connect_created_destination(move |download, target| {
            let path = PathBuf::from(target.strip_prefix("file://").unwrap_or(target));
            let url = download.request().and_then(|r| r.uri()).map(String::from).unwrap_or_default();
            let total = download.response().map_or(0, |r| r.content_length());
            let item = Download::new(tab, path, url, total);
            id.set(Some(item.id));
            DOWNLOADS.with_borrow_mut(|d| d.insert(item.id, download.clone()));
            let _ = proxy_.send_event(Ev::DownloadStarted(item));
        });
        let (proxy_, id) = (proxy.clone(), started.clone());
        download.connect_received_data(move |download, _| {
            if let Some(id) = id.get() {
                let total = download.response().map_or(0, |r| r.content_length());
                let _ = proxy_.send_event(Ev::DownloadProgress(id, download.received_data_length(), total));
            }
        });
        let (proxy_, id) = (proxy.clone(), started.clone());
        download.connect_failed(move |_, error| {
            if let Some(id) = id.take() {
                let cancelled = error.matches(webkit2gtk::DownloadError::CancelledByUser);
                let (state, note) =
                    if cancelled { (State::Cancelled, "Abgebrochen") } else { (State::Failed, "Fehlgeschlagen") };
                DOWNLOADS.with_borrow_mut(|d| d.remove(&id));
                let _ = proxy_.send_event(Ev::DownloadState(id, state, note.into(), false));
            }
        });
        let proxy_ = proxy.clone();
        download.connect_finished(move |_| {
            // Nach einem Fehler ist die Kennung schon weg.
            if let Some(id) = started.take() {
                DOWNLOADS.with_borrow_mut(|d| d.remove(&id));
                let _ = proxy_.send_event(Ev::DownloadState(id, State::Done, String::new(), false));
            }
        });
    });
}

pub fn cancel_download(id: u64) {
    if let Some(download) = DOWNLOADS.with_borrow(|d| d.get(&id).cloned()) {
        download.cancel();
    }
}

pub fn pause_download(_id: u64) {}
pub fn resume_download(_id: u64) {}

pub fn show_download_check(_web: &Raw) {}

pub fn open_file(path: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

pub fn show_in_folder(path: &Path) {
    open_file(path.parent().unwrap_or(path));
}

/// Fotografiert den sichtbaren Teil der Seite (JPEG).
pub fn capture(web: &Raw, done: impl FnOnce(Option<Vec<u8>>) + 'static) {
    web.snapshot(
        webkit2gtk::SnapshotRegion::Visible,
        webkit2gtk::SnapshotOptions::NONE,
        None::<&gtk::gio::Cancellable>,
        move |surface| {
            let picture = surface.ok().and_then(|s| {
                let image = gtk::cairo::ImageSurface::try_from(s).ok()?;
                let pixels = gdk::pixbuf_get_from_surface(&image, 0, 0, image.width(), image.height())?;
                pixels.save_to_bufferv("jpeg", &[("quality", "88")]).ok()
            });
            done(picture);
        },
    );
}

/// Speicher aller Prozesse des Browsers in MB (anteilig gezählt).
pub fn memory_mb(_view: &WebView) -> Option<u64> {
    let own = std::process::id();
    let mut total = 0;
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
        let parent = stat.rsplit(')').next().and_then(|s| s.split_whitespace().nth(1)?.parse::<u32>().ok());
        if pid == own || parent == Some(own) {
            let rollup = std::fs::read_to_string(entry.path().join("smaps_rollup")).unwrap_or_default();
            let line = rollup.lines().find_map(|l| l.strip_prefix("Pss:"));
            total += line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
        }
    }
    Some(total / 1024)
}

/// Skripte, die vor jedem Dokument eines Tabs laufen.
#[derive(Clone, Default)]
pub struct Scripts {
    base: Rc<RefCell<Option<UserScript>>>,
    /// Große Skripte einzelner Seiten, nach Kennung.
    sites: Rc<RefCell<HashMap<&'static str, UserScript>>>,
    late: Rc<RefCell<VecDeque<(String, UserScript)>>>,
}

impl Scripts {
    /// Setzt das Grundskript und verwirft alle anderen; sie kommen bei Bedarf neu.
    pub fn reset(&self, web: &Raw, base: &str) {
        let Some(manager) = web.user_content_manager() else { return };
        let old = self.base.take().into_iter();
        let old = old.chain(self.sites.take().into_values());
        for script in old.chain(self.late.take().into_iter().map(|(_, s)| s)) {
            remove_script(&manager, &script);
        }
        self.base.replace(Some(add_script(&manager, base)));
    }

    pub fn has_site(&self, key: &str) -> bool {
        self.sites.borrow().contains_key(key)
    }

    pub fn add_site(&self, web: &Raw, key: &'static str, script: &str) {
        if let Some(manager) = web.user_content_manager() {
            self.sites.borrow_mut().insert(key, add_script(&manager, script));
        }
    }

    /// WebKit meldet auch Frames; die Skripte prüfen den Host selbst, also dürfen mehrere bleiben.
    pub fn set_late(&self, web: &Raw, script: Option<String>) {
        let (Some(manager), Some(code)) = (web.user_content_manager(), script) else { return };
        let mut late = self.late.borrow_mut();
        if late.iter().any(|(c, _)| *c == code) {
            return;
        }
        if late.len() >= 8
            && let Some((_, old)) = late.pop_front()
        {
            remove_script(&manager, &old);
        }
        let script = add_script(&manager, &code);
        late.push_back((code, script));
    }
}

fn add_script(manager: &UserContentManager, code: &str) -> UserScript {
    let script = UserScript::new(
        code,
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::Start,
        &[],
        &[],
    );
    manager.add_script(&script);
    script
}

fn remove_script(manager: &UserContentManager, script: &UserScript) {
    unsafe {
        ffi::webkit_user_content_manager_remove_script(manager.to_glib_none().0, script.to_glib_none().0);
    }
}

thread_local! {
    static FILTER: Cell<*mut ffi::WebKitUserContentFilter> = const { Cell::new(ptr::null_mut()) };
}

pub struct Rules {
    id: CString,
    /// `None`, wenn WebKit diesen Stand schon übersetzt gespeichert hat.
    json: Option<String>,
}

fn store_dir() -> PathBuf {
    Profile::default_dir().join("webkit-filter")
}

/// Läuft im Hintergrund. Das Übersetzen dauert Sekunden, deshalb nur bei neuen Listen.
pub fn prepare_rules(shield: &Shield) -> Rules {
    let id = shield.revision();
    let dir = store_dir();
    let _ = std::fs::create_dir_all(&dir);
    let current = format!("ContentRuleList-{id}");
    let mut known = false;
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy() == current {
            known = true;
        } else {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Rules {
        id: CString::new(id).unwrap_or_default(),
        json: if known { None } else { shield.webkit_rules() },
    }
}

/// Übergibt WebKit die Regeln und meldet `RulesReady`, sobald sie gelten können.
pub fn install_rules(rules: Rules, proxy: &EventLoopProxy<Ev>) {
    unsafe extern "C" fn saved(
        store: *mut glib::gobject_ffi::GObject,
        result: *mut gtk::gio::ffi::GAsyncResult,
        data: glib::ffi::gpointer,
    ) {
        unsafe {
            let mut error = ptr::null_mut();
            let filter =
                ffi::webkit_user_content_filter_store_save_finish(store as *mut _, result, &mut error);
            finish(store, filter, error, data);
        }
    }
    unsafe extern "C" fn loaded(
        store: *mut glib::gobject_ffi::GObject,
        result: *mut gtk::gio::ffi::GAsyncResult,
        data: glib::ffi::gpointer,
    ) {
        unsafe {
            let mut error = ptr::null_mut();
            let filter =
                ffi::webkit_user_content_filter_store_load_finish(store as *mut _, result, &mut error);
            finish(store, filter, error, data);
        }
    }

    let Ok(path) = CString::new(store_dir().to_string_lossy().as_bytes()) else { return };
    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(path.as_ptr());
        let data = Box::into_raw(Box::new(proxy.clone())) as glib::ffi::gpointer;
        match rules.json {
            Some(json) => {
                let bytes = glib::Bytes::from_owned(json);
                ffi::webkit_user_content_filter_store_save(
                    store,
                    rules.id.as_ptr(),
                    bytes.to_glib_none().0,
                    ptr::null_mut(),
                    Some(saved),
                    data,
                );
            }
            None => ffi::webkit_user_content_filter_store_load(
                store,
                rules.id.as_ptr(),
                ptr::null_mut(),
                Some(loaded),
                data,
            ),
        }
    }
}

unsafe fn finish(
    store: *mut glib::gobject_ffi::GObject,
    filter: *mut ffi::WebKitUserContentFilter,
    error: *mut glib::ffi::GError,
    data: glib::ffi::gpointer,
) {
    unsafe {
        let proxy = Box::from_raw(data as *mut EventLoopProxy<Ev>);
        if filter.is_null() {
            let message = if error.is_null() {
                "unbekannt".to_string()
            } else {
                let m = from_glib_none::<*const c_char, String>((*error).message);
                glib::ffi::g_error_free(error);
                m
            };
            eprintln!("WebKit-Filter: {message}");
        } else {
            let old = FILTER.replace(filter);
            if !old.is_null() {
                ffi::webkit_user_content_filter_unref(old);
            }
        }
        // Auch nach einem Fehler weitermachen: ohne Netzregeln ist besser als gar keine Seite.
        let _ = proxy.send_event(Ev::RulesReady);
        glib::gobject_ffi::g_object_unref(store);
    }
}

pub fn apply_rules(web: &Raw, on: bool) {
    let Some(manager) = web.user_content_manager() else { return };
    let filter = FILTER.get();
    unsafe {
        let manager = manager.to_glib_none().0;
        ffi::webkit_user_content_manager_remove_all_filters(manager);
        if on && !filter.is_null() {
            ffi::webkit_user_content_manager_add_filter(manager, filter);
        }
    }
}

/// GTK zeichnet überlappende Ansichten in der Reihenfolge, in der sie eingehängt wurden;
/// nach oben kommt eine Ansicht also nur, wenn sie zuletzt eingehängt ist.
pub fn raise(view: &WebView) {
    let web = view.webview();
    let Some(fixed) = web.parent().and_then(|p| p.downcast::<gtk::Fixed>().ok()) else { return };
    if fixed.children().last().is_some_and(|top| *top == web) {
        return;
    }
    let (x, y) = (fixed.child_x(&web), fixed.child_y(&web));
    fixed.remove(&web);
    fixed.put(&web, x, y);
    web.show();
}

pub fn stop(web: &Raw) {
    web.stop_loading();
}

pub fn set_passwords(_web: &Raw, _on: bool) {}

pub fn is_playing(web: &Raw) -> bool {
    web.is_playing_audio()
}

/// WebKit räumt bei Speicherdruck selbst auf.
pub fn set_idle(_view: &WebView, _idle: bool) {}

pub fn set_muted(web: &Raw, muted: bool) {
    web.set_is_muted(muted);
}

pub fn suspend(_view: &WebView) {}
pub fn since_use(_view: &WebView) -> std::time::Duration {
    std::time::Duration::ZERO
}
pub fn rest(_view: &WebView) {}

/// Nur zum Testen; Vorgabe ist Deutsch.
pub fn system_german() -> bool {
    std::env::var("TRANSIT_SYSTEM").map_or(true, |l| l != "en")
}

pub fn show_error(_text: &str) {}

pub fn check_requests(_web: &Raw, _on: bool) {}
pub fn install_blocker(_rules: &Rules, _view: &WebView, _proxy: &EventLoopProxy<Ev>) {}
pub fn drop_old_blockers(_revision: &str, _view: &WebView) {}

pub fn run_as_user(_web: &Raw, _script: &str) {}

/// Ein laufendes Transit je Profil, wie unter Windows; hier über einen Unix-Socket.
pub fn claim(dir: &Path, args: &[String], _wait: bool) -> bool {
    use std::io::Write;
    match std::os::unix::net::UnixStream::connect(dir.join("instanz")) {
        Ok(mut other) => other.write_all(args.join("\n").as_bytes()).is_err(),
        Err(_) => true,
    }
}

pub fn listen(dir: &Path, proxy: &EventLoopProxy<Ev>) {
    use std::io::Read;
    let (path, proxy) = (dir.join("instanz"), proxy.clone());
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = std::os::unix::net::UnixListener::bind(path) else { return };
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut text = String::new();
            let _ = stream.read_to_string(&mut text);
            let _ = proxy.send_event(Ev::Handover(text.lines().map(String::from).collect()));
        }
    });
}

pub fn is_installed() -> bool {
    false
}
pub fn is_default() -> bool {
    false
}
pub fn install() -> Result<std::path::PathBuf, String> {
    Err("nur unter Windows".into())
}
pub fn choose_default() {}
pub fn refresh_install() {}
pub fn uninstall(_dir: &Path) {}

pub fn app_icon(_app: &crate::apps::WebApp) -> Option<tao::window::Icon> {
    None
}
pub fn mark_app_window(_window: &Window, _app: &crate::apps::WebApp) {}
pub fn create_app_links(_app: &crate::apps::WebApp) -> Result<Vec<std::path::PathBuf>, String> {
    Ok(Vec::new())
}

/// Ist die linke Maustaste gedrückt?
/// Hier zieht die Fensterverwaltung.
pub const MOVES_WINDOWS: bool = false;
pub fn release_mouse() {}
pub fn work_area() -> Option<super::Screen> {
    None
}
pub fn move_to(_: &Window, _: (f64, f64)) {}
pub fn keep_children(_: &Window) {}
pub fn veil(_: &Window, _: bool) {}
pub fn place(_: &Window, _: (f64, f64, f64, f64)) {}

/// GTK verrät nicht, was sonst noch zwischen den Fenstern liegt.
pub fn is_next_below(_top: &Window, _under: &Window) -> bool {
    true
}

pub fn mouse_down() -> bool {
    let Some(screen) = gdk::Screen::default() else { return false };
    let Some(pointer) = screen.display().default_seat().and_then(|s| s.pointer()) else { return false };
    let Some(root) = screen.root_window() else { return false };
    root.device_position(&pointer).3.contains(gdk::ModifierType::BUTTON1_MASK)
}

pub fn title(web: &Raw) -> String {
    web.title().map(Into::into).unwrap_or_default()
}

pub fn start_plain(_args: &[String]) -> bool {
    false
}
