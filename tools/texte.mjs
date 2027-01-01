// Sammelt alle Texte der Oberfläche und prüft, ob es sie in ui/en.json auch auf Englisch gibt.
// Aufruf: node tools/texte.mjs [--liste]. Ohne --liste: Fehler, wenn etwas fehlt oder nicht übersetzt wird.
import { readFileSync, readdirSync, existsSync } from 'node:fs';
const read = f => readFileSync(f, 'utf8');
const files = (dir, end) => readdirSync(dir, { recursive: true }).filter(f => f.endsWith(end)).map(f => `${dir}/${f}`);
const ui = [...files('ui', '.html'), ...files('android/app/src/main/ui', '.html')];
const js = [...files('ui', '.js'), ...files('android/app/src/main/ui', '.js')].filter(f => !/translator|ton\.js|blocker/.test(f));
const rust = files('src', '.rs'), java = files('android/app/src/main/java', '.java');
const keys = new Map(), loose = [];
const tidy = s => s.replace(/\s+/g, ' ').trim();
const add = (key, file) => { if (/\p{L}{2}/u.test(key)) keys.set(key, [...(keys.get(key) ?? []), file]); };
const decode = s => s.replace(/&amp;/g, '&').replace(/&nbsp;/g, '\u00a0');
for (const f of ui) {
  const text = read(f).replace(/<(script|style)\b[\s\S]*?<\/\1>/g, '').replace(/<!--[\s\S]*?-->/g, '');
  for (const m of text.matchAll(/>([^<>]+)</g)) add(tidy(decode(m[1])), f);
  for (const m of text.matchAll(/ (?:title|placeholder|aria-label)="([^"]+)"/g)) add(tidy(decode(m[1])), f);
}
const unescape = s => s.replace(/\\n/g, '\n').replace(/\\\n\s*/g, '').replace(/\\(["'\\])/g, '$1');
const german = s => /[äöüßÄÖÜ„]|\b(der|die|das|und|nicht|ist|oder|ein|eine|im|den|dem|wird|auf|mit|von|zu|neu|alle|kein|keine)\b/.test(s);
const scan = (list, call, literal, skip) => { for (const f of list) {
  const text = read(f).replace(/#\[cfg\(test\)\][\s\S]*$/, '').split('\n').map(z => (/^\s*(\/\/|\*|\/\*)/.test(z) ? '' : z)).join('\n');
  for (const m of text.matchAll(call)) add(unescape(m[1]), f);
  for (const m of text.replace(call, '').matchAll(literal)) { const s = unescape(m[1] ?? m[2] ?? ''); if (german(s) && !skip.test(s)) loose.push(`${f}: ${s.slice(0, 110)}`); }
} };
scan(js, /\bT\('((?:[^'\\]|\\.)*)'/g, /'((?:[^'\\\n]|\\.)*)'|`((?:[^`\\]|\\.)*)`/g, /^[#.]/);
scan(rust, /\bt\(\s*"((?:[^"\\]|\\[\s\S])*)"/g, /"((?:[^"\\]|\\[\s\S])*)"/g, /^$/);
for (const m of read('src/translate.rs').matchAll(/^    \("[a-z]{2}", "(\p{L}+)", "/gmu)) add(m[1], 'src/translate.rs');
for (const m of read('ui/scenes.js').matchAll(/^ {2,4}\w+: \['((?:[^'\\]|\\.)+)',/gm)) add(unescape(m[1]), 'ui/scenes.js');
scan(java, /(?:\bL\.t\(|\blabel\([\w.() \-]+, )"((?:[^"\\]|\\.)*)"/g, /"((?:[^"\\]|\\.)*)"/g, /^$/);
if (process.argv.includes('--liste')) { console.log([...keys.keys()].join('\n')); console.log('--- lose'); console.log(loose.join('\n')); process.exit(); }
const en = JSON.parse(read('ui/en.json'));
const missing = [...keys.keys()].filter(k => !(k in en)), unused = Object.keys(en).filter(k => !keys.has(k));
const holes = Object.entries(en).filter(([de, e]) => String((de.match(/\{\d\}/g) ?? []).sort()) !== String((e.match(/\{\d\}/g) ?? []).sort()));
for (const k of missing) console.log('FEHLT', JSON.stringify(k), keys.get(k)[0]);
for (const k of unused) console.log('UNBENUTZT', JSON.stringify(k));
for (const [k] of holes) console.log('PLATZHALTER', JSON.stringify(k));
console.log(`${keys.size} Texte, ${missing.length} fehlen, ${unused.length} unbenutzt`);
process.exit(missing.length || holes.length ? 1 : 0);
