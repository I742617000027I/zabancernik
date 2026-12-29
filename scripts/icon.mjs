// Robi app/icons/icon.ico, app/ui/icon.png i ikonę Androida z app/ui/logo.svg (rysuje Edge bez okna).
// Uruchomienie: node scripts/icon.mjs
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const root = path.join(import.meta.dirname, '..'), at = (...p) => path.join(root, ...p);
const logo = fs.readFileSync(at('app/ui/logo.svg'), 'utf8');
const [, box, art] = /viewBox="([^"]+)"[^>]*>([\s\S]*)<\/svg>/.exec(logo);

/** Kwadrat 100×100 ze znakiem na środku; `fill` mówi, jaką część boku zajmuje. */
const svg = (fill, back) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">${back ? '<rect width="100" height="100" rx="22" fill="#27272a"/>' : ''}<svg x="${50 - 50 * fill}" y="${50 - 50 * fill}" width="${100 * fill}" height="${100 * fill}" viewBox="${box}">${art}</svg></svg>`;

const edge = process.env.EDGE || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'zabancernik-ikona-')), port = 9461;
const child = spawn(edge, ['--headless=new', '--disable-gpu', `--remote-debugging-port=${port}`, `--user-data-dir=${tmp}`, 'about:blank'], { stdio: 'ignore' });
const sleep = ms => new Promise(r => setTimeout(r, ms));
let page;
for (let i = 0; i < 60 && !page; i++) { await sleep(250); try { page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(x => x.type === 'page'); } catch {} }
const ws = new WebSocket(page.webSocketDebuggerUrl), wait = new Map();
await new Promise(r => { ws.onopen = r; });
let n = 0;
ws.onmessage = e => { const m = JSON.parse(e.data); wait.get(m.id)?.(m.result); };
const cmd = (method, params = {}) => new Promise(r => { wait.set(++n, r); ws.send(JSON.stringify({ id: n, method, params })); });

async function png(size, source) {
  await cmd('Emulation.setDeviceMetricsOverride', { width: size, height: size, deviceScaleFactor: 1, mobile: false });
  await cmd('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
  const html = `<body style="margin:0"><img style="display:block;width:${size}px" src="data:image/svg+xml;base64,${btoa(source)}">`;
  await cmd('Page.navigate', { url: `data:text/html;base64,${btoa(html)}` });
  await sleep(300);
  return Buffer.from((await cmd('Page.captureScreenshot', { format: 'png' })).data, 'base64');
}

// Tauri bierze ikonę okna z pierwszej warstwy, dlatego 32 jest na początku. Małe są bez tła, żeby znak był jak największy.
const layers = [];
for (const size of [32, 16, 20, 24, 40, 48, 64, 128, 256]) layers.push([size, await png(size, size < 48 ? svg(1, false) : svg(0.84, true))]);
const head = Buffer.alloc(6 + 16 * layers.length);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(layers.length, 4);
let offset = head.length;
layers.forEach(([size, data], i) => {
  const o = 6 + 16 * i;
  head[o] = head[o + 1] = size % 256;
  head.writeUInt16LE(1, o + 4);
  head.writeUInt16LE(32, o + 6);
  head.writeUInt32LE(data.length, o + 8);
  head.writeUInt32LE(offset, o + 12);
  offset += data.length;
});
fs.writeFileSync(at('app/icons/icon.ico'), Buffer.concat([head, ...layers.map(l => l[1])]));
fs.writeFileSync(at('app/ui/icon.png'), layers.at(-1)[1]);
// Android: system wycina z tego koło lub zaokrąglony kwadrat (środkowe 2/3), więc znak jest mniejszy, a tło osobno.
const res = at('app/gen/android/app/src/main/res/mipmap-xxxhdpi');
fs.mkdirSync(res, { recursive: true });
fs.writeFileSync(path.join(res, 'logo.png'), await png(432, svg(0.53, false)));
await cmd('Browser.close');

await Promise.race([new Promise(r => child.once('exit', r)), sleep(3000)]);
try { fs.rmSync(tmp, { recursive: true, force: true }); } catch {}
process.exit(0);
