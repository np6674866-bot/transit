'use strict';
const address = $('#address');
const tabNodes = new Map();
let state = { tabs: [], active: 0, url: '' };
let typed = false;      // Eingabe des Nutzers, die nicht überschrieben werden darf
let list = [];          // aktuelle Vorschläge
let picked = -1;
let query = '';
let popup = '';

const setIcon = (node, name) => { if (node.dataset.now !== name) { node.dataset.now = name; node.replaceChildren(icon(name)); } };

const tabNode = id => {
  const img = el('img', { alt: '', hidden: true });
  const fallback = icon('globe');
  img.onerror = () => { img.hidden = true; fallback.removeAttribute('hidden'); };
  const name = el('span', { className: 'name' });
  const x = el('button', { className: 'x', title: T('Tab schließen (Strg+W)'), ariaLabel: T('Tab schließen') }, icon('close'));
  const snd = el('button', { className: 'snd', hidden: true });
  const node = el('div', { className: 'tab', role: 'tab' }, img, fallback, name, snd, x);
  snd.onmousedown = e => e.stopPropagation();
  snd.onclick = e => { e.stopPropagation(); send('tab_action', { id: node.id_, action: 'mute' }); };
  x.onmousedown = e => e.stopPropagation();
  x.onclick = e => { e.stopPropagation(); send('close_tab', { id: node.id_ }); };
  node.onmousedown = e => { if (e.button === 0) { e.preventDefault(); address.blur(); send('select_tab', { id: node.id_ }); grab(node, node.id_, e); } };
  node.oncontextmenu = e => { e.preventDefault(); popup = 'tab'; send('tab_popup', { id: node.id_, left: Math.max(0, Math.min(e.clientX, innerWidth - 256)) }); };
  node.onauxclick = e => { if (e.button === 1) send('close_tab', { id: node.id_ }); };
  return Object.assign(node, { id_: id, img, fallback, name, snd, src: '', private: false });
};

// --- Tabs mit der Maus verschieben -------------------------------------------------
const GLIDE = { duration: 160, easing: 'cubic-bezier(.2, .8, .2, 1)' };
let held = null;
const grab = (node, id, e) => { held = { node, id, start: e.clientX, top: e.clientY, grip: e.clientX - node.offsetLeft, moving: false }; };
const drag = e => {
  if (!held) return;
  if (!(e.buttons & 1) || !held.node.isConnected) return drop();
  if (!held.moving) {
    if (Math.hypot(e.clientX - held.start, e.clientY - held.top) < 6) return;
    // Der einzige Tab nimmt sein Fenster gleich mit.
    if (state.tabs.length === 1) return tear();
    held.moving = true;
    send('tab_grab');
  }
  // Aus der Leiste gezogen: Der Tab bekommt ein eigenes Fenster, das der Maus folgt.
  if (e.clientY > (held.caught ? 72 : 58) || e.clientY < -24 || e.clientX < -40 || e.clientX > innerWidth + 40) return tear();
  held.x = e.clientX;
  held.y = e.clientY;
  follow();
};
const tear = () => {
  const { node, id } = held;
  held = null;
  node.classList.remove('drag');
  node.style.transform = '';
  send('tear_tab', { id });
};
// Kam der Tab aus einem anderen Fenster, endet die Mausverfolgung am Rand der Leiste. Eine schnelle
// Bewegung überspringt die Grenze oben; dann zählt das Verlassen.
document.documentElement.addEventListener('mouseleave', e => { if (held?.caught && e.buttons & 1) tear(); });
// Hält den Tab unter dem Mauszeiger, auch nachdem er seinen Platz gewechselt hat.
const follow = () => {
  if (!held?.moving) return;
  held.node.classList.add('drag');
  const strip = $('#tabs');
  const left = Math.max(0, Math.min(held.x - held.grip, strip.scrollWidth - held.node.offsetWidth));
  // Etwas Widerstand nach unten: Man spürt, dass er sich gleich löst.
  const down = Math.max(-4, Math.min(8, ((held.y ?? 19) - (held.top ?? 19)) * .25));
  held.node.style.transform = `translate(${left - held.node.offsetLeft}px, ${down}px)`;
  const middle = left + held.node.offsetWidth / 2;
  const row = [...strip.children].filter(n => !gone(n));
  const from = row.indexOf(held.node);
  const to = row.filter(n => n !== held.node && n.offsetLeft + n.offsetWidth / 2 < middle).length;
  if (to !== from && to !== held.asked) { held.asked = to; send('move_tab', { id: held.id, to }); }
};
const drop = () => {
  if (!held) return;
  const { node } = held, was = node.style.transform;
  held = null;
  node.classList.remove('drag');
  node.style.transform = '';
  if (was && !still()) node.animate([{ transform: was }, { transform: 'none' }], GLIDE);
};
addEventListener('mousemove', drag);
addEventListener('mouseup', drop);

// Platz, an dem ein Tab aus einem anderen Fenster landen würde.
let ghost = null;
const gone = n => n === ghost || n.classList.contains('leave');

const still = () => !state.animated || matchMedia('(prefers-reduced-motion: reduce)').matches;
const renderTabs = first => {
  const strip = $('#tabs');
  const alive = new Set(state.tabs.map(t => t.id));
  // Eine vorausgeladene Seite übernimmt den Platz ihres Vorgängers, ohne dass etwas springt.
  for (const { id, was } of state.tabs) {
    const node = was && !tabNodes.has(id) && !alive.has(was) && tabNodes.get(was);
    if (node) { tabNodes.delete(was); node.id_ = id; tabNodes.set(id, node); }
  }
  for (const [id, node] of tabNodes) if (!alive.has(id)) {
    tabNodes.delete(id);
    if (still()) { node.remove(); continue; }
    node.style.width = node.offsetWidth + 'px';
    node.classList.remove('enter', 'on');
    node.classList.add('leave');
    node.onmousedown = node.onauxclick = null;
    setTimeout(() => node.remove(), 170);
  }
  let place = strip.firstElementChild;
  const skip = () => { while (place && gone(place)) place = place.nextElementSibling; };
  // Solange einer gezogen wird, gleiten die anderen zur Seite, statt zu springen.
  const before = held?.moving && !still() ? new Map([...strip.children].map(n => [n, n.offsetLeft])) : null;
  for (const t of state.tabs) {
    let node = tabNodes.get(t.id);
    if (!node) {
      tabNodes.set(t.id, node = tabNode(t.id));
      if (!first && !still()) {
        node.classList.add('enter');
        node.addEventListener('animationend', e => { if (e.animationName === 'tab-in') node.classList.remove('enter'); });
      }
    }
    skip();
    if (place === node) place = node.nextElementSibling; else strip.insertBefore(node, place);
    node.name.textContent = node.title = t.title;
    node.classList.toggle('on', t.id === state.active);
    node.classList.toggle('busy', t.loading);
    node.classList.toggle('asleep', t.asleep);
    node.classList.toggle('private', t.private);
    node.classList.toggle('left', t.beside === 'left');
    node.classList.toggle('right', t.beside === 'right');
    if (t.private && !node.private) { node.private = true; const mask = icon('mask'); node.fallback.replaceWith(mask); node.fallback = mask; }
    node.snd.hidden = !t.playing && !t.muted;
    if (!node.snd.hidden) { setIcon(node.snd, t.muted ? 'silent' : 'sound'); node.snd.title = t.muted ? T('Ton an') : T('Stummschalten'); }
    node.ariaSelected = String(t.id === state.active);
    if (node.src !== t.icon) {
      node.src = t.icon;
      node.img.hidden = !t.icon;
      node.fallback.toggleAttribute('hidden', !!t.icon);
      if (t.icon) node.img.src = t.icon; else node.img.removeAttribute('src');
    }
  }
  if (before) glide(before);
};

const glide = before => {
  for (const [node, left] of before) {
    const by = node === held?.node || gone(node) || !node.isConnected ? 0 : left - node.offsetLeft;
    if (by) node.animate([{ transform: `translateX(${by}px)` }, { transform: 'none' }], GLIDE);
  }
};

const progress = $('#progress');
const renderProgress = moved => {
  const running = progress.classList.contains('run');
  if (state.waiting) {
    if (!running || moved) { progress.className = ''; void progress.offsetWidth; progress.className = 'run'; }
  } else if (moved) progress.className = '';
  else if (running) {
    progress.style.setProperty('--at', new DOMMatrix(getComputedStyle(progress).transform).a);
    progress.className = 'done';
  }
};


const hidePopup = () => { if (popup) { popup = ''; send('popup_hide'); } list = []; picked = -1; };
const showPopup = (kind, node) => {
  if (popup === kind) return hidePopup();
  const r = node.getBoundingClientRect();
  popup = kind;
  send('popup', { kind, right: r.right });
};

const reset = () => { typed = false; address.value = state.url; };
const go = (text, background = false) => { reset(); hidePopup(); send('go', { text, new_tab: background }); };

window.transit = {
  state(next) {
    const moved = next.active !== state.active;
    const first = !state.tabs.length;
    state = next;
    document.body.classList.toggle('still', !state.animated);
    document.body.classList.toggle('private', !!state.private);
    document.body.classList.toggle('app', !!state.app);
    for (const id of ['#app-bar', '#app-menu']) $(id).hidden = !state.app;
    $('#app-mini').hidden = !state.app || !state.video;
    if (state.app) {
      const title = state.tabs[0]?.title || state.app.name;
      // Führt ein Link aus der App hinaus, etwa zu einer Anmeldung, steht da, wo man ist.
      $('#app-name').textContent = $('#app-name').title = state.app.away ? state.url : title;
      $('#app-back').disabled = !state.back;
      $('#app-notice').hidden = !state.notice;
      $('#app-notice').textContent = state.notice || '';
    }
    renderTabs(first);
    if (held) { held.asked = undefined; follow(); }
    renderProgress(moved);
    if (moved || !typed) reset();
    if (moved) { list = []; picked = -1; }
    $('#back').disabled = !state.back;
    $('#forward').disabled = !state.forward;
    setIcon($('#reload'), state.loading ? 'stop' : 'reload');
    $('#reload').title = state.loading ? T('Anhalten (Esc)') : T('Neu laden (F5)');
    $('#star').classList.toggle('on', state.starred);
    $('#star').disabled = !state.site;
    $('#star').title = state.starred ? T('Lesezeichen bearbeiten (Strg+D)') : T('Lesezeichen setzen (Strg+D)');
    $('#mini').hidden = !state.video;
    $('#mini').classList.toggle('on', state.mini);
    const t = $('#translate');
    t.hidden = !state.lang && !state.translated && popup !== 'translate';
    t.classList.toggle('on', state.translated);
    t.classList.toggle('busy', state.translating);
    t.title = state.translated ? T('Übersetzt · Original zeigen') : T('Seite übersetzen') + (state.lang ? ` (${state.lang})` : '');
    $('#shield').classList.toggle('off', !state.shield);
    $('#shield').title = state.shield ? T('Werbeblocker aktiv') : T('Werbeblocker aus');
    $('#shield b').textContent = state.shield && state.blocked ? (state.blocked > 999 ? '999+' : state.blocked) : '';
    $('#claude').classList.toggle('on', state.claude);
    $('#claude-page').hidden = $('#claude-screen').hidden = !state.claude || !state.site;
    const d = state.downloads;
    $('#downloads').classList.toggle('active', d.active > 0);
    $('#downloads').classList.toggle('fresh', d.fresh && !d.active);
    $('#downloads i').style.setProperty('--done', d.progress ?? .5);
    setIcon($('[data-win=max]'), state.maximized ? 'restore' : 'max');
    const n = $('#notice');
    n.hidden = !state.notice;
    n.textContent = n.title = state.notice || '';
  },
  suggestions(q, items, complete) {
    if (q !== query || document.activeElement !== address) return;
    offered = null;
    if (complete && address.value === q && address.selectionStart === q.length && !composing) {
      const [text, go] = complete;
      offered = { text, go };
      address.value = text;
      address.setSelectionRange(q.length, text.length);
    }
    list = items; picked = -1;
    popup = items.length ? 'suggest' : '';
  },
  focus() { address.focus(); address.select(); },
  // Der Blocker läuft als Teil der Engine. Über einen unsichtbaren Rahmen bekommt er die
  // Einstellungen und meldet, ob er wirklich wirkt.
  blocker(config, tries = 3) {
    const frame = el('iframe', { src: `bridge?${Date.now()}`, hidden: true });
    let over = 0;
    const end = answer => {
      clearTimeout(over);
      removeEventListener('message', hear);
      frame.remove();
      if (!answer.working && tries > 1) return void setTimeout(() => window.transit.blocker(config, tries - 1), 700);
      send('blocker', answer);
    };
    const hear = e => {
      if (e.source !== frame.contentWindow || e.origin !== location.origin) return;
      if (e.data?.blockerHere) frame.contentWindow.postMessage({ blocker: config }, location.origin);
      if (e.data?.blockerAnswer) end(e.data.blockerAnswer);
    };
    addEventListener('message', hear);
    over = setTimeout(() => end({ working: false }), 6000);
    document.body.append(frame);
  },
  // Ein Tab aus einem anderen Fenster ist hereingerutscht, die Maustaste ist noch gedrückt.
  hold({ id, x }) {
    const node = tabNodes.get(id);
    if (!node) return;
    node.classList.remove('enter');
    held = { node, id, start: -1e4, grip: Math.min(110, node.offsetWidth / 2), moving: true, x, caught: true };
    follow();
  },
  landing(tab) {
    ghost?.remove();
    ghost = null;
    if (!tab) return;
    const face = tab.icon ? el('img', { src: tab.icon, alt: '' }) : icon('globe');
    ghost = el('div', { className: 'tab ghost' }, face, el('span', { className: 'name', textContent: tab.title }));
    const row = [...$('#tabs').children].filter(n => !gone(n));
    $('#tabs').insertBefore(ghost, row[tab.at] || null);
  },
  marks({ shown, list, folders }) {
    document.body.classList.toggle('marks', shown);
    marks = list;
    folderNames = folders;
    $('#marks').hidden = !shown;
    renderMarks();
  },
  // Öffnet eine Auswahl unter ihrem Knopf, auch wenn der gerade nicht zu sehen ist.
  ask(kind) {
    const node = { bookmark: '#star', translate: '#translate', app: '#menu' }[kind];
    popup = '';
    $(node).hidden = false;
    showPopup(kind, $(node));
  },
  async compute({ tab, run, seq, pairs, texts }) {
    send('computed', { id: tab, run, seq, texts: await translator(pairs, texts) });
  },
  popupOpened(kind) { popup = kind; },
  popupClosed() { popup = ''; list = []; picked = -1; },
};

// --- Lesezeichenleiste ------------------------------------------------------------
let marks = [];
let folderNames = [];
const markButton = (label, face, title) => el('button', { title }, face, el('span', { textContent: label }));
const markFace = m => {
  const globe = icon('globe');
  if (!m.icon) return globe;
  const img = el('img', { src: m.icon, alt: '' });
  img.onerror = () => img.replaceWith(globe);
  return img;
};
const folderPopup = (node, ids) => {
  const name = 'folder' + node.title;
  if (popup === name) return hidePopup();
  popup = name;
  send('folder_popup', { ids, left: Math.max(0, Math.min(node.getBoundingClientRect().left, innerWidth - 288)) });
};
const renderMarks = () => {
  const shelf = $('#marks');
  const items = marks.filter(m => !m.folder).map(m => {
    const b = markButton(m.title, markFace(m), `${m.title}\n${m.url}`);
    b.onclick = e => { hidePopup(); send('go', { text: m.url, new_tab: e.ctrlKey }); };
    b.onauxclick = e => { if (e.button === 1) send('go', { text: m.url, new_tab: true }); };
    return Object.assign(b, { ids: [m.id] });
  });
  const folders = folderNames.map(name => {
    const ids = marks.filter(m => m.folder === name).map(m => m.id);
    const b = markButton(name, icon('folder'), name);
    b.onclick = () => folderPopup(b, ids);
    return Object.assign(b, { ids });
  });
  const more = el('button', { className: 'more', title: T('Weitere Lesezeichen'), ariaLabel: T('Weitere Lesezeichen') }, icon('more'));
  shelf.replaceChildren(...items, ...folders, more);
  // Was nicht in die Zeile passt, steht im Menü rechts.
  const room = shelf.clientWidth - 16;
  let used = 0;
  const hidden = [];
  for (const b of [...items, ...folders]) used += b.offsetWidth + 2;
  if (used > room) {
    used = 34;
    for (const b of [...items, ...folders]) { used += b.offsetWidth + 2; if (used > room || hidden.length) { hidden.push(...b.ids); b.hidden = true; } }
  }
  more.hidden = !hidden.length;
  more.onclick = () => folderPopup(more, hidden);
};
let fitting = 0;
addEventListener('resize', () => { clearTimeout(fitting); fitting = setTimeout(renderMarks, 120); });

let offered = null;     // ergänzte Adresse, deren Rest markiert im Feld steht
let composing = false;  // Eingabemethode (Akzente, asiatische Schrift) ist mitten im Zeichen
address.addEventListener('compositionstart', () => { composing = true; });
address.addEventListener('compositionend', () => { composing = false; });
address.oninput = e => {
  typed = true; query = address.value; offered = null;
  const r = $('#field').getBoundingClientRect();
  send('suggest', { text: query, left: r.left, right: r.right, typed: e.inputType === 'insertText' });
};
address.onfocus = () => setTimeout(() => address.select());
address.onblur = () => { if (popup === 'suggest') hidePopup(); if (!address.value.trim()) reset(); };
address.onkeydown = e => {
  if (e.key === 'Enter' && address.value.trim()) {
    e.preventDefault();
    const known = offered && address.value === offered.text ? offered.go : address.value;
    go(picked >= 0 ? list[picked].go : known, e.altKey);
  } else if (e.key === 'Escape') {
    hidePopup(); reset(); address.select();
  } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && list.length) {
    e.preventDefault();
    const n = list.length + 1;
    picked = (picked + 1 + (e.key === 'ArrowDown' ? 1 : n - 1)) % n - 1;
    offered = null;
    address.value = picked >= 0 ? list[picked].go : query;
    send('popup_pick', { index: picked });
  }
};

for (const cmd of ['back', 'forward', 'star']) $('#' + cmd).onclick = () => send(cmd);
$('#reload').onclick = () => send(state.loading ? 'stop' : 'reload');
$('#new').onclick = () => send('new_tab');
$('#claude').onclick = () => send('claude');
$('#claude-page').onclick = () => send('claude_page');
$('#claude-screen').onclick = () => send('claude_screen');
$('#downloads').onclick = e => showPopup('downloads', e.currentTarget);
$('#mini').onclick = () => send('mini');
$('#translate').onclick = e => (state.translated && !state.translating ? send('translate', { on: false }) : showPopup('translate', e.currentTarget));
$('#app-back').onclick = () => send('back');
$('#app-reload').onclick = () => send('reload');
$('#app-mini').onclick = () => send('mini');
$('#app-notice').onclick = () => send('notice');
$('#app-menu').onclick = e => showPopup('menu', e.currentTarget);
$('#menu').onclick = e => showPopup('menu', e.currentTarget);
$('#shield').onclick = e => showPopup('shield', e.currentTarget);
$('#notice').onclick = () => send('notice');
document.querySelectorAll('.win').forEach(b => { b.onclick = () => send('window', { action: b.dataset.win }); });

document.onmousedown = e => {
  if (popup && popup !== 'suggest' && !e.target.closest('#menu, #shield, #downloads, #star, #translate, #marks, #app-menu')) hidePopup();
  if (e.button !== 0 || e.target.closest('button, input, .tab')) return;
  e.preventDefault();
  send('window', { action: e.detail === 2 ? 'max' : 'drag' });
};
send('ready');
