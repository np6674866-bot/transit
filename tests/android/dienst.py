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
        h.oeffne('https://m.twitch.tv/bobross', 3); s = Seite('twitch.tv/bobross', 20)
        for mal in range(2):
            time.sleep(14)
            print('TWITCH', s.js("""(async () => { const r = await navigator.serviceWorker.getRegistrations(); const c = navigator.serviceWorker.controller;
              const text = c ? await fetch(c.scriptURL).then(x => x.text(), x => String(x)) : '';
              return JSON.stringify({ dienst: c && c.scriptURL, angemeldet: r.map(x => x.active && x.active.scriptURL), faengt: /addEventListener\\(["']fetch|onfetch/.test(text), laenge: text.length, werbung: await fetch('https://edge.ads.twitch.tv/ads?bp=preroll', { mode: 'no-cors' }).then(() => 'DURCH', () => 'gesperrt') }); })()"""), flush=True)
            s.js('location.reload()')
    except Exception as e: print('TWITCH nicht prüfbar:', repr(e)[:200], flush=True)
