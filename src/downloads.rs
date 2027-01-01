//! Liste der laufenden und früheren Downloads.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::{i18n::t, profile::now, shield::host_of};

const KEEP: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Active,
    Paused,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Download {
    pub id: u64,
    pub name: String,
    pub path: PathBuf,
    /// Woher die Datei kommt, zur Anzeige.
    pub site: String,
    /// Vollständige Adresse, um es noch einmal zu versuchen.
    #[serde(default)]
    pub url: String,
    pub received: u64,
    /// 0, wenn der Server die Größe nicht nennt.
    pub total: u64,
    pub state: State,
    pub note: String,
    pub at: u64,
    /// Tab, der den Download trägt; nur in dieser Sitzung gültig.
    #[serde(skip)]
    pub tab: u32,
    /// Lässt sich an derselben Stelle fortsetzen.
    #[serde(skip)]
    pub resumable: bool,
}

impl Download {
    /// Läuft oder wartet nur; in beiden Fällen hängt noch ein Tab daran.
    pub fn running(&self) -> bool {
        matches!(self.state, State::Active | State::Paused)
    }

    pub fn new(tab: u32, path: PathBuf, url: String, total: u64) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // Fortlaufend innerhalb einer Sitzung, verschieden über Sitzungen hinweg.
        let _ = NEXT.compare_exchange(0, now() * 1000, Ordering::Relaxed, Ordering::Relaxed);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            name: path.file_name().map_or("Datei".into(), |n| n.to_string_lossy().into_owned()),
            path,
            site: host_of(&url).unwrap_or_default(),
            url,
            received: 0,
            total,
            state: State::Active,
            note: String::new(),
            at: now(),
            tab,
            resumable: false,
        }
    }
}

#[derive(Default)]
pub struct Downloads {
    /// Neueste zuerst.
    pub list: Vec<Download>,
    /// Etwas ist fertig geworden, seit die Liste zuletzt offen war.
    pub fresh: bool,
}

impl Downloads {
    pub fn restore(mut list: Vec<Download>) -> Self {
        for d in list.iter_mut().filter(|d| d.running()) {
            d.state = State::Failed;
            d.note = t("Beim Beenden abgebrochen").into();
        }
        Self { list, fresh: false }
    }

    pub fn add(&mut self, download: Download) {
        self.list.insert(0, download);
        // Laufende nie verdrängen.
        while self.list.len() > KEEP
            && let Some(i) = self.list.iter().rposition(|d| !d.running())
        {
            self.list.remove(i);
        }
    }

    pub fn get(&mut self, id: u64) -> Option<&mut Download> {
        self.list.iter_mut().find(|d| d.id == id)
    }

    /// Neuer Zustand; `None`, wenn sich nichts geändert hat.
    pub fn update(&mut self, id: u64, state: State, note: String, resumable: bool) -> Option<&Download> {
        let d = self.list.iter_mut().find(|d| d.id == id && d.state != state)?;
        d.resumable = resumable;
        d.state = state;
        d.note = note;
        if state == State::Done {
            d.received = d.received.max(d.total);
            self.fresh = true;
        }
        Some(d)
    }

    pub fn active(&self) -> usize {
        self.list.iter().filter(|d| d.state == State::Active).count()
    }

    pub fn busy(&self, tab: u32) -> bool {
        self.list.iter().any(|d| (d.running() || d.resumable) && d.tab == tab)
    }

    /// Gemeinsamer Fortschritt der laufenden Downloads; `None`, wenn eine Größe fehlt.
    pub fn progress(&self) -> Option<f64> {
        let (mut received, mut total) = (0, 0);
        for d in self.list.iter().filter(|d| d.state == State::Active) {
            if d.total == 0 {
                return None;
            }
            received += d.received;
            total += d.total;
        }
        (total > 0).then(|| (received as f64 / total as f64).min(1.0))
    }

    pub fn clear(&mut self) {
        self.list.retain(Download::running);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, total: u64) -> Download {
        Download::new(1, PathBuf::from("/tmp").join(name), "https://a.de/x".into(), total)
    }

    #[test]
    fn tracks_progress_and_results() {
        let mut d = Downloads::default();
        let (a, b) = (item("a.zip", 100), item("b.zip", 300));
        let (ia, ib) = (a.id, b.id);
        assert_ne!(ia, ib);
        d.add(a);
        d.add(b);
        d.get(ia).unwrap().received = 100;
        assert_eq!((d.active(), d.progress(), d.busy(1), d.busy(2)), (2, Some(0.25), true, false));
        assert_eq!(d.update(ia, State::Done, String::new(), false).unwrap().name, "a.zip");
        assert!(d.fresh && d.update(ia, State::Done, String::new(), false).is_none());
        d.update(ib, State::Paused, String::new(), true);
        assert!(d.busy(1) && d.active() == 0 && d.progress().is_none());
        d.update(ib, State::Active, String::new(), false);
        assert_eq!(d.active(), 1);
        d.clear();
        assert_eq!(d.list.len(), 1);
        d.add(item("c", 0));
        assert_eq!(d.progress(), None);
    }

    #[test]
    fn restore_and_limit() {
        let mut d = Downloads::restore(vec![item("alt", 5)]);
        assert_eq!((d.list[0].state, d.active()), (State::Failed, 0));
        d.add(item("läuft", 5));
        for i in 0..KEEP + 20 {
            let x = item(&i.to_string(), 1);
            let id = x.id;
            d.add(x);
            d.update(id, State::Done, String::new(), false);
        }
        assert_eq!((d.list.len(), d.active()), (KEEP, 1));
    }
}
