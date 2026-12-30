"""Wirkt der Blocker auch bei Seiten mit Hintergrunddienst (Service Worker)? Und hat Twitchs Handyseite einen?"""
import time

def los(h):
    # Hintergrunddienste gibt es nur auf sicheren Seiten; localhost zählt dazu.
    h.adb('reverse', 'tcp:8123', 'tcp:8123')
    h.oeffne('http://localhost:8123/dienst.html', 25); h.bild('dienst')
    for nr, name in ((55, 'ohne Dienst'), (56, 'mit Dienst')):
        letzte = [s for _, s in h.staende if s.get('wer') == str(nr)]
        if not letzte: h.pruefe(name, False, 'keine Meldung'); continue
        s = letzte[-1]; h.pruefe(name, (s['at'], s['an'], s['versteckt']) == ('0', '0', '1'), f"Twitch-Werbung={s['at']} Doubleclick={s['an']} erlaubte Seite={s['versteckt']}")
    try:
        from cdp import Seite
        # Kleine Bildgröße: Große Streams überfordern den Emulator.
        h.oeffne('https://m.twitch.tv/bobross', 3); s = Seite('twitch.tv/bobross', 20)
        s.ruf('Runtime.enable'); s.ruf('Target.setAutoAttach', autoAttach=True, waitForDebuggerOnStart=False, flatten=True)
        s.js('location.reload()'); gesehen, zeilen, beginn, gestellt = 0, [], time.time(), False
        while time.time() - beginn < 75:
            for e in s.ereignisse[gesehen:]:
                gesehen += 1
                if e['method'] == 'Target.attachedToTarget': s.ruf('Runtime.enable', e['params']['sessionId'])
                if e['method'] == 'Runtime.consoleAPICalled':
                    text = ' '.join(str(a.get('value', a.get('description', ''))) for a in e['params']['args'])
                    if 'AD DEBUG' in text or 'SimulatedAds' in text: zeilen.append(f'{time.time() - beginn:3.0f} {text[:260]}')
            if not gestellt and time.time() - beginn > 22:
                gestellt = True
                print('TWITCH vorher', s.js("""(async () => JSON.stringify({ videos: [...document.querySelectorAll('video')].map(v => [v.currentTime, v.paused, v.videoWidth]), dienst: !!navigator.serviceWorker.controller,
                  werbeserver: await fetch('https://edge.ads.twitch.tv/ads?bp=preroll').then(r => r.status + ' ' + r.statusText, x => 'Netzfehler') }))()"""), flush=True)
                s.js('simulateAds(1)')
            if gestellt and time.time() - beginn > 50: s.js('window.fertig || (window.fertig = 1, simulateAds(0))')
            time.sleep(.5)
        print('\n'.join('TWITCH ' + z for z in dict.fromkeys(zeilen))); print('TWITCH nachher', s.js("JSON.stringify([...document.querySelectorAll('video')].map(v => [v.currentTime, v.paused, v.videoWidth]))"), flush=True)
        h.tippe('Werbeblocker', 2); h.bild('schild'); x = h.baum(); import re
        n = int((re.findall(r'Twitch-Protokoll teilen \((\d+) Zeilen', x) or ['0'])[0]); h.pruefe('Protokoll sammelt mit', n >= len(zeilen) * .7, f'{n} von {len(zeilen)} Zeilen')
        h.tippe('Twitch-Protokoll teilen.*', 4); h.bild('teilen'); h.adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1); h.adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1)
        h.bild('twitch'); h.pruefe('Twitch-Skript ersetzt Werbung in der App', any('Blocking' in z and 'backup found' in z for z in zeilen))
    except Exception as e: print('TWITCH nicht prüfbar:', repr(e)[:200], flush=True)
