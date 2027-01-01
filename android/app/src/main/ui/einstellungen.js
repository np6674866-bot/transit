'use strict';
const STANDARD = { language: 'auto', shield: true, twitch: true, twitch_updates: false, tracking: true, cookies: false, https: true, clean_links: true, history: true, updates: true, background_audio: true, dark: false, translate: true, search_engine: 'duckduckgo', background: 'halfdome' };
const KEYS = Object.keys(STANDARD).filter(k => k !== 'background');
const node = id => document.getElementById(id);
for (const key of KEYS) node(key).onchange = e => send('set', { key, value: e.target.type === 'checkbox' ? e.target.checked : e.target.value });
const scenes = {};
const scene = (name, label, shelf) => {
  const face = el('i');
  const b = el('button', { className: 'scene', type: 'button', onclick: () => send('set', { key: 'background', value: name }) }, face, el('span', { textContent: label }));
  scenes[name] = b;
  node(shelf).append(b);
  return face;
};
for (const [name, [label]] of Object.entries(PHOTOS)) scene(name, T(label), 'photos').style.backgroundImage = `url(foto/${name}-klein)`;
(async () => {
  for (const [name, [label]] of Object.entries(SCENES)) {
    const face = scene(name, T(label), 'scenes');
    await new Promise(done => setTimeout(done, 30));
    face.style.backgroundImage = `url(${URL.createObjectURL(await paintScene(name, 560, 350, .5))})`;
  }
})();
node('default').onclick = () => send('default_browser');
node('update').onclick = () => send('update');
node('forget').onclick = () => send('translate_forget');
node('reload').onclick = () => send('lists');
node('clear').onclick = e => {
  const b = e.target;
  if (b.dataset.sure) { delete b.dataset.sure; b.textContent = T('Löschen'); send('clear'); return; }
  b.dataset.sure = '1'; b.textContent = T('Wirklich?');
  setTimeout(() => { delete b.dataset.sure; b.textContent = T('Löschen'); }, 4000);
};
window.transit = {
  settings(d) {
    const s = { ...STANDARD, ...d.settings };
    if (!node('search_engine').options.length) node('search_engine').append(...d.engines.map(([value, textContent]) => el('option', { value, textContent })));
    for (const key of KEYS) { const n = node(key); if (n.type === 'checkbox') n.checked = s[key]; else n.value = s[key]; }
    for (const [name, b] of Object.entries(scenes)) b.classList.toggle('on', name === s.background);
    node('default-info').textContent = d.is_default ? T('Links aus anderen Apps öffnen sich in Transit.') : T('Links aus anderen Apps in Transit öffnen.');
    node('default').textContent = d.is_default ? T('Ändern') : T('Festlegen');
    node('news').textContent = `Version ${d.version}${d.news ? ' · ' + d.news : ''}`;
    node('update').textContent = d.ready ? T('Installieren') : T('Suchen');
    node('lists').textContent = d.lists;
    node('languages').textContent = d.languages ? T('Belegen {0} MB. Ohne sie lädt Transit eine Sprache beim nächsten Mal neu.', d.languages) : T('Noch keine geladen');
    node('forget').disabled = !d.languages;
    node('exceptions').replaceChildren(...(d.exceptions.length ? d.exceptions.map(site => el('li', {}, site,
      el('button', { ariaLabel: T('{0} entfernen', site), onclick: () => send('exception_remove', { site }) }, icon('close')))) : [el('li', { className: 'none', textContent: T('Keine') })]));
    node('about').textContent = T('Transit {0} für Android · Freie Software unter GPL-3.0', d.version);
  },
};
addEventListener('visibilitychange', () => { if (!document.hidden) send('settings'); });
send('settings');
