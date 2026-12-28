// Prüft die Seitenskripte in echtem Chromium gegen nachgebaute Seiten.
//   TRANSIT_DUMP=/tmp/k.json cargo test dump_scripts -- --ignored
//   TRANSIT_DUMP=/tmp/k.json node tests/pages.mjs      (braucht Playwright)
import fs from 'node:fs';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
let playwright;
try { playwright = createRequire(import.meta.url)('playwright'); } catch { playwright = createRequire('/')('playwright'); }

const dump = JSON.parse(fs.readFileSync(process.env.TRANSIT_DUMP, 'utf8'));
const browser = await playwright.chromium.launch();
const cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': '*' };

const open = async (guarded, routes, url) => {
  const context = await browser.newContext();
  const page = await context.newPage();
  page.logs = [];
  page.on('console', m => page.logs.push(m.text()));
  page.on('pageerror', e => page.logs.push('FEHLER ' + e.message));
  await context.route('**/*', route => {
    const u = new URL(route.request().url());
    if (route.request().method() === 'OPTIONS') return route.fulfill({ status: 204, headers: cors });
    const answer = routes(u, route.request());
    return answer ? route.fulfill({ ...answer, headers: { ...cors, ...answer.headers } }) : route.abort();
  });
  if (guarded) {
    // Platzhalter für die Brücke zum Browser, dann dieselben Skripte wie in Transit.
    await context.addInitScript(() => { window.sent = []; window.ipc = { postMessage: m => window.sent.push(JSON.parse(m)) }; });
    for (const content of dump.early) await context.addInitScript({ content });
  }
  await page.goto(url);
  return page;
};
const html = (body, headers = {}) => ({ contentType: 'text/html', body: '<!doctype html><meta charset=utf-8>' + body, headers });

// --- Twitch: Werbung ist in die Playlist eingenäht -----------------------------------
const twitch = async guarded => {
  const t0 = Date.now();
  const iso = ms => new Date(ms).toISOString();
  const token = type => JSON.stringify({ channel: 'testkanal', player_type: type });
  const routes = (u, req) => {
    if (u.host === 'www.twitch.tv') return html(`<div id=root></div><script>
      window.segments = [];
      window.popup = !!window.open('/leer');
      const code = ${JSON.stringify(`
        const master = 'https://usher.ttvnw.net/api/channel/hls/testkanal.m3u8?allow_source=true&sig=s&token=' + encodeURIComponent(${JSON.stringify(token('site'))});
        (async () => {
          const list = await (await fetch(master)).text();
          const variant = list.split('\\n').find(l => l.startsWith('https'));
          for (;;) {
            const text = await (await fetch(variant)).text();
            postMessage({ test: text.split('\\n').filter(l => l.startsWith('https')) });
            await new Promise(r => setTimeout(r, 400));
          }
        })();`)};
      const w = new Worker(URL.createObjectURL(new Blob([code], { type: 'application/javascript' })));
      w.addEventListener('message', e => { if (e.data.test) window.segments.push(...e.data.test); });
    </script>`);
    if (u.host === 'gql.twitch.tv') {
      const answer = q => ({ data: { streamPlaybackAccessToken: { value: token(q.variables?.playerType ?? 'site'), signature: 's' } } });
      const body = JSON.parse(req.postData());
      return { contentType: 'application/json', body: JSON.stringify(Array.isArray(body) ? body.map(answer) : answer(body)) };
    }
    if (u.host === 'usher.ttvnw.net') {
      const type = JSON.parse(u.searchParams.get('token')).player_type;
      return { contentType: 'application/vnd.apple.mpegurl', body: `#EXTM3U
#EXT-X-TWITCH-INFO:NODE="x",SERVER-TIME="${Date.now() / 1000}",USER-COUNTRY="DE"
#EXT-X-MEDIA:TYPE=VIDEO,GROUP-ID="chunked",NAME="1080p60 (source)",AUTOSELECT=YES,DEFAULT=YES
#EXT-X-STREAM-INF:BANDWIDTH=8000000,RESOLUTION=1920x1080,CODECS="avc1.64002A,mp4a.40.2",VIDEO="chunked",FRAME-RATE=60.000
https://video.ttvnw.net/v1/playlist/${type}.m3u8` };
    }
    if (u.host === 'video.ttvnw.net') {
      const first = u.pathname.endsWith('/site.m3u8');       // nur die Hauptsitzung hat Werbung
      const n = Math.floor((Date.now() - t0) / 2000);
      const lines = ['#EXTM3U', '#EXT-X-VERSION:3', '#EXT-X-TARGETDURATION:6', `#EXT-X-MEDIA-SEQUENCE:${n}`];
      if (first) lines.push(`#EXT-X-DATERANGE:ID="stitched-ad-1",CLASS="twitch-stitched-ad",START-DATE="${iso(t0)}",DURATION=60.0,X-TV-TWITCH-AD-ROLL-TYPE="PREROLL",X-TV-TWITCH-AD-POD-LENGTH="1",X-TV-TWITCH-AD-RADS-TOKEN="t"`);
      for (let i = n; i < n + 5; i++) {
        lines.push(`#EXT-X-PROGRAM-DATE-TIME:${iso(t0 + i * 2000)}`, first ? '#EXTINF:2.000,Amazon|1234' : '#EXTINF:2.000,live',
          `https://video.ttvnw.net/${first ? 'WERBUNG' : 'live'}-${i}.ts`);
      }
      return { contentType: 'application/vnd.apple.mpegurl', body: lines.join('\n') + '\n' };
    }
  };
  const page = await open(guarded, routes, 'https://www.twitch.tv/testkanal');
  await page.waitForTimeout(6000);
  const segments = await page.evaluate(() => window.segments);
  const popup = await page.evaluate(() => window.popup);
  const ads = segments.filter(s => s.includes('WERBUNG')).length;
  const live = segments.filter(s => s.includes('live-')).length;
  if (process.env.VERBOSE) console.log(page.logs.slice(0, 40).join('\n'));
  await page.context().close();
  return { ads, live, popup };
};

// --- YouTube: Werbung steckt in den Player-Daten --------------------------------------
const youtube = async guarded => {
  const player = () => JSON.stringify({
    videoDetails: { title: 'Testvideo' }, playerAds: [{ ad: 1 }],
    adPlacements: [{ adPlacementRenderer: { kind: 'AD_PLACEMENT_KIND_START' } }], adSlots: [{ ad: 1 }],
    playabilityStatus: { status: 'OK' },
  });
  const routes = u => {
    if (u.pathname === '/watch') return html(`<script nonce=n>var ytInitialPlayerResponse = ${player()};</script>`,
      { 'content-security-policy': "script-src 'nonce-n'; require-trusted-types-for 'script'" });
    if (u.pathname.startsWith('/youtubei/v1/player')) return { contentType: 'application/json', body: player() };
  };
  const page = await open(guarded, routes, 'https://www.youtube.com/watch?v=1');
  const seen = await page.evaluate(async () => {
    // `playerAds` allein löst nichts aus; uBlock lässt es in nachgeladenen Daten stehen.
    const ads = r => ['adPlacements', 'adSlots'].filter(k => r?.[k] !== undefined);
    const url = '/youtubei/v1/player?prettyPrint=false';
    const viaFetch = await (await fetch(url, { method: 'POST', body: '{}' })).json();
    const viaXhr = await new Promise(done => {
      const x = new XMLHttpRequest(); x.open('POST', url); x.onload = () => done(JSON.parse(x.responseText)); x.send('{}');
    });
    return { start: ads(window.ytInitialPlayerResponse), fetch: ads(viaFetch), xhr: ads(viaXhr),
      titles: [window.ytInitialPlayerResponse, viaFetch, viaXhr].map(r => r.videoDetails.title) };
  });
  await page.context().close();
  return seen;
};

// --- Verstecken trotz strenger Content-Security-Policy ----------------------------------
const hiding = async () => {
  const routes = u => u.pathname === '/' && html(`
    <ins class=adsbygoogle data-ad-slot=1 id=a>Werbung</ins><p id=text class=artikel>Text</p>
    <div id=b><i>Anzeige</i></div><section><div><b id=c>gesponsert</b></div></section><div id=d class=x>Rest</div>`,
    { 'content-security-policy': "default-src 'none'; style-src 'none'" });
  const page = await open(true, routes, 'https://www.spiegel.de/');
  const result = await page.evaluate(async ({ css, handle }) => {
    const native = (0, Function)(`return ${handle}`)();
    const rule = (selector, action) => JSON.stringify({ selector, ...(action ? { action } : {}) });
    native.rules(css, [
      rule([{ type: 'css-selector', arg: '#b' }, { type: 'has-text', arg: '/^anzeige$/i' }]),
      rule([{ type: 'css-selector', arg: '#c' }, { type: 'has-text', arg: 'gesponsert' }, { type: 'upward', arg: '2' }]),
      rule([{ type: 'css-selector', arg: '#d' }, { type: 'matches-css', arg: 'display: block' }], { type: 'remove-class', arg: 'x' }),
      'kaputt',
    ], true);
    const late = document.createElement('div');
    late.id = 'spaet'; late.className = 'spaete-werbung';
    document.body.append(late);
    document.adoptedStyleSheets = [];      // manche Seiten setzen die Liste neu
    await new Promise(r => setTimeout(r, 200));
    const shown = id => getComputedStyle(document.getElementById(id)).display !== 'none';
    return {
      shown: ['a', 'text', 'b', 'd'].filter(shown), section: getComputedStyle(document.querySelector('section')).display,
      classD: document.getElementById('d').className, reported: window.sent.filter(m => m.t === 'names').flatMap(m => m.c),
      kinds: [...new Set(window.sent.map(m => m.t))],
    };
  }, { css: dump.css, handle: dump.handle });
  const errors = page.logs.filter(l => l.startsWith('FEHLER'));
  await page.context().close();
  return { ...result, errors };
};

// --- Claude-Seitenleiste: Text, Bild und "@bildschirm" -----------------------------------
const panel = async pasteWorks => {
  const context = await browser.newContext();
  const p = await context.newPage();
  await context.route('**/*', r => r.fulfill(html(`<div id=box contenteditable=true></div><input type=file hidden>
    <script nonce=n>window.got = [];
      const note = (how, f) => createImageBitmap(f).then(b => got.push([how, f.name, f.type, b.width, b.height]));
      if (${pasteWorks}) box.addEventListener('paste', e => { const f = e.clipboardData.files[0]; if (f) { e.preventDefault(); note('eingefügt', f); } });
      document.querySelector('input').onchange = e => note('gewählt', e.target.files[0]);
    </script>`, { 'content-security-policy': "default-src 'none'; script-src 'nonce-n'; connect-src 'self'" })));
  await context.addInitScript(() => { window.sent = []; window.ipc = { postMessage: m => window.sent.push(JSON.parse(m)) }; });
  await context.addInitScript({ content: dump.panel });
  await p.goto('https://claude.ai/new');
  const picture = (await p.screenshot({ type: 'jpeg' })).toString('base64');
  await p.evaluate(async ([handle, picture]) => {
    const native = window[handle.slice(8, -2)];
    await native.give('text', 'Zeile 1\nZeile 2');
    await native.give('image', picture);
    await new Promise(r => setTimeout(r, 200));
  }, [dump.panelHandle, picture]);
  await p.click('#box');
  await p.keyboard.type(' schau mal @bildschirm bitte');
  const result = await p.evaluate(() => ({ text: box.innerText, got: window.got, sent: window.sent.map(m => [m.t, m.ok === true, !!m.key]) }));
  await context.close();
  return result;
};

const [plainTwitch, twitchGuarded, plainTube, tube, hide, pasted, chosen] =
  await Promise.all([twitch(false), twitch(true), youtube(false), youtube(true), hiding(), panel(true), panel(false)]);
await browser.close();
console.log('Twitch  ohne Schutz:', plainTwitch, ' mit Schutz:', twitchGuarded);
console.log('YouTube ohne Schutz:', plainTube, ' mit Schutz:', tube);
console.log('Verstecken:', hide);

assert(plainTwitch.ads > 0, 'Der Nachbau muss ohne Schutz Werbung liefern');
assert.equal(twitchGuarded.ads, 0, 'Twitch-Werbung kam beim Player an');
assert(twitchGuarded.live > 0, 'Der Stream lief nicht weiter');
assert.equal(plainTube.start.length, 2);
assert.deepEqual([tube.start, tube.fetch, tube.xhr].flat(), []);
assert.deepEqual(tube.titles, Array(3).fill('Testvideo'));
assert.deepEqual(hide.shown, ['text', 'd']);
assert.equal(hide.section, 'none');
assert.equal(hide.classD, '');
assert(hide.reported.includes('spaete-werbung') && hide.reported.includes('artikel'));
assert.equal(twitchGuarded.popup, false, 'Pop-up ohne Eingabe geöffnet');
assert.deepEqual(hide.errors, []);
console.log('Claude:', JSON.stringify(pasted), JSON.stringify(chosen));
for (const [result, how] of [[pasted, 'eingefügt'], [chosen, 'gewählt']]) {
  assert(result.text.includes('Zeile 1') && result.text.includes('Zeile 2'));
  assert.deepEqual(result.got, [[how, 'Bildschirm.jpg', 'image/jpeg', 1280, 720]]);
  // Zweimal übergeben, danach genau eine Bitte um ein Bild, alle mit Schlüssel.
  assert.deepEqual(result.sent, [['given', true, true], ['given', true, true], ['screen', false, true]]);
}
console.log('Alles in Ordnung.');
