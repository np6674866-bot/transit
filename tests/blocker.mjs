// Prüft den Blocker in der Engine mit echtem Chromium.
//   TRANSIT_DUMP_DIR=/tmp/ext cargo test dump_extension -- --ignored
//   TRANSIT_DUMP_DIR=/tmp/ext node tests/blocker.mjs
import fs from 'node:fs';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
let playwright;
try { playwright = createRequire(import.meta.url)('playwright'); } catch { playwright = createRequire('/')('playwright'); }
const base = process.env.TRANSIT_DUMP_DIR + '/blocker/';
const dir = base + fs.readdirSync(base)[0];
const profile = fs.mkdtempSync('/tmp/transit-blocker-');
const context = await playwright.chromium.launchPersistentContext(profile, {
  channel: 'chromium', args: [`--disable-extensions-except=${dir}`, `--load-extension=${dir}`],
});
const t0 = Date.now();
const worker = context.serviceWorkers()[0] ?? await context.waitForEvent('serviceworker', { timeout: 20000 });
console.log('Erweiterung bereit nach', Date.now() - t0, 'ms');
await context.route('**/*', route => {
  const u = new URL(route.request().url());
  if (u.protocol === 'chrome-extension:') return route.continue();
  if (u.host === 'transit.localhost') return route.fulfill({ contentType: 'text/html', body: '<title>Brücke</title>' });
  if (route.request().resourceType() === 'document') return route.fulfill({ contentType: 'text/html', body: '<h1>Seite</h1>' });
  return route.fulfill({ contentType: 'text/javascript', headers: { 'access-control-allow-origin': '*' }, body: 'window.loaded=(window.loaded||0)+1' });
});

const configure = async config => {
  const page = await context.newPage();
  await page.goto('http://transit.localhost/bridge');
  const answer = await page.evaluate(blocker => new Promise(done => {
    addEventListener('message', e => { if (e.data?.blockerAnswer) done(e.data.blockerAnswer); });
    postMessage({ blocker }, location.origin);
  }), config);
  await page.close();
  return answer;
};
assert.deepEqual(await configure({ enabled: true, exceptions: ['claude.ai'] }), { working: true });

const verdict = (url, page, type) => worker.evaluate(async ([url, initiator, type]) => {
  const { matchedRules } = await chrome.declarativeNetRequest.testMatchOutcome({ url, initiator, type });
  return matchedRules.length > 0;
}, [url, new URL(page).origin, type]);
const spiegel = 'https://www.spiegel.de/', twitch = 'https://www.twitch.tv/', youtube = 'https://www.youtube.com/';
for (const [url, page, type] of [
  ['https://securepubads.g.doubleclick.net/pagead/ppub_config', spiegel, 'xmlhttprequest'],
  ['https://cdn.taboola.com/libtrc/x/loader.js', spiegel, 'script'],
  ['https://script.ioam.de/iam.js', spiegel, 'script'],
  ['https://edge.ads.twitch.tv/ads', twitch, 'xmlhttprequest'],
  ['https://www.google-analytics.com/collect?v=1', spiegel, 'image'],
]) assert(await verdict(url, page, type), 'nicht blockiert: ' + url);
for (const [url, page, type] of [
  ['https://www.spiegel.de/public/app.js', spiegel, 'script'],
  ['https://usher.ttvnw.net/api/channel/hls/x.m3u8', twitch, 'xmlhttprequest'],
  ['https://gql.twitch.tv/gql', twitch, 'xmlhttprequest'],
  ['https://assets.twitch.tv/assets/core.js', twitch, 'script'],
  ['https://i.ytimg.com/vi/x/hq720.jpg', youtube, 'image'],
  ['https://www.youtube.com/youtubei/v1/browse', youtube, 'xmlhttprequest'],
  ['https://assets.nflxext.com/web/ffe/x.js', 'https://www.netflix.com/', 'script'],
  ['https://occ-0-1-2.1.nflxso.net/dnm/x.jpg', 'https://www.netflix.com/', 'image'],
]) assert(!await verdict(url, page, type), 'zu Unrecht blockiert: ' + url);

// Im echten Seitenaufbau, dann mit Ausnahme, dann ganz ausgeschaltet.
const visit = async () => {
  const page = await context.newPage();
  await page.goto('https://beispiel.de/');
  const result = await page.evaluate(async () => {
    const load = src => new Promise(done => { const s = document.createElement('script'); s.src = src; s.onload = () => done(true); s.onerror = () => done(false); document.head.append(s); });
    return { ad: await load('https://ad.doubleclick.net/ddm/ad.js'), own: await load('https://beispiel.de/app.js'),
      gpt: await load('https://www.googletagservices.com/tag/js/gpt.js'), stub: typeof window.googletag };
  });
  await page.close();
  return result;
};
assert.deepEqual(await visit(), { ad: false, own: true, gpt: true, stub: 'object' });   // gpt.js kommt als Ersatz
await configure({ enabled: true, exceptions: ['beispiel.de'] });
assert.equal((await visit()).ad, true, 'Ausnahme wirkt nicht');
await configure({ enabled: false, exceptions: [] });
assert.equal((await visit()).ad, true, 'Hauptschalter wirkt nicht');
// Die echte Leiste mit den echten Sicherheitsregeln erreicht den Blocker über ihren Rahmen.
const origin = 'http://transit.localhost', ui = new URL('../ui/', import.meta.url);
const csp = embed => `default-src 'none'; script-src ${origin}; style-src ${origin} 'unsafe-inline'; frame-src ${origin}; img-src ${origin} https: http: data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors ${embed}`;
await context.route(origin + '/**', route => {
  const name = new URL(route.request().url()).pathname.slice(1);
  const file = name === 'bar' ? 'bar.html' : name;
  if (name === 'bridge') return route.fulfill({ contentType: 'text/html', headers: { 'Content-Security-Policy': csp(origin) }, body: '<!doctype html>' });
  if (!fs.existsSync(new URL(file, ui))) return route.fulfill({ status: 404, body: '' });
  const contentType = { html: 'text/html', js: 'text/javascript', css: 'text/css' }[file.split('.').pop()];
  return route.fulfill({ contentType, headers: { 'Content-Security-Policy': csp("'none'") }, body: fs.readFileSync(new URL(file, ui)) });
});
const bar = await context.newPage();
await bar.addInitScript(() => { window.sent = []; window.ipc = { postMessage: m => window.sent.push(JSON.parse(m)) }; });
await bar.goto(origin + '/bar');
await bar.evaluate(() => window.transit.blocker({ enabled: true, exceptions: [] }));
await bar.waitForFunction(() => window.sent.some(m => m.cmd === 'blocker'), null, { timeout: 10000 });
assert.equal(await bar.evaluate(() => window.sent.find(m => m.cmd === 'blocker').working), true, 'Leiste erreicht den Blocker nicht');
assert.equal(await bar.evaluate(() => document.querySelectorAll('iframe').length), 0);
assert.equal((await visit()).ad, false, 'Blocker nach dem Einschalten wirkungslos');
await context.close();
fs.rmSync(profile, { recursive: true, force: true });
console.log('Blocker in der Engine: alles in Ordnung.');
