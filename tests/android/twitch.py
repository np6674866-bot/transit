"""Werbung auf Twitchs Handyseite: dieselben großen Kanäle ohne und mit Schutz ansehen und mitlesen."""
import collections, json, re, time
from cdp import Seite

def einstellen(h, an):
    h.oeffne('https://example.com/', 4)      # damit ein Tab offen ist
    h.tippe('Menü'); h.tippe('Einstellungen', 3)
    s = Seite('transit.localhost/einstellungen')
    s.js(f"send('set', {{key: 'twitch', value: {'true' if an else 'false'}}})"); time.sleep(1)

def schaue(h, kanal, name, sekunden=32):
    h.oeffne(f'https://m.twitch.tv/{kanal}', 2)
    s = Seite(f'twitch.tv/{kanal}')
    s.ruf('Runtime.enable'); s.ruf('Network.enable')
    s.ruf('Target.setAutoAttach', autoAttach=True, waitForDebuggerOnStart=False, flatten=True)
    s.ruf('Page.reload')
    gesehen, werbung, worker, listen, hosts = 0, [], {}, [], collections.Counter()
    ende = time.time() + sekunden
    while time.time() < ende:
        neu = s.ereignisse[gesehen:]; gesehen += len(neu)
        for e in neu:
            m, p, sitzung = e['method'], e.get('params', {}), e.get('sessionId')
            if m == 'Target.attachedToTarget':
                sid = p['sessionId']; worker[sid] = p['targetInfo']['type'] + ' ' + p['targetInfo']['url'][:60]
                s.ruf('Runtime.enable', sid); s.ruf('Network.enable', sid)
            elif m == 'Runtime.consoleAPICalled':
                text = ' '.join(str(a.get('value', a.get('description', ''))) for a in p['args'])
                if 'AD DEBUG' in text and not re.search(r'loading|Browser:|Config:|hook installed|headers captured', text): werbung.append(f"{'W' if sitzung else 'S'} {text[11:230]}")
            elif m == 'Network.requestWillBeSent':
                u = p['request']['url']; hosts[re.sub(r'^https?://([^/]+).*', r'\1', u)[:60]] += 1
                if 'gql.twitch' in u and 'PlaybackAccessToken' in p['request'].get('postData', ''):
                    werbung.append('MARKE ' + ('W ' if sitzung else 'S ') + str(re.findall(r'"(?:playerType|platform)":"(\w+)"', p['request']['postData'])))
                if '.m3u8' in u or 'usher' in u: listen.append((sitzung, p['requestId'], u))
        time.sleep(.5)
        if int(ende - time.time()) == sekunden - 14: h.bild(name + '-a')
    h.bild(name + '-b')
    art = collections.Counter()
    for sitzung, nr, u in listen:
        r = s.ruf('Network.getResponseBody', sitzung, requestId=nr).get('result', {})
        body = r.get('body', '')
        if 'stitched' in body or 'twitch-ad' in body.lower(): art['mit Werbung'] += 1
        elif body: art['sauber'] += 1
        else: art['leer'] += 1
    zustand = s.js("""JSON.stringify({videos: [...document.querySelectorAll('video')].map(v => [v.currentSrc.slice(0, 90), Math.round(v.currentTime), v.paused, v.videoWidth]),
      werbung: [...document.querySelectorAll('[data-a-target*="ad"],[data-test-selector*="ad-"],[class*="ad-overlay"],[aria-label*="Ad "]')].map(e => (e.dataset.aTarget || e.dataset.testSelector || e.className) + ':' + e.innerText.slice(0, 40)).filter(t => /video-ad|sad-|ad-banner|countdown|ad-overlay|Learn more/i.test(t)).slice(0, 8),
      text: (document.body.innerText.match(/.{0,40}(Ad \\d|Learn more|will resume|commercial).{0,60}/i) || [''])[0], sw: !!navigator.serviceWorker?.controller})""")
    print(f'KANAL {name} {kanal} Listen={dict(art)} {zustand}')
    for w in list(dict.fromkeys(werbung))[:28]: print('   ', w)
    print('    WORKER', list(worker.values())); print('    HOSTS', dict(hosts.most_common(22)), flush=True)
    s.ws.close()

def los(h):
    h.oeffne('https://m.twitch.tv/directory/all', 8)
    s = Seite('twitch.tv/directory'); s.js('scrollTo(0, 1500)'); time.sleep(3)
    links = json.loads(s.js("JSON.stringify([...document.querySelectorAll('a[href]')].map(a => a.getAttribute('href')))") or '[]')
    kanaele = [k for k in dict.fromkeys(l.strip('/').split('?')[0] for l in links) if re.fullmatch(r'\w{3,25}', k) and k not in ('directory', 'following', 'activity', 'search', 'login', 'signup', 'home')][:5]
    print('KANÄLE', kanaele, flush=True); s.ws.close()
    for an in (False, True):
        einstellen(h, an)
        for i, k in enumerate(kanaele or ['bobross']): 
            try: schaue(h, k, f"{'mit' if an else 'ohne'}{i}")
            except Exception as e: print('FEHLT', k, repr(e)[:200], flush=True)
