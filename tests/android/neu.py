"""Herunterziehen zum Neuladen, dunkler Modus und Übersetzen."""
import re, subprocess, threading, time
from cdp import Seite

def los(h):
    breite, hoehe = map(int, re.findall(r'(\d+)x(\d+)', h.adb('shell', 'wm', 'size'))[-1])
    geladen = lambda: sum(1 for _, s in h.staende if s.get('wer') == '77')
    def ziehe(von, bis, ms=700): h.adb('shell', 'input', 'swipe', str(breite // 2), str(int(hoehe * von)), str(breite // 2), str(int(hoehe * bis)), str(ms))
    h.oeffne(h.SEITE + 'ziehen.html', 6); s = Seite('ziehen.html')
    lage = lambda wo: s.js(f"(()=>{{const r=document.querySelector('{wo}').getBoundingClientRect();return (r.top+r.height/2)*devicePixelRatio}})()")
    oben = hoehe * .055       # Statusleiste

    h.pruefe('Zähler zählt', geladen() == 1, str(geladen()))
    n = geladen(); t = threading.Thread(target=ziehe, args=(.55, .85, 2600)); t.start(); time.sleep(1.4); h.bild('ziehen'); t.join(); time.sleep(4)
    # .55 liegt in der langen Fläche unter Karte und Liste
    h.pruefe('Herunterziehen lädt neu', geladen() == n + 1, f'{n} -> {geladen()}')
    s = Seite('ziehen.html'); n = geladen(); ziehe(.55, .60); time.sleep(3)
    h.pruefe('Kurzes Ziehen lädt nicht neu', geladen() == n, f'{n} -> {geladen()}')
    s.js('scrollTo(0, 900)'); time.sleep(1); ziehe(.4, .7); time.sleep(3)
    h.pruefe('Mitten in der Seite wird nur geblättert', geladen() == n and s.js('scrollY') < 900, f'{n} -> {geladen()}, Stelle {s.js("scrollY")}')
    s.js('scrollTo(0, 0)'); time.sleep(1); y = (oben + lage('#karte')) / hoehe; ziehe(y, y + .4); time.sleep(3)
    h.pruefe('Karte ziehen lädt nicht neu', geladen() == n, f'{n} -> {geladen()}')
    s.js('liste.scrollTop = 700'); y = (oben + lage('#liste')) / hoehe; ziehe(y, y + .25); time.sleep(3)
    h.pruefe('Liste blättern lädt nicht neu', geladen() == n and s.js('liste.scrollTop') < 700, f'{n} -> {geladen()}, Liste {s.js("liste.scrollTop")}')

    # Dunkel: Helligkeit mitten in der Seite vergleichen
    def helle(name):
        h.bild(name)
        return float(subprocess.run(['convert', f'bilder/{name}.png', '-crop', f'{breite - 100}x300+50+{int(hoehe * .6)}', '-colorspace', 'gray', '-format', '%[fx:mean]', 'info:'], capture_output=True, text=True).stdout or -1)
    hell = helle('hell'); h.tippe('Menü'); h.bild('menue'); h.tippe('Dunkler Modus an', 3); dunkel = helle('dunkel')
    h.pruefe('Dunkler Modus', hell > .8 and dunkel < .25, f'{hell:.2f} -> {dunkel:.2f}')
    h.tippe('Menü'); h.tippe('Dunkler Modus aus', 3); wieder = helle('wieder-hell')
    h.pruefe('Dunkler Modus wieder aus', wieder > .8, f'{wieder:.2f}')

    # Übersetzen
    h.oeffne(h.SEITE + 'english.html', 9); h.bild('englisch'); s = Seite('english.html'); vorher = s.js('document.body.innerText')
    h.tippe('Übersetzen', 2); h.bild('fragt'); h.tippe('Laden|LADEN', 2)
    beginn = time.time(); text = vorher
    while time.time() - beginn < 150 and text == vorher: time.sleep(2); text = s.js('document.body.innerText')
    time.sleep(4); text = s.js('document.body.innerText'); h.bild('deutsch')
    print('ÜBERSETZT nach', round(time.time() - beginn), 's:', repr(text)[:600], flush=True)
    h.pruefe('Seite übersetzt', 'Leuchtt' in text and s.js("document.querySelectorAll('a').length") >= 1)
    h.oeffne(h.SEITE + 'english.html?zwei', 3); beginn = time.time(); s2 = Seite('english.html?zwei'); text = ''
    while time.time() - beginn < 40 and 'Leuchtt' not in text: time.sleep(1); text = s2.js('document.body.innerText') or ''; h.tippe('Übersetzen', 0) if time.time() - beginn < 3 else None
    h.pruefe('Zweites Mal ohne Laden', 'Leuchtt' in text, f'{time.time() - beginn:.0f} s')
    h.tippe('Original zeigen', 2); h.pruefe('Original wieder da', s2.js('document.body.innerText') == vorher)
    h.tippe('Menü'); h.tippe('Einstellungen', 4); h.bild('einstellungen')

    # Sprache im laufenden Betrieb umstellen
    s = Seite('transit.localhost/einstellungen'); s.js("send('set', {key: 'language', value: 'en'})"); time.sleep(3); h.bild('englisch-einstellungen')
    text = Seite('transit.localhost/einstellungen').js('document.body.innerText') or ''; rest = re.findall(r'[^\n]*(?:[äöüß„]|\bist\b|\bnicht\b|\bund\b)[^\n]*', text)
    h.pruefe('Einstellungen auf Englisch', 'Dark mode' in text and not rest, str(rest[:4]))
    h.tippe('Menu', 2); h.bild('englisch-menue'); x = h.baum(); h.pruefe('Menü auf Englisch', all(w in x for w in ('New private tab', 'Find in page')) or 'New private tab' in x and 'Settings' in x)
    h.adb('shell', 'input', 'keyevent', 'KEYCODE_BACK'); time.sleep(1); h.tippe('Tabs', 2); x = h.baum(); h.bild('englisch-tabs'); h.pruefe('Tab-Übersicht auf Englisch', 'Search tabs' in x and 'New tab' in x)
