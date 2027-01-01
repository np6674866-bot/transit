'use strict';
const KEYS = ['language', 'search_engine', 'restore_session', 'shield', 'twitch', 'tracking', 'cookies', 'twitch_updates', 'own_rules', 'show_tiles', 'history', 'passwords', 'sleep_minutes', 'memory_limit', 'animations', 'https', 'clean_links', 'preload', 'speed', 'bookmark_bar', 'translate', 'updates'];
const node = key => document.getElementById(key);

for (const key of KEYS) {
  node(key).onchange = e => send('set', { key, value: e.target.type === 'checkbox' ? e.target.checked : ['sleep_minutes', 'memory_limit'].includes(key) ? Number(e.target.value) : e.target.value });
}
// --- Hintergründe ---------------------------------------------------------------
const sceneButtons = {};
const addScene = (name, label, shelf, ...inside) => {
  const face = el('i', {}, ...inside);
  const button = el('button', { className: 'scene', type: 'button' }, face, el('span', { textContent: label }));
  button.onclick = () => (name === 'image' ? $('#image-file').click() : send('set', { key: 'background', value: name }));
  sceneButtons[name] = Object.assign(button, { face });
  $(shelf).append(button);
};
for (const [name, [label, , plain]] of Object.entries(SCENES)) addScene(name, T(label), plain ? '#scenes-plain' : '#scenes');
addScene('plain', T('Einfarbig'), '#scenes-plain');
for (const [name, [label, by]] of Object.entries(PHOTOS)) {
  addScene(name, T(label), '#photos');
  sceneButtons[name].title = T('Foto: {0}', by);
  sceneButtons[name].face.style.backgroundImage = `url(foto/${name}-klein)`;
}
addScene('image', T('Eigenes Bild …'), '#photos', icon('plus'));
(async () => {
  for (const name of Object.keys(SCENES)) {
    await new Promise(done => setTimeout(done));
    // Groß rechnen, klein ausgeben: so zeigt die Vorschau denselben Ausschnitt.
    sceneButtons[name].face.style.backgroundImage = `url(${URL.createObjectURL(await paintScene(name, 1120, 700, .25))})`;
  }
})();
$('#image-file').onchange = async e => {
  const file = e.target.files[0];
  e.target.value = '';
  if (!file) return;
  try {
    const image = await createImageBitmap(file);
    const scale = Math.min(1, 2560 / Math.max(image.width, image.height));
    const canvas = el('canvas', { width: Math.round(image.width * scale), height: Math.round(image.height * scale) });
    canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
    image.close();
    send('set_image', { data: canvas.toDataURL('image/jpeg', .88).split(',')[1] });
    canvas.width = canvas.height = 0;
  } catch {
    sceneButtons.image.lastChild.textContent = T('Bild nicht lesbar');
  }
};

$('#update').onclick = () => { $('#update').disabled = true; $('#filter-info').textContent = T('Wird aktualisiert …'); send('update_filters'); };
$('#default').onclick = () => send('install', { default: true });
$('#install').onclick = () => send('install', { default: false });
let ready = false;
$('#news-go').onclick = () => send(ready ? 'update_restart' : 'update_check');
$('#forget').onclick = () => send('translate_forget');
// Der Standardbrowser wird in Windows gewählt; danach soll hier das Richtige stehen.
document.addEventListener('visibilitychange', () => { if (!document.hidden) send('settings'); });
addEventListener('focus', () => send('settings'));
$('#clear').onclick = () => {
  const b = $('#clear');
  if (b.dataset.sure) { delete b.dataset.sure; b.textContent = T('Alles löschen'); send('clear_data'); return; }
  b.dataset.sure = '1'; b.textContent = T('Wirklich löschen?');
  setTimeout(() => { delete b.dataset.sure; b.textContent = T('Alles löschen'); }, 4000);
};

window.transit = {
  settings(d) {
    const engines = node('search_engine');
    if (!engines.options.length) engines.append(...d.engines.map(([value, textContent]) => el('option', { value, textContent })));
    for (const key of KEYS) {
      const n = node(key);
      if (n.type === 'checkbox') n.checked = d.settings[key];
      else if (document.activeElement !== n || n.tagName === 'SELECT') n.value = d.settings[key];
    }
    for (const [name, button] of Object.entries(sceneButtons)) button.classList.toggle('on', name === d.settings.background);
    if (d.settings.background === 'image') sceneButtons.image.face.style.backgroundImage = `url(background?${Date.now()})`;
    document.body.classList.toggle('still', !d.settings.animations);
    $('#passwords-line').hidden = !d.has_passwords;
    $('#update').disabled = d.updating;
    $('#filter-info').textContent = d.updating ? T('Wird aktualisiert …') : d.filter_info;
    const list = d.settings.exceptions.map(site => el('li', {}, site,
      el('button', { title: T('{0} entfernen', site), ariaLabel: T('{0} entfernen', site), onclick: () => send('exception_remove', { site }) }, icon('close'))));
    $('#exceptions').replaceChildren(...(list.length ? list : [el('li', { className: 'none', textContent: T('Keine') })]));
    $('#apps-section').hidden = !d.apps.length;
    $('#apps').replaceChildren(...d.apps.map(([app, name, url]) => el('div', { className: 'line' },
      el('span', {}, name, el('small', { textContent: url.replace(/^https?:\/\/(www\.)?/, '').slice(0, 60) })),
      el('span', { className: 'pair' }, el('button', { textContent: T('Öffnen'), onclick: () => send('app_open', { app }) }),
        el('button', { textContent: T('Entfernen'), onclick: () => send('app_remove', { app }) })))));
    $('#setup').hidden = !d.can_install;
    $('#default').textContent = d.is_default ? T('Ändern') : T('Festlegen');
    $('#default-info').textContent = d.is_default ? T('Links aus anderen Programmen öffnen sich in Transit.')
      : d.installed ? T('Öffnet die Windows-Einstellungen. Dort oben auf „Standard festlegen“ klicken.')
        : T('Installiert Transit zuerst und öffnet dann die Windows-Einstellungen. Dort auf „Standard festlegen“ klicken.');
    $('#install-line').hidden = d.installed;
    $('#news').textContent = d.news;
    ready = d.update_ready;
    $('#news-go').textContent = ready ? T('Jetzt neu starten') : T('Suchen');
    $('#always-line').hidden = !d.always.length;
    $('#always').replaceChildren(...d.always.map(([lang, name]) => el('li', {}, name,
      el('button', { title: T('{0} entfernen', name), ariaLabel: T('{0} entfernen', name), onclick: () => send('translate_always', { lang, on: false }) }, icon('close')))));
    $('#languages-line').hidden = !d.languages_mb;
    $('#languages').textContent = T('Belegen {0} MB auf der Festplatte.', d.languages_mb);
    $('#about').textContent = d.about;
  },
};
send('settings');
