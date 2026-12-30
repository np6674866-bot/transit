"""Sieht in die Seiten der Testfassung von Transit hinein (Entwicklerwerkzeuge über adb)."""
import json, subprocess, threading, time, urllib.request
import websocket     # pip install websocket-client

APP = 'app.transit.browser'

def seiten():
    pid = subprocess.run(['adb', 'shell', 'pidof', APP], capture_output=True, text=True).stdout.split()
    if not pid: return []
    subprocess.run(['adb', 'forward', 'tcp:9333', f'localabstract:webview_devtools_remote_{pid[0]}'], capture_output=True)
    try: return json.load(urllib.request.urlopen('http://127.0.0.1:9333/json', timeout=10))
    except Exception: return []

class Seite:
    """Verbindung zu einer Seite, deren Adresse `teil` enthält. `ereignisse` sammelt alles, was sie meldet."""
    def __init__(self, teil, sekunden=30):
        bis = time.time() + sekunden
        while True:
            treffer = [s for s in seiten() if teil in s.get('url', '') and s.get('type') == 'page']
            if treffer: break
            if time.time() > bis: raise RuntimeError(f'keine Seite mit {teil}: ' + str([s.get('url') for s in seiten()]))
            time.sleep(1)
        self.ws = websocket.create_connection(treffer[0]['webSocketDebuggerUrl'], suppress_origin=True, timeout=30)
        self.nr, self.antworten, self.ereignisse = 0, {}, []
        threading.Thread(target=self._lesen, daemon=True).start()

    def _lesen(self):
        while True:
            try: m = json.loads(self.ws.recv())
            except websocket.WebSocketTimeoutException: continue
            except Exception: return
            if 'id' in m: self.antworten[m['id']] = m
            else: self.ereignisse.append(m)

    def ruf(self, was, sitzung=None, **p):
        self.nr += 1; nr = self.nr
        m = {'id': nr, 'method': was, 'params': p}
        if sitzung: m['sessionId'] = sitzung
        self.ws.send(json.dumps(m))
        bis = time.time() + 30
        while nr not in self.antworten:
            if time.time() > bis: return {'error': 'Zeit abgelaufen'}
            time.sleep(.02)
        return self.antworten.pop(nr)

    def js(self, code, sitzung=None):
        r = self.ruf('Runtime.evaluate', sitzung, expression=code, returnByValue=True, awaitPromise=True, userGesture=True)
        r = r.get('result', r)
        return r.get('exceptionDetails', {}).get('exception', {}).get('description') or r.get('result', {}).get('value')
