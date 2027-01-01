//! Einrichtung unter Windows: ein einziges laufendes Transit, Startmenü, Standardbrowser.
//! Alles geschieht nur für den angemeldeten Nutzer und braucht keine Administratorrechte.

use std::{
    ffi::c_void,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use tao::{
    event_loop::EventLoopProxy,
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::{Icon, Window},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, ERROR_ALREADY_EXISTS, GetLastError},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
                StructuredStorage::PROPVARIANT,
            },
            Registry::{
                HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegSetKeyValueW,
            },
            Threading::{
                CREATE_NO_WINDOW, CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
                WaitForSingleObject,
            },
        },
        Storage::EnhancedStorage::{
            PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand, PKEY_AppUserModel_RelaunchDisplayNameResource,
            PKEY_AppUserModel_RelaunchIconResource,
        },
        UI::{
            Shell::{
                PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
                ASSOCF_NONE, ASSOCSTR_PROGID, AssocQueryStringW, IShellLinkW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
                SHChangeNotify, ShellExecuteW, ShellLink,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO, MessageBoxW,
                SW_SHOWNORMAL,
            },
        },
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, w},
};

use crate::{Ev, apps::{WebApp, icon_file}, i18n::{t, tf}};

const PROG_ID: &str = "TransitHTML";
const CLIENT: &str = r"Software\Clients\StartMenuInternet\Transit";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Transit";
/// Was zum Programm gehört; nur das wird kopiert und beim Entfernen gelöscht.
const FILES: [&str; 5] = ["transit.exe", "WebView2Loader.dll", "LICENSE", "DRITTE.md", "LIESMICH.md"];

// --- Nur ein Transit je Profil -------------------------------------------------------------

fn name(dir: &Path, kind: &str) -> HSTRING {
    let mut h = DefaultHasher::new();
    dir.to_string_lossy().to_lowercase().hash(&mut h);
    HSTRING::from(format!("Local\\Transit-{:016x}-{kind}", h.finish()))
}

/// Belegt das Profil. Läuft dort schon ein Transit, bekommt es die Adressen, und die Antwort ist
/// `false`. `wait` lässt einem gerade endenden Vorgänger Zeit.
pub fn claim(dir: &Path, args: &[String], wait: bool) -> bool {
    let until = Instant::now() + Duration::from_secs(if wait { 15 } else { 0 });
    unsafe {
        loop {
            // Die Marke bleibt absichtlich offen; Windows gibt sie mit dem Prozess frei.
            let Ok(mutex) = CreateMutexW(None, false, &name(dir, "da")) else { return true };
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return true;
            }
            let _ = CloseHandle(mutex);
            if Instant::now() >= until {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let inbox = dir.join("eingang");
        let stamp = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
        let _ = fs::create_dir_all(&inbox);
        let part = inbox.join(format!("{stamp}.tmp"));
        let _ = fs::write(&part, args.join("\n")).and_then(|()| fs::rename(&part, part.with_extension("txt")));
        // Das laufende Fenster darf sich nach vorn holen.
        const ANY: u32 = u32::MAX;
        let _ = AllowSetForegroundWindow(ANY);
        // Startet das andere gerade erst, lauscht es vielleicht noch nicht.
        for _ in 0..50 {
            if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &name(dir, "post")) {
                let _ = SetEvent(event);
                let _ = CloseHandle(event);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    false
}

/// Nimmt Adressen entgegen, die weitere Starts von Transit abgeben.
pub fn listen(dir: &Path, proxy: &EventLoopProxy<Ev>) {
    let (inbox, name, proxy) = (dir.join("eingang"), name(dir, "post"), proxy.clone());
    let _ = fs::remove_dir_all(&inbox);
    std::thread::spawn(move || unsafe {
        let Ok(event) = CreateEventW(None, false, false, &name) else { return };
        loop {
            WaitForSingleObject(event, INFINITE);
            let mut files: Vec<_> = fs::read_dir(&inbox).into_iter().flatten().flatten().map(|f| f.path()).collect();
            files.retain(|f| f.extension().is_some_and(|e| e == "txt"));
            files.sort();
            let mut lines = Vec::new();
            for file in files {
                lines.extend(fs::read_to_string(&file).unwrap_or_default().lines().map(String::from));
                let _ = fs::remove_file(&file);
            }
            if proxy.send_event(Ev::Handover(lines)).is_err() {
                return;
            }
        }
    });
}

// --- Einrichten ---------------------------------------------------------------------------

fn program_dir() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("Programs").join("Transit"))
}

fn shortcuts() -> impl Iterator<Item = PathBuf> {
    let menu = dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs"));
    [menu, dirs::desktop_dir()].into_iter().flatten().map(|d| d.join("Transit.lnk"))
}

pub fn is_installed() -> bool {
    let here = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    here.zip(program_dir()).is_some_and(|(a, b)| same(&a, &b))
}

fn set(key: &str, value: &str, text: &str) -> windows::core::Result<()> {
    let data = HSTRING::from(text);
    let bytes = (data.len() + 1) * 2;
    unsafe {
        let data = Some(data.as_ptr() as *const c_void);
        RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(value), REG_SZ.0, data, bytes as u32).ok()
    }
}

/// Kopiert Transit an seinen festen Platz, legt Verknüpfungen an und meldet es als Browser an.
/// Gibt das dortige Programm zurück.
pub fn install() -> Result<PathBuf, String> {
    let say = |e: std::io::Error| e.to_string();
    let target = program_dir().ok_or(t("kein Programmordner"))?;
    let exe = target.join("transit.exe");
    if !is_installed() {
        let here = std::env::current_exe().map_err(say)?;
        let source = here.parent().ok_or(t("kein Quellordner"))?;
        fs::create_dir_all(&target).map_err(say)?;
        for file in FILES {
            let from = if file == "transit.exe" { here.clone() } else { source.join(file) };
            let to = target.join(file);
            if !from.exists() {
                continue;
            }
            // Eine ältere, noch benutzte Fassung lässt sich nur zur Seite schieben.
            let old = target.join(format!("{file}.alt"));
            let _ = fs::remove_file(&old);
            let _ = fs::rename(&to, &old);
            fs::read(&from).and_then(|data| fs::write(&to, data)).map_err(say)?;
        }
    }
    register(&exe).map_err(|e| e.message())?;
    remove_predecessor();
    for link in shortcuts() {
        let _ = shortcut(&exe, &link, None);
    }
    Ok(exe)
}

fn register(exe: &Path) -> windows::core::Result<()> {
    let exe = exe.display().to_string();
    let (icon, open) = (format!("{exe},0"), format!("\"{exe}\" \"%1\""));
    let class = format!(r"Software\Classes\{PROG_ID}");
    let can = format!(r"{CLIENT}\Capabilities");
    set(&class, "", "Transit-Dokument")?;
    set(&format!(r"{class}\DefaultIcon"), "", &icon)?;
    set(&format!(r"{class}\shell\open\command"), "", &open)?;
    set(&format!(r"{class}\Application"), "ApplicationName", "Transit")?;
    set(&format!(r"{class}\Application"), "ApplicationIcon", &icon)?;
    set(CLIENT, "", "Transit")?;
    set(&format!(r"{CLIENT}\DefaultIcon"), "", &icon)?;
    set(&format!(r"{CLIENT}\shell\open\command"), "", &format!("\"{exe}\""))?;
    set(&can, "ApplicationName", "Transit")?;
    set(&can, "ApplicationDescription", t("Minimalistischer Browser mit Werbeblocker"))?;
    set(&can, "ApplicationIcon", &icon)?;
    set(&format!(r"{can}\StartMenu"), "StartMenuInternet", "Transit")?;
    for scheme in ["http", "https"] {
        set(&format!(r"{can}\URLAssociations"), scheme, PROG_ID)?;
    }
    for ending in [".htm", ".html"] {
        set(&format!(r"{can}\FileAssociations"), ending, PROG_ID)?;
    }
    set(r"Software\RegisteredApplications", "Transit", &can)?;
    set(UNINSTALL, "DisplayName", "Transit")?;
    set(UNINSTALL, "DisplayIcon", &icon)?;
    set(UNINSTALL, "Publisher", "Transit")?;
    set(UNINSTALL, "UninstallString", &format!("\"{exe}\" --entfernen"))?;
    unsafe {
        for value in [w!("NoModify"), w!("NoRepair")] {
            let one = 1u32;
            let data = Some((&raw const one).cast());
            RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL), value, REG_DWORD.0, data, 4).ok()?;
        }
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    refresh_install();
    Ok(())
}

/// Räumt ein installiertes Russet weg, den Vorgänger von Transit. Die Daten sind da schon umgezogen.
fn remove_predecessor() {
    unsafe {
        for key in [
            r"Software\Clients\StartMenuInternet\Russet",
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Russet",
            r"Software\Classes\RussetHTML",
        ] {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key));
        }
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, w!(r"Software\RegisteredApplications"), w!("Russet"));
    }
    for link in shortcuts() {
        let _ = fs::remove_file(link.with_file_name("Russet.lnk"));
    }
    if let Some(dir) = program_dir().map(|d| d.with_file_name("Russet")) {
        for file in ["russet.exe", "WebView2Loader.dll", "LICENSE", "DRITTE.md", "LIESMICH.md"] {
            let _ = fs::remove_file(dir.join(file));
            let _ = fs::remove_file(dir.join(format!("{file}.alt")));
        }
        let _ = fs::remove_dir(dir); // nur, wenn er leer ist
    }
}

/// Hält die Versionsnummer in der Windows-Liste der Programme aktuell.
pub fn refresh_install() {
    if is_installed() {
        let _ = set(UNINSTALL, "DisplayVersion", env!("CARGO_PKG_VERSION"));
    }
}

fn shortcut(exe: &Path, link: &Path, app: Option<&WebApp>) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(&HSTRING::from(exe))?;
        shell.SetDescription(&HSTRING::from(t("Im Web surfen")))?;
        if let Some(dir) = exe.parent() {
            shell.SetWorkingDirectory(&HSTRING::from(dir))?;
        }
        if let Some(app) = app {
            shell.SetArguments(&HSTRING::from(format!("--app={}", app.id)))?;
            shell.SetDescription(&HSTRING::from(app.url.as_str()))?;
            let icon = icon_file(&app.id);
            if icon.exists() {
                shell.SetIconLocation(&HSTRING::from(icon.as_path()), 0)?;
            }
            // Dieselbe Kennung wie das Fenster: So gehört beides in der Taskleiste zusammen.
            let store: IPropertyStore = shell.cast()?;
            store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(app_model(app).as_str()))?;
            store.Commit()?;
        }
        shell.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
    }
}

// --- Websites als Apps ----------------------------------------------------------------------

fn app_model(app: &WebApp) -> String {
    format!("Transit.App.{}", app.id)
}

/// Startet Transit noch einmal ohne die Kennung der Verknüpfung. Windows vererbt sie sonst an alle
/// Fenster des Programms, und der Browser stünde in der Taskleiste unter dem Symbol der App.
pub fn start_plain(args: &[String]) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(u32::MAX);
    }
    let start = |exe| std::process::Command::new(exe).args(args).arg("--direkt").spawn();
    std::env::current_exe().and_then(start).is_ok()
}

pub fn app_icon(app: &WebApp) -> Option<Icon> {
    Icon::from_path(icon_file(&app.id), None).ok()
}

/// Gibt dem Fenster einer App einen eigenen Platz in der Taskleiste, der sich auch anheften lässt.
pub fn mark_app_window(window: &Window, app: &WebApp) {
    let result = std::env::current_exe().map_err(windows::core::Error::from).and_then(|exe| unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(HWND(window.hwnd() as _))?;
        let icon = icon_file(&app.id);
        let icon = if icon.exists() { icon.display().to_string() } else { format!("{},0", exe.display()) };
        for (key, text) in [
            (&PKEY_AppUserModel_RelaunchCommand, format!("\"{}\" --app={}", exe.display(), app.id)),
            (&PKEY_AppUserModel_RelaunchDisplayNameResource, app.name.clone()),
            (&PKEY_AppUserModel_RelaunchIconResource, icon),
            (&PKEY_AppUserModel_ID, app_model(app)),
        ] {
            store.SetValue(key, &PROPVARIANT::from(text.as_str()))?;
        }
        Ok(())
    });
    if let Err(e) = result {
        eprintln!("Taskleiste: {e}");
    }
}

/// Legt eine App ins Startmenü und auf den Desktop. Transit wird dafür fest installiert, denn die
/// Verknüpfungen brauchen ein Programm, das nicht mehr umzieht.
pub fn create_app_links(app: &WebApp) -> Result<Vec<PathBuf>, String> {
    let exe = install()?;
    let mut made = Vec::new();
    for folder in shortcuts().filter_map(|l| l.parent().map(Path::to_path_buf)) {
        // Nie eine fremde Verknüpfung gleichen Namens überschreiben.
        let names = [app.name.clone(), format!("{} (Transit)", app.name), format!("{} {}", app.name, app.id)];
        let free = names.iter().map(|n| folder.join(format!("{n}.lnk"))).find(|l| !l.exists());
        let Some(link) = free else { continue };
        match shortcut(&exe, &link, Some(app)) {
            Ok(()) => made.push(link),
            Err(e) => eprintln!("{}: {e}", link.display()),
        }
    }
    if made.is_empty() { Err(t("keine Verknüpfung möglich").into()) } else { Ok(made) }
}

/// Öffnet Transit gerade Links aus anderen Programmen?
pub fn is_default() -> bool {
    let mut text = [0u16; 128];
    let mut length = text.len() as u32;
    let asked = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE, ASSOCSTR_PROGID, w!("https"), PCWSTR::null(), Some(PWSTR(text.as_mut_ptr())), &mut length,
        )
    };
    asked.is_ok() && String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1).min(128)]) == PROG_ID
}

/// Den Standardbrowser darf nur der Nutzer selbst festlegen; Windows zeigt dafür diese Seite.
pub fn choose_default() {
    unsafe {
        let page = w!("ms-settings:defaultapps?registeredAppUser=Transit");
        ShellExecuteW(None, w!("open"), page, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Aufgerufen aus der Windows-Liste der Programme.
pub fn uninstall(dir: &Path) {
    let Some(target) = program_dir() else { return };
    unsafe {
        let text = tf(
            t("Transit von diesem PC entfernen?\n\nLesezeichen, Verlauf und Anmeldungen bleiben erhalten. Sie liegen in\n{0}"),
            &[&dir.display()],
        );
        if MessageBoxW(None, &HSTRING::from(text), w!("Transit"), MB_YESNO | MB_ICONQUESTION) != IDYES {
            return;
        }
        if !claim(dir, &[], false) {
            MessageBoxW(None, &HSTRING::from(t("Bitte zuerst alle Fenster von Transit schließen.")), w!("Transit"), MB_OK | MB_ICONINFORMATION);
            return;
        }
        for key in [CLIENT, UNINSTALL, &format!(r"Software\Classes\{PROG_ID}")] {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key));
        }
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, w!(r"Software\RegisteredApplications"), w!("Transit"));
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    let apps: Vec<WebApp> = fs::read(dir.join("apps.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default();
    for link in shortcuts().chain(apps.into_iter().flat_map(|a| a.links)) {
        let _ = fs::remove_file(link);
    }
    if !is_installed() {
        return;
    }
    // Ein laufendes Programm kann sich nicht selbst löschen; das übernimmt gleich danach cmd.
    // Gelöscht werden nur unsere Dateien, der Ordner nur, wenn er dann leer ist.
    let files: String = FILES.iter().flat_map(|f| [format!(" \"{f}\""), format!(" \"{f}.alt\"")]).collect();
    let _ = std::process::Command::new("cmd")
        .raw_arg(format!("/D /C \"ping -n 3 127.0.0.1 >nul & del /q{files} & cd .. & rmdir \"{}\"\"", target.display()))
        .current_dir(&target)
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn();
}
