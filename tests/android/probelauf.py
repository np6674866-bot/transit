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
    data = adb('exec-out', 'screencap', '-p', roh=True)
    open(f'bilder/{name}.png', 'wb').write(data)
    subprocess.run(['convert', f'bilder/{name}.png', '-resize', '420x', '-quality', '72', f'bilder/{name}.jpg'])
    print(f'BILD {name}', base64.b64encode(open(f'bilder/{name}.jpg', 'rb').read()).decode(), flush=True)

def baum():
    for _ in range(4):
        adb('shell', 'uiautomator', 'dump', '/sdcard/b.xml')
        x = adb('shell', 'cat', '/sdcard/b.xml')
        if '<hierarchy' in x: return x
        time.sleep(1)
    return ''

def finde(text, x=None):
    """Mitte des ersten Elements, dessen Text oder Beschreibung passt."""
    for n in re.findall(r'<node [^>]*>', x or baum()):
        if re.search(rf'(text|content-desc)="{text}"', n):
            a, b, c, d = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', n).groups())
            return (a + c) // 2, (b + d) // 2
    return None

def tippe(text, warte=1.5):
    p = finde(text)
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

print(adb('install', '-r', '-g', sys.argv[1], t=300).strip())
adb('shell', 'pm', 'clear', APP)
print('WebView:', re.findall(r'Current WebView package.*', adb('shell', 'dumpsys', 'webviewupdate'))[:1])
adb('shell', 'settings', 'put', 'secure', 'immersive_mode_confirmations', 'confirmed')
adb('shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1')     # der Emulator selbst hängt manchmal
adb('logcat', '-c'); time.sleep(20)
print(adb('shell', 'am', 'start', '-W', '-n', f'{APP}/.MainActivity').strip()); time.sleep(10)
bild('start'); x = baum()
if 'YouTube' not in x: time.sleep(4); x = baum()     # Texte aus Webseiten kommen etwas später dazu
pruefe('Startseite mit Kacheln', 'YouTube' in x and 'Wikipedia' in x)

oeffne(SEITE + 'blocker.html', 9); x = baum(); bild('blocker')
e = (re.search(r'ERGEBNIS [^"]*', x) or [''])[0]
pruefe('Blocker', all(w in e for w in ('werbung=gesperrt', 'tracker=ge', 'ersatz=geladen/object', 'eigen=geladen', 'flaeche=0')), e)

# Adressleiste mit Vorschlägen
p = finde('Suchen oder Adresse|10\\.0\\.2\\.2', x); adb('shell', 'input', 'tap', str(p[0]), str(p[1])); time.sleep(2)
adb('shell', 'input', 'text', 'wiki'); time.sleep(2); bild('tippen'); x = baum()
pruefe('Vorschläge', 'Wikipedia' in x and 'wikipedia.org' in x)
tippe('Wikipedia', 9); bild('wikipedia'); pruefe('Vorschlag öffnet die Seite', 'ikipedia' in baum())

tippe('Menü'); bild('menue'); tippe('Lesezeichen')     # der Stern oben im Menü
tippe('Tabs', 2); bild('tabs'); x = baum(); pruefe('Tab-Übersicht', 'Startseite' in x and 'Neuer privater Tab' in x)
tippe('Startseite', 3); bild('gewechselt'); pruefe('Tab gewechselt', 'Kacheln' in baum() or 'Hinzufügen' in baum())
adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1); adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(2)

# PC-Ansicht, privater Tab, Website als App
oeffne(SEITE + 'agent.html', 5); x = baum(); pruefe('Kennung wie ein Browser', 'Mobile Safari' in x and '; wv' not in x and 'Version/4' not in x, (re.search(r'Mozilla[^"]*', x) or [''])[0])
tippe('Menü'); tippe('PC-Ansicht', 5); x = baum(); bild('pc'); pruefe('PC-Ansicht', 'X11; Linux' in x and 'Mobile' not in x)
adb('shell', 'am', 'start', '-n', f'{APP}/.AppActivity', '-a', 'android.intent.action.VIEW', '-d', SEITE + 'agent.html', '--es', 'name', 'Testapp'); time.sleep(6); bild('app'); x = baum()
pruefe('Website als App ohne Leiste', 'Mozilla' in x and 'Menü' not in x)
adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(3)
tippe('Menü'); tippe('Neuer privater Tab', 5); x = baum(); pruefe('Privater Tab', 'Privater Tab' in x and 'Privat suchen' in x)
print('Privates Bild ist geschützt:', len(adb('exec-out', 'screencap', '-p', roh=True)) < 60000)
tippe('Tabs', 2); bild('mitprivat'); tippe('Startseite', 3)

# Vollbild und Mini-Player
oeffne(SEITE + 'video.html', 6); tippe('Vollbild', 4); bild('vollbild')
adb('shell', 'input', 'keyevent', 'KEYCODE_HOME'); time.sleep(4); bild('mini')
pruefe('Mini-Player', bool(re.search(r'mode=pinned|windowingMode=pinned|PINNED', adb('shell', 'dumpsys', 'activity', 'activities'), re.I)))
adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(3); adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(2)

tippe('Menü'); tippe('Einstellungen', 4); bild('einstellungen'); x = baum(); pruefe('Einstellungen', 'Werbung blockieren' in x and 'Standardbrowser' in x)
tippe('Menü'); tippe('Verlauf', 4); bild('verlauf'); pruefe('Verlauf', 'Blockertest' in baum())
oeffne('https://m.youtube.com/watch?v=jNQXAC9IVRw', 16); bild('youtube')
oeffne('https://www.spiegel.de/', 16); bild('spiegel')
oeffne('https://m.twitch.tv/', 14); bild('twitch')
oeffne('https://gibt-es-nicht.transit-test.invalid/', 5); bild('fehler'); pruefe('Fehlerseite', 'Diese Adresse gibt es nicht' in baum() or 'erreichbar' in baum())

# Beenden und neu starten: Die Tabs müssen wieder da sein.
adb('shell', 'input', 'keyevent', 'KEYCODE_HOME'); time.sleep(2); adb('shell', 'am', 'force-stop', APP)
adb('shell', 'am', 'start', '-n', f'{APP}/.MainActivity'); time.sleep(9); tippe('Tabs', 2); bild('nachher')
pruefe('Tabs nach Neustart', 'Videotest' in baum())

print('Speicher:', re.findall(r'TOTAL PSS:\s+\d+|TOTAL\s+\d+', adb('shell', 'dumpsys', 'meminfo', APP))[:1])
crash = adb('logcat', '-d', '-b', 'crash')
pruefe('Kein Absturz', APP not in crash, crash[-1500:] if APP in crash else '')
print('\n'.join(l[:300] for l in adb('logcat', '-d', '-s', 'chromium:E', 'AndroidRuntime:E', 'cr_*:E').splitlines()[-25:]))
if fehler:
    print('Fehler:', '; '.join(fehler)); sys.exit(1)
print('Android: alles in Ordnung.')
