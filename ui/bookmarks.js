'use strict';
let data = { list: [], folders: [] };
let saving = () => {};

const tool = (name, title, onclick, disabled = false) => el('button', { className: 'mini', title, ariaLabel: title, onclick, disabled }, icon(name));
const face = m => {
  const letter = el('i', { className: 'face', textContent: m.title.trim()[0]?.toUpperCase() ?? '?' });
  if (!m.icon) return letter;
  const img = el('img', { src: m.icon, alt: '' });
  img.onerror = () => img.replaceWith(letter);
  return img;
};
const line = (m, i, row, sortable) => {
  const a = el('a', { href: m.url, title: m.url, draggable: false }, el('b', { textContent: m.title }), el('span', { textContent: m.url.replace(/^https?:\/\/(www\.)?/, '') }));
  a.onclick = e => { if (!e.ctrlKey && !e.shiftKey) { e.preventDefault(); send('go', { text: m.url }); } };
  return el('div', { className: 'item' }, face(m), a,
    ...(sortable ? [tool('up', T('Nach vorn'), () => send('bookmark_step', { id: m.id, up: true }), i === 0),
      tool('down', T('Nach hinten'), () => send('bookmark_step', { id: m.id, up: false }), i === row.length - 1)] : []),
    tool('edit', T('Bearbeiten'), () => editMark(m)),
    tool('trash', T('Entfernen'), () => send('bookmark_remove', { id: m.id })));
};
const section = (name, label, row) => {
  const head = el('h2', { textContent: label });
  if (name) {
    const remove = tool('trash', T('Ordner löschen'), () => {
      if (row.length && !remove.dataset.sure) {
        // Ein voller Ordner verschwindet erst nach dem zweiten Klick.
        remove.dataset.sure = '1';
        remove.classList.add('danger');
        head.firstChild.nodeValue = T('„{0}“ mit {1} Lesezeichen löschen? Noch einmal klicken', name, row.length);
        setTimeout(render, 4000);
      } else send('folder_remove', { name });
    });
    head.append(tool('edit', T('Ordner umbenennen'), () => editFolder(name)), remove);
  }
  return el('section', {}, head, ...row.map((m, i) => line(m, i, row, true)));
};
const render = () => {
  const words = $('#q').value.toLowerCase().split(/\s+/).filter(Boolean);
  const found = data.list.filter(m => { const t = `${m.title} ${m.url} ${m.folder}`.toLowerCase(); return words.every(w => t.includes(w)); });
  if (words.length) $('#list').replaceChildren(...found.map((m, i) => line(m, i, found, false)));
  else {
    const top = found.filter(m => !m.folder);
    $('#list').replaceChildren(...(top.length ? [section('', T('Lesezeichenleiste'), top)] : []),
      ...data.folders.map(name => section(name, name, found.filter(m => m.folder === name))));
  }
  $('#empty').hidden = $('#list').childElementCount > 0;
  $('#empty').textContent = words.length ? T('Nichts gefunden.') : T('Noch keine Lesezeichen. Mit Strg+D merkst du dir die offene Seite.');
};
const open = (heading, title, withAddress) => {
  $('#edit h1').textContent = heading;
  $('#title').value = title;
  $('#url-line').hidden = $('#folder-line').hidden = !withAddress;
  $('#folders').replaceChildren(...data.folders.map(value => el('option', { value })));
  $('#edit').showModal();
  $('#title').select();
};
const editMark = m => {
  open(m ? T('Lesezeichen bearbeiten') : T('Lesezeichen hinzufügen'), m?.title ?? '', true);
  $('#url').value = m?.url ?? '';
  $('#folder').value = m?.folder ?? '';
  saving = () => {
    if (!$('#url').value.trim()) { $('#url').focus(); return false; }
    send('bookmark_save', { ...(m && { id: m.id }), title: $('#title').value, url: $('#url').value, folder: $('#folder').value });
  };
};
const editFolder = name => {
  open(T('Ordner umbenennen'), name, false);
  saving = () => { send('folder_rename', { old: name, new: $('#title').value }); };
};
$('#edit form').onsubmit = e => { if (saving() === false) e.preventDefault(); };
$('#cancel').onclick = () => $('#edit').close();
$('#add').onclick = () => editMark(null);
$('#q').oninput = render;
window.transit = { bookmarks(next) { data = next; render(); } };
send('bookmarks');
