'use strict';
const PER_PAGE = 7;
let tiles = [];
let page = 0;
let editing = null;

const render = () => {
  const cells = [...tiles.map((t, i) => {
    const face = el('i');
    if (t.icon) {
      face.append(el('img', { src: t.icon, alt: '', onerror() { face.textContent = t.title.trim()[0]?.toUpperCase() ?? '?'; } }));
    } else face.textContent = t.title.trim()[0]?.toUpperCase() ?? '?';
    const a = el('a', { className: 'tile', href: t.url, title: t.url, draggable: false }, face, el('span', { textContent: t.title }));
    // Wer kurz auf der Kachel bleibt, klickt meistens auch: dann lädt die Seite schon.
    let hover = 0;
    a.onmouseenter = () => { hover = setTimeout(() => send('warm', { url: t.url }), 80); };
    a.onmouseleave = () => clearTimeout(hover);
    a.onclick = e => { if (!e.ctrlKey && !e.shiftKey && e.button === 0) { e.preventDefault(); send('go', { text: t.url }); } };
    a.oncontextmenu = e => { e.preventDefault(); openEditor(i); };
    return a;
  }), el('a', { className: 'tile add', href: '#', title: T('Favorit hinzufügen'), onclick: e => { e.preventDefault(); openEditor(null); } },
    el('i', {}, icon('plus')), el('span', { textContent: T('Hinzufügen') }))];
  const pages = Math.ceil(cells.length / PER_PAGE);
  page = Math.min(page, pages - 1);
  $('#tiles').replaceChildren(...cells.slice(page * PER_PAGE, (page + 1) * PER_PAGE));
  $('#dots').replaceChildren(...(pages > 1 ? Array.from({ length: pages }, (_, i) => el('button', {
    className: i === page ? 'on' : '', ariaLabel: T('Seite {0}', i + 1), onclick() { page = i; render(); },
  })) : []));
};

let scene = '';
let drawn = '';
let shownSize = '';
const backdrop = $('#backdrop');
const present = async (url, photo) => {
  // Erst fertig laden, dann einblenden, sonst baut sich das Bild sichtbar auf.
  const image = new Image();
  image.src = url;
  try { await image.decode(); } catch { return; }
  backdrop.classList.toggle('photo', photo);
  backdrop.style.backgroundImage = `url("${url}")`;
  backdrop.classList.add('on');
};
const paint = async force => {
  const size = `${innerWidth}x${innerHeight}`;
  if (!SCENES[scene] || !innerWidth || !innerHeight || (!force && size === shownSize)) return;
  shownSize = size;
  const wanted = scene;
  const blob = await paintScene(scene, innerWidth, innerHeight, Math.min(devicePixelRatio || 1, 1.5));
  if (wanted !== scene) return;
  const old = drawn;
  drawn = URL.createObjectURL(blob);
  await present(drawn, false);
  if (old) URL.revokeObjectURL(old);
};
const setBackdrop = next => {
  if (next === scene && next !== 'image') return;
  scene = next;
  if (SCENES[next]) setTimeout(() => paint(true));   // erst die Kacheln zeigen, dann zeichnen
  else if (PHOTOS[next]) present(`foto/${next}`, true);
  else if (next === 'image') present(`background?${Date.now()}`, true);
  else backdrop.classList.remove('on');
};
let resizing = 0;
addEventListener('resize', () => { clearTimeout(resizing); resizing = setTimeout(() => paint(false), 200); });

const openEditor = index => {
  editing = index;
  const t = index === null ? { title: '', url: '' } : tiles[index];
  $('#edit h1').textContent = index === null ? T('Favorit hinzufügen') : T('Favorit bearbeiten');
  $('#tile-title').value = t.title;
  $('#tile-url').value = t.url;
  $('#remove').hidden = index === null;
  $('#edit').showModal();
};
$('#cancel').onclick = () => $('#edit').close();
$('#remove').onclick = () => { $('#edit').close(); send('tile_remove', { url: tiles[editing].url }); };
$('#edit form').onsubmit = e => {
  const url = $('#tile-url').value.trim();
  if (!url) { e.preventDefault(); $('#tile-url').focus(); return; }
  send('tile_save', { old: editing === null ? null : tiles[editing].url, url, title: $('#tile-title').value.trim() });
};
$('#search').onsubmit = e => {
  e.preventDefault();
  if ($('#q').value.trim()) send('go', { text: $('#q').value });
};
$('#tiles').addEventListener('wheel', e => {
  const pages = Math.ceil((tiles.length + 1) / PER_PAGE);
  const next = Math.max(0, Math.min(pages - 1, page + Math.sign(e.deltaY)));
  if (next !== page) { page = next; render(); }
}, { passive: true });

window.transit = {
  home(data) {
    document.body.classList.toggle('still', !data.animated);
    document.body.classList.toggle('private', !!data.private);
    $('#private').hidden = !data.private;
    if (data.private) { document.title = T('Privater Tab'); data.background = 'plain'; data.show_tiles = false; }
    tiles = data.tiles;
    $('#tiles').hidden = $('#dots').hidden = !data.show_tiles;
    render();
    setBackdrop(data.background);
  },
};
send('home');
