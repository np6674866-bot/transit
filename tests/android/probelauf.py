"""Bedient Transit auf einem Android-Gerät oder Emulator und macht dabei Bilder.
Aufruf: probelauf.py <apk>. Nur für Wegwerf-Geräte: Daten von Transit werden gelöscht."""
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
    print(f'BILD {name}', base64.b64encode(open(f'bilder/{name}.jpg', 'rb').read()).decode(), flush=True)

def baum():
    for _ in range(6):
        adb('shell', 'uiautomator', 'dump', '/sdcard/b.xml')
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

def tippe(text, warte=1.5, oben=False):
    p = finde(text, oben=oben)
    if not p:
        fehler.append(f'nicht gefunden: {text}')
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

class Still(http.server.SimpleHTTPRequestHandler):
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
    adb('shell', 'pm', 'clear', APP)
    print('WebView:', re.findall(r'Current WebView package.*', adb('shell', 'dumpsys', 'webviewupdate'))[:1])
    adb('shell', 'settings', 'put', 'secure', 'immersive_mode_confirmations', 'confirmed')
    adb('shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1')     # der Emulator selbst hängt manchmal
    adb('logcat', '-c'); time.sleep(20)
    print(adb('shell', 'am', 'start', '-W', '-n', f'{APP}/.MainActivity').strip()); time.sleep(10)
    bild('start'); x = warte('YouTube', 'Wikipedia'); zustand('nach dem Start')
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
    oeffne('https://m.twitch.tv/', 14); bild('twitch'); tippe('Tabs', 2); bild('viele'); x = baum(); vorher = x.count('content-desc="Tab schließen"')
    tippe('Tab schließen', 2, oben=True); x = baum(); bild('geschlossen'); pruefe('Tab über das Kreuz geschlossen', 'Twitch' not in x and 'In Tabs suchen' in x, f'{vorher} Kreuze vorher')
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

try:
    ablauf()
except Exception:
    import traceback
    traceback.print_exc(); fehler.append('Testablauf abgebrochen'); ende()
