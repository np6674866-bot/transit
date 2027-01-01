//! Zwei Seiten nebeneinander in einem Fenster.
//!
//! Zwei Tabs bilden ein Paar. Ist einer davon der aktive, sind beide zu sehen; andere Tabs
//! füllen das Fenster wie sonst. Die Leiste gilt immer für die Seite, die zuletzt benutzt wurde.

use tao::{
    dpi::PhysicalPosition,
    event::{ElementState, MouseButton, WindowEvent},
    window::CursorIcon,
};
use wry::{Rect, WebView};

use super::{Act, App, Win, rect};
use crate::{i18n::t, pages, platform};

/// Breite des Spalts zwischen den Seiten, an dem man zieht.
const GAP: f64 = 8.0;
/// So schmal darf eine Seite höchstens werden, als Anteil der Breite.
const LEAST: f64 = 0.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Split {
    pub left: u32,
    pub right: u32,
    /// Anteil der linken Seite an der Breite.
    pub at: f64,
}

impl Split {
    fn other(&self, id: u32) -> Option<u32> {
        if id == self.left {
            Some(self.right)
        } else if id == self.right {
            Some(self.left)
        } else {
            None
        }
    }

    /// Flächen der linken und der rechten Seite. `x`, `y`, Breite, Höhe.
    fn areas(&self, (x, y, width, height): (f64, f64, f64, f64)) -> [(f64, f64, f64, f64); 2] {
        let left = ((width - GAP) * self.at).round().max(1.0);
        [(x, y, left, height), (x + left + GAP, y, (width - left - GAP).max(1.0), height)]
    }
}

impl Win {
    /// Der Tab, der neben dem aktiven zu sehen ist.
    pub(super) fn partner(&self) -> Option<u32> {
        self.split.and_then(|s| s.other(self.active))
    }

    pub(super) fn shows(&self, id: u32) -> bool {
        id == self.active || self.partner() == Some(id)
    }

    /// Steht der Mauszeiger auf dem Spalt?
    fn on_gap(&self) -> bool {
        let Some(split) = self.split.filter(|_| self.partner().is_some() && !self.page_fullscreen) else { return false };
        let [left, right] = split.areas(self.split_area);
        let (x, y) = self.mouse;
        (left.0 + left.2..right.0).contains(&x) && (left.1..left.1 + left.3).contains(&y)
    }
}

impl App {
    /// Legt die Seiten in ihre Fläche und gibt die der aktiven zurück.
    pub(super) fn place_pages(&mut self, area: (f64, f64, f64, f64)) -> Rect {
        self.win.split_area = area;
        let whole = rect(area.0, area.1, area.2, area.3);
        let (active, partner) = (self.win.active, self.win.partner());
        let shown = partner.zip(self.win.split).filter(|_| !self.win.page_fullscreen);
        let Some((partner, split)) = shown else {
            // Ein Video im Vollbild bekommt den ganzen Bildschirm.
            if let Some(view) = partner.and_then(|id| self.tab(id)).and_then(|t| t.view.as_ref()) {
                let _ = view.set_visible(false);
            }
            if let Some(view) = self.view() {
                let _ = view.set_bounds(whole);
            }
            return whole;
        };
        let [left, right] = split.areas(area).map(|a| rect(a.0, a.1, a.2, a.3));
        let (mine, its) = if active == split.left { (left, right) } else { (right, left) };
        if let Some(view) = self.view() {
            let _ = view.set_bounds(mine);
        }
        if let Some(view) = self.tab(partner).and_then(|t| t.view.as_ref()) {
            let _ = view.set_bounds(its);
            let _ = view.set_visible(true);
        }
        mine
    }

    pub(super) fn partner_view(&self) -> Option<&WebView> {
        let id = self.win.partner()?;
        self.win.tabs.iter().find(|t| t.id == id)?.view.as_ref()
    }

    /// Zeigt den aktiven Tab links und einen anderen rechts; ohne Angabe eine neue Startseite.
    pub(super) fn split_with(&mut self, other: Option<u32>) {
        if self.win.app.is_some() {
            return;
        }
        let left = self.win.active;
        let right = match other.filter(|id| *id != left && self.index(*id).is_some()) {
            Some(id) => id,
            None => {
                // Der neue Tab erbt, ob es privat zugeht.
                let private = self.active_tab().private;
                let id = self.add_tab(pages::url("home"), Some(left));
                if let Some(tab) = self.tab(id).filter(|_| private) {
                    tab.private = true;
                    tab.icon.clear();
                }
                id
            }
        };
        self.end_split();
        self.win.split = Some(Split { left, right, at: 0.5 });
        self.select(right);
        self.save_session();
    }

    /// Löst das Paar auf; der aktive Tab bekommt wieder das ganze Fenster.
    pub(super) fn end_split(&mut self) {
        let partner = self.win.partner();
        if self.win.split.take().is_none() {
            return;
        }
        if let Some(id) = partner {
            self.retire(id);
        }
        self.layout();
    }

    pub(super) fn toggle_split(&mut self) {
        if self.win.partner().is_some() {
            self.end_split();
            self.save_session();
        } else {
            self.split_with(None);
        }
    }

    /// Ein Tab verschwindet aus dem Fenster. Gibt den Partner zurück, der ihn ersetzen soll.
    pub(super) fn leave_split(&mut self, id: u32) -> Option<u32> {
        let split = self.win.split?;
        let other = split.other(id)?;
        self.win.split = None;
        Some(other)
    }

    /// Eine der beiden sichtbaren Seiten wurde angeklickt: Ab jetzt gilt die Leiste für sie.
    pub(super) fn focus_shown(&mut self, id: u32) {
        if id != self.win.active && self.win.shows(id) {
            self.win.active = id;
            self.win.dirty = true;
        }
    }

    /// Ziehen am Spalt. `true`, wenn das Ereignis damit erledigt ist.
    pub(super) fn split_event(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let PhysicalPosition { x, y } = *position;
                let scale = self.win.window.scale_factor();
                self.win.mouse = (x / scale, y / scale);
                if self.win.dragging_split {
                    let (left, _, width, _) = self.win.split_area;
                    let at = (self.win.mouse.0 - left - GAP / 2.0) / (width - GAP).max(1.0);
                    if let Some(split) = &mut self.win.split {
                        // In der Mitte rastet der Spalt ein.
                        split.at = if (at - 0.5).abs() < 0.015 { 0.5 } else { at.clamp(LEAST, 1.0 - LEAST) };
                    }
                    self.layout();
                    return true;
                }
                let here = self.win.on_gap();
                if here != self.win.gap_cursor {
                    self.win.gap_cursor = here;
                    self.win.window.set_cursor_icon(if here { CursorIcon::EwResize } else { CursorIcon::Default });
                }
                here
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } if self.win.on_gap() => {
                self.win.dragging_split = true;
                true
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                std::mem::take(&mut self.win.dragging_split)
            }
            _ => false,
        }
    }

    /// Bringt den zweiten sichtbaren Tab auf den Bildschirm.
    pub(super) fn reveal_partner(&mut self) {
        let Some(id) = self.win.partner() else { return };
        self.wake(id);
        self.layout();
        if let Some(tab) = self.tab(id) {
            tab.suspended = false;
            if let Some(view) = &tab.view {
                platform::set_idle(view, false);
                let _ = view.set_visible(true);
            } else {
                self.notify(t("Die zweite Seite konnte nicht geöffnet werden"), Act::None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_leave_room_for_the_gap() {
        let split = Split { left: 1, right: 2, at: 0.5 };
        let [l, r] = split.areas((2.0, 80.0, 1008.0, 600.0));
        assert_eq!((l, r), ((2.0, 80.0, 500.0, 600.0), (510.0, 80.0, 500.0, 600.0)));
        assert_eq!((split.other(1), split.other(2), split.other(3)), (Some(2), Some(1), None));
    }
}
