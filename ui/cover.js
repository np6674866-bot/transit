'use strict';
window.transit = {
  async cover(id) {
    const shot = $('#shot');
    shot.src = `snapshot/${id}?${Date.now()}`;
    shot.hidden = false;
    try { await shot.decode(); } catch { /* dann bleibt die Fläche dunkel */ }
    send('cover_ready', { id });
  },
  clear() { $('#shot').hidden = true; $('#shot').removeAttribute('src'); },
};
send('ready');
