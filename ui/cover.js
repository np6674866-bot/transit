'use strict';
window.transit = {
  async cover(id) {
    const shot = $('#shot');
    // Nicht auf decode() warten: Diese Ansicht ist noch unsichtbar, und unter Windows wird es
    // dann erst fertig, wenn es zu spät ist. Kommt kein Bild, bleibt die Fläche dunkel.
    const loaded = new Promise(done => { shot.onload = shot.onerror = done; });
    shot.src = `snapshot/${id}?${Date.now()}`;
    shot.hidden = false;
    await loaded;
    send('cover_ready', { id });
  },
  clear() { $('#shot').hidden = true; $('#shot').removeAttribute('src'); },
};
send('ready');
