'use strict';
const box = $('#box');
const done = () => { reported = box.offsetHeight; send('popup_size', { height: Math.ceil(box.getBoundingClientRect().height) }); };
// Fängt spätere Änderungen ab, etwa wenn sich der Text in der Breite anders umbricht.
let reported = 0;
new ResizeObserver(() => { if (box.childElementCount && box.offsetHeight !== reported) done(); }).observe(box);
// Passt ein langes Menü nicht ins Fenster, lässt es sich scrollen.
addEventListener('resize', () => document.documentElement.classList.toggle('scroll', box.offsetHeight > innerHeight + 1));
const row = (iconName, label, props, ...rest) =>
  el('button', { className: 'row', ...props }, icon(iconName), el('span', { textContent: label }), ...rest);

// --- Downloads -------------------------------------------------------------------
const files = new Map();
const comma = n => n.toLocaleString(LOCALE, { minimumFractionDigits: 1, maximumFractionDigits: 1, useGrouping: false });
const size = n => n >= 1e9 ? comma(n / 1e9) + ' GB' : n >= 1e6 ? comma(n / 1e6) + ' MB' : Math.max(1, Math.round(n / 1e3)) + ' KB';
const part = d => (d.total ? T('{0} von {1}', size(d.received), size(d.total)) : size(d.received));
const when = at => {
  const day = new Date(at * 1000), today = new Date();
  return day.toDateString() === today.toDateString()
    ? day.toLocaleTimeString(LOCALE, { hour: '2-digit', minute: '2-digit' })
    : day.toLocaleDateString(LOCALE, { day: 'numeric', month: 'short' });
};
// Zeilen bleiben bestehen und ändern nur ihren Text, damit ein Klick nicht ins Leere geht.
const fileRow = id => {
  const act = action => e => { e.stopPropagation(); send('download', { file: id, action }); };
  const name = el('b'), info = el('small'), bar = el('i');
  const tool = (iconName, title, action) => el('button', { className: 'mini', title, ariaLabel: title, onclick: act(action) }, icon(iconName));
  const reveal = tool('folder', T('Im Ordner zeigen'), 'reveal');
  const pause = tool('pause', T('Anhalten'), 'pause');
  const resume = tool('play', T('Fortsetzen'), 'resume');
  const retry = tool('reload', T('Noch einmal laden'), 'retry');
  const cancel = tool('close', T('Abbrechen'), 'cancel');
  const remove = tool('close', T('Aus der Liste entfernen'), 'remove');
  const check = el('button', { className: 'check', textContent: T('Prüfen'), title: T('Windows wartet auf deine Entscheidung zu dieser Datei'), onclick: act('check') });
  const node = el('div', { className: 'file' }, icon('file'), el('div', {}, name, info, bar), check, pause, resume, retry, reveal, cancel, remove);
  let speed = null;
  node.update = d => {
    const active = d.state === 'active', paused = d.state === 'paused', ready = d.state === 'done' && !d.gone;
    name.textContent = name.title = d.name;
    node.classList.toggle('ready', ready);
    node.classList.toggle('bad', d.state === 'failed');
    node.onclick = ready ? act('open') : null;
    node.title = ready ? T('Öffnen') : '';
    bar.hidden = !active && !paused;
    pause.hidden = !(active && d.pausable);
    resume.hidden = !d.resumable;
    retry.hidden = active || paused || ready || d.resumable || !d.retry;
    bar.style.setProperty('--done', d.total ? d.received / d.total : .5);
    reveal.hidden = !ready; cancel.hidden = !active && !paused; remove.hidden = active || paused;
    check.hidden = !(active && d.total && d.received >= d.total);
    if (active) {
      const now = performance.now();
      if (!speed) speed = { at: now, bytes: d.received, rate: 0 };
      else if (now - speed.at > 900) speed = { at: now, bytes: d.received, rate: (d.received - speed.bytes) / (now - speed.at) * 1000 };
    }
    info.textContent = active
      ? `${part(d)}${speed?.rate > 1000 ? ' · ' + size(speed.rate) + '/s' : ''}`
      : paused ? `${T('Angehalten')} · ${part(d)}`
      : [d.gone ? T('Datei verschoben oder gelöscht') : d.note || size(d.received), d.site, when(d.at)].filter(Boolean).join(' · ');
  };
  return node;
};

window.transit = {
  suggest(items) {
    box.replaceChildren(...items.map(s => row(
      { search: 'search', history: 'clock', open: 'globe', star: 'star' }[s.kind], s.title,
      // mousedown statt click: das Eingabefeld verliert sonst vorher den Fokus.
      { onmousedown: e => { e.preventDefault(); send('go', { text: s.go }); } },
      el('span', { className: 'more', textContent: s.detail }),
    )));
    done();
  },
  enter() {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    box.animate([{ opacity: 0, transform: 'translateY(-7px)' }, { opacity: 1, transform: 'none' }], { duration: 130, easing: 'cubic-bezier(.2,.8,.2,1)' });
  },
  pick(index) { [...box.children].forEach((n, i) => n.classList.toggle('on', i === index)); },
  menu(memory, app, split, windows) {
    const item = (iconName, label, cmd, key = '') =>
      row(iconName, label, { onclick: () => send('menu', { action: cmd }) }, el('kbd', { textContent: keyName(key) }));
    box.replaceChildren(
      item('plus', T('Neuer Tab'), 'new_tab', 'Strg+T'),
      item('window', T('Neues Fenster'), 'new_window', 'Strg+N'),
      item('mask', T('Neuer privater Tab'), 'private', 'Strg+Umschalt+N'),
      item('reload', T('Tab wieder öffnen'), 'reopen', 'Strg+Umschalt+T'),
      item('search', T('Tabs durchsuchen'), 'find', 'Strg+Umschalt+A'),
      ...(windows ? [item('window', T('Alle Fenster zusammenführen'), 'gather')] : []),
      item('split', split ? T('Geteilte Ansicht aus') : T('Geteilte Ansicht'), 'split', 'Strg+Umschalt+S'),
      el('hr'),
      item('spark', 'Claude', 'claude', 'Strg+E'),
      item('max', T('Vollbild'), 'fullscreen', 'F11'),
      item('print', T('Drucken'), 'print', 'Strg+P'),
      item('download', T('Downloads'), 'downloads', 'Strg+J'),
      item('clock', T('Verlauf'), 'history', 'Strg+H'),
      item('star', T('Lesezeichen'), 'bookmarks', 'Strg+Umschalt+O'),
      item('translate', T('Seite übersetzen'), 'translate'),
      ...(app ? [item('app', T('Als App installieren …'), 'app')] : []),
      item('broom', T('Speicher freigeben'), 'free', memory ? `${memory} MB` : ''),
      el('hr'),
      item('gear', T('Einstellungen'), 'settings', 'Strg+,'),
      item('close', T('Beenden'), 'quit'),
    );
    done();
  },
  appMenu(name) {
    const item = (iconName, label, cmd, key = '') =>
      row(iconName, label, { onclick: () => send('menu', { action: cmd }) }, el('kbd', { textContent: keyName(key) }));
    box.replaceChildren(
      item('out', T('Im Browser öffnen'), 'app_browser'),
      item('max', T('Vollbild'), 'fullscreen', 'F11'),
      item('print', T('Drucken'), 'print', 'Strg+P'),
      el('hr'),
      item('trash', T('{0} entfernen', name), 'app_drop'),
    );
    done();
  },
  // Erst ohne Angaben, dann mit dem, was die Website über sich verrät.
  app(draft) {
    if (!draft) send('app_ask');
    const name = el('input', { type: 'text', value: draft?.name ?? '', maxLength: 60, ariaLabel: T('Name'), disabled: !draft });
    const face = el('canvas', { width: 256, height: 256, className: 'face' });
    const add = el('button', { className: 'main', textContent: T('Installieren'), disabled: true });
    box.replaceChildren(el('div', { className: 'form' },
      el('h1', { textContent: T('Als App installieren') }),
      el('div', { className: 'app' }, face, name),
      el('p', { textContent: T('Öffnet sich danach in einem eigenen Fenster, mit Symbol im Startmenü und auf dem Desktop. Transit wird dafür fest installiert.') }),
      el('div', { className: 'buttons' }, el('button', { className: 'plain', textContent: T('Abbrechen'), onclick: () => send('popup_hide') }), add)));
    done();
    if (!draft) return;
    const paint = async size => {
      const c = el('canvas', { width: size, height: size }), g = c.getContext('2d');
      g.imageSmoothingQuality = 'high';
      const picture = draft.icon && await new Promise(ok => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => ok(null); i.src = draft.icon; });
      // Winzige Symbole würden aufgeblasen nur verschwimmen; dann lieber ein Buchstabe.
      if (picture && (picture.naturalWidth >= 48 || !picture.naturalWidth || /svg/.test(draft.icon.slice(0, 30)))) {
        g.drawImage(picture, 0, 0, size, size);
      } else {
        const letter = (name.value.trim()[0] || '?').toUpperCase();
        const hue = [...draft.url].reduce((h, ch) => (h * 31 + ch.charCodeAt(0)) % 360, 7);
        g.fillStyle = `hsl(${hue} 45% 38%)`;
        g.beginPath(); g.roundRect(size * .04, size * .04, size * .92, size * .92, size * .22); g.fill();
        g.fillStyle = '#fff'; g.font = `600 ${size * .56}px "Segoe UI", sans-serif`; g.textAlign = 'center'; g.textBaseline = 'middle';
        g.fillText(letter, size / 2, size * .54);
      }
      return c;
    };
    paint(256).then(c => face.getContext('2d').drawImage(c, 0, 0));
    add.disabled = false;
    add.onclick = async () => {
      add.disabled = true;
      const images = {};
      for (const size of [256, 64, 48, 32, 24, 16]) images[size] = (await paint(size)).toDataURL('image/png').split(',')[1];
      send('app_install', { name: name.value, url: draft.url, images });
    };
    name.onkeydown = e => { if (e.key === 'Enter') add.click(); };
    name.select();
  },
  downloads(list) {
    if (!box.querySelector('.files')) {
      files.clear();
      box.replaceChildren(
        el('div', { className: 'files' }),
        el('p', { className: 'empty', textContent: T('Noch keine Downloads') }),
        el('div', { className: 'foot' },
          el('button', { textContent: T('Ordner öffnen'), onclick: () => send('download', { action: 'folder' }) }),
          el('button', { className: 'wipe', textContent: T('Liste leeren'), onclick: () => send('download', { action: 'clear' }) })),
      );
    }
    const shelf = box.querySelector('.files');
    const alive = new Set(list.map(d => d.id));
    for (const [id, node] of files) if (!alive.has(id)) { node.remove(); files.delete(id); }
    list.forEach((d, i) => {
      let node = files.get(d.id);
      if (!node) files.set(d.id, node = fileRow(d.id));
      if (shelf.children[i] !== node) shelf.insertBefore(node, shelf.children[i] || null);
      node.update(d);
    });
    box.querySelector('.empty').hidden = list.length > 0;
    box.querySelector('.wipe').hidden = !list.some(d => d.state !== 'active' && d.state !== 'paused');
    done();
  },
  tab(t) {
    const item = (iconName, label, action, shown = true) => (shown
      ? [row(iconName, label, { onclick: () => send('tab_action', { id: t.id, action }) })] : []);
    box.replaceChildren(
      ...item('reload', T('Neu laden'), 'reload', t.web),
      ...item('copy', T('Duplizieren'), 'duplicate'),
      ...(t.beside ? item('split', T('Wieder einzeln zeigen'), 'unsplit') : item('split', t.on ? T('Zweite Seite daneben öffnen') : T('Neben der offenen Seite zeigen'), 'split')),
      ...item('window', T('In neues Fenster'), 'window', t.others),
      ...t.windows.flatMap(([no, title]) => item('out', T('Zu „{0}“', title.slice(0, 22) + (title.length > 22 ? T('…') : '')), `to:${no}`)),
      ...item(t.muted ? 'sound' : 'silent', t.muted ? T('Ton an') : T('Stummschalten'), 'mute', t.web),
      el('hr'),
      ...item('close', T('Schließen'), 'close'),
      ...item('close', T('Andere schließen'), 'others', t.others),
      ...item('close', T('Rechts davon schließen'), 'right', t.right),
    );
    done();
  },
  find(tabs) {
    const input = el('input', { type: 'text', placeholder: T('Offene Tabs durchsuchen'), spellcheck: false, ariaLabel: T('Offene Tabs durchsuchen') });
    const results = el('div', { className: 'results' });
    let shown = [], at = 0;
    const mark = () => { [...results.children].forEach((n, i) => n.classList.toggle('on', i === at)); results.children[at]?.scrollIntoView({ block: 'nearest' }); };
    const choose = tab => tab && send('select_tab', { id: tab.id });
    const render = () => {
      const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
      shown = tabs.filter(t => words.every(w => `${t.title} ${t.url}`.toLowerCase().includes(w)));
      at = words.length ? 0 : Math.max(0, shown.findIndex(t => t.on));
      results.replaceChildren(...shown.map(t => {
        const line = row('globe', t.title, { onclick: () => choose(t) }, el('span', { className: 'more', textContent: t.url }));
        if (t.icon) { const img = el('img', { src: t.icon, alt: '' }); const old = line.firstChild; img.onerror = () => img.replaceWith(old); old.replaceWith(img); }
        if (t.asleep) line.style.opacity = '.6';
        return line;
      }));
      if (!shown.length) results.append(el('p', { className: 'empty', textContent: T('Kein Tab passt dazu') }));
      mark();
      done();
    };
    input.oninput = render;
    input.onkeydown = e => {
      if (e.key === 'Enter') choose(shown[at]);
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        at = (at + (e.key === 'ArrowDown' ? 1 : shown.length - 1)) % Math.max(1, shown.length);
        mark();
      }
    };
    box.replaceChildren(input, results);
    render();
    input.focus();
    setTimeout(() => input.focus(), 120);
  },
  folder(list) {
    box.replaceChildren(el('div', { className: 'results' }, ...(list.length ? list.map(m => {
      const line = row('globe', m.title, { title: m.url });
      line.onclick = e => { send('go', { text: m.url, new_tab: e.ctrlKey }); };
      line.onauxclick = e => { if (e.button === 1) send('go', { text: m.url, new_tab: true }); };
      if (m.icon) { const old = line.firstChild, img = el('img', { src: m.icon, alt: '' }); img.onerror = () => img.replaceWith(old); old.replaceWith(img); }
      return line;
    }) : [el('p', { className: 'empty', textContent: T('Dieser Ordner ist leer') })])));
    done();
  },
  bookmark({ mark, folders, tile }) {
    const title = el('input', { type: 'text', value: mark.title, maxLength: 120, ariaLabel: T('Name') });
    const NEW = '\n';
    const folder = el('select', { ariaLabel: T('Ordner') }, el('option', { value: '', textContent: T('Lesezeichenleiste') }),
      ...folders.map(f => el('option', { value: f, textContent: f })), el('option', { value: NEW, textContent: T('Neuer Ordner …') }));
    folder.value = mark.folder;
    const fresh = el('input', { type: 'text', placeholder: T('Name des Ordners'), maxLength: 60, hidden: true, ariaLabel: T('Name des neuen Ordners') });
    const home = el('input', { type: 'checkbox', checked: tile });
    const save = () => send('bookmark_save', { id: mark.id, title: title.value, url: mark.url, tile: home.checked,
      folder: folder.value === NEW ? fresh.value : folder.value });
    folder.onchange = () => { fresh.hidden = folder.value !== NEW; done(); if (!fresh.hidden) fresh.focus(); else save(); };
    title.onchange = home.onchange = save;
    fresh.onchange = () => { if (fresh.value.trim()) save(); };
    title.onkeydown = fresh.onkeydown = e => { if (e.key === 'Enter') { save(); send('popup_hide'); } };
    box.replaceChildren(el('div', { className: 'form' },
      el('h1', { textContent: T('Lesezeichen') }),
      el('label', {}, T('Name'), title), el('label', {}, T('Ordner'), folder), fresh,
      el('label', { className: 'switch' }, T('Auch auf die Startseite'), home),
      el('div', { className: 'buttons' },
        el('button', { className: 'plain', textContent: T('Entfernen'), onclick: () => send('bookmark_remove', { id: mark.id }) }),
        el('button', { className: 'main', textContent: T('Fertig'), onclick: () => { save(); send('popup_hide'); } }))));
    done();
    title.select();
  },
  translate(t) {
    const from = el('select', { ariaLabel: T('Sprache der Seite'), disabled: t.loading !== null }, ...(t.lang ? [] : [el('option', { value: '', textContent: T('Sprache wählen') })]),
      ...t.languages.map(([value, textContent]) => el('option', { value, textContent })));
    from.value = t.lang ?? '';
    const always = el('input', { type: 'checkbox', checked: t.always, disabled: !t.lang });
    always.onchange = () => send('translate_always', { lang: from.value, on: always.checked });
    const start = el('button', { className: 'main', textContent: T('Auf Deutsch übersetzen'), disabled: !t.lang, onclick: () => send('translate', { lang: from.value, on: true }) });
    from.onchange = () => { always.disabled = start.disabled = !from.value; always.checked = false; };
    const note = el('p', { textContent: T('Übersetzt wird auf deinem PC. Der Text wird nicht verschickt.') });
    if (!t.ready) note.append(' ' + T('Beim ersten Mal lädt Transit dafür einmalig ein Sprachpaket (je nach Sprache 25 bis 80 MB).'));
    const wait = el('div', { className: 'wait' }, T('Sprachpaket wird geladen … {0} %', Math.round((t.loading ?? 0) * 100)), el('i'));
    wait.lastChild.style.setProperty('--done', t.loading ?? 0);
    box.replaceChildren(el('div', { className: 'form' },
      el('h1', { textContent: T('Seite übersetzen') }), el('label', {}, T('Aus dem'), from),
      el('label', { className: 'switch' }, T('Diese Sprache immer übersetzen'), always),
      t.loading === null ? note : wait,
      el('div', { className: 'buttons' }, el('span'), t.loading === null ? start
        : el('button', { className: 'plain', textContent: T('Im Hintergrund weiter'), onclick: () => send('popup_hide') }))));
    done();
  },
  shield(s) {
    const toggle = el('input', { type: 'checkbox', checked: s.on, disabled: !s.site || !s.master });
    toggle.onchange = () => send('site_shield', { on: toggle.checked });
    const lead = !s.site ? T('Auf dieser Seite gibt es nichts zu blockieren.')
      : !s.master ? T('Der Werbeblocker ist in den Einstellungen ausgeschaltet.') : '';
    const text = el('p', { textContent: lead });
    if (!lead && s.count !== null) text.append(el('b', { textContent: s.count }), s.count === 1 ? ' ' + T('Anfrage blockiert') : ' ' + T('Anfragen blockiert'));
    else if (!lead) text.textContent = s.on ? T('Werbung und Tracker werden blockiert.') : T('Hier wird nichts blockiert.');
    box.replaceChildren(el('div', { className: 'shield' },
      el('h1', { textContent: s.site || T('Werbeblocker') }), text,
      el('label', { className: 'switch' }, T('Auf dieser Seite blockieren'), toggle)));
    done();
  },
};
document.onkeydown = e => { if (e.key === 'Escape') send('popup_hide'); };
send('ready');
