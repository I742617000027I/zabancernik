// Zbiera licencje bibliotek do jednego pliku, dołączanego do wydania. Uruchomienie: node scripts/licencje.mjs plik.txt
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const root = path.join(import.meta.dirname, '..');
const run = target => JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--filter-platform', target], { cwd: root, maxBuffer: 1 << 28 }));
const libs = new Map();
for (const target of ['x86_64-pc-windows-msvc', 'aarch64-linux-android']) for (const p of run(target).packages) if (p.source) libs.set(`${p.name} ${p.version}`, p);

const texts = new Map(), noFile = [];
for (const [id, p] of [...libs].sort()) {
  const dir = path.dirname(p.manifest_path);
  const files = fs.readdirSync(dir).filter(f => /^(licen[sc]e|copying|notice|unlicense)/i.test(f) && fs.statSync(path.join(dir, f)).isFile());
  const line = `${id} (${p.license || 'zob. plik'}) ${p.repository || ''}`;
  if (!files.length) noFile.push(line);
  for (const f of files) {
    const t = fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r/g, '').trim();
    texts.set(t, [...(texts.get(t) || []), line]);
  }
}
const bar = '='.repeat(78);
let out = `Biblioteki użyte w Żabancerniku i ich licencje\n\n${bar}\nemojibase (MIT) https://github.com/milesj/emojibase\nSkróty emoji w app/ui/emoji.js. Copyright (c) Miles Johnson\nTekst licencji MIT: zob. plik LICENSE projektu, z powyższym autorem.\n`;
if (noFile.length) out += `\n${bar}\nPaczki bez osobnego pliku z licencją (rodzaj podany w nawiasie):\n${noFile.join('\n')}\n`;
for (const [t, who] of texts) out += `\n${bar}\n${who.join('\n')}\n\n${t}\n`;
fs.writeFileSync(process.argv[2], out);
console.log(`${libs.size} bibliotek, ${Math.round(out.length / 1024)} kB`);
const odd = [...libs.values()].filter(p => /(^|[^L])GPL|AGPL|SSPL/.test(p.license || '') && !/MIT|Apache|BSD/.test(p.license));
if (odd.length) { console.error('Sprawdź licencje:', odd.map(p => `${p.name} ${p.license}`)); process.exit(1); }
