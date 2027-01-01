# Transit

<img src="assets/icon.png" width="96" alt="Logo: ein Planet zieht vor seinem Stern vorbei">

Ein minimalistischer Browser für den PC, geschrieben in Rust, mit eingebautem Werbeblocker.

## Starten (Windows)

ZIP entpacken und `transit.exe` öffnen. `WebView2Loader.dll` muss daneben liegen bleiben.
Windows 11 und aktuelle Windows-10-Systeme bringen alles Nötige mit; sonst führt Transit
beim Start zur Downloadseite der WebView2-Laufzeit.

Die Datei ist nicht signiert. Windows zeigt deshalb beim ersten Start „Der Computer wurde
durch Windows geschützt“: *Weitere Informationen* → *Trotzdem ausführen*.

## Installieren und Standardbrowser

*Einstellungen → Transit auf diesem PC → Installieren* legt Transit unter
`%LOCALAPPDATA%\Programs\Transit` ab, mit Symbol im Startmenü und auf dem Desktop. *Festlegen*
installiert es bei Bedarf und öffnet die Windows-Einstellungen; den letzten Klick auf
„Standard festlegen“ verlangt Windows von dir selbst. Entfernen lässt es sich wie jedes Programm
über *Windows-Einstellungen → Apps*. Lesezeichen und Anmeldungen bleiben dabei erhalten.

Die Oberfläche gibt es auf Deutsch und Englisch (*Einstellungen → Sprache*); ohne Auswahl richtet sie
sich nach dem System.

Neue Versionen lädt Transit im Hintergrund und tauscht sie beim nächsten Beenden ein.

## Android

`Transit-Android.apk` aus den [Veröffentlichungen](https://github.com/np6674866-bot/transit/releases)
laden und öffnen; Android fragt einmal, ob der Browser oder Dateimanager Apps installieren darf. Ab
Android 8. Es gibt Tabs, private Tabs, Werbeblocker (auch für YouTube), Lesezeichen, Verlauf,
PC-Ansicht, Websites als Apps auf dem Startbildschirm und den Mini-Player: Video in den Vollbildmodus
schalten und Transit verlassen. Videos und Musik laufen hinter anderen Apps und bei ausgeschaltetem
Bildschirm weiter, mit Steuerung in der Benachrichtigung. Updates meldet die App selbst.
Herunterziehen lädt eine Seite neu, ein dunkler Modus färbt helle Webseiten um, und übersetzt wird
wie unter Windows auf dem Gerät. Die Claude-Leiste gibt es nur unter Windows.

## Bedienung

| Taste | Wirkung |
| --- | --- |
| Strg+T / Strg+W | Tab öffnen / schließen |
| Strg+N | Neues Fenster |
| Strg+Umschalt+T | Geschlossenen Tab wieder öffnen |
| Strg+Umschalt+N | Neuer privater Tab |
| Strg+Umschalt+A | Offene Tabs durchsuchen |
| Strg+Umschalt+S | Geteilte Ansicht: zwei Seiten nebeneinander |
| Strg+Tab, Strg+1…9 | Tab wechseln |
| Strg+L, F6 | Adressleiste |
| Alt+← / Alt+→ | Zurück / vor |
| Strg+R, F5 | Neu laden |
| Strg+D | Lesezeichen setzen oder bearbeiten |
| Strg+Umschalt+O / Strg+Umschalt+B | Lesezeichen verwalten / Leiste ein und aus |
| Strg+H | Verlauf |
| Strg+Umschalt+M | Mini-Player |
| Strg+J | Downloads |
| Strg+E | Claude-Seitenleiste |
| Strg+Umschalt+E | Bildschirmfoto der Seite an Claude |
| Strg+, | Einstellungen |
| F11 | Vollbild |

In der Adressleiste ergänzt Transit bekannte Adressen („tw“ → twitch.tv). Mit einem Kürzel
suchst du direkt auf einer Seite: `yt` YouTube, `tw` Twitch, `wiki` Wikipedia, `maps` Google Maps,
`ama` Amazon, `gh` GitHub, `steam` Steam, zum Beispiel `yt lofi`.

Tabs lassen sich mit der Maus verschieben. Nach unten aus der Leiste gezogen, bekommt ein Tab sein
eigenes Fenster; über der Leiste eines anderen Fensters rutscht er hinein. Rechtsklick auf einen Tab
zeigt weitere Befehle.
„Neben der offenen Seite zeigen“ teilt das
Fenster zwischen zwei Tabs, am Spalt dazwischen lässt sich ziehen. Rechtsklick auf eine Kachel der Startseite bearbeitet oder entfernt sie. Das Schild in der
Adressleiste schaltet den Blocker für eine Seite ab.

## Claude

Strg+E oder der Stern rechts oben öffnet claude.ai neben der Seite; du brauchst dort ein Konto.
Bei offener Leiste gibt es zwei weitere Knöpfe: Der eine schreibt den Text der offenen Seite (oder
die Markierung) in Claudes Eingabefeld, die Kamera hängt ein Bildschirmfoto der Seite an. Das Foto
kommt auch, wenn du bei Claude `@bildschirm` tippst. Von allein sieht Claude nichts, und
abgeschickt wird erst, wenn du es tust. Claude kann die Seite nicht selbst bedienen
wie die Chrome-Erweiterung: WebView2 bietet deren Seitenleisten-Schnittstelle nicht an.

## Mehrere Fenster

Zieh einen Tab aus der Leiste heraus, und er bekommt ein eigenes Fenster. Die Seite läuft dabei
weiter, auch ein Video. Zurück geht es, indem du den Tab auf die Leiste des anderen Fensters
ziehst, oder über Rechtsklick auf den Tab. Alle offenen Fenster kommen beim nächsten Start wieder.

## Websites als Apps

*Menü → Als App ablegen* macht aus einer Website ein eigenes Programm: eigenes Fenster ohne Tabs
und Adressleiste, eigenes Symbol auf dem Desktop, im Startmenü und in der Taskleiste. Name und
Symbol kommen von der Website. Links zu anderen Seiten öffnen sich im normalen Browser.
Entfernen lässt sie sich über ihr Menü oder unter *Einstellungen → Apps*.

## Übersetzen

Ist eine Seite nicht auf Deutsch, erscheint in der Adressleiste ein Übersetzen-Knopf. Transit
rechnet mit den Sprachmodellen aus Firefox direkt auf deinem PC; der Text wird nicht verschickt.
Beim ersten Mal lädt es je Sprache einmalig 25 bis 80 MB. Übersetzt wird, was zu sehen ist, der
Rest folgt beim Scrollen. Währenddessen braucht Transit etwa 400 MB mehr Arbeitsspeicher
(bei anderen Sprachen als Englisch mehr) und gibt ihn 8 Sekunden nach dem letzten Satz zurück.

## Mini-Player

Läuft auf einer Seite ein Video, holt der Knopf in der Adressleiste es in ein kleines Fenster, das
über allen anderen bleibt. Der Tab dahinter wird solange weder angehalten noch entladen.

## Tempo

- Bleibt die Maus kurz auf einer Kachel oder tippst du auf der Startseite eine bekannte Adresse,
  lädt die Seite schon unsichtbar und stumm. Beim Klick oder Enter ist sie im besten Fall fertig.
- Links derselben Website holt die Engine, sobald die Maus darauf ruht.
- YouTube bekommt die nächsten Videos und Vorschaubilder, bevor sie beim Scrollen gebraucht werden.
- Der Blocker läuft als Regelwerk in der Engine statt jede Anfrage einzeln an Transit zu schicken.
  Unter *Einstellungen → Werbeblocker → Filter* steht dann „Schnellmodus aktiv“. Klappt das auf
  einem PC nicht, prüft Transit wie früher jede Anfrage selbst; blockiert wird in beiden Fällen.

*Einstellungen → Tempo* schaltet das Vorausladen ab und bietet „Schnell“, „Ausgewogen“ und
„Sparsam“. „Schnell“ kann auf großen Seiten doppelt so viel Arbeitsspeicher brauchen.

## Arbeitsspeicher

Tabs, die länger nicht zu sehen waren (Standard: 15 Minuten), werden entladen. Beim Anklicken
laden sie neu. Ausgenommen sind Tabs mit Ton, Downloads oder angefangenen Eingaben. Einstellbar
unter *Einstellungen → Arbeitsspeicher*, dort steht auch die Speichergrenze (Standard: 1 GB), ab der
Hintergrund-Tabs schon nach 2 Minuten entladen werden. *Menü → Speicher freigeben* zeigt den
Verbrauch und entlädt sofort. Verdeckte Tabs werden nach einer Minute angehalten, und nach
5 Minuten ohne Eingabe (bei „Sparsam“ nach 20 Sekunden) gibt Transit ungenutzten Arbeitsspeicher
an Windows zurück. Der größte Teil des Verbrauchs entsteht in der
Web-Engine (WebView2), nicht in Transit selbst.

## Sicherheit und Privatsphäre

- Seiten öffnen immer über HTTPS. Geht das nicht, bietet die Fehlerseite an, sie trotzdem zu öffnen.
- Tracking-Anhängsel (`utm_source`, `fbclid`, …) werden aus Links entfernt.
- Private Tabs hinterlassen keinen Verlauf; Cookies verschwinden mit dem letzten privaten Tab.

## Werbeblocker

- Netzfilter: [adblock-rust](https://github.com/brave/adblock-rust) (die Engine aus Brave) prüft
  jede Anfrage, auch aus Service-Workern. Im Schnellmodus übernimmt das die Engine mit
  denselben Listen.
- Listen: uBlock Origin, EasyList, EasyList Germany, EasyPrivacy, auf Wunsch Cookie-Banner.
  Ein Stand ist eingebaut, danach wird täglich aktualisiert.
- Scriptlets von uBlock Origin, unter anderem gegen Werbung in YouTube-Videos.
- Twitch: Die Werbung steckt dort im Videostream selbst und lässt sich nicht einfach sperren.
  Das Skript [vaft](https://github.com/ryanbr/TwitchAdSolutions) wechselt während der Werbung
  auf einen werbefreien Ersatzstream. Twitch ändert das regelmäßig. Kommt wieder Werbung durch,
  hilft *Einstellungen → Filter → Jetzt aktualisieren*; das lädt auch das neueste Twitch-Skript.

## Daten

Transit hieß bis Version 0.8 „Russet“ und davor „Kontur“. Beim ersten Start übernimmt es deren Daten
samt Lesezeichen, Einstellungen und Anmeldungen.

Alles liegt lokal in `%LOCALAPPDATA%\Transit` (Linux: `~/.local/share/Transit`). Transit selbst
sendet nichts über dich. Es lädt Filterlisten und Updates von GitHub und auf Wunsch
Sprachmodelle von Mozilla (gespeichert bei Google Cloud).

## Bauen

```sh
cargo build --release                      # auf Windows oder Linux
tools/package-windows.sh                   # Windows-ZIP unter Linux (mingw-w64)
tools/build-android.sh                     # APK (Android-SDK und NDK)
```

Linux braucht `libwebkit2gtk-4.1-dev`. Dort zählt die Engine blockierte Anfragen nicht mit;
gedacht ist Transit für Windows.

```sh
cargo test                                 # Logik und Filter
cargo test -- --ignored update_from_network
TRANSIT_DUMP=/tmp/k.json cargo test dump_scripts -- --ignored
TRANSIT_DUMP=/tmp/k.json node tests/pages.mjs   # Twitch/YouTube-Nachbau in Chromium
TRANSIT_DUMP_DIR=/tmp/ext cargo test dump_extension -- --ignored
TRANSIT_DUMP_DIR=/tmp/ext node tests/blocker.mjs # Blocker in der Engine
TRANSIT_DUMP_DIR=/tmp/ext cargo test downloads_models -- --ignored
TRANSIT_DUMP_DIR=/tmp/ext node tests/translate.mjs
TRANSIT_DUMP=/tmp/k.json node tests/mini.mjs     # braucht einen Bildschirm
tools/update-assets.sh                     # eingebaute Listen erneuern
```

| Datei | Aufgabe |
| --- | --- |
| `src/app.rs` | Fenster, Tabs, Ereignisse |
| `src/shield.rs`, `src/lists.rs` | Werbeblocker und Listen |
| `src/rules.rs`, `ui/blocker/` | Blocker als Regelwerk der Engine |
| `src/app/windows.rs` | Mehrere Fenster, Tabs umziehen |
| `src/apps.rs`, `src/app/webapps.rs` | Websites als Apps |
| `android/app` | Bedienung der Android-App (Java) |
| `android/kern` | Werbeblocker als Bibliothek für Android |
| `src/translate.rs`, `src/translate-page.js`, `ui/translator*.js` | Übersetzer |
| `src/update.rs`, `.github/workflows/release.yml` | Neue Versionen |
| `src/platform/setup.rs` | Installation und Standardbrowser |
| `src/content.js` | Teil des Blockers, der in Seiten läuft |
| `src/platform/` | WebView2 (Windows) und WebKitGTK (Linux) |
| `ui/` | Leiste, Startseite, Einstellungen |

## Lizenz

GPL-3.0-or-later. Hinweise zu fremdem Code stehen in `DRITTE.md`. Eingebaut sind Filterlisten und Scriptlets von uBlock Origin (GPL-3.0),
EasyList (GPL-3.0 / CC BY-SA 3.0) und das Twitch-Skript von TwitchAdSolutions (MIT, © 2020
TwitchAdSolutions Contributors).

Die Fotos stammen aus der [Sammlung von elementary OS](https://github.com/elementary/wallpapers)
und stehen unter eigenen, freien Lizenzen (nicht unter der GPL):

| Foto | Quelle | Lizenz |
| --- | --- | --- |
| Schlucht (Ashim D’Silva) | unsplash.com/photos/WeYamle9fDM | CC0 |
| Dolomiten | unsplash.com/photos/yrwpJwDNSHE | CC0 |
| Erde (SpaceX) | unsplash.com/photos/VBNb52J8Trk | CC0 |
| Steg | unsplash.com/photos/ces8_Bo7bhQ | CC0 |
| Farn | unsplash.com/photos/_1UF_3TlKcQ | Unsplash-Lizenz |
| Brandung (Nattu Adnan) | unsplash.com/photos/Ai2TRdvI6gM | Unsplash-Lizenz |
| Blüte (TJ Holowaychuk) | unsplash.com/photos/iGrsa9rL11o | Unsplash-Lizenz |
| Yosemite-Tal (Aniket Deole) | unsplash.com/photos/M6XC789HLe8 | Unsplash-Lizenz |
| Half Dome | pexels.com/photo/2440024 | Pexels-Lizenz |
