"""Bedient Transit auf einem Android-Gerät oder Emulator und macht dabei Bilder.
Aufruf: probelauf.py <apk> [ton]. Nur für Wegwerf-Geräte: Daten von Transit werden gelöscht."""
import base64, http.server, os, re, subprocess, sys, threading, time

APP = 'app.transit.browser'
hier = os.path.dirname(os.path.abspath(__file__))
fehler = []
os.makedirs('bilder', exist_ok=True)

def adb(*a, roh=False, t=90):
    r = subprocess.run(['adb', *a], capture_output=True, timeout=t)
    return r.stdout if roh else r.stdout.decode('utf-8', 'replace') + r.stderr.decode('utf-8', 'replace')

def bild(name):
    if "isn't responding" in adb('shell', 'dumpsys', 'window', 'windows') or 'Application Not Responding' in adb('shell', 'dumpsys', 'window', 'windows'): baum()
    data = adb('exec-out', 'screencap', '-p', roh=True)
    open(f'bilder/{name}.png', 'wb').write(data)
    subprocess.run(['convert', f'bilder/{name}.png', '-resize', '420x', '-quality', '72', f'bilder/{name}.jpg'])
    if not os.path.exists(f'bilder/{name}.jpg'):
        print('Kein Bild', name, adb('devices').strip().splitlines()[-1:], flush=True); return
    print(f'BILD {name}', base64.b64encode(open(f'bilder/{name}.jpg', 'rb').read()).decode(), flush=True)

def baum():
    for _ in range(6):
        adb('shell', 'rm', '-f', '/sdcard/b.xml'); adb('shell', 'uiautomator', 'dump', '/sdcard/b.xml')
        x = adb('shell', 'cat', '/sdcard/b.xml')
        haengt = re.search(r'text="([^"]*) isn(?:\'|&apos;|&#39;|’)t responding"', x)
        if haengt:
            # Hängt etwas vom Emulator selbst, wegtippen; Transit darf nicht hängen.
            print('Hängt:', haengt.group(1), flush=True)
            if 'Transit' in haengt.group(1): fehler.append('Transit reagiert nicht')
            k = re.search(r'text="Wait"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', x)
            if k:
                l, o, r, u = map(int, k.groups())
                adb('shell', 'input', 'tap', str((l + r) // 2), str((o + u) // 2)); time.sleep(2)
            continue
        if '<hierarchy' in x: return x
        time.sleep(1)
    return ''

def finde(text, x=None, oben=False):
    """Mitte des ersten Elements, dessen Text oder Beschreibung passt. Mit oben=True des letzten:
    Die Tab-Übersicht liegt über der Leiste, und beide haben Knöpfe mit denselben Namen."""
    knoten = re.findall(r'<node [^>]*>', x or baum())
    for n in reversed(knoten) if oben else knoten:
        if re.search(rf'(text|content-desc)="{text}"', n):
            a, b, c, d = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', n).groups())
            return (a + c) // 2, (b + d) // 2
    return None

def warte(*woerter, sekunden=20):
    """Der Bildschirminhalt, sobald alle Wörter darin stehen; Texte aus Webseiten kommen verzögert."""
    bis = time.time() + sekunden
    while True:
        x = baum()
        if all(w in x for w in woerter) or time.time() > bis: return x
        time.sleep(1)

def zustand(wann):
    print('Prozess', wann, adb('shell', 'pidof', APP).strip(), flush=True)

def starte():
    """Startet Transit. Beim frischen Emulator starten sich die Google-Play-Dienste oft noch einmal neu, und Android
    beendet dabei alle Apps, die sie benutzen. Nur dann gibt es einen zweiten Versuch."""
    for _ in range(3):
        print(adb('shell', 'am', 'start', '-W', '-n', f'{APP}/.MainActivity').strip()); time.sleep(8)
        x = warte('YouTube', 'Wikipedia', sekunden=45)
        if adb('shell', 'pidof', APP).strip(): return x
        grund = [l for l in adb('logcat', '-d').splitlines() if f':{APP}/' in l and 'in dying proc com.google.android.gms' in l]
        if not grund: return x
        print('Neustart wegen der Play-Dienste:', grund[-1][:200], flush=True)
        adb('logcat', '-c')
    return x

def tippe(text, warte=1.5, oben=False):
    # Knöpfe in Webseiten meldet Android oft erst Sekunden, nachdem sie zu sehen sind.
    bis = time.time() + 15
    while not (p := finde(text, oben=oben)) and time.time() < bis: time.sleep(1)
    if not p:
        fehler.append(f'nicht gefunden: {text}')
        print('Nicht gefunden:', text, 'im Baum:', re.findall(r'(?:text|content-desc)="([^"]+)"', baum())[:30], flush=True)
        return False
    adb('shell', 'input', 'tap', str(p[0]), str(p[1]))
    time.sleep(warte)
    return True

def oeffne(url, warte=8):
    adb('shell', 'am', 'start', '-a', 'android.intent.action.VIEW', '-c', 'android.intent.category.BROWSABLE', '-d', url, APP)
    time.sleep(warte)

def pruefe(name, ok, mehr=''):
    print(('OK     ' if ok else 'FEHLER ') + name, mehr, flush=True)
    if not ok: fehler.append(name)

staende = []     # was die Tonseite von sich meldet

class Still(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith('/stand?'):
            staende.append((time.time(), dict(re.findall(r'(\w+)=([\d.]+)', self.path))))
            self.send_response(204); self.end_headers(); return
        super().do_GET()
    def __init__(self, *a): super().__init__(*a, directory=hier)
    def log_message(self, *a): pass
threading.Thread(target=http.server.ThreadingHTTPServer(('0.0.0.0', 8123), Still).serve_forever, daemon=True).start()
SEITE = 'http://10.0.2.2:8123/'

def ende():
    crash = adb('logcat', '-d', '-b', 'crash')
    pruefe('Kein Absturz', APP not in crash, crash[:3500] if APP in crash else '')
    print('\n'.join(l[:300] for l in adb('logcat', '-d').splitlines() if APP in l and re.search(r'died|kill|ANR|crash|Force', l, re.I))[-3000:])
    if fehler:
        print('Fehler:', '; '.join(fehler)); sys.exit(1)
    print('Android: alles in Ordnung.')

def ablauf():
    print(adb('install', '-r', '-g', sys.argv[1], t=300).strip())
    adb('shell', 'pm', 'clear', APP); adb('shell', 'cmd', 'locale', 'set-app-locales', APP, '--locales', 'de-DE')
    print('WebView:', re.findall(r'Current WebView package.*', adb('shell', 'dumpsys', 'webviewupdate'))[:1])
    adb('shell', 'settings', 'put', 'secure', 'immersive_mode_confirmations', 'confirmed')
    adb('shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1')     # der Emulator selbst hängt manchmal
    adb('logcat', '-c'); time.sleep(20)
    x = starte()
    bild('start'); zustand('nach dem Start')
    pruefe('Startseite mit Kacheln', 'YouTube' in x and 'Wikipedia' in x)

    oeffne(SEITE + 'blocker.html', 9); x = warte('ERGEBNIS'); bild('blocker'); zustand('nach dem Link')
    pruefe('Link öffnet einen zweiten Tab', 'text="2"' in x)
    e = (re.search(r'ERGEBNIS [^"]*', x) or [''])[0]
    pruefe('Blocker', all(w in e for w in ('werbung=gesperrt', 'tracker=ge', 'ersatz=geladen/object', 'eigen=geladen', 'flaeche=0')), e)

    # Adressleiste mit Vorschlägen
    p = finde('Suchen oder Adresse|10\\.0\\.2\\.2', x); adb('shell', 'input', 'tap', str(p[0]), str(p[1])); time.sleep(2)
    adb('shell', 'input', 'text', 'wiki'); time.sleep(2); bild('tippen'); x = baum()
    pruefe('Vorschläge', 'Wikipedia' in x and 'wikipedia.org' in x)
    tippe('Wikipedia', 9); bild('wikipedia'); pruefe('Vorschlag öffnet die Seite', 'ikipedia' in baum())

    tippe('Menü'); bild('menue'); tippe('Lesezeichen')     # der Stern oben im Menü
    tippe('Tabs', 2); bild('tabs'); x = baum(); pruefe('Tab-Übersicht', 'Startseite' in x and 'In Tabs suchen' in x and 'Neuer Tab' in x)
    tippe('In Tabs suchen'); adb('shell', 'input', 'text', 'wiki'); time.sleep(2); bild('tabsuche'); x = baum()
    pruefe('In Tabs suchen', 'Wikipedia' in x and 'text="Startseite"' not in x)
    adb('shell', 'input', 'keyevent', '--longpress', *['KEYCODE_DEL'] * 5); time.sleep(1); adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1)
    tippe('Startseite', 3, oben=True); bild('gewechselt'); x = warte('Hinzufügen', sekunden=8); pruefe('Tab gewechselt', 'Hinzufügen' in x and 'In Tabs suchen' not in x)
    adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1); adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(2)

    # PC-Ansicht, privater Tab, Website als App
    oeffne(SEITE + 'agent.html', 5); x = baum(); pruefe('Kennung wie ein Browser', 'Mobile Safari' in x and '; wv' not in x and 'Version/4' not in x, (re.search(r'Mozilla[^"]*', x) or [''])[0])
    tippe('Menü'); tippe('PC-Ansicht', 5); x = baum(); bild('pc'); pruefe('PC-Ansicht', 'X11; Linux' in x and 'Mobile' not in x)
    adb('shell', 'am', 'start', '-n', f'{APP}/.AppActivity', '-a', 'android.intent.action.VIEW', '-d', SEITE + 'agent.html', '--es', 'name', 'Testapp'); time.sleep(6); bild('app'); x = baum()
    pruefe('Website als App ohne Leiste', 'Mozilla' in x and 'Menü' not in x)
    adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(3)
    tippe('Menü'); tippe('Neuer privater Tab', 5); x = baum(); pruefe('Privater Tab', 'Privater Tab' in x and 'Privat suchen' in x)
    print('Privates Bild ist geschützt:', len(adb('exec-out', 'screencap', '-p', roh=True)) < 60000)
    tippe('Tabs', 2); x = baum(); pruefe('Private Tabs getrennt', 'text="Kennung"' not in x); tippe('Tabs', 2, oben=True); tippe('Kennung', 3, oben=True); pruefe('Zurück zum normalen Tab', 'In Tabs suchen' not in baum())

    # Vollbild und Mini-Player
    oeffne(SEITE + 'video.html', 6); tippe('Vollbild', 4); bild('vollbild')
    adb('shell', 'input', 'keyevent', 'KEYCODE_HOME'); time.sleep(4); bild('mini')
    pruefe('Mini-Player', bool(re.search(r'mode=pinned|windowingMode=pinned|PINNED', adb('shell', 'dumpsys', 'activity', 'activities'), re.I)))
    adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(3); adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(2)

    tippe('Menü'); tippe('Einstellungen', 4); bild('einstellungen'); x = baum(); pruefe('Einstellungen', 'Werbung blockieren' in x and 'Standardbrowser' in x)
    tippe('Menü'); tippe('Verlauf', 4); bild('verlauf'); pruefe('Verlauf', 'Blockertest' in baum())
    oeffne('https://m.youtube.com/watch?v=jNQXAC9IVRw', 16); bild('youtube')
    oeffne('https://www.spiegel.de/', 16); bild('spiegel')
    oeffne('https://m.twitch.tv/', 14); bild('twitch'); tippe('Tabs', 2); bild('viele'); zahl = lambda x: int((re.findall(r'text="(\d+)"', x) or ['0'])[-1]); vorher = zahl(baum())
    tippe('Tab schließen', 2, oben=True); x = baum(); bild('geschlossen'); pruefe('Tab über das Kreuz geschlossen', zahl(x) == vorher - 1 and 'In Tabs suchen' in x, f'{vorher} -> {zahl(x)}')
    adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1)
    oeffne(SEITE + 'leer.html', 5); bild('leer')
    farbe = subprocess.run(['convert', 'bilder/leer.png', '-crop', '1000x500+40+170', '+repage', '-unique-colors', '-format', '%w', 'info:'], capture_output=True, text=True).stdout
    pruefe('Kein graues Abspielzeichen', farbe.strip() == '1', f'{farbe} Farben in der Videofläche')
    oeffne('https://gibt-es-nicht.transit-test.invalid/', 5); bild('fehler'); pruefe('Fehlerseite', 'Diese Adresse gibt es nicht' in baum() or 'erreichbar' in baum())

    # Beenden und neu starten: Die Tabs müssen wieder da sein.
    adb('shell', 'input', 'keyevent', 'KEYCODE_HOME'); time.sleep(2); adb('shell', 'am', 'force-stop', APP)
    adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(9); tippe('Tabs', 2); bild('nachher'); tippe('Weitere Befehle'); pruefe('Menü der Übersicht', 'Alle Tabs schließen' in baum()); adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1)
    tippe('In Tabs suchen'); adb('shell', 'input', 'text', 'video'); time.sleep(2); x = baum(); pruefe('Tabs nach Neustart', 'Videotest' in x and 'Leeres Video' in x)

    print('Speicher:', re.findall(r'TOTAL PSS:\s+\d+|TOTAL\s+\d+', adb('shell', 'dumpsys', 'meminfo', APP))[:1])
    zustand('am Ende')
    ende()

def neueste():
    folge = list(dict.fromkeys(s['wer'] for _, s in staende))
    return [s for _, s in staende if s['wer'] == folge[-1]]

def lief(sekunden):
    """Wie viele Sekunden Ton die Seite in den letzten Sekunden abgespielt hat, und ob sie sich versteckt glaubte."""
    # Nur die Seite, die zuletzt geöffnet wurde; ältere melden sich vielleicht noch.
    wer = next((s['wer'] for s in reversed(neueste() if staende else [])), None)
    letzte = [s for t, s in staende if t > time.time() - sekunden and s['wer'] == wer]
    if len(letzte) < 2: return 0.0, f'{len(letzte)} Meldungen'
    return float(letzte[-1]['at']) - float(letzte[0]['at']), f"{len(letzte)} Meldungen, zuletzt {letzte[-1]}"

def spielt(name, sekunden=10):
    time.sleep(sekunden + 1); n, mehr = lief(sekunden)
    # YouTube und andere halten an, sobald sie merken, dass niemand hinsieht.
    pruefe(name, n > sekunden * .6 and "'versteckt': '0'" in mehr, f'{n:.1f} s Ton in {sekunden} s, {mehr}')

def dienst(): return 'isForeground=true' in adb('shell', 'dumpsys', 'activity', 'services', f'{APP}/.Audio')

def vorne(): return any(APP in l for l in adb('shell', 'dumpsys', 'activity', 'activities').splitlines() if 'ResumedActivity' in l)

def vorbereiten():
    print(adb('install', '-r', '-g', sys.argv[1], t=300).strip()); adb('shell', 'pm', 'clear', APP); adb('shell', 'cmd', 'locale', 'set-app-locales', APP, '--locales', 'de-DE')
    print('WebView:', re.findall(r'Current WebView package.*', adb('shell', 'dumpsys', 'webviewupdate'))[:1])
    adb('shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1'); adb('shell', 'settings', 'put', 'secure', 'immersive_mode_confirmations', 'confirmed')
    adb('logcat', '-c'); time.sleep(15)
    starte()

def ton():
    vorbereiten()

    # Tab schließen, während darin etwas läuft
    oeffne(SEITE + 'ton.html', 5); spielt('Ton spielt', 5); pid = adb('shell', 'pidof', APP).strip()
    tippe('Tabs', 2); warte('In Tabs suchen', 'Tab schließen'); tippe('Tab schließen', 3, oben=True); bild('zu')
    pruefe('Tab mit laufendem Video schließen', adb('shell', 'pidof', APP).strip() == pid and vorne() and 'Tontest' not in baum(), f'Prozess {pid}')
    if APP in adb('logcat', '-d', '-b', 'crash'): ende()
    time.sleep(4); pruefe('Danach ist Ruhe', lief(3)[0] == 0 and not dienst())
    adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1)

    # Andere App, Bildschirm aus, Steuerung
    oeffne(SEITE + 'ton.html', 5); pruefe('Dienst läuft', dienst())
    adb('shell', 'input', 'keyevent', 'KEYCODE_HOME'); spielt('Ton hinter dem Startbildschirm', 20)
    adb('shell', 'cmd', 'statusbar', 'expand-notifications'); time.sleep(3); bild('steuerung'); sitzung = adb('shell', 'dumpsys', 'media_session'); pruefe('Steuerung zeigt den Titel', APP in sitzung and 'description=Tontest' in sitzung, (re.search(r'description=.*', sitzung) or [''])[0])
    adb('shell', 'cmd', 'statusbar', 'collapse'); time.sleep(1)
    adb('shell', 'input', 'keyevent', 'KEYCODE_SLEEP'); spielt('Ton bei ausgeschaltetem Bildschirm', 30)
    print('Bildschirm:', re.findall(r'mWakefulness=\w+', adb('shell', 'dumpsys', 'power'))[:1])
    adb('shell', 'cmd', 'media_session', 'dispatch', 'pause'); time.sleep(5); pruefe('Pause von außen', lief(3)[0] == 0, lief(3)[1])
    adb('shell', 'cmd', 'media_session', 'dispatch', 'play'); time.sleep(2); spielt('Weiter von außen', 6)
    adb('shell', 'input', 'keyevent', 'KEYCODE_WAKEUP'); time.sleep(2); bild('sperre'); adb('shell', 'wm', 'dismiss-keyguard'); time.sleep(1)
    adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(4); bild('wieder'); spielt('Ton nach der Rückkehr', 5)
    print('Tonfokus:', re.findall(r'source:.*', adb('shell', 'dumpsys', 'audio'))[:3])

    # Vollbild und dann Bildschirm aus
    breite, hoehe = map(int, re.findall(r'(\d+)x(\d+)', adb('shell', 'wm', 'size'))[-1])
    adb('shell', 'input', 'tap', str(breite // 2), str(hoehe // 2)); time.sleep(4); bild('voll')
    pruefe('Video im Vollbild', neueste()[-1]['voll'] == '1')
    adb('shell', 'input', 'keyevent', 'KEYCODE_SLEEP'); spielt('Vollbild bei ausgeschaltetem Bildschirm', 15)
    adb('shell', 'input', 'keyevent', 'KEYCODE_WAKEUP'); adb('shell', 'wm', 'dismiss-keyguard'); time.sleep(2)
    adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(2)

    # Ohne Ton darf die Seite im Hintergrund schlafen
    oeffne(SEITE + 'ton.html#still', 5); adb('shell', 'input', 'keyevent', 'KEYCODE_HOME'); time.sleep(8)
    stumm = [s for t, s in staende if t > time.time() - 6 and s['wer'] == neueste()[-1]['wer']]
    pruefe('Ohne Ton schläft die Seite', not stumm or stumm[-1]['versteckt'] == '1', str(stumm[-1:]))
    zustand('am Ende'); ende()

try:
    teil = (sys.argv[2:] or ['bedienung'])[0]
    if teil == 'ton': ton()
    elif teil == 'bedienung': ablauf()
    else: vorbereiten(); __import__(teil).los(sys.modules[__name__]); ende()
except Exception:
    import traceback
    traceback.print_exc(); fehler.append('Testablauf abgebrochen'); ende()
