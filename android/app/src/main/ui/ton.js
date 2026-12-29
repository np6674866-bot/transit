// Läuft in jedem Rahmen vor den Skripten der Seite. Meldet, ob gerade etwas mit Ton spielt, und
// nimmt die Befehle aus der Benachrichtigung entgegen.
(() => {
  const raw = window.ipc;
  if (!raw) return;
  const post = raw.postMessage.bind(raw), { stringify } = JSON;
  const id = Math.random().toString(36).slice(2), known = new WeakSet();
  let current = null, last = '', timer = 0;
  const playing = m => !m.paused && !m.ended;
  // Kurze Geräusche und stumme Videos zählen nicht als Wiedergabe.
  const loud = m => playing(m) && !m.muted && m.volume > 0 && !(m.duration < 6);
  const report = () => {
    timer = 0;
    if (!current) return;
    const on = loud(current), info = navigator.mediaSession && navigator.mediaSession.metadata;
    if (!on && !last) return;
    const now = { t: 'ton', id, on, title: (info && info.title) || document.title, by: (info && info.artist) || '',
      len: Number.isFinite(current.duration) ? current.duration : 0, at: current.currentTime, rate: current.playbackRate };
    const text = stringify(now);
    if (text !== last) { last = text; post(text); }
  };
  const later = () => { if (!timer) timer = setTimeout(report, 200); };
  const note = m => {
    if (loud(m) && (m === current || !current || !loud(current))) current = m;
    if (m === current) later();
  };
  const kinds = ['play', 'playing', 'pause', 'ended', 'emptied', 'volumechange', 'durationchange', 'seeked', 'ratechange'];
  for (const k of kinds) addEventListener(k, e => { if (e.target instanceof HTMLMediaElement) note(e.target); }, true);
  // Elemente, die nie in der Seite stecken, melden sich nur bei sich selbst.
  HTMLMediaElement.prototype.play = new Proxy(HTMLMediaElement.prototype.play, {
    apply(target, self, args) {
      if (self instanceof HTMLMediaElement && !self.isConnected && !known.has(self)) {
        known.add(self);
        for (const k of kinds) self.addEventListener(k, () => { if (!self.isConnected) note(self); });
      }
      return Reflect.apply(target, self, args);
    },
  });
  // Titel und Künstler kommen oft erst nach dem Start.
  setInterval(() => { if (current && loud(current)) later(); }, 5000);
  addEventListener('pagehide', () => { if (last) post(stringify({ t: 'ton', id, on: false, gone: true })); });
  raw.onmessage = e => {
    if (!current) return;
    const [what, at] = String(e.data).split(' ');
    if (what === 'play') current.play().catch(() => {});
    else if (what === 'pause') current.pause();
    else if (what === 'seek' && Number.isFinite(+at)) current.currentTime = +at;
  };
})();
