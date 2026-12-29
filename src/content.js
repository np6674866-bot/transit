// Läuft in jeder Seite vor deren eigenen Skripten. Meldet dem Browser, was auf
// der Seite steckt, und setzt die zurückgelieferten Regeln um.
(() => {
  'use strict';
  const HANDLE = '$MARKERc';
  if (Object.prototype.hasOwnProperty.call(window, HANDLE)) return;

  const host = location.hostname;
  if (host === 'transit.localhost') return;   // eigene Seiten
  if (/(^|\.)challenges\.cloudflare\.com$/.test(host)) return;
  // Bei Claude wird nur zugesehen (Farbe, Eingaben), nichts verändert.
  const handsOff = /(^|\.)claude\.ai$/.test(host);

  // Fenster nur nach einer echten Eingabe öffnen lassen.
  const open = window.open;
  if (navigator.userActivation && !handsOff) {
    window.open = new Proxy(open, {
      apply: (target, self, args) =>
        navigator.userActivation.isActive ? Reflect.apply(target, self, args) : null,
    });
  }

  if (window.top !== window || !/^https?:$/.test(location.protocol)) return;
  const post = window.ipc && window.ipc.postMessage;
  if (!post) return;
  const { stringify, parse } = JSON;
  const send = msg => post(stringify(msg));

  // --- Sanfter Übergang ---------------------------------------------------------
  // Sagt Bescheid, sobald etwas zu sehen ist, und meldet die Grundfarbe der Seite:
  // beim nächsten Besuch steht sie schon da, bevor der erste Inhalt kommt.
  const tone = () => {
    for (const el of [document.documentElement, document.body]) {
      if (!el) continue;
      const c = getComputedStyle(el).backgroundColor.match(/[\d.]+/g)?.map(Number);
      if (c && c.length >= 3 && (c[3] ?? 1) > .9) return { own: true, color: c.slice(0, 3).map(Math.round) };
    }
    const dark = getComputedStyle(document.documentElement).colorScheme.includes('dark')
      && matchMedia('(prefers-color-scheme: dark)').matches;
    return { own: false, color: dark ? [18, 18, 18] : [255, 255, 255] };
  };
  if ('$FADE' && !handsOff && matchMedia('(prefers-reduced-motion: no-preference)').matches) {
    try {
      const fade = new CSSStyleSheet();
      fade.replaceSync('@keyframes transit-in{from{opacity:0}}html{animation:transit-in .12s ease-out}');
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, fade];
      addEventListener('load', () => setTimeout(() => {
        document.adoptedStyleSheets = document.adoptedStyleSheets.filter(s => s !== fade);
      }, 600), { once: true });
    } catch { /* dann eben ohne */ }
  }
  let painted = false;
  const reportPaint = () => {
    if (painted || document.readyState === 'loading' || !performance.getEntriesByName('first-contentful-paint').length) return;
    painted = true;
    send({ t: 'painted', ...tone() });
  };
  try { new PerformanceObserver(reportPaint).observe({ type: 'paint', buffered: true }); } catch { /* alte Engine */ }
  addEventListener('DOMContentLoaded', () => { reportPaint(); setTimeout(reportPaint, 400); }, { once: true });
  addEventListener('load', () => setTimeout(() => send({ t: 'tone', ...tone() }), 1500), { once: true });

  // --- Angefangene Eingaben -------------------------------------------------------
  // Ein Tab mit halb geschriebenem Text soll nicht entladen werden. Suchfelder zählen
  // nicht, und sobald der Text abgeschickt oder gelöscht ist, gilt die Sperre nicht mehr.
  const isSearch = el => el.type === 'search' || /search|combobox/.test(el.getAttribute('role') || '')
    || /^(q|query|search.*|suche.*)$/i.test(el.name || el.id || '') || !!el.closest('[role="search"], search');
  let draft = null;
  let watching = 0;
  const holdsText = el => el.isConnected && (el.value ?? el.innerText ?? '').trim() !== '';
  const checkDraft = () => {
    if (draft && holdsText(draft)) return;
    draft = null;
    clearInterval(watching);
    watching = 0;
    send({ t: 'edited', on: false });
  };
  addEventListener('input', e => {
    const el = e.isTrusted && e.target.closest?.('input, textarea, [contenteditable]');
    if (!el || /^(checkbox|radio|range|color|file)$/.test(el.type) || isSearch(el) || !holdsText(el)) return;
    draft = el;
    if (watching) return;
    watching = setInterval(checkDraft, 5000);
    send({ t: 'edited', on: true });
  }, true);

  // Strg- und Mittelklick auf Links öffnen im Hintergrund.
  const background = e => {
    if (e.isTrusted && (e.button === 1 || e.ctrlKey) && e.target.closest?.('a[href]')) send({ t: 'background' });
  };
  addEventListener('click', background, true);
  addEventListener('auxclick', background, true);

  if (handsOff) return;

  // --- Mini-Player ------------------------------------------------------------------
  const bigVideo = () => [...document.querySelectorAll('video')]
    .filter(v => v.videoWidth && v.clientWidth >= 200 && v.readyState > 1)
    .sort((a, b) => (a.paused - b.paused) || b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight)[0];
  let video = '';
  const reportVideo = () => {
    const mini = !!document.pictureInPictureElement;
    const now = `${mini || !!bigVideo()} ${mini}`;
    if (now !== video) { video = now; send({ t: 'video', on: mini || !!bigVideo(), mini }); }
  };
  if (document.pictureInPictureEnabled) {
    for (const name of ['playing', 'pause', 'emptied', 'enterpictureinpicture', 'leavepictureinpicture']) {
      addEventListener(name, () => setTimeout(reportVideo, name === 'emptied' ? 800 : 0), true);
    }
  }
  const mini = async () => {
    try {
      if (document.pictureInPictureElement) return void await document.exitPictureInPicture();
      const v = bigVideo();
      if (!v) return send({ t: 'mini_failed', why: 'none' });
      v.disablePictureInPicture = false;   // manche Seiten sperren das Fenster nur über dieses Attribut
      await v.requestPictureInPicture();
    } catch (e) { send({ t: 'mini_failed', why: String(e && e.name) }); }
  };

  // --- Als App ablegen ----------------------------------------------------------------
  const app = () => {
    const size = l => (l.sizes && l.sizes.value.includes('any') ? 512 : parseInt(l.sizes && l.sizes.value) || 0);
    const icons = [...document.querySelectorAll('link[rel~="apple-touch-icon"], link[rel~="icon"]')]
      .sort((a, b) => /apple/.test(b.rel) - /apple/.test(a.rel) || size(b) - size(a)).map(l => l.href);
    const name = document.querySelector('meta[name="application-name"], meta[property="og:site_name"]');
    send({ t: 'app', title: (name && name.content) || document.title || host,
      manifest: (document.querySelector('link[rel~="manifest"]') || {}).href || '', icons: [...icons, location.origin + '/favicon.ico'] });
  };

  // --- Sprache der Seite ---------------------------------------------------------------
  // Eine Textprobe reicht dem Browser, um das Übersetzen anzubieten. Sie bleibt auf dem PC.
  if ('$TRANSLATE') {
    const probe = () => {
      const walk = document.createTreeWalker(document.body, 4);
      let sample = '';
      for (let n = walk.nextNode(), i = 0; n && sample.length < 1500 && i < 3000; n = walk.nextNode(), i++) {
        if (n.nodeValue.length > 12 && !n.parentElement?.closest('script,style,noscript,code,pre,textarea')) sample += n.nodeValue.trim() + ' ';
      }
      send({ t: 'lang', lang: document.documentElement.lang || '', sample: sample.slice(0, 1600) });
    };
    const soon = () => setTimeout(() => { if (document.body) probe(); }, 700);
    if (document.readyState === 'loading') addEventListener('DOMContentLoaded', soon, { once: true }); else soon();
    // Seiten, die sich erst per Skript füllen, sind beim ersten Mal noch leer.
    addEventListener('load', () => setTimeout(() => { if (document.body) probe(); }, 2500), { once: true });
  }

  // --- Links vorausladen ----------------------------------------------------------
  // Zeigt die Maus kurz auf einen Link derselben Website, holt die Engine die Seite schon.
  // Adressen mit Fragezeichen und Abmelde-Links bleiben außen vor: sie können etwas auslösen.
  if ('$PRELOAD' && HTMLScriptElement.supports?.('speculationrules')) {
    addEventListener('DOMContentLoaded', () => {
      const rules = document.createElement('script');
      rules.type = 'speculationrules';
      const not = pattern => ({ not: { href_matches: pattern } });
      const text = stringify({ prefetch: [{ eagerness: 'moderate', where: { and: [{ href_matches: '/*' },
        not('/*\\?*'), ...['log*out', 'sign*out', 'abmelden', 'delete', 'remove', 'cart', 'warenkorb'].map(w => not(`/*${w}*`)),
        { not: { selector_matches: '[rel~=nofollow], [download], [target=_blank]' } }] } }] });
      // Manche Seiten (YouTube) verbieten Text in Skripten; dann eben ohne.
      try { rules.textContent = text; } catch { return; }
      document.head?.append(rules);
    }, { once: true });
  }

  // --- Stilregeln -----------------------------------------------------------
  // Konstruierte Stylesheets unterliegen nicht der Content-Security-Policy.
  let sheet = null;
  const keepSheet = () => {
    if (sheet && !document.adoptedStyleSheets.includes(sheet)) {
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    }
  };
  const addCss = css => {
    if (!css) return;
    if (!sheet) {
      sheet = new CSSStyleSheet();
      sheet.replaceSync(css);
    } else {
      // Nur Neues ergänzen: alles neu zu setzen lässt die ganze Seite neu berechnen.
      for (const rule of css.split('\n')) {
        try { if (rule) sheet.insertRule(rule, sheet.cssRules.length); } catch { /* ungültiger Selektor */ }
      }
    }
    keepSheet();
  };

  // --- Prozedurale Filter ---------------------------------------------------
  const matcher = arg => {
    const m = /^\/(.+)\/([a-z]*)$/s.exec(arg);
    if (m) {
      try { const re = new RegExp(m[1], m[2].replace('g', '')); return s => re.test(s); } catch { return () => false; }
    }
    return s => s.includes(arg);
  };
  const styleMatch = (arg, pseudo) => {
    const i = arg.indexOf(':');
    const prop = arg.slice(0, i).trim();
    const raw = arg.slice(i + 1).trim();
    const re = /^\/.+\/[a-z]*$/.test(raw) ? matcher(raw) : v => v === raw;
    return el => re(getComputedStyle(el, pseudo).getPropertyValue(prop));
  };
  const attrMatch = arg => {
    const m = /^"?(.+?)"?(?:="?(.*?)"?)?$/s.exec(arg);
    const exact = t => (/^\/.+\/[a-z]*$/.test(t) ? matcher(t) : v => v === t);
    const name = exact(m[1]);
    const value = m[2] === undefined ? () => true : exact(m[2]);
    return el => el.getAttributeNames().some(n => name(n) && value(el.getAttribute(n)));
  };
  const filterOps = {
    'has-text': arg => { const t = matcher(arg); return el => t(el.textContent); },
    'min-text-length': arg => el => el.textContent.length >= Number(arg),
    'matches-attr': attrMatch,
    'matches-css': arg => styleMatch(arg, null),
    'matches-css-before': arg => styleMatch(arg, '::before'),
    'matches-css-after': arg => styleMatch(arg, '::after'),
    'matches-path': arg => { const t = matcher(arg); return () => t(location.pathname + location.search); },
  };
  const compile = ({ type, arg }, first) => {
    if (type === 'css-selector') {
      // Am Anfang sucht der Selektor im Dokument, danach relativ zum Element.
      if (first) return () => [...document.querySelectorAll(arg)];
      return els => els.flatMap(el => {
        if (/^\s*[+~]/.test(arg)) {
          return el.parentElement ? [...el.parentElement.querySelectorAll(`:scope > :nth-child(${1 + [...el.parentElement.children].indexOf(el)})${arg}`)] : [];
        }
        if (/^\s*>/.test(arg)) return [...el.querySelectorAll(`:scope ${arg}`)];
        return /^\s/.test(arg) ? [...el.querySelectorAll(arg)] : el.matches(arg) ? [el] : [];
      });
    }
    if (type === 'upward') {
      const n = Number(arg);
      return els => els.map(el => {
        if (!Number.isInteger(n)) return el.parentElement && el.parentElement.closest(arg);
        for (let i = 0; el && i < n; i++) el = el.parentElement;
        return el;
      }).filter(Boolean);
    }
    if (type === 'xpath') {
      return els => (first ? [document] : els).flatMap(ctx => {
        const r = document.evaluate(arg, ctx, null, XPathResult.UNORDERED_NODE_SNAPSHOT_TYPE, null);
        return Array.from({ length: r.snapshotLength }, (_, i) => r.snapshotItem(i)).filter(n => n.nodeType === 1);
      });
    }
    const make = filterOps[type];
    if (!make) throw new Error(type);
    const test = make(arg);
    return els => (first ? [...document.querySelectorAll('*')] : els).filter(test);
  };
  const act = (el, action) => {
    if (!action) return el.style.setProperty('display', 'none', 'important');
    switch (action.type) {
      case 'remove': return el.remove();
      case 'style': return void (el.style.cssText += ';' + action.arg);
      case 'remove-attr': return el.removeAttribute(action.arg);
      case 'remove-class': return el.classList.remove(action.arg);
    }
  };
  let procedural = [];
  const runProcedural = () => {
    for (const f of procedural) {
      try {
        let els = [];
        for (const step of f.steps) els = step(els);
        for (const el of new Set(els)) act(el, f.action);
      } catch { /* ein kaputter Filter darf die übrigen nicht stören */ }
    }
  };

  // --- Klassen und IDs melden -------------------------------------------------
  const seen = { c: new Set(), i: new Set() };
  let fresh = { c: [], i: [] };
  let generic = false;
  const note = (kind, value) => {
    if (value && value.length < 200 && !seen[kind].has(value)) {
      seen[kind].add(value);
      fresh[kind].push(value);
    }
  };
  const collect = el => {
    if (el.id) note('i', el.id);
    for (const c of el.classList) note('c', c);
  };
  const scan = root => {
    if (root.nodeType !== 1) return;
    collect(root);
    for (const el of root.querySelectorAll('[class],[id]')) collect(el);
  };
  const flush = () => {
    if (generic && (fresh.c.length || fresh.i.length)) {
      send({ t: 'names', c: fresh.c, i: fresh.i });
      fresh = { c: [], i: [] };
    }
  };

  // Arbeit bündeln. Je teurer ein Durchgang war, desto länger die Pause danach,
  // damit der Blocker auch auf unruhigen Seiten (Chats) kaum Rechenzeit nimmt.
  const throttled = (job, wait, share) => {
    let waiting = false;
    let pause = 0;
    const run = () => {
      waiting = false;
      const began = performance.now();
      job();
      pause = Math.min(3000, Math.max(wait, (performance.now() - began) / share));
    };
    return () => {
      if (waiting) return;
      waiting = true;
      setTimeout(run, pause);
    };
  };
  let added = [];
  const scanAdded = throttled(() => {
    const nodes = added;
    added = [];
    for (const n of nodes) if (n.isConnected) scan(n);
    flush();
  }, 40, .05);
  const filterSoon = throttled(runProcedural, 100, .03);
  const start = () => {
    if (!generic && !procedural.length) return;
    new MutationObserver(records => {
      keepSheet();
      for (const r of records) {
        if (!generic) break;
        if (r.type === 'attributes') collect(r.target);
        else for (const n of r.addedNodes) if (n.nodeType === 1) added.push(n);
      }
      if (generic) scanAdded();
      if (procedural.length) filterSoon();
    }).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'id'] });
  };

  // --- Schnittstelle für den Browser -------------------------------------------
  let started = false;
  Object.defineProperty(window, HANDLE, {
    value: Object.freeze({
      mini,
      app,
      css: addCss,
      rules(css, filters, wantsGeneric) {
        addCss(css);
        procedural = filters.flatMap(text => {
          try {
            const f = parse(text);
            return [{ action: f.action, steps: f.selector.map((s, i) => compile(s, i === 0)) }];
          } catch { return []; }
        });
        generic = wantsGeneric;
        if (!started) { started = true; start(); }
        if (generic && document.documentElement) scan(document.documentElement);
        flush();
        if (procedural.length) runProcedural();
      },
    }),
  });

  const reportIcon = () => {
    const links = [...document.querySelectorAll('link[rel~="icon"]')];
    const best = links.find(l => /svg|32|48|64/.test(l.type + l.sizes)) || links[0];
    send({ t: 'icon', href: best ? best.href : location.origin + '/favicon.ico' });
  };
  send({ t: 'hello' });
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', reportIcon, { once: true });
  else reportIcon();
})();
