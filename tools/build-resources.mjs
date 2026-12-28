// Wandelt uBlock Origins Scriptlets und Redirect-Ressourcen in das JSON-Format
// der Rust-Engine `adblock` um.
//   node tools/build-resources.mjs <uBlock-Quellverzeichnis> <ausgabe.json>
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const [, , srcDir, outFile] = process.argv;
const js = p => import(pathToFileURL(path.resolve(srcDir, 'src/js', p)).href);
const b64 = data => Buffer.from(data).toString('base64');
const out = [];

const { registeredScriptlets } = await js('resources/base.js');
await js('resources/scriptlets.js');
for (const s of registeredScriptlets) {
  const isFn = s.name.endsWith('.fn');
  out.push({
    name: s.name,
    aliases: s.aliases ?? [],
    kind: { mime: isFn ? 'fn/javascript' : 'application/javascript' },
    content: b64(s.fn.toString()),
    ...(s.dependencies?.length ? { dependencies: s.dependencies } : {}),
    // Bit 0 = "trusted": nur Listen des uBlock-Teams dürfen diese Scriptlets nutzen.
    ...(s.requiresTrust ? { permission: 1 } : {}),
  });
}

const MIME = {
  '.gif': 'image/gif', '.png': 'image/png', '.js': 'application/javascript',
  '.html': 'text/html', '.css': 'text/css', '.json': 'application/json',
  '.mp3': 'audio/mp3', '.mp4': 'video/mp4', '.txt': 'text/plain', '.xml': 'text/xml', '': 'text/plain',
};
const { default: redirects } = await js('redirect-resources.js');
for (const [name, info] of redirects) {
  const file = path.join(srcDir, 'src/web_accessible_resources', name);
  if (info.params || !fs.existsSync(file)) continue;
  out.push({
    name,
    aliases: [].concat(info.alias ?? []),
    kind: { mime: MIME[path.extname(name)] ?? 'text/plain' },
    content: b64(fs.readFileSync(file)),
  });
}
fs.writeFileSync(outFile, JSON.stringify(out));
console.log(`${registeredScriptlets.length} Scriptlets, ${out.length - registeredScriptlets.length} Redirects`);
