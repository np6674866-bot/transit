// Mini-Player in echtem Chromium. Braucht einen Bildschirm (unter Linux: Xvfb).
//   TRANSIT_DUMP=/tmp/k.json cargo test dump_scripts -- --ignored
//   TRANSIT_DUMP=/tmp/k.json node tests/mini.mjs
import fs from 'node:fs';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
let playwright;
try { playwright = createRequire(import.meta.url)('playwright'); } catch { playwright = createRequire('/')('playwright'); }
const base = JSON.parse(fs.readFileSync(process.env.TRANSIT_DUMP)).early[0];
const handle = base.match(/const HANDLE = '([^']+)'/)[1];
const browser = await playwright.chromium.launch({ headless: false, channel: 'chromium' });
const context = await browser.newContext();
await context.addInitScript(() => { window.sent = []; window.ipc = { postMessage: m => window.sent.push(JSON.parse(m)) }; });
await context.addInitScript({ content: base });
await context.route('https://video.test/**', r => r.fulfill(r.request().url().includes('leer') ? { contentType: 'text/html', body: '<p>Kein Video</p>' } : { contentType: 'text/html', body: `<video id="v" width="640" height="360" muted disablepictureinpicture></video><script>
  const c = document.createElement('canvas'); c.width = 640; c.height = 360; const g = c.getContext('2d');
  setInterval(() => { g.fillStyle = 'hsl(' + Date.now() / 20 % 360 + ' 60% 40%)'; g.fillRect(0, 0, 640, 360); }, 50);
  v.srcObject = c.captureStream(20); v.play();</script>` }));
const page = await context.newPage();
await page.goto('https://video.test/');
const last = () => page.evaluate(() => window.sent.filter(m => m.t === 'video').at(-1));
const cdp = await context.newCDPSession(page);
const press = userGesture => cdp.send('Runtime.evaluate', { expression: `window["${handle}"].mini()`, userGesture });
await page.waitForFunction(() => window.sent.some(m => m.t === 'video' && m.on), null, { timeout: 8000, polling: 100 });
assert.deepEqual(await last(), { t: 'video', on: true, mini: false });
await press(true);
await page.waitForFunction(() => window.sent.some(m => m.mini), null, { timeout: 8000, polling: 100 });
assert(await page.evaluate(() => document.pictureInPictureElement?.id === 'v'));
// Der Tab verschwindet hinter einem anderen, das Video läuft weiter.
const other = await context.newPage();
await other.goto('about:blank');
const at = await page.evaluate(() => v.currentTime);
await other.waitForTimeout(1200);
assert(await page.evaluate(() => v.currentTime) > at + .5, 'Video steht im Hintergrund');
await press(true);
await page.waitForFunction(() => window.sent.filter(m => m.t === 'video').at(-1).mini === false, null, { timeout: 8000, polling: 100 });
await page.goto('https://video.test/?leer');
await press(true);
await page.waitForFunction(() => window.sent.some(m => m.t === 'mini_failed' && m.why === 'none'), null, { timeout: 8000, polling: 100 });
await browser.close();
console.log('Mini-Player: alles in Ordnung.');
