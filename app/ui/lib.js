// Czyste funkcje: bez DOM i bez sieci, więc testowalne w Node.

export const parseJson = (v, fallback = null) => {
  if (typeof v !== 'string') return v ?? fallback;
  try { return JSON.parse(v) ?? fallback; } catch { return fallback; }
};

export const escapeTag = v => v.replace(/[\\; \r\n]/g, c => ({ '\\': '\\\\', ';': '\\:', ' ': '\\s', '\r': '\\r', '\n': '\\n' })[c]);

/** Identyfikator wiadomości to UUID v1, więc zawiera czas serwera. */
export function uuidTime(id) {
  const m = /^([0-9a-f]{8})-([0-9a-f]{4})-1([0-9a-f]{3})-/i.exec(id || '');
  if (!m) return null;
  return Number((BigInt('0x' + m[3] + m[2] + m[1]) - 0x01b21dd213814000n) / 10000n);
}

export const decodeBase64 = s => {
  try { return new TextDecoder().decode(Uint8Array.from(atob(s || ''), c => c.charCodeAt(0))); } catch { return ''; }
};

const luminance = ([r, g, b]) => {
  const f = c => (c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};

/** Dopasowuje kolor nicka do tła, żeby dało się go przeczytać w obu motywach. */
export function readableColor(hex, dark) {
  const m = /^#?([0-9a-f]{6}|[0-9a-f]{3})$/i.exec(hex || '');
  if (!m) return null;
  const h = m[1].length === 3 ? [...m[1]].map(c => c + c).join('') : m[1];
  let rgb = [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16));
  const bg = luminance(dark ? [18, 19, 23] : [255, 255, 255]), goal = dark ? 255 : 0;
  for (let i = 0; i < 20; i++) {
    const l = luminance(rgb);
    if ((Math.max(l, bg) + 0.05) / (Math.min(l, bg) + 0.05) >= 3.2) break;
    rgb = rgb.map(c => Math.round(c + (goal - c) * 0.12));
  }
  return `rgb(${rgb.join(', ')})`;
}

const escRe = s => s.replace(/[.*+?^${}()|[\]\\/-]/g, '\\$&');
const word = '\\p{L}\\p{N}';

/** Najdłuższa nazwa wygrywa, wielkość liter ma znaczenie, sąsiadem nie może być litera ani cyfra. */
export function emoteRegex(names) {
  const list = [...names].sort((a, b) => b.length - a.length).map(escRe);
  return list.length ? new RegExp(`(?<![${word}])(?:${list.join('|')})(?![${word}])`, 'gu') : null;
}

/** Wzorzec na dowolne z podanych słów jako całość (np. nick i własna lista). */
export function wordsRegex(list) {
  const w = list.map(x => x.trim()).filter(Boolean).map(escRe);
  return w.length ? new RegExp(`(?<![${word}_])(?:${w.join('|')})(?![${word}_])`, 'iu') : null;
}
export const mentions = (text, nick) => !!wordsRegex([nick || ''])?.test(text);

/** Dzieli tekst na fragmenty według kodów formatowania IRC. */
export function styleRuns(text) {
  const runs = [];
  let st = {}, buf = '';
  const flush = () => { if (buf) runs.push({ text: buf, ...st }); buf = ''; };
  for (let i = 0; i < text.length; i++) {
    const key = { '\x02': 'bold', '\x1d': 'italic', '\x1f': 'under', '\x1e': 'strike', '\x11': 'mono' }[text[i]];
    if (key) { flush(); st = { ...st, [key]: !st[key] }; }
    else if (text[i] === '\x0f') { flush(); st = {}; }
    else if (text[i] === '\x16') { flush(); }
    else if (text[i] === '\x03') {
      flush();
      const m = /^(\d{1,2})(?:,(\d{1,2}))?/.exec(text.slice(i + 1));
      st = { ...st, fg: m ? +m[1] : undefined, bg: m ? (m[2] !== undefined ? +m[2] : st.bg) : undefined };
      if (m) i += m[0].length;
    } else if (text[i] >= ' ' || text[i] === '\n' || text[i] === '\t') buf += text[i];
  }
  flush();
  return runs;
}

export const plain = text => styleRuns(text).map(r => r.text).join('');

/** Kończące znaki interpunkcyjne i niesparowany nawias nie należą do adresu. */
function trimUrl(u) {
  for (;;) {
    const last = u.at(-1);
    if (/[.,;:!?'"*>\]]/.test(last)) u = u.slice(0, -1);
    else if (last === ')' && u.split(')').length > u.split('(').length) u = u.slice(0, -1);
    else return u;
  }
}

/** Zamienia tekst na tokeny: text | link | emote | emoji. */
export function tokenize(text, { emotes = new Map(), regex = null, emoji = {} } = {}) {
  const out = [];
  for (const { text: run, ...style } of styleRuns(text)) {
    const spoiler = style.fg !== undefined && style.fg === style.bg;
    const push = t => out.push({ ...t, style, spoiler });
    const words = s => {
      const hits = [];
      if (regex) for (const m of s.matchAll(regex)) hits.push({ i: m.index, len: m[0].length, tok: { type: 'emote', name: m[0], file: emotes.get(m[0]) } });
      for (const m of s.matchAll(/:([\w+-]+):/g)) if (Object.hasOwn(emoji, m[1])) hits.push({ i: m.index, len: m[0].length, tok: { type: 'emoji', text: emoji[m[1]], name: m[0] } });
      hits.sort((a, b) => a.i - b.i);
      let at = 0;
      for (const h of hits) {
        if (h.i < at) continue;
        if (h.i > at) push({ type: 'text', text: s.slice(at, h.i) });
        push(h.tok);
        at = h.i + h.len;
      }
      if (at < s.length) push({ type: 'text', text: s.slice(at) });
    };
    let at = 0;
    for (const m of run.matchAll(/https?:\/\/[^\s<>\x00-\x1f]+/gi)) {
      const url = trimUrl(m[0]);
      if (!URL.canParse(url)) continue;
      if (m.index > at) words(run.slice(at, m.index));
      push({ type: 'link', url, quiet: run[m.index - 1] === '<' });
      at = m.index + url.length;
    }
    if (at < run.length) words(run.slice(at));
  }
  return out;
}

const seconds = t => {
  if (!t) return 0;
  if (/^\d+s?$/.test(t)) return parseInt(t);
  const m = /^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?$/.exec(t);
  return m ? (+m[1] || 0) * 3600 + (+m[2] || 0) * 60 + (+m[3] || 0) : 0;
};

/** Rozpoznaje linki, które umiemy pokazać lub odtworzyć w czacie. */
export function mediaFor(url) {
  let u;
  try { u = new URL(url); } catch { return null; }
  if (u.protocol !== 'https:' && u.protocol !== 'http:') return null;
  const host = u.hostname.replace(/^(www|m|music)\./, ''), path = u.pathname;
  let id;
  if (host === 'youtu.be') id = path.slice(1).split('/')[0];
  else if (host === 'youtube.com' || host === 'youtube-nocookie.com') id = path === '/watch' ? u.searchParams.get('v') : /^\/(?:shorts|live|embed|v)\/([^/]+)/.exec(path)?.[1];
  else if (host === 'pancernik.info') id = /^\/youtube\/([^/]+)/.exec(path)?.[1];
  if (id && /^[\w-]{11}$/.test(id)) {
    const start = seconds(u.searchParams.get('t') || u.searchParams.get('start'));
    return { kind: 'player', site: 'YouTube', id, short: path.startsWith('/shorts/'), src: `https://www.youtube-nocookie.com/embed/${id}?autoplay=1&rel=0${start ? `&start=${start}` : ''}`, thumb: `https://i.ytimg.com/vi/${id}/hqdefault.jpg` };
  }
  if (host === 'streamable.com') {
    const s = /^\/(?:[eos]\/)?([a-z0-9]+)$/i.exec(path)?.[1];
    return s ? { kind: 'player', site: 'Streamable', id: s, src: `https://streamable.com/e/${s}?autoplay=1` } : null;
  }
  const seven = host === '7tv.app' && /^\/emotes\/(\w+)/.exec(path)?.[1];
  if (seven) return { kind: 'image', url: `https://cdn.7tv.app/emote/${seven}/4x.webp` };
  if (host === 'cdn.7tv.app' && /^\/emote\/\w+\/?$/.test(path)) return { kind: 'image', url: `https://cdn.7tv.app${path.replace(/\/$/, '')}/4x.webp` };
  if (host === 'i.imgur.com' && /\.gifv$/i.test(path)) return { kind: 'gifv', url: `https://i.imgur.com${path.replace(/\.gifv$/i, '.mp4')}` };
  const https = url.replace(/^http:/i, 'https:');
  if (/\.(png|jpe?g|gif|webp|avif|bmp)$/i.test(path)) return { kind: 'image', url: https };
  if (/\.(mp4|webm|mov|m4v)$/i.test(path)) return { kind: 'video', url: https };
  if (/\.(mp3|ogg|wav|flac|m4a|opus)$/i.test(path)) return { kind: 'audio', url: https };
  return null;
}

/** Największy próg nie większy od wartości. */
export const tier = (list, key, value) => (list || []).filter(b => b[key] <= value).sort((a, b) => b[key] - a[key])[0]?.file;

/** Pliki odznak w kolejności jak na stronie: ranga, subskrypcja, prezenty. */
export function badgesFor({ modes = '', sub, gifter }, global = [], channel = {}) {
  const out = [];
  const rank = [...'amqoh'].find(m => modes.includes(m));
  const file = rank && global.find(b => b.mode === rank)?.file;
  if (file) out.push({ file, title: { a: 'Administrator', m: 'Moderator globalny', q: 'Właściciel', o: 'Moderator', h: 'Wyróżniony' }[rank] });
  if (sub) {
    const f = tier(channel.subscriber, 'months', sub.badge || sub.months);
    if (f) out.push({ file: f, title: `Subskrybent: ${sub.months} mies.` });
  }
  if (gifter) {
    const f = channel[`top_gift_${gifter.week_position}`]?.file || tier(global.find(b => b.mode === 'g')?.badges, 'gifts', gifter.badge || gifter.months);
    if (f) out.push({ file: f, title: `Podarowane subskrypcje: ${gifter.months}` });
  }
  return out;
}

export function closesAt(v) {
  if (v === null || v === undefined || v === '') return null;
  const n = Number(v);
  if (Number.isFinite(n)) return n > 1e12 ? n : n * 1000;
  const d = Date.parse(v);
  return Number.isNaN(d) ? null : d;
}

export const bytes = s => new TextEncoder().encode(s).length;

/** Tnie na kawałki do `max` bajtów, bez rozcinania znaków. */
export function chunk(text, max = 400) {
  const out = [];
  let cur = '', size = 0;
  for (const ch of text) {
    const n = bytes(ch);
    if (size + n > max) { out.push(cur); cur = ''; size = 0; }
    cur += ch; size += n;
  }
  out.push(cur);
  return out;
}

/** Buduje linie IRC dla wiadomości; długie i wielowierszowe idą jako BATCH multiline. */
export function buildMessage(target, text, tags, id) {
  const t = Object.entries(tags).filter(([, v]) => v).map(([k, v]) => `${k}=${escapeTag(v)}`).join(';');
  const head = t ? `@${t} ` : '';
  if (!text.includes('\n') && bytes(text) <= 400) return [`${head}PRIVMSG ${target} :${text}`];
  const lines = [`${head}BATCH +${id} multiline ${target}`];
  for (const row of text.split('\n')) chunk(row).forEach((c, i) => lines.push(`@batch=${id}${i ? ';multiline-concat' : ''} PRIVMSG ${target} :${c}`));
  return [...lines, `BATCH -${id}`];
}

const tagsOf = t => (t && !Array.isArray(t) ? t : {});

/** Wiadomość z REST (historia) w naszym wspólnym kształcie. */
export function fromHistory(h) {
  const t = tagsOf(h.tags);
  const p = h.parent;
  return {
    id: h.id, type: h.type, nick: h.user?.name || (h.type === 'NOTICE' ? '' : '(usunięte konto)'), uid: h.user_id, color: h.user_color,
    modes: (h.user_status || '').replaceAll(',', ''), text: h.message || '', time: Date.parse(h.created_at) || uuidTime(h.id) || 0,
    sub: parseJson(t['poorchat.net/subscription']), gifter: parseJson(t['poorchat.net/subscriptiongifter']),
    attachments: h.attachments || [], embeds: h.embeds || [], poll: h.poll || null,
    votes: Object.fromEntries((h.votes || []).filter(v => v.user).map(v => [v.user.name, v.vote])),
    parent: p ? { id: p.id, nick: p.user?.name || '?', text: p.message || '', attachments: p.attachments || [], embeds: p.embeds || [], poll: p.poll } : null,
  };
}

/** Wiadomość na żywo z IRC w tym samym kształcie. */
export function fromIrc(line, text, now = Date.now()) {
  const t = line.tags, r = parseJson(t.replymessage);
  return {
    id: t.msgid || `lokalna-${now}-${Math.random()}`, type: line.cmd === 'NOTICE' ? 'NOTICE' : 'PRIVMSG', nick: line.nick, uid: +t['poorchat.net/user-id'] || null,
    color: t['poorchat.net/color'], modes: (t['poorchat.net/status'] || '').replaceAll(',', ''), text, time: uuidTime(t.msgid) || now,
    sub: parseJson(t['poorchat.net/subscription']), gifter: parseJson(t['poorchat.net/subscriptiongifter']),
    attachments: parseJson(t['poorchat.net/attachment'], []), embeds: [], poll: parseJson(t['poorchat.net/poll']), votes: {},
    parent: r ? { id: r.id, nick: r.user_name || '?', text: decodeBase64(r.message), attachments: r.attachments || [], embeds: r.embeds || [], poll: r.poll } : null,
  };
}

/** Numery stron do pokazania; null to „…”. Tak samo liczy `pager` w core. */
export function pager(page, last) {
  const out = [];
  let prev = 0;
  for (let n = 1; n <= last; n++) {
    const near = page <= 3 ? n <= 4 : page > last - 3 ? n > last - 4 : Math.abs(n - page) < 2;
    if (n !== 1 && n !== last && !near) continue;
    if (n - prev === 2) out.push(n - 1);
    else if (n - prev > 2) out.push(null);
    out.push(n);
    prev = n;
  }
  return out;
}
