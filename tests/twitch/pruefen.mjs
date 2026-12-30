// Sieht sich große Twitch-Kanäle auf der Handyseite an, je einmal ohne und mit dem Twitch-Skript.
// Aufruf: node pruefen.mjs [Kanäle durch Komma]. Braucht Chrome (für die Videoformate) und playwright-core.
import { readFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { chromium } from 'playwright-core';

const vaft = process.env.VAFT ? readFileSync(process.env.VAFT, 'utf8') : gunzipSync(readFileSync('assets/twitch.js.gz')).toString();
const browser = await chromium.launch({ channel: 'chrome', headless: false, args: ['--autoplay-policy=no-user-gesture-required', '--mute-audio', '--disable-blink-features=AutomationControlled'] });
const major = browser.version().split('.')[0];
const PC = process.env.ANSICHT === 'pc';
const handy = PC ? { viewport: { width: 1280, height: 800 } } : {
  viewport: { width: 384, height: 780 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true,
  userAgent: `Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${major}.0.0.0 Mobile Safari/537.36` };
const HOST = PC ? 'www' : 'm';

let kanaele = (process.argv[2] || '').split(',').filter(Boolean);
if (!kanaele.length) {
  const c = await browser.newContext(handy), p = await c.newPage();
  await p.goto(`https://${HOST}.twitch.tv/directory/all?sort=VIEWER_COUNT`); await p.waitForTimeout(9000);
  const links = await p.$$eval('a[href]', a => a.map(x => x.getAttribute('href').replace(/^\/|\/.*$|\?.*$/g, '')));
  kanaele = [...new Set(links)].filter(k => /^\w{4,25}$/.test(k) && !/^(directory|following|activity|search|login|signup|home|settings|downloads|jobs|store|turbo|videos|friends|subscriptions|inventory|wallet|privacy|broadcast|prime|partner)$/i.test(k)).slice(0, 8);
  await c.close();
}
console.log('KANÄLE', kanaele.join(' '), 'Chrome', browser.version(), PC ? 'PC' : 'Handy');

const schaue = async (kanal, mit) => {
  const name = `${mit ? 'mit' : 'ohne'}-${kanal}`, context = await browser.newContext(handy), page = await context.newPage();
  const log = [], hosts = {}, art = { werbung: 0, sauber: 0 }, start = Date.now(), t = () => ((Date.now() - start) / 1000).toFixed(0);
  const sage = z => { if (log.length < 60 && log.at(-1)?.replace(/^\d+ /, '') !== z) log.push(`${t()} ${z}`); };
  if (mit) await context.addInitScript({ content: vaft });
  page.on('console', m => { const x = m.text(); if (x.includes('AD DEBUG') && !/loading|Browser:|Config:|hook installed|headers captured/.test(x)) sage('SKRIPT ' + x.slice(11, 260)); });
  context.on('request', r => {
    const u = r.url(); hosts[new URL(u).host] = (hosts[new URL(u).host] || 0) + 1;
    if (/gql\.twitch/.test(u) && /PlaybackAccessToken/.test(r.postData() || '')) sage('MARKE ' + (r.postData().match(/"(?:playerType|platform)":"\w+"/g) || []).join());
    if (/usher\.ttvnw/.test(u)) sage('USHER ' + u.slice(0, 60) + ' ' + (u.match(/(player_type|platform|supported_codecs|play_session_id)=[^&]*/g) || []).join(' ').slice(0, 160));
    if (/edge\.ads|ads\.twitch|amazon-adsystem|doubleclick|imasdk|\/ads?\//.test(u)) sage('WERBESERVER ' + u.slice(0, 120));
  });
  context.on('response', async r => {
    if (!/\.m3u8/.test(r.url())) return;
    const body = await r.text().catch(() => '');
    if (/stitched|twitch-(stream-)?ad|CLASS="twitch-.*ad/i.test(body)) { art.werbung++; sage('LISTE MIT WERBUNG ' + (body.match(/CLASS="[^"]*ad[^"]*"/i) || [''])[0]); } else if (/EXTINF/.test(body)) art.sauber++;
  });
  try {
    await page.goto(`https://${HOST}.twitch.tv/${kanal}`, { timeout: 45000, waitUntil: 'domcontentloaded' });
    for (let i = 0; i < 6; i++) {
      await page.waitForTimeout(8000);
      const z = await page.evaluate(() => {
        const text = document.body.innerText;
        for (const b of document.querySelectorAll('button')) if (/^(Start Watching|Continue watching|Proceed|Accept)$/i.test(b.innerText.trim())) b.click();
        return { videos: [...document.querySelectorAll('video')].map(v => [v.currentSrc.replace(/\?.*/, '').slice(0, 70), +v.currentTime.toFixed(0), v.paused ? 'pause' : 'läuft', v.videoWidth]),
          anzeige: (text.match(/[^\n]*(\bAd\b|Ads? \d|Learn More|commercial break|will resume|Go ad-free|ad-free)[^\n]*/gi) || []).slice(0, 4).map(x => x.slice(0, 80)),
          teile: [...document.querySelectorAll('[data-a-target],[data-test-selector]')].map(e => e.dataset.aTarget || e.dataset.testSelector).filter(x => /(^|[-_])(ad|ads|sda|countdown)([-_]|$)/i.test(x)).slice(0, 5) };
      }).catch(e => ({ fehler: String(e).slice(0, 100) }));
      sage('STAND ' + JSON.stringify(z));
      if (i === 1 || i === 4) { const b = await page.screenshot({ type: 'jpeg', quality: 45, scale: 'css' }).catch(() => null); if (b) console.log(`BILD ${name}-${i} ${b.toString('base64')}`); }
    }
  } catch (e) { sage('FEHLER ' + String(e).slice(0, 160)); }
  await context.close();
  console.log(`\n=== ${name} Listen ${JSON.stringify(art)} Hosts ${Object.entries(hosts).sort((a, b) => b[1] - a[1]).slice(0, 14).map(x => x.join(':')).join(' ')}\n` + log.map(l => '  ' + l).join('\n'));
};
for (const mit of [false, true]) for (let i = 0; i < kanaele.length; i += 3) await Promise.all(kanaele.slice(i, i + 3).map(k => schaue(k, mit)));
await browser.close();
