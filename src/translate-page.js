// Ersetzt die Texte einer Seite durch ihre Übersetzung. Kommt erst in die Seite, wenn sie
// übersetzt werden soll. Übersetzt wird nur, was zu sehen ist oder gleich ins Bild kommt.
(() => {
  'use strict';
  const HANDLE = '$MARKERt';
  if (window[HANDLE]) return window[HANDLE].start();
  const post = window.ipc.postMessage;
  const { stringify } = JSON;
  const run = String(Math.random()).slice(2);
  const SKIP = 'script,style,noscript,template,textarea,input,select,code,pre,kbd,samp,svg,math,canvas,iframe,video,audio,object,'
    + '[translate=no],.notranslate,[contenteditable=""],[contenteditable=true],[role=textbox],[class*="material-icons"],[class*="material-symbols"]';
  const AHEAD = 600;        // Pixel über und unter dem Bild
  const BATCH = 1200;       // Zeichen je Auftrag: klein genug, dass Sichtbares schnell drankommt
  const wordy = text => /\p{L}{2}|[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u.test(text);
  const escape = text => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const unescape = text => text.replace(/&(lt|gt|quot|apos|amp|nbsp|#\d+);/g, (_, e) =>
    ({ lt: '<', gt: '>', quot: '"', apos: "'", amp: '&', nbsp: '\u00a0' })[e] ?? String.fromCodePoint(+e.slice(1)));
  const inline = el => /^(inline|contents|ruby)$/.test(getComputedStyle(el).display);

  let on = false;
  let waiting = [];
  let sent = new Map();
  let seq = 0;
  const known = new WeakMap();   // Absatz → zuletzt gesetzter Inhalt
  const texts = new Map();       // Textknoten → [ursprünglich, unserer]
  const orders = new Map();      // Element → ursprüngliche Reihenfolge der Kinder
  const gaps = new WeakMap();    // eingebettetes Element → Leerzeichen davor, dahinter
  const made = new Set();        // von uns angelegte Textknoten
  const attributes = new Map();  // Element → ursprünglicher Platzhaltertext

  // Ein Absatz als vereinfachtes HTML: eingebettete Elemente tragen nur ihre Nummer.
  const encode = unit => {
    const slots = [];
    const walk = el => {
      let out = '';
      for (const child of el.childNodes) {
        if (child.nodeType === 3) out += escape(child.nodeValue.replace(/\s+/g, ' '));
        else if (child.nodeType === 1) {
          const gap = side => /\s/.test(side?.nodeType === 3 ? side.nodeValue.at(side === child.previousSibling ? -1 : 0) ?? '' : '');
          const i = slots.push(child) - 1;
          gaps.set(child, [gap(child.previousSibling), gap(child.nextSibling)]);
          const text = child.childNodes.length && !child.matches(SKIP) && inline(child) && child.textContent.trim();
          out += text ? `<b i="${i}">${walk(child)}</b>` : `<img i="${i}">`;
        }
      }
      return out;
    };
    const html = walk(unit);
    return { html, slots };
  };

  const decode = html => {
    const root = { parts: [] };
    const stack = [root];
    for (const [, close, tag, i, text] of html.matchAll(/<(\/?)(b|img)(?: i="(\d+)")?[^>]*>|([^<]+)/g)) {
      const top = stack.at(-1);
      if (text !== undefined) top.parts.push(unescape(text));
      else if (tag === 'img') top.parts.push({ i: +i, parts: null });
      else if (!close) { const node = { i: +i, parts: [] }; top.parts.push(node); stack.push(node); }
      else if (stack.length > 1) stack.pop();
    }
    return root;
  };

  const setText = (node, value) => {
    const old = texts.get(node);
    if (!old) texts.set(node, [node.nodeValue, value]); else old[1] = value;
    if (node.nodeValue !== value) node.nodeValue = value;
  };
  // Kein Knoten der Seite wird entfernt oder ersetzt: Skripte der Seite halten sie noch fest.
  const place = (el, parts, slots, used) => {
    if (!orders.has(el)) orders.set(el, [...el.childNodes]);
    const own = [...el.childNodes].filter(n => n.nodeType === 3);
    const wanted = [];
    let last = null;
    let spaced = false;
    const say = text => {
      if (last) { last.text += text; return; }
      if (spaced && /^[\p{L}\p{N}]/u.test(text)) text = ' ' + text;
      last = { text };
      wanted.push(last);
    };
    const add = list => {
      for (const part of list) {
        if (typeof part === 'string') { say(part); continue; }
        const node = slots[part.i];
        // Ein geteiltes Element gibt es nur einmal; der zweite Teil wird zu einfachem Text.
        if (!node || used.has(part.i) || node.parentNode !== el) { if (part.parts) add(part.parts); continue; }
        used.add(part.i);
        // Stand im Original ein Leerzeichen davor oder dahinter, darf es nicht verloren gehen.
        if (last && gaps.get(node)?.[0] && /[\p{L}\p{N}]$/u.test(last.text)) last.text += ' ';
        spaced = !!gaps.get(node)?.[1];
        last = null;
        wanted.push(node);
        if (part.parts) place(node, part.parts, slots, used);
      }
    };
    add(parts);
    const nodes = wanted.map(w => {
      if (w.nodeType) return w;
      let node = own.shift();
      if (!node) { node = document.createTextNode(''); made.add(node); }
      setText(node, w.text);
      return node;
    });
    for (const rest of own) setText(rest, '');
    let at = el.firstChild;
    const keep = new Set(nodes);
    for (const node of nodes) {
      while (at && !keep.has(at)) at = at.nextSibling;
      if (node === at) at = at.nextSibling; else el.insertBefore(node, at);
    }
  };

  const apply = (item, html) => {
    if (item.attribute) {
      if (!attributes.has(item.unit)) attributes.set(item.unit, item.unit.placeholder);
      item.unit.placeholder = unescape(html.replace(/<[^>]*>/g, ''));
      return;
    }
    const { unit } = item;
    if (!unit.isConnected) return;
    const now = encode(unit);
    if (now.html !== item.html) { known.delete(unit); return void note(unit); }   // inzwischen geändert
    place(unit, decode(html).parts, now.slots, new Set());
    known.set(unit, encode(unit).html);
  };

  const pump = () => {
    while (on && sent.size < 2 && waiting.length) {
      const items = [];
      let size = 0;
      while (waiting.length && size < BATCH && items.length < 40) {
        const { unit, attribute } = waiting.shift();
        if (!unit.isConnected) continue;
        const html = attribute ? escape(unit.placeholder) : encode(unit).html;
        if (!html.trim() || html.length > 20000 || (!attribute && known.get(unit) === html)) continue;
        size += html.length;
        items.push({ unit, attribute, html });
      }
      if (!items.length) break;
      sent.set(++seq, items);
      post(stringify({ t: 'tr', run, seq, texts: items.map(i => i.html) }));
    }
  };

  const seen = new IntersectionObserver(entries => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      seen.unobserve(e.target);
      waiting.push({ unit: e.target, attribute: e.target.matches('input, textarea') });
    }
    pump();
  }, { rootMargin: `${AHEAD}px 0px` });
  const note = unit => { if (on) seen.observe(unit); };

  const collect = root => {
    if (root.nodeType === 3) root = root.parentElement;
    if (!root || root.nodeType !== 1 || root.closest(SKIP)) return;
    const units = new Set();
    const walk = document.createTreeWalker(root, 4);
    for (let node = walk.nextNode(); node; node = walk.nextNode()) {
      if (!wordy(node.nodeValue)) continue;
      let el = node.parentElement;
      if (!el || units.has(el) || el.closest(SKIP)) continue;
      while (el !== document.body && el.parentElement && inline(el)) el = el.parentElement;
      units.add(el);
    }
    units.forEach(note);
    for (const field of root.querySelectorAll('input[placeholder], textarea[placeholder]')) {
      if (wordy(field.placeholder) && !attributes.has(field)) note(field);
    }
  };

  let changed = new Set();
  const absorb = records => {
    for (const r of records) {
      if (r.type === 'characterData') { if (texts.get(r.target)?.[1] !== r.target.nodeValue) changed.add(r.target); }
      else for (const n of r.addedNodes) if (!made.has(n)) changed.add(n);
    }
    if (changed.size && !timer) timer = setTimeout(rescan, 150);
  };
  const changes = new MutationObserver(absorb);
  let timer = 0;
  const rescan = () => {
    timer = 0;
    const list = changed;
    changed = new Set();
    for (const node of list) if (node.isConnected) collect(node);
    // Was die Seite weggeworfen hat, nicht länger festhalten.
    for (const map of [texts, orders, attributes]) for (const node of map.keys()) if (!node.isConnected) map.delete(node);
    for (const node of made) if (!node.isConnected) made.delete(node);
  };
  const watch = () => changes.observe(document.body, { subtree: true, childList: true, characterData: true });

  let title = null;
  Object.defineProperty(window, HANDLE, { value: Object.freeze({
    start() {
      if (on || !document.body) return;
      on = true;
      collect(document.body);
      watch();
      if (wordy(document.title)) {
        title = [document.title, null];
        sent.set(++seq, 'title');
        post(stringify({ t: 'tr', run, seq, texts: [escape(document.title)] }));
      }
    },
    result(from, number, answers) {
      const items = from === run && sent.get(number);
      if (!items) return;
      sent.delete(number);
      if (on && answers) {
        absorb(changes.takeRecords());
        if (items === 'title') {
          if (answers[0] && document.title === title[0]) document.title = title[1] = unescape(answers[0]);
        } else items.forEach((item, i) => { if (answers[i]) try { apply(item, answers[i]); } catch { /* nächster */ } });
        changes.takeRecords();   // das waren wir selbst
      }
      pump();
    },
    stop() {
      if (!on) return;
      on = false;
      seen.disconnect();
      changes.disconnect();
      waiting = [];
      sent = new Map();
      for (const [el, order] of orders) for (const node of order) if (node.parentNode === el) el.append(node);
      for (const node of made) node.remove();
      for (const [node, [before, ours]] of texts) if (node.nodeValue === ours) node.nodeValue = before;
      for (const [el, before] of attributes) el.placeholder = before;
      if (title && document.title === title[1]) document.title = title[0];
      for (const map of [orders, made, texts, attributes]) map.clear();
      title = null;
    },
  }) });
  window[HANDLE].start();
})();
