//! Websites als eigene Programme ablegen, öffnen und wieder entfernen.

use super::*;
use crate::apps;

impl App {
    /// Lässt sich die offene Seite als App ablegen?
    pub(super) fn can_be_app(&self) -> bool {
        let tab = self.active_tab();
        let url = tab.address();
        self.win.app.is_none() && !tab.private && url.starts_with("http") && !pages::is_internal(&url)
    }

    /// Das Menü ist offen: die Seite nach Name und Symbolen fragen.
    pub(super) fn ask_app(&mut self) {
        let handle = self.shield.content_handle();
        if self.can_be_app()
            && let Some(view) = self.view()
        {
            let _ = view.evaluate_script(&format!("{handle}&&{handle}.app()"));
        }
    }

    /// Antwort der Seite. Holt Beschreibung und Symbol im Hintergrund.
    pub(super) fn draft_app(&self, id: u32, url: String, message: &Value) {
        let asked = self.win.popup_request.as_ref().is_some_and(|r| r.kind == "app");
        if !asked || id != self.win.active {
            return;
        }
        let text = |key: &str| message[key].as_str().unwrap_or("").to_string();
        let (title, manifest) = (text("title"), text("manifest"));
        let icons: Vec<_> = strings(&message["icons"]).into_iter().take(6).collect();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let draft = apps::draft(&url, &title, &manifest, &icons);
            let _ = proxy.send_event(Ev::AppDraft(id, draft));
        });
    }

    pub(super) fn show_app_draft(&mut self, id: u32, draft: apps::Draft) {
        if id == self.win.active
            && self.win.popup_request.as_ref().is_some_and(|r| r.kind == "app")
            && let Some(popup) = &self.win.popup
        {
            let _ = popup.evaluate_script(&format!("transit.app({})", json!(draft)));
        }
    }

    pub(super) fn install_app(&mut self, args: &Value) {
        self.hide_popup();
        let Some(url) = args["url"].as_str().filter(|u| u.starts_with("http")) else { return };
        let mut app = WebApp::new(args["name"].as_str().unwrap_or(""), url);
        let images: Vec<_> = args["images"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(size, data)| Some((size.parse().ok()?, BASE64_STANDARD.decode(data.as_str()?).ok()?)))
            .collect();
        let icon = apps::icon_file(&app.id);
        if let Some(data) = apps::ico(&images) {
            let made = icon.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| lists::write_atomic(&icon, &data));
            if let Err(e) = made {
                eprintln!("Symbol: {e}");
            }
        }
        // Dieselbe Seite noch einmal abgelegt: Name und Symbol erneuern statt verdoppeln.
        if let Some(i) = self.profile.apps.iter().position(|a| a.id == app.id) {
            let old = self.profile.apps.remove(i);
            old.links.iter().for_each(|l| drop(std::fs::remove_file(l)));
            app.window = old.window;
        }
        match platform::create_app_links(&app) {
            Ok(links) => app.links = links,
            Err(e) => {
                eprintln!("App: {e}");
                return self.notify(t("Die App konnte nicht angelegt werden"), Act::None);
            }
        }
        let id = app.id.clone();
        self.profile.apps.push(app);
        self.profile.save_apps();
        self.refresh_settings_pages();
        self.open_app(&id);
    }

    pub(super) fn remove_app(&mut self, id: &str) {
        let Some(i) = self.profile.apps.iter().position(|a| a.id == id) else { return };
        let app = self.profile.apps.remove(i);
        app.links.iter().for_each(|l| drop(std::fs::remove_file(l)));
        let _ = std::fs::remove_file(apps::icon_file(&app.id));
        self.profile.save_apps();
        self.refresh_settings_pages();
        let open = self.wins().find(|w| w.app.as_ref().is_some_and(|a| a.id == id)).map(|w| w.no);
        if let Some(no) = open {
            // War es das letzte Fenster, geht es im Browser weiter.
            if self.others.is_empty() {
                let url = self.active_tab().address();
                self.win.app = None;
                self.win.marks_dirty = true;
                self.layout();
                return self.navigate(self.win.active, url);
            }
            self.enter(no);
            self.close_window();
        }
    }

    /// Andere Browserfenster für das Menü eines Tabs: Nummer und Name.
    pub(super) fn other_windows(&self) -> Vec<(u32, String)> {
        let here = self.win.no;
        let others = self.wins().filter(|w| w.no != here && w.app.is_none());
        others
            .map(|w| (w.no, w.tabs.iter().find(|t| t.id == w.active).map_or(String::new(), |t| t.title.clone())))
            .collect()
    }
}
