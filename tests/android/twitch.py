"""Sieht nach, ob das Twitch-Skript auf der Handyseite greift und woher der Stream kommt."""
import json, time
from cdp import Seite, seiten

KANAELE = ['bobross', 'rifftrax', 'monstercat', 'relaxbeats', 'food', 'mst3k']

def los(h):
    for i, (host, kanal) in enumerate([(h_, k) for k in KANAELE[:3] for h_ in ('m',)]):
        h.oeffne(f'https://{host}.twitch.tv/{kanal}', 3)
        s = Seite(f'twitch.tv/{kanal}')
        s.ruf('Runtime.enable'); s.ruf('Network.enable'); s.ruf('Page.enable')
        s.ruf('Target.setAutoAttach', autoAttach=True, waitForDebuggerOnStart=False, flatten=True)
        s.ruf('Page.reload'); time.sleep(12)
        # Hinweise wegklicken und abspielen
        s.js("[...document.querySelectorAll('button')].filter(b => /proceed|accept|start watching|weiter|continue|play/i.test(b.textContent + b.ariaLabel)).forEach(b => b.click())")
        time.sleep(25); h.bild(f'twitch{i}')
        print('ADRESSE', s.js('location.href'), '|', s.js('document.title'))
        print('ZUSTAND', s.js("""JSON.stringify({version: window.twitchAdSolutionsVersion, worker: String(window.Worker).slice(0, 60), eigenerWorker: Object.getOwnPropertyDescriptor(window, 'Worker') && String(Object.getOwnPropertyDescriptor(window, 'Worker').get).slice(0, 60),
          hls: document.createElement('video').canPlayType('application/vnd.apple.mpegurl'), mse: typeof MediaSource, wurzel: [...document.body.children].map(e => e.tagName + '#' + e.id).slice(0, 12),
          videos: [...document.querySelectorAll('video')].map(v => ({src: v.currentSrc.slice(0, 160), t: v.currentTime, pause: v.paused, stumm: v.muted, w: v.videoWidth})),
          rahmen: [...document.querySelectorAll('iframe')].map(f => f.src.slice(0, 100)), text: document.body.innerText.slice(0, 500)})"""))
        for e in s.ereignisse:
            m, p = e['method'], e.get('params', {})
            if m == 'Target.attachedToTarget': print('ZIEL', p['targetInfo']['type'], p['targetInfo']['url'][:120])
            if m == 'Runtime.consoleAPICalled':
                text = ' '.join(str(a.get('value', a.get('description', ''))) for a in p['args'])
                if 'AD DEBUG' in text or 'orker' in text: print('KONSOLE', text[:260])
            if m == 'Runtime.exceptionThrown': print('AUSNAHME', json.dumps(p['exceptionDetails'])[:300])
            if m == 'Network.requestWillBeSent':
                u = p['request']['url']
                if any(w in u for w in ('.m3u8', 'usher', 'worker', '.wasm', 'player-core', 'amazon-ivs', 'ads.')): print('ANFRAGE', p.get('type'), u[:230], 'von', (p.get('documentURL') or '')[:60])
                if 'gql.twitch' in u and 'PlaybackAccessToken' in p['request'].get('postData', ''): print('MARKE', p['request']['postData'][:700])
        skripte = s.js("JSON.stringify(performance.getEntriesByType('resource').filter(e => /\\.js/.test(e.name)).map(e => e.name).slice(0, 60))")
        print('SKRIPTE', (skripte or '')[:3000], flush=True)
