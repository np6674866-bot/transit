// Übersetzt eine Testseite in echtem Chromium, mit den echten Modellen und der echten Leiste.
//   TRANSIT_DUMP_DIR=/tmp/ext cargo test downloads_models -- --ignored
//   TRANSIT_DUMP_DIR=/tmp/ext node tests/translate.mjs
import fs from 'node:fs';
import zlib from 'node:zlib';
import assert from 'node:assert/strict';
import { execSync } from 'node:child_process';
import { createRequire } from 'node:module';
let playwright;
try { playwright = createRequire(import.meta.url)('playwright'); } catch { playwright = createRequire('/')('playwright'); }
const dir = process.env.TRANSIT_DUMP_DIR + '/';
const here = path => new URL('../' + path, import.meta.url);
const origin = 'http://transit.localhost';
const csp = `default-src 'none'; script-src ${origin} 'wasm-unsafe-eval'; worker-src blob:; connect-src ${origin}; style-src ${origin} 'unsafe-inline'; frame-src ${origin}; img-src ${origin} https: http: data: blob:`;
const browser = await playwright.chromium.launch();
const context = await browser.newContext({ viewport: { width: 1000, height: 700 } });
await context.route(origin + '/**', route => {
  const name = new URL(route.request().url()).pathname.slice(1);
  const file = name.startsWith('sprachen/') ? dir + name : name === 'bar' ? here('ui/bar.html')
    : name === 'bergamot.js' ? here('assets/translator/bergamot.js') : here('ui/' + name);
  const body = name === 'bergamot.wasm' ? zlib.gunzipSync(fs.readFileSync(here('assets/translator/bergamot.wasm.gz'))) : fs.readFileSync(file);
  const contentType = name === 'bar' ? 'text/html; charset=utf-8' : name.endsWith('.js') ? 'text/javascript; charset=utf-8' : name.endsWith('.css') ? 'text/css' : 'application/octet-stream';
  return route.fulfill({ contentType, headers: { 'Content-Security-Policy': csp }, body });
});
const page = await context.newPage();
const bar = await context.newPage();
await bar.addInitScript(() => { window.ipc = { postMessage: () => {} }; });
bar.on('pageerror', e => console.log('Leiste:', e.message));
await bar.goto(origin + '/bar');
page.on('pageerror', e => console.log('Seite:', e.message));

let jobs = 0;
let from = 'en';
await page.exposeFunction('hostMessage', async text => {
  const m = JSON.parse(text);
  if (m.t !== 'tr') return;
  jobs++;
  const pairs = from === 'en' ? ['en-de'] : [`${from}-en`, 'en-de'];
  const answers = await bar.evaluate(([pairs, texts]) => translator(pairs, texts), [pairs, m.texts]);
  await page.evaluate(([run, seq, answers]) => window.Kt.result(run, seq, answers), [m.run, m.seq, answers]).catch(() => {});
});
await page.addInitScript(() => { window.ipc = { postMessage: t => window.hostMessage(t) }; });
const filler = Array.from({ length: 60 }, (_, i) => `<p>Paragraph number ${i} talks about the weather in the mountains.</p>`).join('');
// Trusted Types wie bei YouTube, damit nichts davon abhängt, HTML einsetzen zu dürfen.
await page.route('https://beispiel.test/', r => r.fulfill({ contentType: 'text/html; charset=utf-8', headers: { 'Content-Security-Policy': "require-trusted-types-for 'script'" }, body: `<!doctype html><html lang="en"><title>The best openings for beginners</title><body>
  <h1 id="h">How to <em id="em">win</em> your first game</h1>
  <p id="p">Read the <a id="a" href="/rules">complete rules</a> before you play, or <b id="b">watch a video</b>.</p>
  <p id="code">Run <code id="c">npm install</code> to get started.</p>
  <ul><li id="li">Main topic<ul><li id="sub">A smaller topic</li></ul></li></ul>
  <button id="btn"><svg width="8" height="8"></svg> Sign in</button> <input id="in" placeholder="Search for players">
  <p id="no" translate="no">Do not touch</p><textarea id="ta">My own words</textarea>
  ${filler}<p id="end">The end of the page is far away.</p></body></html>` }));
await page.goto('https://beispiel.test/');
const before = await page.evaluate(() => document.body.innerHTML);
const script = fs.readFileSync(here('src/translate-page.js'), 'utf8').replace('$MARKER', 'K');
const text = id => page.evaluate(id => { const n = document.getElementById(id); return (n.placeholder || n.textContent).trim().replace(/\s+/g, ' '); }, id);
const t0 = Date.now();
await page.evaluate(script);
await page.waitForFunction(() => /Regeln/.test(document.getElementById('p').textContent), null, { timeout: 30000 });
console.log('Erster sichtbarer Text nach', Date.now() - t0, 'ms');
await page.waitForFunction(() => /Spiel/i.test(document.getElementById('in').placeholder) && /anmelden/i.test(document.getElementById('btn').textContent), null, { timeout: 30000 });
console.log('Sichtbares fertig nach', Date.now() - t0, 'ms,', jobs, 'Aufträge');
for (const id of ['h', 'p', 'code', 'li', 'btn', 'in']) console.log(`  ${id}:`, await text(id));
assert.equal(await text('no'), 'Do not touch');
assert.equal(await text('ta'), 'My own words');
assert.equal(await text('c'), 'npm install');
assert.match(await text('sub'), /Thema/);
assert.match(await text('a'), /Regeln/);
assert(await page.evaluate(() => document.getElementById('a').getAttribute('href') === '/rules' && document.getElementById('btn').firstElementChild.tagName === 'svg'));
assert.equal(await text('end'), 'The end of the page is far away.', 'Unsichtbares soll warten');
await page.waitForTimeout(300);
assert.match(await page.title(), /Eröffnung|Anfänger/);

// Nachgeladenes und Verändertes wird mitübersetzt.
await page.evaluate(() => { const p = document.createElement('p'); p.id = 'late'; p.append('This text arrived later.'); document.body.prepend(p); });
await page.waitForFunction(() => /später/.test(document.getElementById('late').textContent), null, { timeout: 15000 });
await page.evaluate(() => { document.getElementById('late').firstChild.nodeValue = 'The price is now lower.'; });
await page.waitForFunction(() => /Preis/.test(document.getElementById('late').textContent), null, { timeout: 15000 });
await page.evaluate(() => { document.getElementById('late').remove(); scrollTo(0, document.body.scrollHeight); });
await page.waitForFunction(() => /Ende/.test(document.getElementById('end').textContent), null, { timeout: 30000 });

// Speicher: während der Arbeit und nach der Ruhezeit.
const memory = () => execSync("ps -eo rss,args | grep -- '--type=renderer' | grep -v grep").toString().trim().split('\n').map(l => Math.round(parseInt(l) / 1000)).sort((a, b) => b - a)[0];
const busy = memory();
await page.waitForTimeout(9500);
console.log('Speicher der Leiste: beim Übersetzen', busy, 'MB, in Ruhe', memory(), 'MB');
assert(memory() < busy - 250, 'Übersetzer gibt den Speicher nicht frei');

await page.evaluate(() => window.Kt.stop());
assert.equal(await page.evaluate(() => document.body.innerHTML), before, 'Original nicht wiederhergestellt');
assert.equal(await page.title(), 'The best openings for beginners');

from = 'fr';
await page.evaluate(() => { document.getElementById('h').textContent = 'Le petit chat dort dans la cuisine.'; scrollTo(0, 0); window.Kt.start(); });
await page.waitForFunction(() => /Küche/.test(document.getElementById('h').textContent), null, { timeout: 30000 });
console.log('Französisch:', await text('h'));
await browser.close();
console.log('Übersetzen: alles in Ordnung.');
