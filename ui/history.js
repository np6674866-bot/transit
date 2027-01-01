'use strict';
const STEP = 150;      // so viele Zeilen auf einmal; der Rest kommt beim Scrollen
let all = [];
let shown = [];
let drawn = 0;
let day = '';
let shelf = null;

const dayOf = at => {
  const date = new Date(at * 1000), today = new Date();
  const days = Math.round((new Date(today).setHours(0, 0, 0, 0) - new Date(date).setHours(0, 0, 0, 0)) / 86400000);
  if (days <= 0) return T('Heute');
  if (days === 1) return T('Gestern');
  return date.toLocaleDateString(LOCALE, { weekday: 'long', day: 'numeric', month: 'long', ...(date.getFullYear() !== today.getFullYear() && { year: 'numeric' }) });
};
const siteOf = url => { try { return new URL(url).host.replace(/^www\./, ''); } catch { return url; } };

const line = v => {
  const site = siteOf(v.url);
  const node = el('div', { className: 'item' },
    el('time', { textContent: new Date(v.last * 1000).toLocaleTimeString(LOCALE, { hour: '2-digit', minute: '2-digit' }) }),
    el('i', { className: 'face', textContent: site[0]?.toUpperCase() ?? '?' }),
    el('a', { href: v.url, title: v.url, draggable: false }, el('b', { textContent: v.title || site }), el('span', { textContent: site })),
    el('button', { className: 'mini', title: T('Aus dem Verlauf entfernen'), ariaLabel: T('Aus dem Verlauf entfernen'), onclick() {
      all = all.filter(x => x !== v); shown = shown.filter(x => x !== v); drawn--;
      const box = node.parentNode;
      node.remove();
      if (!box.querySelector('.item')) box.remove();
      send('history_forget', { urls: [v.url] });
    } }, icon('close')));
  node.querySelector('a').onclick = e => { if (!e.ctrlKey && !e.shiftKey) { e.preventDefault(); send('go', { text: v.url }); } };
  return node;
};
const more = () => {
  for (const v of shown.slice(drawn, drawn + STEP)) {
    const name = dayOf(v.last);
    if (name !== day) { day = name; shelf = el('section', {}, el('h2', { textContent: name })); $('#list').append(shelf); }
    shelf.append(line(v));
    drawn++;
  }
};
const render = () => {
  const words = $('#q').value.toLowerCase().split(/\s+/).filter(Boolean);
  shown = words.length ? all.filter(v => { const t = `${v.title} ${v.url}`.toLowerCase(); return words.every(w => t.includes(w)); }) : all;
  drawn = 0; day = '';
  $('#list').replaceChildren();
  more();
  $('#empty').hidden = shown.length > 0;
  if (words.length) $('#empty').textContent = T('Nichts gefunden.');
};
addEventListener('scroll', () => { if (drawn < shown.length && innerHeight + scrollY > document.body.scrollHeight - 800) more(); }, { passive: true });
$('#q').oninput = render;
const wipe = $('#wipe');
wipe.onchange = () => {
  $('#sure').hidden = !wipe.value;
  $('#sure span').textContent = wipe.value === 'all' ? T('Den ganzen Verlauf löschen?') : T('Verlauf löschen: {0}?', wipe.selectedOptions[0].textContent.toLowerCase());
};
$('#no').onclick = () => { wipe.value = ''; $('#sure').hidden = true; };
$('#yes').onclick = () => { send('history_forget', wipe.value === 'all' ? { all: true } : { hours: +wipe.value }); $('#no').onclick(); };

let kept = 0;
window.transit = {
  history({ list, on }) {
    // Nach dem Entfernen einer Zeile kommt dieselbe Liste zurück: dann nicht springen.
    if (list.length === all.length && kept) return;
    kept = 1;
    all = list;
    $('#empty').textContent = on ? T('Hier stehen bald die Seiten, die du besuchst.') : T('Der Verlauf ist in den Einstellungen ausgeschaltet.');
    render();
  },
};
document.addEventListener('visibilitychange', () => { if (!document.hidden) { kept = 0; send('history'); } });
send('history');
$('#q').focus();
