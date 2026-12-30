//! Mehrere Fenster: anlegen, wechseln, schließen und Tabs dazwischen umziehen.

use tao::{
    dpi::{PhysicalPosition, Position},
    event::WindowEvent,
    event_loop::EventLoopWindowTarget,
    window::WindowId,
};

use super::{split::Split, *};
use crate::profile::SavedWindow;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Was `make_window` außer der App noch wissen muss.
pub(super) struct Plan<'a> {
    pub no: u32,
    pub size: Option<(f64, f64, bool)>,
    pub at: Option<PhysicalPosition<f64>>,
    pub app: Option<WebApp>,
    pub sibling: Option<&'a platform::Host>,
}

pub(super) fn make_window(
    target: &EventLoopWindowTarget<Ev>,
    context: &mut WebContext,
    proxy: &EventLoopProxy<Ev>,
    speed: &str,
    plan: Plan,
) -> Result<Win> {
    let Plan { no, size, at, app, sibling } = plan;
    let (width, height, maximized) = size.unwrap_or((1240.0, 800.0, false));
    let least = if app.is_some() { 320.0 } else { 560.0 };
    let mut builder = WindowBuilder::new()
        .with_title(app.as_ref().map_or("Transit", |a| &a.name))
        .with_inner_size(LogicalSize::new(width.max(least), height.max(360.0)))
        .with_min_inner_size(LogicalSize::new(least, 300.0))
        .with_maximized(maximized)
        .with_decorations(false)
        .with_background_color(STRIP)
        .with_window_icon(app.as_ref().and_then(platform::app_icon).or_else(window_icon));
    if let Some(at) = at {
        builder = builder.with_position(Position::Physical(at.cast()));
    }
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_undecorated_shadow(true)
    };
    let window = builder.build(target)?;
    if let Some(app) = &app {
        platform::mark_app_window(&window, app);
    }
    let host = platform::Host::new(&window, proxy, speed, no, sibling);
    let bounds = rect(0.0, 0.0, 300.0, BAR_HEIGHT);
    let bar = build_ui(&host, &window, context, proxy, Pane::Bar(no), sibling.is_none(), bounds)?;
    Ok(Win {
        no,
        app,
        tabs: Vec::new(),
        side: None,
        gift: None,
        warm: None,
        wish: None,
        bar,
        popup: None,
        popup_ready: false,
        popup_script: None,
        popup_request: None,
        popup_visible: false,
        host,
        window,
        active: 0,
        focus: Pane::Bar(no),
        minimized: false,
        page_bounds: rect(0.0, BAR_HEIGHT, 800.0, 600.0),
        unfocused: None,
        trimmed: false,
        page_fullscreen: false,
        split: None,
        split_area: (0.0, 0.0, 1.0, 1.0),
        dragging_split: false,
        mouse: (-1.0, -1.0),
        gap_cursor: false,
        notice: None,
        pushed: Instant::now(),
        dirty: true,
        marks_dirty: true,
        bar_ready: false,
        focus_address: false,
    })
}

impl App {
    // --- Zwischen Fenstern wechseln -------------------------------------------------

    /// Macht ein Fenster zu dem, um das es gerade geht.
    pub(super) fn enter(&mut self, no: u32) -> bool {
        if self.win.no == no {
            return true;
        }
        let Some(i) = self.others.iter().position(|w| w.no == no) else { return false };
        std::mem::swap(&mut self.win, &mut self.others[i]);
        true
    }

    /// Wechselt zu dem Fenster, in dem ein Tab liegt.
    pub(super) fn enter_tab(&mut self, id: u32) -> bool {
        let holds = |w: &Win| {
            w.tabs.iter().chain(&w.side).chain(w.warm.as_ref().map(|w| &w.tab)).any(|t| t.id == id)
        };
        if holds(&self.win) {
            return true;
        }
        let no = self.others.iter().find(|w| holds(w)).map(|w| w.no);
        no.is_some_and(|no| self.enter(no))
    }

    /// Führt etwas für jedes Fenster aus und kehrt danach zum jetzigen zurück.
    pub(super) fn each(&mut self, mut run: impl FnMut(&mut Self)) {
        let current = self.win.no;
        let mut all: Vec<_> = self.wins().map(|w| w.no).collect();
        all.sort_unstable();
        for no in all {
            if self.enter(no) {
                run(self);
            }
        }
        self.enter(current);
    }

    pub(super) fn wins(&self) -> impl Iterator<Item = &Win> {
        std::iter::once(&self.win).chain(&self.others)
    }

    /// Alle Tabs aller Fenster, ohne die Claude-Leiste.
    pub(super) fn all_tabs(&self) -> impl Iterator<Item = &Tab> {
        self.wins().flat_map(|w| &w.tabs)
    }

    pub(super) fn touch_all(&mut self) {
        self.win.dirty = true;
        self.others.iter_mut().for_each(|w| w.dirty = true);
    }

    /// Wechselt in ein normales Browserfenster, am liebsten das zuletzt benutzte.
    pub(super) fn enter_browser(&mut self) -> bool {
        let front = self.front;
        let best = self.wins().filter(|w| w.app.is_none()).max_by_key(|w| (w.no == front, w.no)).map(|w| w.no);
        best.is_some_and(|no| self.enter(no))
    }

    fn raise_window(&mut self) {
        self.front = self.win.no;
        self.win.window.set_minimized(false);
        self.win.window.set_focus();
    }

    // --- Anlegen --------------------------------------------------------------------

    /// Bestellt die Fenster der letzten Sitzung, oder ein leeres, wenn das nicht gewünscht ist.
    pub(super) fn order_browser(&mut self, urls: Vec<String>) {
        let session = &self.profile.session;
        let mut saved = SavedWindow { window: session.window, ..Default::default() };
        if self.profile.settings.restore_session {
            (saved.tabs, saved.active, saved.split) = (session.tabs.clone(), session.active, session.split);
            let more = session.more.clone();
            self.orders.extend(more.into_iter().map(|saved| Order::Browser { saved, urls: Vec::new(), quiet: true }));
        }
        self.orders.push(Order::Browser { saved, urls, quiet: false });
    }

    pub(super) fn new_window(&mut self) {
        let saved = SavedWindow { window: Some(self.window_size()), ..Default::default() };
        self.orders.push(Order::Browser { saved, urls: Vec::new(), quiet: false });
    }

    pub(super) fn open_app(&mut self, id: &str) {
        let open = self.wins().find(|w| w.app.as_ref().is_some_and(|a| a.id == id)).map(|w| w.no);
        if let Some(no) = open {
            self.enter(no);
            return self.raise_window();
        }
        match self.profile.apps.iter().find(|a| a.id == id) {
            Some(app) => self.orders.push(Order::App(app.clone())),
            // Die Verknüpfung hat ihre App überlebt: dann wenigstens den Browser zeigen.
            None => self.show_browser(Vec::new()),
        }
    }

    /// Öffnet Adressen im Browser und holt ihn nach vorn; legt ihn an, falls nur Apps offen sind.
    pub(super) fn show_browser(&mut self, urls: Vec<String>) {
        if self.enter_browser() {
            self.raise_window();
            urls.into_iter().for_each(|url| self.open_tab(url, None, false));
        } else {
            self.order_browser(urls);
        }
    }

    /// Legt bestellte Fenster an.
    pub fn open_windows(&mut self, target: &EventLoopWindowTarget<Ev>) {
        for order in std::mem::take(&mut self.orders) {
            let no = self.next_win;
            self.next_win += 1;
            let scale = self.win.window.scale_factor();
            let (size, app, at) = match &order {
                Order::Browser { saved, .. } => (saved.window, None, None),
                Order::App(app) => (app.window.or(Some((1100.0, 760.0, false))), Some(app.clone()), None),
                Order::Torn { size, .. } => {
                    let at = self.win.window.cursor_position().ok();
                    let at = at.map(|c| PhysicalPosition::new(c.x - 110.0 * scale, c.y - 22.0 * scale));
                    (Some((size.0, size.1, false)), None, at)
                }
            };
            let plan = Plan { no, size, at, app, sibling: Some(&self.win.host) };
            let made = make_window(target, &mut self.context, &self.proxy, &self.profile.settings.speed, plan);
            let win = match made {
                Ok(win) => win,
                Err(e) => {
                    eprintln!("Fenster: {e}");
                    if let Order::Torn { tab, .. } = order {
                        // Der Tab darf dabei nicht verloren gehen.
                        let id = tab.id;
                        self.win.tabs.push(*tab);
                        self.select(id);
                    }
                    self.notify("Das Fenster konnte nicht geöffnet werden", Act::None);
                    continue;
                }
            };
            let before = self.front;
            let quiet = matches!(order, Order::Browser { quiet: true, .. });
            self.others.push(std::mem::replace(&mut self.win, win));
            self.front = no;
            match order {
                Order::Browser { saved, urls, .. } => self.fill(saved, urls),
                Order::App(app) => self.fill(SavedWindow::default(), vec![app.url]),
                Order::Torn { tab, .. } => {
                    self.receive(*tab, 0);
                    if platform::mouse_down() {
                        self.flying = Some(no);
                        let _ = self.win.window.drag_window();
                    }
                }
            }
            if quiet {
                self.front = before;
                self.enter(before);
            }
            self.win.window.set_focus();
            self.save_session();
        }
    }

    /// Füllt ein neues Fenster mit Tabs und zeigt den richtigen davon.
    pub(super) fn fill(&mut self, saved: SavedWindow, urls: Vec<String>) {
        let mut active = saved.active;
        for url in saved.tabs {
            self.add_tab(pages::modernize(url), None);
        }
        for url in urls {
            active = self.win.tabs.len();
            self.add_tab(url, None);
        }
        if self.win.tabs.is_empty() {
            self.add_tab(pages::url("home"), None);
        }
        let id = |i: usize| self.win.tabs.get(i).map(|t| t.id);
        self.win.split = saved.split.filter(|s| s.0 != s.1).and_then(|(l, r, at)| {
            Some(Split { left: id(l)?, right: id(r)?, at: if at.is_finite() { at.clamp(0.2, 0.8) } else { 0.5 } })
        });
        let first = self.win.tabs[active.min(self.win.tabs.len() - 1)].id;
        self.layout();
        self.select(first);
    }

    // --- Tabs umziehen ----------------------------------------------------------------

    /// Nimmt einen Tab aus dem jetzigen Fenster heraus. Er lebt dabei weiter.
    fn take_tab(&mut self, id: u32) -> Option<Tab> {
        let i = self.index(id)?;
        self.hide_popup();
        if self.win.page_fullscreen {
            self.set_page_fullscreen(false);
        }
        let partner = self.leave_split(id);
        let tab = self.win.tabs.remove(i);
        if self.win.active == id && !self.win.tabs.is_empty() {
            self.select(partner.unwrap_or(self.win.tabs[i.min(self.win.tabs.len() - 1)].id));
        } else if partner.is_some() {
            self.layout();
        }
        self.win.dirty = true;
        Some(tab)
    }

    /// Hängt einen Tab in das jetzige Fenster ein und zeigt ihn.
    fn receive(&mut self, mut tab: Tab, at: usize) {
        if let Some(view) = &tab.view
            && let Err(e) = self.win.host.adopt(&self.win.window, view)
        {
            eprintln!("Umzug: {e}");
            // Notfalls lädt die Seite im neuen Fenster neu.
            tab.pending = Some(tab.shared.url());
            tab.scripts = platform::Scripts::default();
            tab.view = None;
        }
        tab.was = None;
        let id = tab.id;
        self.win.tabs.insert(at.min(self.win.tabs.len()), tab);
        self.layout();
        self.select(id);
    }

    /// Ein Tab wurde aus der Leiste gezogen, die Maustaste ist womöglich noch gedrückt.
    pub(super) fn tear_tab(&mut self, id: u32) {
        if self.win.app.is_some() || self.index(id).is_none() {
            return;
        }
        if self.win.tabs.len() == 1 {
            // Der einzige Tab nimmt sein Fenster mit.
            if platform::mouse_down() {
                if self.win.window.is_maximized() {
                    self.win.window.set_maximized(false);
                }
                self.flying = Some(self.win.no);
                let _ = self.win.window.drag_window();
            }
            return;
        }
        let (width, height, _) = self.window_size();
        if let Some(tab) = self.take_tab(id) {
            self.orders.push(Order::Torn { tab: Box::new(tab), size: (width, height) });
        }
    }

    /// Verschiebt einen Tab in ein bestimmtes anderes Fenster; ein leeres Fenster verschwindet.
    pub(super) fn send_tab(&mut self, id: u32, to: u32, at: usize) {
        let from = self.win.no;
        if from == to || !self.others.iter().any(|w| w.no == to) {
            return;
        }
        let Some(tab) = self.take_tab(id) else { return };
        self.enter(to);
        self.receive(tab, at);
        self.raise_window();
        if self.others.iter().any(|w| w.no == from && w.tabs.is_empty()) {
            self.drop_window(from);
            // GTK zeichnet die Seite erst wieder, wenn sie neu eingeblendet wird.
            if cfg!(target_os = "linux")
                && let Some(view) = self.view()
            {
                let _ = view.set_visible(false);
                self.reveal(id);
            }
        }
        self.save_session();
    }

    /// Browserfenster, über dessen Tab-Leiste der Mauszeiger steht, und die Stelle darin.
    fn strip_below(&self, except: u32) -> Option<(u32, usize)> {
        let cursor = self.win.window.cursor_position().ok()?;
        self.wins().filter(|w| w.no != except && w.app.is_none() && !w.minimized).find_map(|w| {
            let (at, size) = (w.window.inner_position().ok()?, w.window.inner_size());
            let scale = w.window.scale_factor();
            let (x, y) = ((cursor.x - f64::from(at.x)) / scale, (cursor.y - f64::from(at.y)) / scale);
            let inside = (0.0..f64::from(size.width) / scale).contains(&x) && (0.0..44.0).contains(&y);
            // So breit sind Tabs höchstens; auf eine Stelle genau kommt es hier nicht an.
            inside.then(|| (w.no, ((x / 220.0).round() as usize).min(w.tabs.len())))
        })
    }

    /// Das gezogene Fenster wurde losgelassen: über einer anderen Tab-Leiste zieht es dort ein.
    pub(super) fn land(&mut self) {
        let Some(no) = self.flying.filter(|_| !platform::mouse_down()) else { return };
        self.flying = None;
        if let Some((to, at)) = self.strip_below(no)
            && self.enter(no)
        {
            let ids: Vec<_> = self.win.tabs.iter().map(|t| t.id).collect();
            for (i, id) in ids.into_iter().enumerate() {
                self.enter(no);
                self.send_tab(id, to, at + i);
            }
        }
    }

    // --- Schließen --------------------------------------------------------------------

    /// Schließt das jetzige Fenster; das letzte beendet das Programm.
    pub(super) fn close_window(&mut self) {
        if self.others.is_empty() {
            return self.request_quit();
        }
        self.remember_app_size();
        let browsers = self.wins().filter(|w| w.app.is_none()).count();
        if self.win.app.is_none() && browsers == 1 {
            // Nur noch Apps bleiben offen: Das hier ist die Sitzung, die wiederkommen soll.
            self.save_session();
        } else if self.win.app.is_none() {
            let urls = self.win.tabs.iter().filter(|t| !t.private).map(Tab::address);
            self.closed.extend(urls.filter(|u| u.starts_with("http") && !pages::is_internal(u)));
            let extra = self.closed.len().saturating_sub(25);
            self.closed.drain(..extra);
        }
        self.drop_window(self.win.no);
        self.save_session();
    }

    fn drop_window(&mut self, no: u32) {
        let old = if self.win.no == no {
            if self.others.is_empty() {
                return;
            }
            let last = self.others.pop().expect("eben geprüft");
            std::mem::replace(&mut self.win, last)
        } else {
            let Some(i) = self.others.iter().position(|w| w.no == no) else { return };
            self.others.remove(i)
        };
        if self.flying == Some(no) {
            self.flying = None;
        }
        if self.front == no {
            self.front = self.win.no;
        }
        // Laufende Downloads hängen an ihrem Tab und ziehen deshalb mit um.
        let mut old = old;
        for tab in old.tabs.drain(..).chain(old.side.take()) {
            if let Some(view) = &tab.view
                && self.profile.downloads.busy(tab.id)
            {
                let _ = self.win.host.adopt(&self.win.window, view);
            }
            self.park(tab);
        }
        for tab in &self.parked {
            if let Some(view) = &tab.view {
                let _ = self.win.host.adopt(&self.win.window, view);
            }
        }
    }

    /// Größe des Fensters ohne Maximierung, soweit bekannt.
    pub(super) fn window_size(&self) -> (f64, f64, bool) {
        let w = &self.win.window;
        if w.is_maximized() || w.fullscreen().is_some() {
            let (width, height, _) = self.profile.session.window.unwrap_or((1240.0, 800.0, false));
            return (width, height, false);
        }
        let size = w.inner_size().to_logical::<f64>(w.scale_factor());
        (size.width, size.height, false)
    }

    pub(super) fn remember_app_size(&mut self) {
        let maximized = self.win.window.is_maximized();
        let size = self.win.window.inner_size().to_logical::<f64>(self.win.window.scale_factor());
        let Some(open) = &self.win.app else { return };
        if let Some(app) = self.profile.apps.iter_mut().find(|a| a.id == open.id) {
            app.window = match app.window {
                Some((w, h, _)) if maximized => Some((w, h, true)),
                _ => Some((size.width, size.height, maximized)),
            };
            self.profile.save_apps();
        }
    }

    // --- Ereignisse ---------------------------------------------------------------------

    pub fn window_event(&mut self, key: WindowId, event: &WindowEvent) {
        let Some(no) = self.wins().find(|w| w.window.id() == key).map(|w| w.no) else { return };
        self.enter(no);
        if self.split_event(event) {
            self.enter(self.front);
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.close_window(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.layout(),
            WindowEvent::Focused(on) => {
                if *on {
                    self.front = no;
                }
                self.window_focus(*on);
            }
            _ => {}
        }
        self.enter(self.front);
    }
}
