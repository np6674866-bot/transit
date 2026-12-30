// Schiebt dem Player auf Twitch eine Werbeunterbrechung unter, wie Twitch sie in den Stream einbaut, und
// zählt, ob er danach die "Werbestücke" oder den Ersatz des Twitch-Skripts lädt.
// Aufruf: node nachstellen.mjs kanal1,kanal2   (ANSICHT=pc für die Seite am Rechner, VAFT=<Datei> für ein anderes Skript)
import { readFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { chromium } from 'playwright-core';

const vaft = process.env.VAFT ? readFileSync(process.env.VAFT, 'utf8') : gunzipSync(readFileSync('assets/twitch.js.gz')).toString();
const browser = await chromium.launch({ channel: 'chrome', headless: false, args: ['--autoplay-policy=no-user-gesture-required', '--mute-audio', '--disable-blink-features=AutomationControlled'] });
const major = browser.version().split('.')[0];
const VON = 15, BIS = 45, ENDE = 70;

const pruefe = async (kanal, pc, mit) => {
  const name = `${pc ? 'pc' : 'handy'}-${mit ? 'mit' : 'ohne'}-${kanal}`;
  const context = await browser.newContext(pc ? { viewport: { width: 1280, height: 800 }, serviceWorkers: 'block' } : {
    viewport: { width: 384, height: 780 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, serviceWorkers: 'block',
    userAgent: `Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${major}.0.0.0 Mobile Safari/537.36` });
  if (mit) await context.addInitScript({ content: vaft });
  const page = await context.newPage(), log = [], zaehler = {}, gql = new Set();
  let beginn = 0;
  const t = () => (beginn ? (Date.now() - beginn) / 1000 : -1), sage = z => { if (log.length < 90) log.push(`${t().toFixed(0).padStart(3)} ${z}`); };
  const haupt = new Set(), wessen = new Map();     // Adresse einer Liste oder eines Stücks -> Quelle
  page.on('console', m => { const x = m.text(); if (x.includes('AD DEBUG') && !/loading|Browser:|Config:|hook installed|headers captured/.test(x)) sage('SKRIPT ' + x.slice(11, 330)); });
  context.on('request', r => { if (/gql\.twitch/.test(r.url())) for (const o of (r.postData() || '').matchAll(/"operationName":"(\w*Ad[A-Z]?\w*)"/g)) gql.add(o[1]); });
  const holen = async route => { const r = await route.fetch(); return [r, await r.text()]; };
  await context.route(/usher\.ttvnw\.net/, async route => {
    try {
      const url = new URL(route.request().url()), token = JSON.parse(url.searchParams.get('token') || '{}');
      const [r, body] = await holen(route), art = `${token.player_type}/${token.platform}`;
      const quelle = haupt.size ? 'ERSATZ ' + art : 'HAUPT ' + art;
      for (const z of body.split('\n')) if (z.startsWith('http')) { if (!wessen.has(z)) wessen.set(z.split('?')[0], quelle); if (quelle.startsWith('HAUPT')) haupt.add(z.split('?')[0]); }
      sage(`USHER ${quelle} ${r.status()} ${(body.match(/RESOLUTION=\d+x(\d+)/g) || []).map(x => x.split('x')[1]).join('/')} ${(body.match(/CODECS="(\w+)/g) || []).map(x => x.slice(8)).join('/')}`);
      await route.fulfill({ response: r, body });
    } catch (e) { sage('USHER-FEHLER ' + String(e).slice(0, 100)); await route.abort().catch(() => {}); }
  });
  await context.route(/playlist\.(live-video|ttvnw)\.net.*\.m3u8|\/v1\/playlist\//, async route => {
    try {
      const u = route.request().url().split('?')[0]; let [r, body] = await holen(route);
      const quelle = wessen.get(u) || 'UNBEKANNT';
      if (haupt.has(u) && !beginn) beginn = Date.now();
      const werbung = haupt.has(u) && t() >= VON && t() < BIS;
      if (werbung) {
        const wann = (body.match(/PROGRAM-DATE-TIME:(\S+)/) || [, new Date().toISOString()])[1];
        body = body.replace(/(#EXTINF:[\d.]+),live/g, '$1,Amazon|987654321').replace(/(#EXT-X-PROGRAM-DATE-TIME)/, `#EXT-X-DATERANGE:ID="stitched-ad-1700000000-30000000000",CLASS="twitch-stitched-ad",START-DATE="${wann}",DURATION=30.000,X-TV-TWITCH-AD-COMMERCIAL-ID="987654321",X-TV-TWITCH-AD-ROLL-TYPE="MIDROLL",X-TV-TWITCH-AD-POD-LENGTH="1",X-TV-TWITCH-AD-POD-POSITION="0",X-TV-TWITCH-AD-RADS-TOKEN="x",X-TV-TWITCH-AD-LOUDNESS="-23.00"\n$1`);
      }
      for (const z of body.split('\n')) { const s = z.startsWith('http') ? z : (z.match(/^#EXT-X-TWITCH-PREFETCH:(\S+)/) || [])[1]; if (s) wessen.set(s.split('?')[0], quelle.split(' ')[0] === 'HAUPT' && werbung ? 'WERBUNG' : quelle); }
      await route.fulfill({ response: r, body });
    } catch (e) { sage('LISTEN-FEHLER ' + String(e).slice(0, 100)); await route.abort().catch(() => {}); }
  });
  context.on('request', r => {
    const q = wessen.get(r.url().split('?')[0]); if (!q || /m3u8|playlist/.test(r.url())) return;
    const phase = t() < VON ? 'vorher' : t() < BIS + 2 ? 'während' : 'danach'; ((zaehler[phase] ||= {})[q] ||= 0); zaehler[phase][q]++;
  });
  try {
    await page.goto(`https://${pc ? 'www' : 'm'}.twitch.tv/${kanal}`, { timeout: 45000, waitUntil: 'domcontentloaded' });
    for (let i = 0; i < 40 && !beginn; i++) await page.waitForTimeout(500);
    for (const s of [8, 24, 38, 58, ENDE]) {
      await page.waitForTimeout(Math.max(0, (s - t()) * 1000));
      sage('STAND ' + JSON.stringify(await page.evaluate(() => {
        for (const b of document.querySelectorAll('button')) if (/^(Start Watching|Continue watching|Proceed|Accept)$/i.test(b.innerText.trim())) b.click();
        return [...document.querySelectorAll('video')].map(v => [+v.currentTime.toFixed(0), v.paused ? 'pause' : 'läuft', v.videoWidth]); }).catch(e => String(e).slice(0, 80))));
      const b = await page.screenshot({ type: 'jpeg', quality: 40, scale: 'css' }).catch(() => null); if (b) console.log(`BILD ${name}-${s} ${b.toString('base64')}`);
    }
  } catch (e) { sage('FEHLER ' + String(e).slice(0, 160)); }
  await context.close();
  console.log(`\n=== ${name} ${JSON.stringify(zaehler)}\n  GQL ${[...gql].join(' ')}\n` + log.map(l => '  ' + l).join('\n'));
};
const kanaele = (process.argv[2] || 'chess,caedrel').split(',');
await pruefe(kanaele[0], false, false);
for (const k of kanaele) await Promise.all([pruefe(k, false, true), pruefe(k, true, true)]);
await browser.close();
