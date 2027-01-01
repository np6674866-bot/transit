//! Windows: WebView2 (Chromium).

use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, LazyLock, atomic::Ordering},
    time::Duration,
};

use tao::{event_loop::EventLoopProxy, platform::windows::WindowExtWindows, window::Window};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CLOAK, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute, DwmSetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint},
        },
        Globalization::GetUserDefaultUILanguage,
        System::{
            Com::{IStream, STREAM_SEEK_SET},
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2},
            SystemInformation::GetTickCount,
            SystemServices::PROCESS_MITIGATION_EXTENSION_POINT_DISABLE_POLICY,
            Threading::{
                GetCurrentProcess, GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SET_QUOTA, PROCESS_VM_READ, ProcessExtensionPointDisablePolicy,
                SetProcessMitigationPolicy, SetProcessWorkingSetSize,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, GetLastInputInfo, LASTINPUTINFO, ReleaseCapture, VK_CONTROL, VK_LBUTTON, VK_MENU, VK_RBUTTON, VK_SHIFT},
            Shell::{SHCreateMemStream, ShellExecuteW},
            WindowsAndMessaging::{
                CallWindowProcW, EnumThreadWindows, GW_HWNDNEXT, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetCursorPos, GetTopWindow, GetWindow, GetWindowRect, IsWindowVisible, SWP_NOZORDER, WS_CLIPCHILDREN, WS_EX_TRANSPARENT, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, SM_SWAPBUTTON,
                GetWindowThreadProcessId, PostMessageW, RegisterWindowMessageW, SetWindowLongPtrW, WM_CLOSE, WNDPROC,
                HWND_TOP, IDOK, MB_ICONINFORMATION, MB_OK, MB_OKCANCEL, MessageBoxW, SW_SHOWNORMAL,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
            },
        },
    },
    core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w},
};
use wry::{ScrollBarStyle, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use super::Shortcut;
use crate::{
    Ev, Pane, TabShared,
    downloads::{Download, State},
    i18n::t,
    pages,
    shield::{Shield, Verdict},
};

pub type Raw = ICoreWebView2;

/// WebView2 meldet jede einzelne Anfrage, also lassen sie sich zählen.
pub const COUNTS_REQUESTS: bool = true;
pub const HAS_PASSWORDS: bool = true;
pub const CAN_PAUSE: bool = true;
pub const HAS_MINI: bool = true;
/// Einrichtung und Updates gibt es nur unter Windows.
pub const CAN_INSTALL: bool = true;
/// WebView2 bestätigt neue Skripte erst später; eine laufende Navigation kann schneller sein.
pub const INSTANT_SCRIPTS: bool = false;

/// Nur diese Arten von Anfragen kommen zur Prüfung zu uns. Jede davon hält die Seite kurz
/// an; für Schriften und Stylesheets gibt es kaum Regeln, die das wert wären.
const CHECKED: &[COREWEBVIEW2_WEB_RESOURCE_CONTEXT] = &[
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
];

/// Schalter der Engine. Alle Ansichten eines Profils müssen dieselben bekommen.
///
/// * SmartScreen bleibt an (wry schaltet ihn ohne eigene Angabe ab); ein Browser braucht ihn.
/// * Ansichten derselben Website teilen sich einen Prozess.
/// * Edge-Beiwerk (Übersetzer, Einkaufshilfe, Seitenleiste, Hintergrundabgleich) ist aus. Die
///   Auswahl stammt aus Gunwale (MIT). `--disable-component-update` gehört nicht dazu: ohne die
///   Komponente Widevine spielt Netflix nichts ab.
const ENGINE_ARGS: &str = "--process-per-site \
--disable-background-networking --component-updater=initial-delay=31536000,disable-pings --disable-sync \
--no-pings --disable-breakpad --disable-domain-reliability --no-first-run --disable-default-apps \
--disable-auto-reload";
const DISABLED: &str = "msWebOOUI,msEdgeTranslate,Translate,msShoppingTrigger,msEdgeCollections,\
msEdgeSidebarV2,msEdgeDiscover,OptimizationHints,MediaRouter,DialMediaRouteProvider,\
InterestFeedContentSuggestions,AutofillServerCommunication";

/// * "fast": nichts wird für den Speicher geopfert.
/// * "balanced": JavaScript auf Größe trimmen. Halbierte im Test eine schwere Seite (577 → 267 MB)
///   und kostet beim Laden höchstens etwa 10 %.
/// * "lean": zusätzlich keine verlassenen Seiten für "Zurück" und kein Prozess auf Vorrat.
fn engine_args(speed: &str) -> String {
    let small = if speed == "fast" { "" } else { " --js-flags=--optimize-for-size" };
    let lean = if speed == "lean" { ",BackForwardCache,SpareRendererForSitePerProcess" } else { "" };
    format!("{ENGINE_ARGS}{small} --disable-features={DISABLED}{lean}")
}

/// Elternelement für die Ansichten.
#[derive(Default)]
pub struct Host {
    /// Einmal angelegt und von allen Ansichten genutzt; wry legt sonst für jede eine neue an.
    engine: OnceCell<ICoreWebView2Environment>,
    args: String,
}

impl Host {
    /// Alle Fenster teilen sich eine Engine; weitere übernehmen sie samt Schaltern vom ersten.
    pub fn new(_window: &Window, _proxy: &EventLoopProxy<Ev>, speed: &str, _no: u32, sibling: Option<&Self>) -> Self {
        sibling.map_or_else(
            || Self { args: engine_args(speed), ..Self::default() },
            |s| Self { args: s.args.clone(), engine: s.engine.clone() },
        )
    }

    /// Hängt eine Ansicht aus einem anderen Fenster hierher um; die Seite läuft dabei weiter.
    pub fn adopt(&self, window: &Window, view: &WebView) -> wry::Result<()> {
        view.reparent(window.hwnd())
    }

    pub fn build(&self, window: &Window, builder: WebViewBuilder, pane: Pane) -> wry::Result<WebView> {
        let mut builder = builder
            .with_additional_browser_args(self.args.as_str())
            .with_browser_extensions_enabled(true)
            .with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
            .with_browser_accelerator_keys(matches!(pane, Pane::Tab(_)))
            .with_default_context_menus(!matches!(pane, Pane::Popup(_)))
            .with_theme(wry::Theme::Dark);
        if let Some(engine) = self.engine.get() {
            builder = builder.with_environment(engine.clone());
        }
        let view = builder.build_as_child(window)?;
        let _ = self.engine.set(view.environment());
        Ok(view)
    }
}

// --- Schutz der Ereignisschleife --------------------------------------------------------
// Nach Gunwale (MIT, © 2026 The Gunwale Contributors), src/platform/windows.rs.

/// Hält Zusatzprogramme (Ton- und Grafiktreiber) davon ab, sich in unseren Prozess einzuhängen,
/// wie es auch Chrome tut. Muss vor dem ersten Fenster geschehen.
pub fn before_start() {
    let mut policy = PROCESS_MITIGATION_EXTENSION_POINT_DISABLE_POLICY::default();
    policy.Anonymous.Flags = 1;
    unsafe {
        let _ = SetProcessMitigationPolicy(
            ProcessExtensionPointDisablePolicy,
            (&raw const policy).cast(),
            size_of_val(&policy),
        );
    }
}

thread_local! {
    /// Unser Programmcode arbeitet gerade; und ob dabei der Zeitgeber der Schleife kam.
    static AT_WORK: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    /// Das unsichtbare Fenster der Schleife und seine ursprüngliche Prozedur.
    static LOOP_WINDOW: Cell<(isize, isize)> = const { Cell::new((0, 0)) };
}

fn timer_message() -> u32 {
    static MESSAGE: LazyLock<u32> =
        LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("Tao::ProcessNewEvents")) });
    *MESSAGE
}

/// Lebt, solange ein Ereignis bearbeitet wird.
pub struct Handling(());

impl Handling {
    pub fn start() -> Self {
        AT_WORK.set((true, false));
        Self(())
    }
}

impl Drop for Handling {
    fn drop(&mut self) {
        let (_, missed) = AT_WORK.replace((false, false));
        if missed {
            unsafe {
                let window = HWND(LOOP_WINDOW.get().0 as _);
                let _ = PostMessageW(Some(window), timer_message(), WPARAM(0), LPARAM(0));
            }
        }
    }
}

/// `tao` 0.38 ruft bei einem Zeitgeber unseren Code auf, ohne zu prüfen, ob er schon läuft. Das
/// passiert, wenn WebView2 beim Warten Nachrichten durchlässt, und beendet das Programm. Hier wird
/// der Zeitgeber so lange zurückgehalten (siehe `Handling`).
pub fn guard_event_loop() {
    unsafe extern "system" fn guarded(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if msg == WM_CLOSE {
            return LRESULT(0); // sonst bliebe das Programm ohne Fenster im Speicher
        }
        if msg == timer_message() && AT_WORK.get().0 {
            AT_WORK.set((true, true));
            return LRESULT(0);
        }
        unsafe {
            let next: WNDPROC = std::mem::transmute(LOOP_WINDOW.get().1);
            CallWindowProcW(next, hwnd, msg, wparam, lparam)
        }
    }
    unsafe extern "system" fn each(hwnd: HWND, _: LPARAM) -> BOOL {
        let mut name = [0u16; 64];
        unsafe {
            let length = GetClassNameW(hwnd, &mut name) as usize;
            if String::from_utf16_lossy(&name[..length.min(name.len())]) != "Tao Thread Event Target" {
                return true.into();
            }
            LOOP_WINDOW.set((hwnd.0 as isize, GetWindowLongPtrW(hwnd, GWLP_WNDPROC)));
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, guarded as *const () as isize);
        }
        false.into()
    }
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(0));
    }
}

pub fn raw(view: &WebView) -> Raw {
    view.webview()
}

/// WebView2 fehlt nur auf alten Windows-10-Systemen.
pub fn check_runtime() -> bool {
    if wry::webview_version().is_ok() {
        return true;
    }
    unsafe {
        let choice = MessageBoxW(
            None,
            &HSTRING::from(t("Transit braucht die \"WebView2-Laufzeit\" von Microsoft. Sie fehlt auf diesem PC.\n\nOK öffnet die Downloadseite. Danach Transit neu starten.")),
            w!("Transit"),
            MB_OKCANCEL | MB_ICONINFORMATION,
        );
        if choice == IDOK {
            ShellExecuteW(
                None,
                w!("open"),
                w!("https://go.microsoft.com/fwlink/p/?LinkId=2124703"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    false
}

/// Tasten und Fokus, für alle Ansichten.
pub fn attach_common(view: &WebView, pane: Pane, proxy: &EventLoopProxy<Ev>) -> windows::core::Result<()> {
    let controller = view.controller();
    let mut token = 0;
    let keys = proxy.clone();
    let focus = proxy.clone();
    unsafe {
        controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut code = 0;
                args.VirtualKey(&mut code)?;
                let down = |vk: i32| GetKeyState(vk) < 0;
                let (ctrl, shift, alt) =
                    (down(VK_CONTROL.0.into()), down(VK_SHIFT.0.into()), down(VK_MENU.0.into()));
                if let Some(shortcut) = Shortcut::from_key(code, ctrl, shift, alt) {
                    args.SetHandled(true)?;
                    let _ = keys.send_event(Ev::Key(pane, shortcut));
                }
                Ok(())
            })),
            &mut token,
        )?;
        controller.add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                let _ = focus.send_event(Ev::Focused(pane));
                Ok(())
            })),
            &mut token,
        )
    }
}

/// Alles, was nur für Tabs gilt: Anfragen filtern, Adresse und Vollbild verfolgen.
pub fn attach_tab(
    view: &WebView,
    id: u32,
    shared: &Arc<TabShared>,
    shield: &Arc<Shield>,
    scripts: &Scripts,
    check: bool,
    proxy: &EventLoopProxy<Ev>,
) -> windows::core::Result<()> {
    let web = view.webview();
    let env = view.environment();
    let mut token = 0;
    unsafe {
        // Auch Anfragen aus Service- und Shared-Workern sehen, sonst entgeht uns ein Teil.
        if check {
            each_filter(&web, true)?;
        }
        let shield_ = shield.clone();
        let (shared_, shield, proxy_) = (shared.clone(), shield.clone(), proxy.clone());
        web.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let request = args.Request()?;
                let url = read(|p| request.Uri(p))?;
                if !url.starts_with("http") && !url.starts_with("ws") || pages::is_internal(&url) {
                    return Ok(());
                }
                let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                args.ResourceContext(&mut context)?;
                let page = shared_.request_page();
                if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT 
                    && url.split('#').next() == page.split('#').next()
                {
                    return Ok(()); // Hauptdokument: schon beim Navigieren geprüft
                }
                // Bei Anfragen aus einem Frame nennt der Referer dessen Adresse.
                let referer = request
                    .Headers()
                    .and_then(|h| read(|p| h.GetHeader(w!("Referer"), p)))
                    .unwrap_or_default();
                let source = if referer.starts_with("http") { &referer } else { &page };
                let method = read(|p| request.Method(p)).unwrap_or_default();

                let (status, headers, body) = match shield.check(&url, &page, source, kind(context), &method) {
                    Verdict::Allow => return Ok(()),
                    Verdict::Block => (403, HSTRING::new(), Vec::new()),
                    Verdict::Replace { mime, body } => (
                        200,
                        HSTRING::from(format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: *")),
                        body,
                    ),
                };
                let stream = SHCreateMemStream(Some(&body));
                let reason = if status == 200 { w!("OK") } else { w!("Blocked") };
                let response = env.CreateWebResourceResponse(stream.as_ref(), status, reason, &headers)?;
                args.SetResponse(&response)?;
                shared_.blocked.fetch_add(1, Ordering::Relaxed);
                if !shared_.reported.swap(true, Ordering::Relaxed) {
                    let _ = proxy_.send_event(Ev::Blocked(id));
                }
                Ok(())
            })),
            &mut token,
        )?;

        let (shared_, proxy_) = (shared.clone(), proxy.clone());
        web.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |web, _| {
                let Some(web) = web else { return Ok(()) };
                let url = read(|p| web.Source(p))?;
                shared_.set_url(&url);
                let _ = proxy_.send_event(Ev::Url(id, url));
                Ok(())
            })),
            &mut token,
        )?;

        let proxy_ = proxy.clone();
        web.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |web, _| {
                let Some(web) = web else { return Ok(()) };
                let mut on = BOOL::default();
                web.ContainsFullScreenElement(&mut on)?;
                let _ = proxy_.send_event(Ev::PageFullscreen(id, on.as_bool()));
                Ok(())
            })),
            &mut token,
        )?;

        // Eingebettete Twitch- und YouTube-Player auf fremden Seiten.
        let scripts = scripts.clone();
        web.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                let url = read(|p| args.Uri(p))?;
                if let Some(key) = shield_.site_key(&url).filter(|k| !scripts.has_site(k))
                    && let Some(code) = shield_.site_script(key)
                {
                    scripts.add_site_soon(&web, key, &code);
                }
                Ok(())
            })),
            &mut token,
        )?;

        let proxy_ = proxy.clone();
        web.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                let event = match kind {
                    COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Ev::EngineLost,
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Ev::Trouble(id, true),
                    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => Ev::Trouble(id, false),
                    _ => return Ok(()), // Hilfsprozesse startet WebView2 selbst neu
                };
                let _ = proxy_.send_event(event);
                Ok(())
            })),
            &mut token,
        )?;

        // Zeigt unten links, wohin der Link unter dem Mauszeiger führt.
        web.Settings()?.SetIsStatusBarEnabled(true)?;

        let proxy_ = proxy.clone();
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                let mut ok = BOOL::default();
                args.IsSuccess(&mut ok)?;
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                args.WebErrorStatus(&mut status)?;
                let mut http = 0;
                if let Ok(args) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                    let _ = args.HttpStatusCode(&mut http);
                }
                // Hat der Server geantwortet, zeigt er seine eigene Fehlerseite.
                let Some(cause) = cause(status).filter(|_| !ok.as_bool() && http == 0) else { return Ok(()) };
                let url = read(|p| web.Source(p))?;
                if !url.starts_with("http") || pages::is_internal(&url) {
                    return Ok(());
                }
                let proxy = proxy_.clone();
                // Warnseiten von SmartScreen melden denselben Status. Sie dürfen nie verdeckt
                // werden, also nur eingreifen, wenn es wirklich Chromiums Netzfehler-Seite ist.
                web.ExecuteScript(
                    w!("!!document.getElementById('main-frame-error')"),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
                        if answer == "true" {
                            let _ = proxy.send_event(Ev::Failed(id, url, cause));
                        }
                        Ok(())
                    })),
                )
            })),
            &mut token,
        )?;

        if let Ok(web8) = web.cast::<ICoreWebView2_8>() {
            let proxy_ = proxy.clone();
            web8.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |web, _| {
                    if let Some(web) = web {
                        let _ = proxy_.send_event(Ev::Audio(id, is_playing(&web)));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }

        if let Ok(web4) = web.cast::<ICoreWebView2_4>() {
            let proxy_ = proxy.clone();
            web4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let operation = args.DownloadOperation()?;
                    let path = PathBuf::from(read(|p| args.ResultFilePath(p))?);
                    let url = read(|p| operation.Uri(p)).unwrap_or_default();
                    let mut total = 0;
                    let _ = operation.TotalBytesToReceive(&mut total);
                    let item = Download::new(id, path, url, total.max(0) as u64);
                    track(item.id, &operation, &proxy_)?;
                    args.SetHandled(true)?; // unsere Liste statt der eingebauten Anzeige
                    let _ = proxy_.send_event(Ev::DownloadStarted(item));
                    Ok(())
                })),
                &mut token,
            )?;
        }

        let proxy_ = proxy.clone();
        web.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = proxy_.send_event(Ev::PageClosed(id));
                Ok(())
            })),
            &mut token,
        )
    }
}

/// Meldet die Prüfung jeder Anfrage durch unseren eigenen Code an oder ab.
fn each_filter(web: &Raw, add: bool) -> windows::core::Result<()> {
    let all = COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL;
    let web22 = web.cast::<ICoreWebView2_22>().ok();
    for context in CHECKED {
        unsafe {
            #[allow(deprecated)]
            match (&web22, add) {
                (Some(w), true) => w.AddWebResourceRequestedFilterWithRequestSourceKinds(w!("*"), *context, all)?,
                (Some(w), false) => w.RemoveWebResourceRequestedFilterWithRequestSourceKinds(w!("*"), *context, all)?,
                (None, true) => web.AddWebResourceRequestedFilter(w!("*"), *context)?,
                (None, false) => web.RemoveWebResourceRequestedFilter(w!("*"), *context)?,
            }
        }
    }
    Ok(())
}

/// Wirkt der Blocker in der Engine, machen Anfragen keinen Umweg mehr über uns.
pub fn check_requests(web: &Raw, on: bool) {
    if let Err(e) = each_filter(web, on) {
        eprintln!("Prüfung umschalten: {e}");
    }
}

const BLOCKER_NAME: &str = "Transit-Blocker ";
/// So hieß der Blocker, bevor Transit seinen Namen bekam.
const OLD_BLOCKER_NAME: &str = "Russet-Blocker ";

fn profile(view: &WebView) -> windows::core::Result<ICoreWebView2Profile7> {
    unsafe { view.webview().cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

/// Alle Fassungen unseres Blockers im Profil, mit ihrer Kennung.
fn blockers(list: &ICoreWebView2BrowserExtensionList) -> Vec<(String, ICoreWebView2BrowserExtension)> {
    let mut found = Vec::new();
    unsafe {
        let mut count = 0;
        let _ = list.Count(&mut count);
        for i in 0..count {
            let Ok(extension) = list.GetValueAtIndex(i) else { continue };
            let name = read(|p| extension.Name(p)).unwrap_or_default();
            if let Some(revision) = name.strip_prefix(BLOCKER_NAME) {
                found.push((revision.to_string(), extension));
            } else if name.starts_with(OLD_BLOCKER_NAME) {
                found.push((name, extension)); // passt zu keinem Regelstand und wird entfernt
            }
        }
    }
    found
}

/// Installiert den Blocker in der Engine, falls dieser Regelstand noch nicht da ist.
pub fn install_blocker(rules: &Rules, view: &WebView, proxy: &EventLoopProxy<Ev>) {
    let Some((dir, revision)) = rules.0.clone() else { return };
    let proxy_ = proxy.clone();
    let result = profile(view).and_then(|profile| unsafe {
        let adder = profile.clone();
        profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |_, list| {
                if list.is_some_and(|l| blockers(&l).iter().any(|b| b.0 == revision)) {
                    let _ = proxy_.send_event(Ev::BlockerInstalled(true));
                    return Ok(());
                }
                let proxy = proxy_.clone();
                adder.AddBrowserExtension(
                    &HSTRING::from(dir.as_path()),
                    &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, _| {
                        if let Err(e) = &result {
                            eprintln!("Blocker: {e}");
                        }
                        let _ = proxy.send_event(Ev::BlockerInstalled(result.is_ok()));
                        Ok(())
                    })),
                )
            },
        )))
    });
    if let Err(e) = result {
        // Ältere Laufzeit ohne Erweiterungen: die eigene Prüfung bleibt einfach an.
        eprintln!("Blocker: {e}");
        let _ = proxy.send_event(Ev::BlockerInstalled(false));
    }
}

/// Entfernt frühere Regelstände, sobald der neue nachweislich wirkt.
pub fn drop_old_blockers(rules: &str, view: &WebView) {
    let keep = rules.to_string();
    let _ = profile(view).and_then(|profile| unsafe {
        profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
            move |_, list| {
                for (revision, extension) in list.iter().flat_map(blockers) {
                    if revision != keep {
                        let _ = extension.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(()))));
                    }
                }
                Ok(())
            },
        )))
    });
}

fn cause(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> Option<&'static str> {
    Some(match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "dns",
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "offline",
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "timeout",
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET
        | COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE
        | COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED
        | COREWEBVIEW2_WEB_ERROR_STATUS_UNEXPECTED_ERROR
        | COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN => "connect",
        // Abbrüche sind keine Fehler, und Zertifikatswarnungen zeigt die Engine selbst.
        _ => return None,
    })
}

thread_local! {
    static DOWNLOADS: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>> = RefCell::default();
}

unsafe fn track(
    id: u64,
    operation: &ICoreWebView2DownloadOperation,
    proxy: &EventLoopProxy<Ev>,
) -> windows::core::Result<()> {
    unsafe {
        let proxy_ = proxy.clone();
        operation.add_BytesReceivedChanged(
            &BytesReceivedChangedEventHandler::create(Box::new(move |operation, _| {
                let Some(operation) = operation else { return Ok(()) };
                let (mut received, mut total) = (0, 0);
                operation.BytesReceived(&mut received)?;
                operation.TotalBytesToReceive(&mut total)?;
                let _ = proxy_.send_event(Ev::DownloadProgress(id, received.max(0) as u64, total.max(0) as u64));
                Ok(())
            })),
            &mut 0,
        )?;
        let proxy_ = proxy.clone();
        operation.add_StateChanged(
            &StateChangedEventHandler::create(Box::new(move |operation, _| {
                let Some(operation) = operation else { return Ok(()) };
                let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                operation.State(&mut state)?;
                let (state, note) = match state {
                    COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => (State::Active, ""),
                    COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => (State::Done, ""),
                    _ => {
                        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                        operation.InterruptReason(&mut reason)?;
                        failure(reason)
                    }
                };
                let mut can_resume = BOOL::default();
                let _ = operation.CanResume(&mut can_resume);
                let resumable = matches!(state, State::Paused | State::Failed) && can_resume.as_bool();
                if !resumable && state != State::Active {
                    DOWNLOADS.with_borrow_mut(|d| d.remove(&id));
                }
                let _ = proxy_.send_event(Ev::DownloadState(id, state, note.into(), resumable));
                Ok(())
            })),
            &mut 0,
        )?;
    }
    DOWNLOADS.with_borrow_mut(|d| d.insert(id, operation.clone()));
    Ok(())
}

fn failure(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> (State, &'static str) {
    match reason {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => (State::Paused, ""),
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => (State::Cancelled, t("Abgebrochen")),
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => {
            (State::Failed, t("Von Windows als gefährlich blockiert"))
        }
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => (State::Failed, t("Kein Speicherplatz frei")),
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => (State::Failed, t("Ordner nicht beschreibbar")),
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED => (State::Failed, t("Verbindung unterbrochen")),
        _ => (State::Failed, t("Fehlgeschlagen")),
    }
}

pub fn cancel_download(id: u64) {
    // Erst aus der Liste lösen: das Abbrechen meldet sich sofort über StateChanged zurück.
    if let Some(operation) = DOWNLOADS.with_borrow(|d| d.get(&id).cloned()) {
        unsafe {
            let _ = operation.Cancel();
        }
    }
}

pub fn pause_download(id: u64) {
    if let Some(operation) = DOWNLOADS.with_borrow(|d| d.get(&id).cloned()) {
        unsafe {
            let _ = operation.Pause();
        }
    }
}

pub fn resume_download(id: u64) {
    if let Some(operation) = DOWNLOADS.with_borrow(|d| d.get(&id).cloned()) {
        unsafe {
            let _ = operation.Resume();
        }
    }
}

/// Zeigt Microsofts eigene Anzeige. Nur dort lässt sich eine Datei freigeben, die
/// Windows vor dem Speichern prüfen will.
pub fn show_download_check(web: &Raw) {
    if let Ok(web9) = web.cast::<ICoreWebView2_9>() {
        unsafe {
            let _ = web9.OpenDefaultDownloadDialog();
        }
    }
}

pub fn open_file(path: &Path) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

pub fn show_in_folder(path: &Path) {
    use std::os::windows::process::CommandExt;
    // explorer erwartet die Anführungszeichen genau so, nicht um das ganze Argument.
    let _ = std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}

/// Fotografiert den sichtbaren Teil der Seite (JPEG).
pub fn capture(web: &Raw, done: impl FnOnce(Option<Vec<u8>>) + 'static) {
    unsafe {
        let Some(stream) = SHCreateMemStream(None) else { return done(None) };
        let target = stream.clone();
        let mut done = Some(done);
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            if let Some(done) = done.take() {
                done(result.ok().and_then(|()| read_stream(&stream)));
            }
            Ok(())
        }));
        let _ = web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, &target, &handler);
    }
}

unsafe fn read_stream(stream: &IStream) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    unsafe {
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        loop {
            let mut got = 0;
            stream.Read(chunk.as_mut_ptr().cast(), chunk.len() as u32, Some(&mut got)).ok().ok()?;
            if got == 0 {
                break;
            }
            out.extend_from_slice(&chunk[..got as usize]);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Speicher aller Prozesse des Browsers in MB, wie ihn der Task-Manager zeigt.
pub fn memory_mb(view: &WebView) -> Option<u64> {
    let mut pids = vec![std::process::id()];
    unsafe {
        let infos = view.environment().cast::<ICoreWebView2Environment8>().ok()?.GetProcessInfos().ok()?;
        let mut count = 0;
        infos.Count(&mut count).ok()?;
        for i in 0..count {
            let mut pid = 0;
            if infos.GetValueAtIndex(i).and_then(|info| info.ProcessId(&mut pid)).is_ok() {
                pids.push(pid as u32);
            }
        }
    }
    Some(pids.into_iter().filter_map(private_bytes).sum::<u64>() / (1024 * 1024))
}

fn private_bytes(pid: u32) -> Option<u64> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid)
            .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid))
            .ok()?;
        // Neuere Windows-Versionen kennen den Wert des Task-Managers, ältere nur den zugesagten Speicher.
        let mut new = PROCESS_MEMORY_COUNTERS_EX2::default();
        let mut old = PROCESS_MEMORY_COUNTERS_EX::default();
        let bytes = if GetProcessMemoryInfo(process, (&raw mut new).cast(), size_of_val(&new) as u32).is_ok() {
            Some(new.PrivateWorkingSetSize as u64)
        } else if GetProcessMemoryInfo(process, (&raw mut old).cast(), size_of_val(&old) as u32).is_ok() {
            Some((old.PrivateUsage as u64).min(old.WorkingSetSize as u64))
        } else {
            None
        };
        let _ = CloseHandle(process);
        bytes
    }
}

fn kind(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
        _ => "other",
    }
}

fn read(get: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> windows::core::Result<String> {
    let mut text = PWSTR::null();
    get(&mut text)?;
    Ok(take_pwstr(text))
}

/// Skripte, die vor jedem Dokument eines Tabs laufen, gemerkt über ihre WebView2-Kennung.
#[derive(Clone, Default)]
pub struct Scripts {
    base: Rc<RefCell<Vec<String>>>,
    /// Große Skripte einzelner Seiten: Schlüssel und Kennung (leer, solange unbestätigt).
    sites: Rc<RefCell<HashMap<&'static str, String>>>,
    late: Rc<RefCell<Option<String>>>,
}

impl Scripts {
    /// Setzt das Grundskript und verwirft alle anderen; sie kommen bei Bedarf neu.
    pub fn reset(&self, web: &Raw, base: &str) {
        let old = self.base.take().into_iter();
        let old = old.chain(self.sites.take().into_values()).chain(self.late.take());
        for id in old.filter(|id| !id.is_empty()) {
            unsafe {
                let _ = web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id));
            }
        }
        self.base.borrow_mut().extend(add_script(web, base));
    }

    pub fn has_site(&self, key: &str) -> bool {
        self.sites.borrow().contains_key(key)
    }

    /// Wartet, bis das Skript sicher registriert ist: erst danach wird geladen.
    pub fn add_site(&self, web: &Raw, key: &'static str, script: &str) {
        // Auch einen Fehlschlag merken, sonst würde die Navigation endlos neu beginnen.
        let id = add_script(web, script).unwrap_or_default();
        self.sites.borrow_mut().insert(key, id);
    }

    /// Wie `add_site`, aber aus einem Ereignis heraus, in dem Warten verboten ist.
    fn add_site_soon(&self, web: &Raw, key: &'static str, script: &str) {
        self.sites.borrow_mut().insert(key, String::new());
        let sites = self.sites.clone();
        let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |error, id| {
            error?;
            sites.borrow_mut().insert(key, id);
            Ok(())
        }));
        unsafe {
            let _ = web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &handler);
        }
    }

    /// Läuft innerhalb eines Navigationsereignisses und darf deshalb nicht warten.
    pub fn set_late(&self, web: &Raw, script: Option<String>) {
        unsafe {
            if let Some(old) = self.late.take() {
                let _ = web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
            }
            let Some(script) = script else { return };
            let slot = self.late.clone();
            let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |error, id| {
                error?;
                slot.replace(Some(id));
                Ok(())
            }));
            let _ = web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &handler);
        }
    }
}

fn add_script(web: &Raw, script: &str) -> Option<String> {
    let (web, code) = (web.clone(), HSTRING::from(script));
    let added = Rc::new(RefCell::new(None));
    let slot = added.clone();
    let result = AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            web.AddScriptToExecuteOnDocumentCreated(&code, &handler).map_err(Into::into)
        }),
        Box::new(move |error, id| {
            error?;
            slot.replace(Some(id));
            Ok(())
        }),
    );
    if let Err(e) = result {
        eprintln!("Skript nicht registriert: {e:?}");
    }
    added.take()
}

/// Ordner und Kennung des Blockers für die Engine; `None`, wenn er sich nicht schreiben ließ.
/// Dann prüft weiter unser eigener Code jede Anfrage.
pub struct Rules(Option<(PathBuf, String)>);
pub fn prepare_rules(shield: &Shield) -> Rules {
    Rules(shield.write_extension().inspect_err(|e| eprintln!("Blocker: {e}")).ok())
}
pub fn install_rules(_rules: Rules, _proxy: &EventLoopProxy<Ev>) {}
pub fn apply_rules(_web: &Raw, _on: bool) {}

pub fn raise(view: &WebView) {
    unsafe {
        let hwnd: HWND = view.hwnd();
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub fn stop(web: &Raw) {
    unsafe {
        let _ = web.Stop();
    }
}

pub fn set_passwords(web: &Raw, on: bool) {
    unsafe {
        if let Ok(s) = web.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
            let _ = s.SetIsPasswordAutosaveEnabled(on);
        }
    }
}

pub fn is_playing(web: &Raw) -> bool {
    let mut on = BOOL::default();
    let asked = web.cast::<ICoreWebView2_8>().and_then(|w| unsafe { w.IsDocumentPlayingAudio(&mut on) });
    asked.is_ok() && on.as_bool()
}

/// Bittet die Engine, für verdeckte Seiten entbehrlichen Speicher freizugeben.
pub fn set_idle(view: &WebView, idle: bool) {
    if !idle && let Ok(web3) = view.webview().cast::<ICoreWebView2_3>() {
        unsafe {
            let _ = web3.Resume();
        }
    }
    let level = if idle { wry::MemoryUsageLevel::Low } else { wry::MemoryUsageLevel::Normal };
    let _ = view.set_memory_usage_level(level);
}

/// Hält eine verdeckte Seite ganz an: kein Skript, kein Zeitgeber, weniger Speicher.
pub fn suspend(view: &WebView) {
    if let Ok(web3) = view.webview().cast::<ICoreWebView2_3>() {
        unsafe {
            let _ = web3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
        }
    }
}

pub fn set_muted(web: &Raw, muted: bool) {
    if let Ok(web8) = web.cast::<ICoreWebView2_8>() {
        unsafe {
            let _ = web8.SetIsMuted(muted);
        }
    }
}

/// Wie lange niemand Maus oder Tastatur in unserem Fenster benutzt hat.
pub fn since_use(view: &WebView) -> Duration {
    unsafe {
        let (mut engine, mut front) = (0, 0);
        let _ = view.webview().BrowserProcessId(&mut engine);
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut front));
        if front != std::process::id() && front != engine {
            return Duration::MAX;
        }
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut last).as_bool() {
            Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime).into())
        } else {
            Duration::ZERO
        }
    }
}

/// Gibt Windows den Arbeitsspeicher zurück, den Transit und die gemeinsamen Prozesse der Engine
/// gerade nicht brauchen. Die Prozesse der Webseiten bleiben unberührt, damit nichts ruckelt.
pub fn rest(view: &WebView) {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        let Ok(infos) = view.environment().cast::<ICoreWebView2Environment8>().and_then(|e| e.GetProcessInfos()) else {
            return;
        };
        let mut count = 0;
        let _ = infos.Count(&mut count);
        for i in 0..count {
            let Ok(info) = infos.GetValueAtIndex(i) else { continue };
            let (mut kind, mut pid) = (COREWEBVIEW2_PROCESS_KIND::default(), 0);
            if info.Kind(&mut kind).is_err() || info.ProcessId(&mut pid).is_err() || kind == COREWEBVIEW2_PROCESS_KIND_RENDERER {
                continue;
            }
            if let Ok(process) = OpenProcess(PROCESS_SET_QUOTA, false, pid as u32) {
                let _ = SetProcessWorkingSetSize(process, usize::MAX, usize::MAX);
                let _ = CloseHandle(process);
            }
        }
    }
}

/// Läuft Windows auf Deutsch?
pub fn system_german() -> bool {
    (unsafe { GetUserDefaultUILanguage() } & 0x3FF) == 0x07
}

pub fn show_error(text: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("Transit"), MB_OK | MB_ICONINFORMATION);
    }
}

/// Führt ein Skript so aus, als hätte der Nutzer gerade in die Seite geklickt. Ohne das
/// erlaubt Chromium kein Mini-Fenster. Nur für Befehle, die wirklich vom Nutzer kommen.
pub fn run_as_user(web: &Raw, script: &str) {
    let request = serde_json::json!({ "expression": script, "userGesture": true }).to_string();
    unsafe {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = web.CallDevToolsProtocolMethod(w!("Runtime.evaluate"), &HSTRING::from(request), &done);
    }
}

/// Ist die Maustaste zum Ziehen gedrückt? Bei vertauschten Tasten ist es die rechte.
/// Transit bewegt Fenster mit einem gezogenen Tab selbst.
pub const MOVES_WINDOWS: bool = true;

/// Nimmt der Leiste, in der das Ziehen begann, die Maus weg; danach bekommt sie, wer darunter liegt.
pub fn release_mouse() {
    unsafe {
        let _ = ReleaseCapture();
    }
}

/// Verschiebt ein Fenster. Anders als `set_outer_position` zeichnet das nichts neu: Beim Ziehen
/// geschieht es über hundertmal in der Sekunde.
pub fn move_to(window: &Window, (x, y): (f64, f64)) {
    unsafe {
        let _ = SetWindowPos(HWND(window.hwnd() as _), None, x as i32, y as i32, 0, 0, SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSIZE);
    }
}

/// Verhüllt ein Fenster: Es ist da und zeichnet, aber auf dem Bildschirm sieht man es nicht.
pub fn veil(window: &Window, on: bool) {
    let on = BOOL::from(on);
    unsafe {
        let _ = DwmSetWindowAttribute(HWND(window.hwnd() as _), DWMWA_CLOAK, (&raw const on).cast(), size_of::<BOOL>() as u32);
    }
}

/// Das Fenster malt seinen Hintergrund nicht über die Seiten darin. `tao` setzt die Eigenschaften
/// eines Fensters manchmal neu; darum gehört das in jede neue Aufteilung.
pub fn keep_children(window: &Window) {
    let hwnd = HWND(window.hwnd() as _);
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if style & WS_CLIPCHILDREN.0 as isize == 0 {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style | WS_CLIPCHILDREN.0 as isize);
        }
    }
}

/// Der Bildschirm unter dem Mauszeiger, ohne Taskleiste.
pub fn work_area() -> Option<super::Screen> {
    unsafe {
        let mut point = POINT::default();
        GetCursorPos(&mut point).ok()?;
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).ok().ok()?;
        let ends = |dx: i32, dy: i32| {
            let beyond = POINT { x: point.x + dx, y: point.y + dy };
            MonitorFromPoint(beyond, MONITOR_DEFAULTTONULL).is_invalid()
        };
        let (r, m) = (info.rcWork, info.rcMonitor);
        let open = [ends(m.left - point.x - 8, 0), ends(0, m.top - point.y - 8), ends(m.right - point.x + 8, 0)];
        Some(((r.left.into(), r.top.into(), (r.right - r.left).into(), (r.bottom - r.top).into()), open))
    }
}

/// Legt ein Fenster genau in eine Fläche. Der unsichtbare Rahmen, den Windows darum zieht, kommt dazu.
pub fn place(window: &Window, (x, y, width, height): (f64, f64, f64, f64)) {
    let hwnd = HWND(window.hwnd() as _);
    unsafe {
        let (mut outer, mut seen) = (RECT::default(), RECT::default());
        let known = GetWindowRect(hwnd, &mut outer).is_ok()
            && DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut seen).cast(), size_of::<RECT>() as u32).is_ok();
        let edge = if known {
            [seen.left - outer.left, seen.top - outer.top, outer.right - seen.right, outer.bottom - seen.bottom].map(|e| e.clamp(0, 40))
        } else {
            [0; 4]
        };
        let (x, y, width, height) = (x as i32 - edge[0], y as i32 - edge[1], width as i32 + edge[0] + edge[2], height as i32 + edge[1] + edge[3]);
        let _ = SetWindowPos(hwnd, None, x, y, width, height, SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Ist `under` das Fenster, das man am Mauszeiger sähe, wenn `top` nicht davor wäre?
pub fn is_next_below(top: &Window, under: &Window) -> bool {
    let (top, under) = (HWND(top.hwnd() as _), HWND(under.hwnd() as _));
    unsafe {
        let mut point = POINT::default();
        if GetCursorPos(&mut point).is_err() {
            return false;
        }
        let mut next = GetTopWindow(None).ok();
        while let Some(window) = next {
            let mut area = RECT::default();
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32);
            let through = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
            if window != top
                && IsWindowVisible(window).as_bool()
                && cloaked == 0
                && !through
                && GetWindowRect(window, &mut area).is_ok()
                && (area.left..area.right).contains(&point.x)
                && (area.top..area.bottom).contains(&point.y)
            {
                return window == under;
            }
            next = GetWindow(window, GW_HWNDNEXT).ok();
        }
        false
    }
}

pub fn mouse_down() -> bool {
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        GetAsyncKeyState(if swapped { VK_RBUTTON } else { VK_LBUTTON }.0.into()) < 0
    }
}

pub fn title(web: &Raw) -> String {
    read(|p| unsafe { web.DocumentTitle(p) }).unwrap_or_default()
}
