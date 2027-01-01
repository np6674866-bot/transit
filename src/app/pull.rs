//! Tabs mit der Maus aus einem Fenster ziehen und in ein anderes hinein.
//!
//! Sobald man einen Tab bewegt, entsteht unsichtbar ein leeres Fenster. Zieht man ihn aus der
//! Leiste, bekommt es den Tab und steht im selben Moment unter dem Mauszeiger. Unter Windows
//! rutscht der Tab wieder in eine Leiste, sobald er darüber ist, und lässt sich dort gleich weiter
//! verschieben; das leere Fenster wartet dann auf das nächste Mal.
//!
//! Dafür bewegt Transit das Fenster selbst. Das Ziehen durch Windows läuft in einer eigenen
//! Schleife, die sich nicht zuverlässig abbrechen und wieder aufnehmen lässt.

use std::time::{Duration, Instant};

use serde_json::json;
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};

use super::{App, Order, PUSH_EVERY, Tab, Win};
use crate::{SIDE, platform};

/// So lange wartet ein leeres Fenster darauf, gebraucht zu werden.
const SPARE_TIME: Duration = Duration::from_secs(20);
/// So lange muss ein Fenster, das an seiner Leiste gezogen wird, über einer anderen stehen. Wer es
/// nur daran vorbeischiebt, will es nicht hineinlegen.
const DWELL: Duration = Duration::from_millis(350);
/// Ein umgezogenes WebView hat für einen Augenblick kein Bild. So lange bleibt das neue Fenster verhüllt.
const VEIL: Duration = Duration::from_millis(45);
/// So weit unter einer Leiste muss der Zeiger gewesen sein, bevor sie den Tab wieder annimmt. Sonst
/// spränge er bei jeder kleinen Handbewegung zwischen den Fenstern hin und her.
const CLEAR: f64 = 90.0;

/// Ein Fenster, das am Mauszeiger hängt.
pub(super) struct Flight {
    pub no: u32,
    /// Gezogen wird der Tab selbst und nicht nur das Fenster.
    by_tab: bool,
    /// Die Leiste darunter: Fenster, Stelle und seit wann. Und ob sie den Platz schon zeigt.
    over: Option<(u32, usize, Instant)>,
    shown: bool,
    /// Leiste, die der Zeiger erst verlassen muss, und wie weit. Meist die, aus der der Tab kam.
    avoid: Option<(u32, f64)>,
    /// Abstand des Mauszeigers von der Ecke des Fensters, falls Transit es selbst bewegt. Ohne die
    /// Vergrößerung des Bildschirms gerechnet, denn die kann auf dem nächsten eine andere sein.
    grip: Option<(f64, f64)>,
    last: (f64, f64),
    /// Eingerastet am Bildschirmrand; und die Größe davor.
    snapped: Option<Snap>,
    size: PhysicalSize<u32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Snap {
    Left,
    Right,
    Whole,
}

/// Leiste unter dem Mauszeiger.
struct Strip {
    no: u32,
    at: usize,
    /// Abstand vom linken Rand des Fensters.
    x: f64,
}

impl App {
    // --- Das Fenster auf Vorrat ---------------------------------------------------------

    /// Ein Tab wird bewegt: Vielleicht verlässt er gleich die Leiste.
    pub(super) fn prepare_spare(&mut self) {
        if let Some((_, since)) = &mut self.spare {
            *since = Instant::now();
        } else if self.win.app.is_none() && self.win.tabs.len() > 1 && !self.orders.iter().any(|o| matches!(o, Order::Spare)) {
            self.orders.push(Order::Spare);
        }
    }

    pub(super) fn spare_until(&self) -> Option<Instant> {
        self.spare.as_ref().map(|s| s.1 + SPARE_TIME)
    }

    pub(super) fn drop_old_spare(&mut self) {
        if self.flight.is_none() && self.spare_until().is_some_and(|at| at <= Instant::now()) {
            self.spare = None;
        }
    }

    /// Meldung aus der Leiste des leeren Fensters. `true`, wenn sie von dort kam.
    pub(super) fn spare_says(&mut self, no: u32, body: &str) -> bool {
        let Some((win, _)) = self.spare.as_mut().filter(|s| s.0.no == no) else { return false };
        win.bar_ready |= body.contains("\"cmd\":\"ready\"");
        true
    }

    // --- Heraus ---------------------------------------------------------------------------

    /// Ein Tab wurde aus der Leiste gezogen, die Maustaste ist meist noch gedrückt.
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
                self.fly(true);
            }
            return;
        }
        let (width, height, _) = self.window_size();
        // Der Tab, der hier nachrückt, darf dem neuen Fenster nicht den Vordergrund nehmen.
        self.quiet = true;
        let tab = self.take_tab(id);
        self.quiet = false;
        let Some(tab) = tab else { return };
        match self.spare.take() {
            Some((win, _)) => self.launch(win, tab, (width, height)),
            None => self.orders.push(Order::Torn { tab: Box::new(tab), size: (width, height) }),
        }
    }

    /// Linke obere Ecke eines neuen Fensters, dessen erster Tab unter dem Mauszeiger liegen soll.
    pub(super) fn under_cursor(&self) -> Option<PhysicalPosition<f64>> {
        let scale = self.win.window.scale_factor();
        let c = self.win.window.cursor_position().ok()?;
        Some(PhysicalPosition::new(c.x - 110.0 * scale, c.y - 22.0 * scale))
    }

    fn launch(&mut self, win: Win, tab: Tab, size: (f64, f64)) {
        let at = self.under_cursor();
        let (source, no) = (self.win.no, win.no);
        self.others.push(std::mem::replace(&mut self.win, win));
        self.front = no;
        self.win.window.set_inner_size(LogicalSize::new(size.0, size.1));
        if let Some(at) = at {
            self.win.window.set_outer_position(at);
        }
        self.win.marks_dirty = true;
        self.receive(tab, 0);
        // Erst zeigen, wenn Tab und Seite an ihrem Platz sind.
        self.push_now();
        platform::veil(&self.win.window, true);
        self.veiled = Some((no, Instant::now()));
        self.win.window.set_visible(true);
        self.win.window.set_focus();
        if platform::mouse_down() {
            self.fly_from(true, Some((source, CLEAR)));
        }
        self.save_session();
    }

    /// Zeigt das verhüllte Fenster, sobald es so weit ist, oder mit `now` sofort.
    pub(super) fn unveil(&mut self, now: bool) {
        let Some((no, _)) = self.veiled.take_if(|v| now || v.1.elapsed() >= VEIL) else { return };
        if let Some(win) = self.wins().find(|w| w.no == no) {
            platform::veil(&win.window, false);
        }
    }

    fn push_now(&mut self) {
        self.win.dirty = true;
        self.win.pushed = Instant::now().checked_sub(PUSH_EVERY * 2).unwrap_or(self.win.pushed);
        self.push_window();
    }

    /// Hängt das jetzige Fenster an den Mauszeiger.
    pub(super) fn fly(&mut self, by_tab: bool) {
        // Liegt schon eine Leiste darunter, ist erst einmal dieses Fenster gemeint.
        let under = self.strip_below(self.win.no).map(|s| (s.no, 44.0));
        self.fly_from(by_tab, under);
    }

    fn fly_from(&mut self, by_tab: bool, avoid: Option<(u32, f64)>) {
        let window = &self.win.window;
        let cursor = window.cursor_position().map_or((0.0, 0.0), |c| (c.x, c.y));
        let scale = window.scale_factor();
        let corner = window.outer_position().ok().map(|p| ((cursor.0 - f64::from(p.x)) / scale, (cursor.1 - f64::from(p.y)) / scale));
        let grip = corner.filter(|_| by_tab && platform::MOVES_WINDOWS);
        self.flight = Some(Flight {
            no: self.win.no,
            by_tab,
            over: None,
            shown: false,
            avoid,
            grip,
            last: cursor,
            snapped: None,
            size: window.inner_size(),
        });
        if grip.is_some() {
            platform::release_mouse();
        } else {
            let _ = window.drag_window();
        }
    }

    /// Zieht das Fenster dem Mauszeiger nach. Am Bildschirmrand nimmt es wie gewohnt die halbe oder,
    /// oben, die ganze Fläche ein.
    fn follow(&mut self) {
        let Some(flight) = &mut self.flight else { return };
        let (no, Some(grip)) = (flight.no, flight.grip) else { return };
        let Some(win) = std::iter::once(&self.win).chain(&self.others).find(|w| w.no == no) else { return };
        let Ok(c) = win.window.cursor_position() else { return };
        if (c.x, c.y) == flight.last {
            return;
        }
        flight.last = (c.x, c.y);
        // Grenzt dort ein weiterer Bildschirm an, ist es kein Rand, sondern der Weg hinüber.
        let screen = platform::work_area();
        let area = screen.map(|s| s.0);
        let snap = screen.and_then(|((x, y, width, _), [left, top, right])| match () {
            () if left && c.x <= x + 2.0 => Some(Snap::Left),
            () if right && c.x >= x + width - 3.0 => Some(Snap::Right),
            () if top && c.y <= y + 2.0 => Some(Snap::Whole),
            () => None,
        });
        let changed = snap != flight.snapped;
        if changed {
            flight.snapped = snap;
            if snap.is_none() {
                win.window.set_inner_size(flight.size);
            }
        }
        if let (Some(snap), Some((x, y, width, height))) = (snap, area) {
            let (left, wide) = match snap {
                Snap::Left => (x, width / 2.0),
                Snap::Right => (x + width / 2.0, width / 2.0),
                Snap::Whole => (x, width),
            };
            if changed {
                platform::place(&win.window, (left, y, wide, height));
            }
        } else {
            let scale = win.window.scale_factor();
            platform::move_to(&win.window, (c.x - grip.0 * scale, c.y - grip.1 * scale));
        }
    }

    /// Das Fenster wird an seiner Leiste gezogen. Mit einem einzigen Tab darf es dabei in ein
    /// anderes einziehen.
    pub(super) fn drag_by_bar(&mut self) {
        let others = self.others.iter().any(|w| w.app.is_none());
        if self.win.app.is_none() && self.win.tabs.len() == 1 && others {
            self.fly(false);
        } else {
            let _ = self.win.window.drag_window();
        }
    }

    // --- Hinein -----------------------------------------------------------------------------

    /// Browserfenster, über dessen Tab-Leiste der Mauszeiger steht und das dort auch zu sehen ist.
    fn strip_below(&self, flying: u32) -> Option<Strip> {
        let cursor = self.win.window.cursor_position().ok()?;
        let top = self.wins().find(|w| w.no == flying)?;
        self.wins().filter(|w| w.no != flying && w.app.is_none() && !w.minimized && !w.page_fullscreen).find_map(|w| {
            let (at, size) = (w.window.inner_position().ok()?, w.window.inner_size());
            let scale = w.window.scale_factor();
            let (x, y) = ((cursor.x - f64::from(at.x)) / scale, (cursor.y - f64::from(at.y)) / scale);
            let width = f64::from(size.width) / scale;
            let inside = (0.0..width).contains(&x) && (0.0..44.0).contains(&y);
            if !inside || !platform::is_next_below(&top.window, &w.window) {
                return None;
            }
            // So breit sind die Tabs dort, wenn noch einer dazukommt.
            let each = ((width - 180.0) / (w.tabs.len() + 1) as f64).clamp(40.0, 220.0);
            Some(Strip { no: w.no, at: ((x / each) as usize).min(w.tabs.len()), x })
        })
    }

    /// Ist der Mauszeiger noch in der Nähe der Leiste eines bestimmten Fensters?
    fn near_strip(&self, no: u32, reach: f64) -> bool {
        let Some(w) = self.wins().find(|w| w.no == no) else { return false };
        let (Ok(cursor), Ok(at)) = (w.window.cursor_position(), w.window.inner_position()) else { return false };
        let scale = w.window.scale_factor();
        let (x, y) = ((cursor.x - f64::from(at.x)) / scale, (cursor.y - f64::from(at.y)) / scale);
        let width = f64::from(w.window.inner_size().width) / scale;
        (-reach..width + reach).contains(&x) && (-reach..reach).contains(&y)
    }

    /// Das Fenster am Mauszeiger hat sich bewegt.
    pub(super) fn hover(&mut self) {
        let Some(flight) = &self.flight else { return };
        let (no, live, avoid) = (flight.no, flight.grip.is_some(), flight.avoid);
        if !platform::mouse_down() {
            return;
        }
        self.unveil(false);
        self.follow();
        let near = avoid.is_some_and(|(strip, reach)| self.near_strip(strip, reach));
        if let Some(flight) = self.flight.as_mut().filter(|_| !near) {
            flight.avoid = None;
        }
        let strip = self.strip_below(no).filter(|s| !near || avoid.is_none_or(|a| a.0 != s.no));
        if live {
            if let Some(strip) = strip {
                self.swallow(no, strip);
            }
            return;
        }
        let Some(flight) = &mut self.flight else { return };
        let wait = if flight.by_tab { Duration::ZERO } else { DWELL };
        let before = flight.over;
        flight.over = strip.as_ref().map(|s| (s.no, s.at, before.filter(|b| b.0 == s.no).map_or_else(Instant::now, |b| b.2)));
        let ripe = flight.over.filter(|o| o.2.elapsed() >= wait);
        let moved = ripe.map(|o| (o.0, o.1)) != before.map(|o| (o.0, o.1)) || ripe.is_some() != flight.shown;
        if !moved {
            return;
        }
        flight.shown = ripe.is_some();
        if let Some(old) = before.filter(|b| ripe.is_none_or(|r| r.0 != b.0)) {
            self.landing(old.0, None);
        }
        if let Some((to, at, _)) = ripe {
            self.landing(to, Some((no, at)));
        }
    }

    /// Zeigt in einer Leiste den Platz, an dem der Tab landen würde, oder nimmt ihn wieder weg.
    fn landing(&self, to: u32, tab: Option<(u32, usize)>) {
        let Some(target) = self.wins().find(|w| w.no == to) else { return };
        let tab = tab.and_then(|(no, at)| {
            let tab = self.wins().find(|w| w.no == no)?.tabs.first()?;
            Some(json!({ "at": at, "title": tab.title, "icon": tab.icon }))
        });
        let _ = target.bar.evaluate_script(&format!("transit.landing({})", json!(tab)));
    }

    /// Nimmt den Tab aus dem Fenster am Mauszeiger sofort in eine Leiste auf. Die Maustaste ist noch
    /// gedrückt; die Leiste übernimmt das Ziehen.
    fn swallow(&mut self, no: u32, strip: Strip) {
        if !self.enter(no) || self.win.tabs.len() != 1 || self.win.side.is_some() {
            return;
        }
        self.flight = None;
        self.unveil(true);
        self.hide_popup();
        self.win.window.set_visible(false);
        let tab = self.win.tabs.remove(0);
        let id = tab.id;
        self.enter(strip.no);
        // Das leere Fenster bleibt für den Fall, dass der Tab gleich wieder herausgezogen wird.
        if let Some(i) = self.others.iter().position(|w| w.no == no) {
            let mut empty = self.others.remove(i);
            (empty.active, empty.split, empty.notice, empty.page_fullscreen) = (0, None, None, false);
            self.spare = Some((empty, Instant::now()));
        }
        self.receive(tab, strip.at);
        self.raise_window();
        self.push_now();
        let _ = self.win.bar.evaluate_script(&format!("transit.hold({})", json!({ "id": id, "x": strip.x })));
        self.save_session();
    }

    /// Das gezogene Fenster wurde losgelassen: über einer anderen Tab-Leiste zieht es dort ein.
    pub(super) fn land(&mut self) {
        if platform::mouse_down() {
            return self.hover();
        }
        let Some(flight) = self.flight.take() else { return };
        if flight.snapped == Some(Snap::Whole) && self.enter(flight.no) {
            self.win.window.set_inner_size(flight.size);
            self.win.window.set_maximized(true);
        }
        // Losgelassen über einer Leiste heißt immer: dort hinein.
        let below = self.strip_below(flight.no).filter(|_| flight.grip.is_some()).map(|s| (s.no, s.at));
        let shown = flight.over.filter(|_| flight.shown).map(|o| (o.0, o.1));
        let Some((to, at)) = shown.or(below) else { return };
        self.landing(to, None);
        if self.enter(flight.no) {
            let ids: Vec<_> = self.win.tabs.iter().map(|t| t.id).collect();
            for (i, id) in ids.into_iter().enumerate() {
                self.enter(flight.no);
                self.send_tab(id, to, at + i);
            }
        }
    }

    /// Holt die Tabs aller anderen Browserfenster in das jetzige.
    pub(super) fn gather(&mut self) {
        let here = self.win.no;
        let tabs: Vec<_> = self.others.iter().filter(|w| w.app.is_none()).flat_map(|w| &w.tabs).map(|t| t.id).collect();
        let shown = self.win.active;
        for id in tabs.into_iter().filter(|id| *id != SIDE) {
            if self.enter_tab(id) {
                self.send_tab(id, here, usize::MAX);
            }
        }
        self.enter(here);
        self.select(shown);
    }
}
