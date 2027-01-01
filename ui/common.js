'use strict';
// Übersetzt einen Text der Oberfläche; {0}, {1} … sind Lücken. `LANG` kommt aus lang.js.
const T = (text, ...parts) => (window.LANG?.[text] ?? text).replace(/\{(\d)\}/g, (_, i) => parts[i]);
const keyName = key => (window.LANG ? key.replace('Strg', 'Ctrl').replace('Umschalt', 'Shift') : key);
const LOCALE = window.LANG ? 'en-GB' : 'de';
if (window.LANG) {
  document.documentElement.lang = 'en';
  const walk = document.createTreeWalker(document.documentElement, 5);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    if (n.nodeType === 3) { const t = n.nodeValue.replace(/\s+/g, ' ').trim(); if (t && LANG[t] && !n.parentElement?.closest('[translate=no]')) n.nodeValue = n.nodeValue.replace(/\S[\s\S]*\S|\S/, () => LANG[t]); }
    else for (const a of ['title', 'placeholder', 'aria-label']) { const t = n.getAttribute(a); if (t && LANG[t]) n.setAttribute(a, LANG[t]); }
  }
}
const $ = sel => document.querySelector(sel);
const send = (cmd, data = {}) => window.ipc.postMessage(JSON.stringify({ cmd, ...data }));
const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};
const ICONS = {
  back: 'M14.5 6 8.5 12l6 6', forward: 'M9.5 6l6 6-6 6',
  reload: 'M18.5 12a6.5 6.5 0 1 1-2-4.7M17 4v3.6h-3.6', stop: 'M7 7l10 10M17 7 7 17',
  star: 'M8 5h8v14l-4-3.2L8 19z', search: 'M10.5 16a5.5 5.5 0 1 0 0-11 5.5 5.5 0 0 0 0 11zM14.6 14.6 19 19',
  shield: 'M12 4l6.5 2.2v5.2c0 4-2.7 7-6.5 8.6-3.8-1.6-6.5-4.6-6.5-8.6V6.2z',
  more: 'M12 6v.01M12 12v.01M12 18v.01', plus: 'M12 6v12M6 12h12', close: 'M8 8l8 8M16 8l-8 8',
  min: 'M7 12h10', max: 'M7.5 7.5h9v9h-9z', restore: 'M7 9.5h7.5V17H7zM9.5 9.5V7H17v7.5h-2.5',
  globe: 'M12 19a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM5 12h14M12 5c2.5 2.4 2.5 11.6 0 14M12 5c-2.5 2.4-2.5 11.6 0 14',
  gear: 'M5 8h8M17 8h2M5 16h2M11 16h8M15 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM9 18a2 2 0 1 0 0-4 2 2 0 0 0 0 4z',
  print: 'M8 9V5h8v4M8 16H5.5v-6.5h13V16H16M8 14h8v5H8z',
  spark: 'M12 4v16M4 12h16M6.5 6.5l11 11M17.5 6.5l-11 11',
  handover: 'M6 5h7l4 4v3M6 5v14h5M13 17h6M16.5 14l3 3-3 3',
  download: 'M12 5v9.5M8 11l4 4 4-4M6 19h12', camera: 'M5 8.5h3.2L9.5 6.5h5l1.3 2H19v9.5H5zM12 15.7a2.7 2.7 0 1 0 0-5.4 2.7 2.7 0 0 0 0 5.4z',
  folder: 'M5 7h5l1.5 2H19v9H5z', file: 'M7 4.5h6.5L17 8v11.5H7zM13.5 4.5V8H17', broom: 'M12 4v7M8 11h8l1.5 8.5h-11zM10 19.5v-4M14 19.5v-4',
  mask: 'M4.5 9.5c3-1.6 5.2-.6 7.5.6 2.300-1.200 4.500-2.200 7.500-.6-.2 4.300-1.800 6.500-4 6.500-1.600 0-2.500-1.400-3.500-1.400S10.100 16 8.500 16c-2.200 0-3.800-2.200-4-6.500zM8 11.500v.01M16 11.500v.01',
  sound: 'M5 10v4h3l4 3.500v-11L8 10zM15 9.500a3.500 3.500 0 0 1 0 5M17.300 7.200a6.800 6.800 0 0 1 0 9.600', silent: 'M5 10v4h3l4 3.500v-11L8 10zM15.500 10l4 4M19.500 10l-4 4',
  copy: 'M9 9h9v9H9zM6 15V6h9', pause: 'M9.500 7v10M14.500 7v10', play: 'M9 7l8 5-8 5z',
  translate: 'M4.500 7h9M9 5v2M11.500 7c-.8 3.500-3 5.800-6 7M7 9.500c1 2 2.600 3.500 4.800 4.300M12.500 19l3.500-8.500L19.500 19M13.700 16h4.600', mini: 'M19 11V6H5v11h5.500M12.500 13H20v5.500h-7.500z', edit: 'M6 18l.8-3.500L15.500 5.800l2.700 2.700-8.700 8.700zM14 7.300l2.700 2.700',
  app: 'M5.500 5.500h5v5h-5zM13.500 5.500h5v5h-5zM5.500 13.500h5v5h-5zM16 13.500v5M13.500 16h5', split: 'M5 6h14v12H5zM12 6v12', window: 'M5 6.500h14v11H5zM5 9.500h14', out: 'M10 6H6v12h12v-4M13 5h6v6M19 5l-8 8',
  up: 'M7 14l5-5 5 5', down: 'M7 10l5 5 5-5', trash: 'M6 8h12M9.500 8V5.500h5V8M7.500 8l.8 11h7.400l.8-11',
  clock: 'M12 19a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM12 8v4l2.5 2',
};
const icon = name => {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', ICONS[name]);
  svg.append(path);
  return svg;
};
document.querySelectorAll('[data-icon]').forEach(n => n.prepend(icon(n.dataset.icon)));
document.addEventListener('contextmenu', e => { if (!e.target.closest('input, textarea')) e.preventDefault(); });
