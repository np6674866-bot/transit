// Zeigt, woher Twitchs eigener Werbespieler (nicht der Stream) seine Videos holt.
import { chromium } from 'playwright-core';
const browser = await chromium.launch({ channel: 'chrome', headless: false, args: ['--autoplay-policy=no-user-gesture-required', '--mute-audio', '--disable-blink-features=AutomationControlled'] });
const major = browser.version().split('.')[0], pc = process.env.ANSICHT === 'pc';
const context = await browser.newContext(pc ? {} : { viewport: { width: 384, height: 780 }, isMobile: true, hasTouch: true,
  userAgent: `Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${major}.0.0.0 Mobile Safari/537.36` });
const page = await context.newPage(), texte = new Map();
page.on('response', async r => {
  const u = r.url();
  if (/assets\.twitch\.tv.*\.js/.test(u)) texte.set(u.split('/').pop(), await r.text().catch(() => ''));
  if (/gql\.twitch/.test(u)) { const b = r.request().postData() || ''; if (/AdRequestHandling|AdManager/.test(b)) { console.log('GQL FRAGE', b.slice(0, 500)); console.log('GQL ANTWORT', (await r.text().catch(() => '')).slice(0, 1200)); } }
});
page.on('request', r => { if (/edge\.ads|amazon-adsystem|\/ads?\b|vast|doubleclick|imasdk/i.test(r.url())) console.log('ANFRAGE', r.method(), r.url().slice(0, 400)); });
await page.goto(`https://${pc ? 'www' : 'm'}.twitch.tv/${process.argv[2] || 'caedrel'}`); await page.waitForTimeout(30000);
for (const [name, text] of texte) for (const [was, vor, nach] of [[/edge\.ads\.twitch\.tv/g, 300, 700], [/["'`]https?:\/\/[^"'`]*(?:ads|adsystem|vast)[^"'`]*["'`]/g, 120, 160], [/isMobileWeb[^;]{0,80}(?:ad|Ad)/g, 160, 200], [/clientSideAd\w*|instreamVideoAd\w*|decline\w*Ad\w*/g, 60, 120]]) {
  let n = 0; for (const m of text.matchAll(was)) { if (n++ > 2) break; console.log('CODE', name.slice(0, 70), '…' + text.slice(Math.max(0, m.index - vor), m.index + nach).replace(/\s+/g, ' ') + '…\n'); }
}
await browser.close();
