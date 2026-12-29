import * as L from './lib.js';
import EMOJI from './emoji.js';
import { el, link, renderEmbed, renderFallback, fileSize } from './media.js';
import { icon, fillIcons } from './icons.js';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = id => document.getElementById(id);
const STATIC = 'https://static.poorchat.net';
const MAX_ROWS = 400, TEXT_SIZE = 14;
const ACCENTS = { orange: 'Pomarańczowy', blue: 'Niebieski', green: 'Zielony', violet: 'Fioletowy', pink: 'Różowy' };
const RANKS = [['q', 'Właściciele'], ['o', 'Moderatorzy'], ['h', 'Wyróżnieni'], ['v', 'Subskrybenci'], ['', 'Pozostali']];

const prefs = {
  theme: 'auto', size: TEXT_SIZE, pics: 100, mono: false, time: true, media: true, joins: false, sound: true, users: true, hotRange: 24, hotPolls: true, accent: 'orange', recent: [], notify: true, updates: true, checked: 0, words: '', hiddenPins: [], navWidth: 0, usersWidth: 0, channels: ['#pancernik'],
  ...L.parseJson(localStorage.getItem('prefs'), {}),
};
const savePrefs = () => localStorage.setItem('prefs', JSON.stringify(prefs));

const state = { me: 'Guest', auth: 'guest', ready: false, buffers: new Map(), active: null, badges: [], emotes: [], blocked: new Map(), colors: new Map(), reply: null, files: [], batches: new Map(), sent: new Map() };
const key = n => n.toLowerCase();
const isMe = n => state.auth !== 'guest' && key(n || '') === key(state.me);
const isBlocked = n => { const t = state.blocked.get(key(n || '')); return t !== undefined && (t === null || t > Date.now()); };
const rid = () => Math.random().toString(36).slice(2, 10);
const touch = matchMedia('(pointer: coarse)').matches;
const narrow = matchMedia('(max-width: 700px)');
const byNick = new Intl.Collator('pl', { sensitivity: 'base' }).compare;
const cur = () => state.buffers.get(state.active);

// ---------- Motyw i ustawienia ----------

const systemDark = matchMedia('(prefers-color-scheme: dark)');
const isDark = () => document.documentElement.dataset.theme === 'dark';
function applyPrefs() {
  const dark = ['dark', 'black'].includes(prefs.theme) || (prefs.theme === 'auto' && systemDark.matches);
  const changed = isDark() !== dark;
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  document.documentElement.toggleAttribute('data-black', prefs.theme === 'black');
  document.documentElement.dataset.accent = prefs.accent;
  // Android: kolor ikon na pasku stanu.
  window.ZabancernikAndroid?.setDark(dark);
  document.documentElement.style.setProperty('--size', `${prefs.size}px`);
  document.documentElement.style.setProperty('--pic', prefs.pics / 100);
  $('s-pics-value').textContent = `${prefs.pics}%`;
  // Szerokość pasków w em, żeby rosła razem z tekstem; 0 to domyślna.
  for (const [v, w] of [['--nav-width', prefs.navWidth], ['--users-width', prefs.usersWidth]]) w ? document.body.style.setProperty(v, `${w}em`) : document.body.style.removeProperty(v);
  for (const [cls, on] of [['mono', prefs.mono], ['no-time', !prefs.time], ['no-media', !prefs.media], ['no-users', !prefs.users]]) document.body.classList.toggle(cls, on);
  if (changed) document.querySelectorAll('[data-color]').forEach(paint);
}
/** Rozmiar tekstu w pikselach; emotki i odznaki rosną razem z nim. */
function setSize(px) {
  prefs.size = Math.min(28, Math.max(11, Math.round(px)));
  $('s-size').value = prefs.size;
  savePrefs();
  applyPrefs();
  grow();
}
for (const g of document.querySelectorAll('.grip')) {
  const k = g.dataset.side, left = k === 'navWidth', side = left ? g.previousElementSibling : g.nextElementSibling;
  const set = px => { prefs[k] = px && Math.min(innerWidth * .4, Math.max(prefs.size * 6, px)) / prefs.size; applyPrefs(); };
  g.onpointerdown = e => {
    if (e.button) return;
    e.preventDefault();
    const from = e.clientX, width = side.offsetWidth;
    g.setPointerCapture(e.pointerId);
    g.classList.add('on');
    g.onpointermove = m => { if (m.clientX !== from) set(width + (left ? m.clientX - from : from - m.clientX)); };
    g.onlostpointercapture = () => { g.onpointermove = null; g.classList.remove('on'); savePrefs(); };
  };
  g.ondblclick = () => { set(0); savePrefs(); };
  g.onkeydown = e => {
    const d = { ArrowLeft: -16, ArrowRight: 16 }[e.key];
    if (d) { e.preventDefault(); set(side.offsetWidth + (left ? d : -d)); savePrefs(); }
  };
}
const paint = n => { n.style.color = L.readableColor(n.dataset.color, isDark()) || ''; };
systemDark.addEventListener('change', applyPrefs);

function bindSettings() {
  for (const [id, k] of [['s-theme', 'theme'], ['s-size', 'size'], ['s-pics', 'pics'], ['s-mono', 'mono'], ['s-time', 'time'], ['s-media', 'media'], ['s-joins', 'joins'], ['s-sound', 'sound'], ['s-notify', 'notify'], ['s-updates', 'updates'], ['s-words', 'words']]) {
    const i = $(id), box = i.type === 'checkbox';
    if (box) i.checked = prefs[k]; else i.value = prefs[k];
    i.oninput = () => {
      prefs[k] = box ? i.checked : i.value;
      savePrefs();
      if (k === 'theme') invoke('set_theme', { theme: prefs.theme });
      if (k === 'words') markAll();
      applyPrefs();
      grow();
    };
  }
  $('s-accent').append(...Object.entries(ACCENTS).map(([k, name]) => {
    const x = el('button');
    Object.assign(x, { type: 'button', title: name, ariaLabel: name, role: 'radio' });
    x.style.cssText = { orange: '--h:24;--s:74%', blue: '--h:212;--s:85%', green: '--h:152;--s:60%', violet: '--h:265;--s:70%', pink: '--h:335;--s:75%' }[k];
    x.ariaChecked = k === prefs.accent;
    x.onclick = () => { prefs.accent = k; savePrefs(); applyPrefs(); for (const o of $('s-accent').children) o.ariaChecked = o === x; };
    return x;
  }));
}

// ---------- Kanały i rozmowy ----------

function buffer(name, uid) {
  const k = key(name);
  let b = state.buffers.get(k);
  if (b) { b.uid ||= uid; return b; }
  const log = el('div', 'log');
  const rows = el('div', 'rows');
  log.append(rows);
  log.hidden = true;
  b = { key: k, name, channel: /^[#&]/.test(name), id: null, uid, log, rows, msgs: new Map(), users: new Map(), badges: {}, emotes: new Map(), regex: null, pins: [], pin: 0, sent: '', unread: 0, hit: false, last: null, seen: null, fresh: null, draft: '', stick: true, top: 0, older: true, loading: false };
  log.onscroll = () => {
    // Od dołu odkleja tylko ruch w górę, a nie to, że treść urosła.
    if (log.scrollHeight - log.scrollTop - log.clientHeight < 60) b.stick = true;
    else if (log.scrollTop < b.top) b.stick = false;
    b.top = log.scrollTop;
    if (b === cur()) {
      if (b.stick && b.unread && document.hasFocus()) { b.unread = 0; b.hit = false; drawBuffers(); }
      drawJump();
    }
    if (log.scrollTop < 80 && log.scrollHeight > log.clientHeight) loadOlder(b);
  };
  // Doładowany obrazek zmienia wysokość: trzymamy widok na najnowszych.
  new ResizeObserver(() => { if (b.stick) log.scrollTop = log.scrollHeight; }).observe(rows);
  new ResizeObserver(() => { if (b.stick) log.scrollTop = log.scrollHeight; }).observe(log);
  state.buffers.set(k, b);
  $('logs').append(log);
  setEmotes(b, []);
  drawBuffers();
  if (!b.channel && uid) loadHistory(b);
  return b;
}

/** Zapamiętuje, dokąd przeczytano: pod tą wiadomością pojawi się kreska „nowe”. */
function markSeen(b) {
  if (!b) return;
  b.seen = b.last?.id || null;
  if (b.fresh) { b.fresh.sep?.remove(); b.fresh.sep = b.fresh = null; }
}
function drawJump() {
  const b = cur();
  $('jump').hidden = b.stick;
  $('jump-text').textContent = b.unread ? `Nowe wiadomości: ${b.unread}` : 'Najnowsze';
}

function activate(k) {
  const b = state.buffers.get(k), old = cur();
  if (!b) return;
  if (old && old !== b) { markSeen(old); old.draft = input.value; }
  if (old !== b) { input.value = b.draft; grow(); }
  toggleSide();
  state.active = k;
  for (const o of state.buffers.values()) o.log.hidden = o !== b;
  b.unread = 0;
  b.hit = false;
  if (b.stick) b.log.scrollTop = b.log.scrollHeight;
  drawJump();
  $('title').textContent = b.name;
  closePanel();
  setReply(null);
  drawPins();
  drawBuffers();
  drawUsers();
  drawComposer();
}

function drawBuffers() {
  const nav = $('buffers');
  nav.replaceChildren();
  const list = [...state.buffers.values()].sort((a, b) => b.channel - a.channel);
  for (const b of list) {
    const btn = el('button', [b.key === state.active && 'active', b.unread && 'unread', b.hit && 'hit'].filter(Boolean).join(' '), el('span', 'name', b.name), b.unread ? el('span', 'n', String(b.unread)) : null);
    btn.onclick = () => activate(b.key);
    btn.oncontextmenu = e => menu(e, [[b.channel ? 'Opuść kanał' : 'Zamknij rozmowę', () => closeBuffer(b)]]);
    nav.append(btn);
  }
  const add = el('button', 'add', icon('plus'), 'Dodaj kanał');
  add.onclick = () => {
    const i = el('input');
    i.placeholder = '#kanał';
    i.onkeydown = e => { if (e.key === 'Enter') join(i.value); else if (e.key === 'Escape') drawBuffers(); };
    i.onblur = () => drawBuffers();
    add.replaceWith(i);
    i.focus();
  };
  nav.append(add);
  const hits = [...state.buffers.values()].reduce((n, b) => n + (b.hit ? 1 : 0), 0);
  const unread = list.reduce((n, b) => n + (b.key === state.active ? 0 : b.unread), 0);
  $('nav-n').hidden = !unread;
  $('nav-n').textContent = unread;
  document.title = hits ? `(${hits}) Żabancernik` : 'Żabancernik';
}

function join(raw) {
  const name = raw.trim().toLowerCase().replace(/^(?![#&])/, '#');
  if (!/^[#&][^\s,:]{1,63}$/.test(name)) return;
  const b = buffer(name);
  if (!prefs.channels.includes(name)) { prefs.channels.push(name); savePrefs(); }
  activate(b.key);
  if (state.ready) enter(b);
}

function closeBuffer(b) {
  if (b.channel) send(`PART ${b.name}`);
  b.log.remove();
  if (state.active === b.key) state.active = null;
  state.buffers.delete(b.key);
  prefs.channels = prefs.channels.filter(c => key(c) !== b.key);
  savePrefs();
  if (!state.buffers.size) join('#pancernik');
  else if (!state.active) activate(state.buffers.keys().next().value);
  drawBuffers();
}

const send = line => invoke('irc_send', { line }).catch(e => system(cur(), String(e), true));
const api = async path => {
  const r = await invoke('api_get', { path });
  if (r.status >= 400) throw Object.assign(new Error(`Serwer odpowiedział ${r.status}`), { status: r.status });
  return r.body;
};

function setEmotes(b, list) {
  b.ownEmotes = list;
  // Emotka kanału wygrywa z globalną o tej samej nazwie.
  b.emotes = new Map([...state.emotes, ...list].map(e => [e.name, e.file]));
  b.regex = L.emoteRegex(b.emotes.keys());
  b.names = null;
}

async function enter(b) {
  send(`JOIN ${b.name}`);
  try {
    if (!b.id) {
      const found = await api(`/channels?name=${encodeURIComponent(b.name.slice(1))}`);
      b.id = (Array.isArray(found) ? found[0] : found)?.id;
      if (!b.id) return system(b, 'Nie ma takiego kanału', true);
      const [badges, emotes] = await Promise.allSettled([api(`/channels/${b.id}/badges`), api(`/channels/${b.id}/emoticons`)]);
      if (badges.status === 'fulfilled') b.badges = badges.value || {};
      setEmotes(b, emotes.value || []);
    }
  } catch (e) { system(b, `Nie udało się wczytać danych kanału: ${e.message || e}`, true); }
  await Promise.all([loadHistory(b), loadPins(b)]);
}

const historyPath = b => (b.channel ? b.id && `/channels/${b.id}/messages` : state.auth === 'token' && b.uid && `/users/${b.uid}/messages`);

async function loadHistory(b) {
  const path = historyPath(b);
  if (!path) return;
  try {
    // Od najstarszej, żeby każda trafiała od razu na koniec.
    for (const m of (await api(path)).map(L.fromHistory).sort((x, y) => x.time - y.time)) addMessage(b, m, true);
    regroup(b);
  } catch (e) { system(b, `Nie udało się wczytać historii: ${e.message || e}`, true); }
}

async function loadOlder(b) {
  const first = [...b.msgs.values()].find(m => !m.id.startsWith('lokalna-')), path = historyPath(b);
  if (b.loading || !b.older || !first || !path) return;
  if (state.auth !== 'token') { b.older = false; b.rows.prepend(systemRow('Starsze wiadomości zobaczysz po zalogowaniu')); return; }
  b.loading = true;
  try {
    const list = await api(`${path}?uuid=${first.id}&direction=up`);
    const before = b.log.scrollHeight, top = b.log.scrollTop, had = b.msgs.size;
    for (const h of list) addMessage(b, L.fromHistory(h), true, true);
    if (b.msgs.size === had) b.older = false;
    regroup(b);
    b.log.scrollTop = top + b.log.scrollHeight - before;
  } catch (e) { b.older = false; system(b, `Nie udało się wczytać starszych: ${e.message || e}`, true); }
  b.loading = false;
}

// ---------- Przypięte i parzące ----------

async function loadPins(b) {
  try { b.pins = (await api(`/channels/${b.id}/messages/pinned`)).map(L.fromHistory); } catch { b.pins = []; }
  if (b === cur()) drawPins();
}
function drawPins() {
  const b = cur(), box = $('pins'), m = b?.pins[b.pin % b.pins.length];
  // Ukryte zostają ukryte także po ponownym uruchomieniu, dopóki nie przyjdzie nowa.
  box.hidden = !m || b.pins.every(p => prefs.hiddenPins.includes(p.id));
  if (box.hidden) return box.replaceChildren();
  const text = el('span', 'pin-text', icon('pin'), ' ', el('strong', '', m.nick), ': ', m.text ? body(b, m.text) : summary(b, m));
  text.title = 'Pokaż przypięte';
  text.onclick = openPins;
  const hide = ghost('close', 'Ukryj przypięte', () => { prefs.hiddenPins = [...new Set([...prefs.hiddenPins, ...b.pins.map(p => p.id)])].slice(-50); savePrefs(); drawPins(); });
  let next = null;
  if (b.pins.length > 1) { next = el('button', 'mini', `${b.pin % b.pins.length + 1}/${b.pins.length}`); next.title = 'Następna przypięta'; next.onclick = () => { b.pin++; drawPins(); }; }
  box.replaceChildren(...[text, next, hide].filter(Boolean));
}
function openPins() { const b = cur(); openPanel({ title: 'Przypięte', symbol: 'pin', load: async () => ({ list: b.pins }) }); }
function ghost(symbol, title, fn) {
  const x = el('button', 'ghost', icon(symbol));
  x.type = 'button';
  x.title = x.ariaLabel = title;
  x.onclick = fn;
  return x;
}

/** Panel nad czatem z listą wiadomości; czat pod spodem działa dalej. `load(strona)` zwraca `{ list, last }`. */
let panel = null;
function openPanel({ title, symbol, load, controls }) {
  const b = cur(), box = $('hot'), rows = el('div', 'rows'), pages = el('div', 'bar pages');
  const mine = panel = { ...b, rows, msgs: new Map(), source: b, page: 1, last: 1 };
  pages.hidden = true;
  box.replaceChildren(el('div', 'bar head', el('h2', '', icon(symbol), title), controls, ghost('close', 'Wróć do czatu (Esc)', closePanel)), rows, pages);
  box.hidden = false;
  mine.go = async page => {
    const run = mine.run = {};
    mine.page = page;
    box.classList.add('busy');
    try {
      const { list, last = 1 } = await load(page);
      if (panel !== mine || mine.run !== run) return;
      mine.msgs.clear();
      for (const src of list) {
        if (isBlocked(src.nick)) continue;
        // Kopia bez odnośników do elementów, które należą do czatu.
        const m = { ...src, votes: { ...src.votes }, pollEl: null, quote: null, sep: null, mark: null, tools: null };
        mine.msgs.set(m.id, m);
      }
      rows.replaceChildren(...[...mine.msgs.values()].map(m => row(mine, m)));
      for (const m of mine.msgs.values()) addFallbacks(m);
      if (!mine.msgs.size) rows.append(el('p', 'empty', 'Nic tu nie ma'));
      mine.last = last;
      drawPages(mine, pages);
      box.scrollTop = 0;
    } catch (e) {
      if (panel !== mine || mine.run !== run) return;
      const again = el('button', '', 'Spróbuj ponownie');
      again.onclick = () => mine.go(page);
      rows.replaceChildren(el('p', 'empty', `Nie udało się wczytać: ${e.message || e} `, again));
    }
    box.classList.remove('busy');
  };
  mine.go(1);
  drawActive();
}
function drawPages(p, bar) {
  bar.hidden = p.last < 2;
  const to = (label, page, cls = '') => { const x = el('button', cls, ...label); x.disabled = page < 1 || page > p.last || page === p.page; x.onclick = () => p.go(page); return x; };
  bar.replaceChildren(
    to([icon('left'), el('span', 'word', 'Poprzednia')], p.page - 1),
    ...L.pager(p.page, p.last).map(n => (n === null ? el('span', 'gap', '…') : to([String(n)], n, n === p.page ? 'here' : ''))),
    to([el('span', 'word', 'Następna'), icon('right')], p.page + 1));
}
const turnPage = step => { if (panel && panel.page + step >= 1 && panel.page + step <= panel.last) panel.go(panel.page + step); };
function closePanel() { panel = null; $('hot').hidden = true; $('hot').replaceChildren(); $('hot').classList.remove('busy'); drawActive(); }
const drawActive = () => { $('hot-btn').classList.toggle('on', panel?.kind === 'hot'); $('search-btn').classList.toggle('on', panel?.kind === 'search'); };

function openHot() {
  const b = cur();
  if (!b.id) return system(b, 'Parzące wiadomości są dostępne tylko na kanale');
  const range = el('select');
  range.title = 'Zakres czasu';
  for (const h of [3, 6, 12, 24, 48]) range.append(new Option(`${h} ${[3, 24].includes(h) ? 'godziny' : 'godzin'}`, h, false, h === prefs.hotRange));
  range.onchange = () => { prefs.hotRange = +range.value; savePrefs(); panel.go(1); };
  const label = () => (prefs.hotPolls ? 'Ukryj ankiety' : 'Pokaż ankiety'), polls = el('button', 'mini', label());
  polls.onclick = () => { prefs.hotPolls = !prefs.hotPolls; savePrefs(); polls.textContent = label(); panel.go(panel.page); };
  const controls = document.createDocumentFragment();
  controls.append(range, polls);
  openPanel({ title: 'Parzące wiadomości', symbol: 'flame', controls, load: async page => {
    const r = await api(`/channels/${b.id}/messages/hot?range=${prefs.hotRange}&page=${page}`);
    return { list: r.data.map(L.fromHistory).filter(m => prefs.hotPolls || !m.poll), last: r.last_page };
  } });
  panel.kind = 'hot';
  drawActive();
}
$('hot-btn').onclick = () => (panel?.kind === 'hot' ? closePanel() : openHot());

/** Szuka w tym, co jest wczytane w bieżącej rozmowie. */
function openSearch() {
  const b = cur(), q = el('input');
  q.placeholder = 'Tekst lub nick…';
  q.type = 'search';
  let timer;
  q.oninput = () => { clearTimeout(timer); timer = setTimeout(() => panel?.go(1), 120); };
  const per = 30, find = () => {
    const w = key(q.value.trim());
    return w ? [...b.msgs.values()].filter(m => !m.gone && (key(L.plain(m.text)).includes(w) || key(m.nick).includes(w))).reverse() : [];
  };
  openPanel({ title: 'Szukaj', symbol: 'search', controls: q, load: async page => { const all = find(); return { list: all.slice((page - 1) * per, page * per), last: Math.max(1, Math.ceil(all.length / per)) }; } });
  panel.kind = 'search';
  drawActive();
  q.focus();
}
$('search-btn').onclick = () => (panel?.kind === 'search' ? closePanel() : openSearch());

// ---------- Rysowanie wiadomości ----------

const onlyEmotes = toks => toks.length < 16 && toks.some(t => t.type === 'emote') && toks.every(t => !t.spoiler && (t.type === 'emote' || (t.type === 'text' && !t.text.trim())));
function body(b, text, compact) {
  const out = document.createDocumentFragment(), toks = L.tokenize(text, { emotes: b.emotes, regex: b.regex, emoji: EMOJI });
  out.jumbo = !compact && onlyEmotes(toks);
  for (const t of toks) {
    let n;
    if (t.type === 'link') n = compact ? el('span', '', t.url) : link(t.url);
    else if (t.type === 'emote') {
      n = el('img', 'emote');
      n.decoding = 'async';
      n.alt = n.title = t.name;
      n.src = `${STATIC}/emoticons/${encodeURIComponent(t.file)}/2x`;
    } else n = document.createTextNode(t.text);
    const s = t.style;
    if (t.spoiler || s.bold || s.italic || s.under || s.strike || s.mono) {
      n = el('span', t.spoiler ? 'spoiler' : '', n);
      if (s.bold) n.style.fontWeight = '700';
      if (s.italic) n.style.fontStyle = 'italic';
      if (s.under || s.strike) n.style.textDecoration = `${s.under ? 'underline ' : ''}${s.strike ? 'line-through' : ''}`;
      if (s.mono) n.style.fontFamily = 'Consolas, monospace';
      if (t.spoiler) { n.title = 'Spoiler: kliknij, aby odsłonić'; n.addEventListener('click', e => { if (!e.currentTarget.classList.contains('open')) { e.preventDefault(); e.stopPropagation(); e.currentTarget.classList.add('open'); } }); }
    }
    out.append(n);
  }
  return out;
}

const action = t => /^\x01ACTION (.*?)\x01?$/s.exec(t)?.[1];
const clock = t => new Date(t).toLocaleTimeString('pl', { hour: '2-digit', minute: '2-digit' });

function summary(b, p) {
  const f = document.createDocumentFragment();
  if (p.text) f.append(body(b, p.text, true));
  else if (p.poll) f.append(`Ankieta: ${p.poll.question || ''}`);
  else if (p.attachments?.length) f.append(p.attachments.some(a => a.type === 'image') ? '[obrazek]' : '[plik]');
  return f;
}

function cite(b, raw) {
  const m = L.fromHistory(raw);
  const nick = el('strong', '', m.nick);
  nick.dataset.color = m.color || '';
  paint(nick);
  return el('div', 'cite', nick, ': ', summary(b, m));
}

function row(b, m) {
  const r = el('div', 'msg');
  const time = el('time', '', clock(m.time));
  time.title = new Date(m.time).toLocaleString('pl');
  m.el = r;
  m.score = el('span', 'score');
  if (m.type === 'NOTICE') {
    r.classList.add('notice');
    r.append(time, el('span', 'body', body(b, m.text)));
    return r;
  }
  if (m.parent) {
    m.quote = el('button', 'quote', el('strong', '', m.parent.nick), ': ', summary(b, m.parent));
    m.quote.onclick = () => jumpTo(b, m.parent.id);
  }
  const act = action(m.text);
  const badges = el('span', 'badges');
  const modes = m.modes || b.users.get(key(m.nick))?.modes || '';
  for (const x of L.badgesFor({ ...m, modes }, state.badges, b.badges)) {
    const i = el('img');
    i.src = `${STATIC}/badges/${encodeURIComponent(x.file)}/2x`;
    i.title = i.alt = x.title;
    i.onerror = () => i.remove();
    badges.append(i);
  }
  const nick = el('span', 'nick', m.nick);
  nick.dataset.color = m.color || '';
  paint(nick);
  nick.onclick = e => (touch ? userMenu(e, m.nick, m.uid) : insert(`${m.nick}, `));
  nick.oncontextmenu = e => userMenu(e, m.nick, m.uid);
  m.head = el('span', 'head', badges, nick, act ? ' ' : ': ');
  const content = body(b, act ?? m.text);
  m.body = el('span', content.jumbo ? 'body jumbo' : 'body', content);
  if (act) m.body.style.fontStyle = 'italic';
  m.media = el('div', 'media');
  r.append(...[m.quote, time, m.score, m.head, m.body, m.media].filter(Boolean));
  r.onmouseenter = () => { m.tools?.remove(); r.append(m.tools = tools(b, m)); drawScore(m); };
  r.onmouseleave = () => { m.tools?.remove(); m.tools = m.up = m.down = null; };
  mark(m);
  if (m.poll) drawPoll(b, m);
  for (const a of m.attachments) addEmbed(b, m, a);
  for (const e of m.embeds) addEmbed(b, m, e);
  drawScore(m);
  return r;
}

/** Wyróżnia własne wiadomości i zaczepki. */
let wanted = null;
function mark(m) {
  if (!m.head) return;
  const mine = isMe(m.nick);
  m.mention = !mine && (!!wanted?.test(L.plain(m.text)) || isMe(m.parent?.nick));
  m.el.classList.toggle('mine', mine);
  m.el.classList.toggle('mention', m.mention);
}
// Historia przychodzi, zanim serwer potwierdzi nick, więc po zalogowaniu trzeba ją oznaczyć jeszcze raz.
const markAll = () => {
  // Zanim serwer potwierdzi nick, każdy nazywa się „Guest”.
  wanted = L.wordsRegex([state.me === 'Guest' ? '' : state.me, ...prefs.words.split(',')]);
  for (const b of [...state.buffers.values(), panel]) for (const m of b?.msgs.values() || []) mark(m);
};

function addEmbed(b, m, e) {
  const n = renderEmbed(e, raw => cite(b, raw));
  if (!n || !m.media) return;
  // Podgląd serwera zastępuje nasz tymczasowy (chyba że film już gra).
  if (e.url && m.fallback?.has(e.url)) {
    const old = m.fallback.get(e.url);
    if (!old.isConnected || old.querySelector?.('iframe')) return;
    old.replaceWith(n);
    m.fallback.delete(e.url);
  } else m.media.append(n);
}

/** Rozwija znane linki, dla których serwer nie przysłał podglądu. */
function addFallbacks(m) {
  if (!m.media || m.gone) return;
  const have = m.embeds.map(e => e.url).filter(Boolean);
  const same = (a, c) => a === c || (L.mediaFor(a)?.id && L.mediaFor(a).id === L.mediaFor(c)?.id) || a.replace(/\/$/, '') === c.replace(/\/$/, '');
  const urls = [...new Set(L.tokenize(m.text).filter(t => t.type === 'link' && !t.quiet && !t.spoiler).map(t => t.url))].slice(0, 4);
  m.fallback = new Map();
  for (const u of urls) {
    if (have.some(h => same(h, u))) continue;
    const n = renderFallback(u, url => invoke('oembed', { url }));
    if (n) { m.media.append(n); m.fallback.set(u, n); }
  }
}

function drawScore(m) {
  const s = Object.values(m.votes).reduce((a, v) => a + v, 0);
  m.score.hidden = !s;
  m.score.textContent = s;
  m.score.classList.toggle('minus', s < 0);
  m.score.title = Object.entries(m.votes).map(([n, v]) => `${v > 0 ? '+' : '−'} ${n}`).join('\n');
  const mine = Object.entries(m.votes).find(([n]) => isMe(n))?.[1];
  m.up?.classList.toggle('on', mine === 1);
  m.down?.classList.toggle('on', mine === -1);
}

const isMod = b => /[qo]/.test(b?.users.get(key(state.me))?.modes || '') && state.auth !== 'guest';
function ask(text) {
  const d = $('ask');
  $('ask-text').textContent = text;
  d.returnValue = '';
  d.showModal();
  return new Promise(ok => { d.onclose = () => ok(d.returnValue === 'ok'); });
}

function tools(b, m) {
  const t = el('div', 'tools');
  const add = (symbol, title, fn) => { const x = ghost(symbol, title, fn); t.append(x); return x; };
  const vote = v => needLogin() || send(`PRIVMSG ${b.name} :.votemessage ${m.votes[Object.keys(m.votes).find(isMe)] === v ? 0 : v} ${m.id}`);
  if (b.channel && !isMe(m.nick)) {
    m.up = add('plus', 'Plus', () => vote(1));
    m.down = add('minus', 'Minus', () => vote(-1));
  }
  add('reply', 'Odpowiedz', () => { if (needLogin()) return; if (panel) closePanel(); setReply(m); });
  if (b.source?.msgs.has(m.id)) add('goto', 'Pokaż w czacie', () => { closePanel(); jumpTo(b.source, m.id); });
  if (b.channel && isMod(b)) add('pin', 'Przypnij lub odepnij', async () => await ask('Przypiąć lub odpiąć tę wiadomość?') && send(`PRIVMSG ${b.name} :.pinmessage ${m.id}`));
  if (isMe(m.nick) || (b.channel && isMod(b))) add('trash', 'Usuń wiadomość', async () => (isMe(m.nick) || await ask(`Usunąć wiadomość użytkownika ${m.nick}?`)) && send(`PRIVMSG ${b.name} :.removemessage ${m.id}`));
  return t;
}

function drawPoll(b, m) {
  const p = m.poll, end = L.closesAt(p.closes_at), closed = end !== null && end <= Date.now();
  const mine = p.options?.some(o => o.is_selected);
  const box = el('div', 'poll', el('h4', '', el('span', '', body(b, p.question || 'Ankieta', true)), el('span', 'count', `${closed ? 'zakończona, ' : ''}głosów: ${p.total_votes ?? 0}`)));
  const total = Math.max(1, (p.options || []).reduce((s, o) => s + (o.votes || 0), 0));
  let pick = null;
  const btn = el('button', '', 'Zagłosuj');
  btn.disabled = true;
  for (const o of p.options || []) {
    const known = typeof o.votes === 'number', pct = known ? Math.round(o.votes / total * 100) : 0;
    const bar = el('i');
    bar.style.width = `${pct}%`;
    const radio = el('input');
    Object.assign(radio, { type: 'radio', name: `poll-${m.id}`, checked: !!o.is_selected, disabled: closed || mine });
    radio.onchange = () => { pick = o.id; btn.disabled = false; };
    box.append(el('label', o.is_selected ? 'mine' : '', bar, radio, el('span', '', body(b, o.label || '', true)), el('span', 'n', known ? `${pct}% (${o.votes})` : 'wynik po głosie')));
  }
  btn.onclick = () => {
    if (needLogin()) return;
    btn.disabled = true;
    btn.textContent = 'Wysyłam głos…';
    send(`PRIVMSG ${b.name} :.pollvote ${pick} ${m.id}`);
    // Serwer przemilcza odmowę, więc po chwili przywracamy przycisk.
    setTimeout(() => { if (btn.isConnected) { btn.textContent = 'Serwer nie przyjął głosu, spróbuj ponownie'; btn.disabled = false; } }, 5000);
  };
  if (!closed && !mine) box.append(btn);
  if (m.pollEl) m.pollEl.replaceWith(box); else m.media.before(box);
  m.pollEl = box;
}

function addMessage(b, m, old, keepAll) {
  const had = b.msgs.get(m.id);
  if (had) {
    // Po ponownym połączeniu historia uzupełnia to, co już widać.
    had.votes = m.votes;
    if (had.type !== 'NOTICE') drawScore(had);
    for (const e of m.embeds) if (!had.embeds.some(x => x.url === e.url)) { had.embeds.push(e); addEmbed(b, had, e); }
    if (m.poll && had.poll) { had.poll = m.poll; drawPoll(b, had); }
    return;
  }
  if (m.color) state.colors.set(key(m.nick), m.color);
  const r = row(b, m);
  r.hidden = isBlocked(m.nick);
  const last = b.last;
  if (!last || last.time <= m.time) {
    b.msgs.set(m.id, m);
    b.last = m;
    b.rows.append(r);
    group(last, m, last && last.id === b.seen && !isMe(m.nick));
    if (m.sep?.classList.contains('fresh')) b.fresh = m;
    if (!old) r.classList.add('new');
  } else {
    const list = [...b.msgs.values()];
    const i = list.findIndex(x => x.time > m.time);
    list[i].el.before(r);
    list.splice(i, 0, m);
    b.msgs = new Map(list.map(x => [x.id, x]));
  }
  if (old) addFallbacks(m); else setTimeout(() => addFallbacks(m), 3000);
  if (!keepAll && b.stick) while (b.msgs.size > MAX_ROWS) { const [id, x] = b.msgs.entries().next().value; x.sep?.remove(); x.el.remove(); b.msgs.delete(id); }
  if (old || isMe(m.nick) || r.hidden) return;
  const hit = m.mention || !b.channel;
  if (b.key !== state.active || !document.hasFocus()) { b.unread++; b.hit ||= hit; drawBuffers(); }
  else if (!b.stick) b.unread++;
  if (b === cur()) drawJump();
  if (hit) { if (prefs.sound) beep(); if (!document.hasFocus()) invoke('attention', { title: m.nick, text: L.plain(m.text) || 'Nowa wiadomość', toast: prefs.notify }); }
}

/** Kolejna wiadomość tej samej osoby dostaje „›” zamiast nicka. */
function group(prev, m, fresh) {
  const day = prev && new Date(prev.time).toDateString() !== new Date(m.time).toDateString();
  if (day || fresh || !m.sep?.classList.contains('fresh')) {
    m.sep?.remove();
    m.sep = fresh || day ? el('div', fresh ? 'sep fresh' : 'sep', fresh ? 'nowe' : new Date(m.time).toLocaleDateString('pl', { weekday: 'long', day: 'numeric', month: 'long' })) : null;
    if (m.sep) m.el.before(m.sep);
  }
  if (!m.head) return;
  const cont = !!prev?.head && prev.nick === m.nick && !m.parent && !m.sep && m.time - prev.time < 300000;
  m.head.hidden = cont;
  m.mark?.remove();
  if (cont) { m.mark = el('span', 'cont-mark', '› '); m.head.after(m.mark); }
}
function regroup(b) { let p = null; for (const m of b.msgs.values()) { group(p, m); if (!m.el.hidden) p = m; } }

function systemRow(text, error) {
  return el('div', `msg system${error ? ' error' : ''}`, el('time', '', clock(Date.now())), text);
}
function system(b, text, error) { (b || cur())?.rows.append(systemRow(text, error)); }

function jumpTo(b, id) {
  const m = b.msgs.get(id);
  if (!m) return system(b, 'Tej wiadomości nie ma już w oknie');
  b.stick = false;
  m.el.scrollIntoView({ block: 'center' });
  m.el.classList.remove('new');
  m.el.classList.add('flash');
  setTimeout(() => m.el.classList.remove('flash'), 1600);
}

function removeMessage(b, id, by) {
  if (b.pins.some(x => x.id === id)) { b.pins = b.pins.filter(x => x.id !== id); if (b === cur()) drawPins(); }
  const m = b.msgs.get(id);
  if (!m) return;
  m.gone = true;
  if (!by) { m.sep?.remove(); m.el.remove(); b.msgs.delete(id); if (b.last === m) b.last = [...b.msgs.values()].at(-1) || null; regroup(b); }
  else {
    m.el.classList.add('gone');
    m.body.textContent = `<usunięta przez ${by}>`;
    m.media.replaceChildren();
    m.pollEl?.remove();
  }
  for (const x of b.msgs.values()) if (x.parent?.id === id && x.quote) x.quote.textContent = '[usunięta wiadomość]';
}

let audio;
function beep() {
  audio ||= new AudioContext();
  const o = audio.createOscillator(), g = audio.createGain(), t = audio.currentTime;
  o.frequency.value = 880;
  g.gain.setValueAtTime(0.12, t);
  g.gain.exponentialRampToValueAtTime(0.001, t + 0.18);
  o.connect(g).connect(audio.destination);
  o.start(t);
  o.stop(t + 0.2);
}

// ---------- Lista osób ----------

let usersTimer;
const usersSoon = () => { usersTimer ||= setTimeout(() => { usersTimer = null; drawUsers(); }, 250); };
function drawUsers() {
  const b = cur(), side = $('users'), all = [...(b?.users.values() || [])].filter(u => key(u.nick) !== 'guest');
  $('count').textContent = all.length;
  // Ukrytej listy nie układamy.
  if (narrow.matches ? !document.body.classList.contains('users-open') : !prefs.users) return;
  all.sort((x, y) => byNick(x.nick, y.nick));
  const out = document.createDocumentFragment();
  const rankOf = u => [...'qohv'].find(m => u.modes.includes(m)) || '';
  for (const [r, label] of RANKS) {
    const part = all.filter(u => rankOf(u) === r);
    if (!part.length) continue;
    out.append(el('h3', '', `${label} · ${part.length}`));
    for (const u of part) {
      const file = state.badges.find(x => x.mode === r)?.file;
      const icon = file && r ? el('img') : null;
      if (icon) { icon.src = `${STATIC}/badges/${file}/1x`; icon.width = icon.height = 16; icon.alt = ''; }
      const btn = el('button', '', icon, el('span', 'name', u.nick));
      const color = state.colors.get(key(u.nick));
      if (color) { btn.lastChild.dataset.color = color; paint(btn.lastChild); }
      btn.onclick = e => (touch ? userMenu(e, u.nick, u.uid) : insert(`${u.nick}, `));
      btn.ondblclick = () => openQuery(u.nick, u.uid);
      btn.oncontextmenu = e => userMenu(e, u.nick, u.uid);
      out.append(btn);
    }
  }
  side.replaceChildren(out);
}

function openQuery(nick, uid) {
  if (needLogin() || isMe(nick)) return;
  activate(buffer(nick, uid).key);
}

function userMenu(e, nick, uid) {
  menu(e, [
    ['Wspomnij', () => insert(`${nick}, `)],
    ['Napisz prywatnie', () => openQuery(nick, uid)],
    ...(isBlocked(nick)
      ? [['Przestań ignorować', () => needLogin() || send(`UNBLOCK ${nick}`)]]
      : [['Ignoruj na dobę', () => needLogin() || send(`BLOCK ${nick} 86400`)], ['Ignoruj na stałe', () => needLogin() || send(`BLOCK ${nick}`)]]),
    ...(cur().channel && isMod(cur()) && !isMe(nick) ? [
      ...[['10 minut', 600], ['godzinę', 3600], ['dobę', 86400]].map(([l, s]) => [`Wycisz na ${l}`, () => moderate(`mute ${nick} ${s}`, `Wyciszyć ${nick} na ${l}?`)]),
      ['Zbanuj', () => moderate(`ban ${nick}`, `Zbanować ${nick} na stałe?`)],
      ['Odbanuj', () => moderate(`unban ${nick}`, `Odbanować ${nick}?`)],
    ] : []),
  ]);
}

async function moderate(cmd, question) { const b = cur(); if (await ask(question)) send(`PRIVMSG ${b.name} :.${cmd}`); }

function menu(e, items) {
  e.preventDefault();
  // Inaczej to samo kliknięcie od razu by je zamknęło.
  e.stopPropagation();
  const m = $('menu');
  m.replaceChildren(...items.map(([t, fn]) => { const x = el('button', '', t); x.onclick = () => { m.hidden = true; toggleSide(); fn(); }; return x; }));
  m.hidden = false;
  m.style.left = `${Math.min(e.clientX, innerWidth - m.offsetWidth - 4)}px`;
  m.style.top = `${Math.min(e.clientY, innerHeight - m.offsetHeight - 4)}px`;
}

function refreshBlocked() { for (const b of state.buffers.values()) { for (const m of b.msgs.values()) m.el.hidden = isBlocked(m.nick); regroup(b); } }

// ---------- Zdarzenia z IRC ----------

const PREFIX = { '~': 'q', '@': 'o', '%': 'h', '+': 'v' };

function onLine(l) {
  const p = l.params, t = l.tags, b = p[0] && state.buffers.get(key(p[0]));
  if (t.batch && state.batches.has(t.batch) && (l.cmd === 'PRIVMSG' || l.cmd === 'NOTICE')) {
    const x = state.batches.get(t.batch);
    x.text += (x.text === null || !x.any || 'multiline-concat' in t ? '' : '\n') + (p[1] || '');
    x.any = true;
    return;
  }
  switch (l.cmd) {
    case '001': state.me = p[0]; markAll(); break;
    case 'NICK': {
      const old = l.nick, nick = p[0];
      if (key(old) === key(state.me) || (old === 'Guest' && state.me === 'Guest' && state.auth !== 'guest')) {
        state.me = nick;
        markAll();
        drawComposer();
        status();
      }
      for (const x of state.buffers.values()) { const u = x.users.get(key(old)); if (u && key(old) !== 'guest') { x.users.delete(key(old)); x.users.set(key(nick), { ...u, nick }); } }
      usersSoon();
      break;
    }
    case 'BATCH':
      if (p[0][0] === '+' && p[1] === 'multiline') state.batches.set(p[0].slice(1), { l: { ...l, cmd: 'PRIVMSG' }, target: p[2], text: '', any: false });
      else if (p[0][0] === '-') {
        const x = state.batches.get(p[0].slice(1));
        state.batches.delete(p[0].slice(1));
        if (x) onMessage(x.l, x.target, x.text);
      }
      break;
    case 'PRIVMSG': onMessage(l, p[0], p[1] || ''); break;
    case 'NOTICE': {
      const i = L.parseJson(t['poorchat.net/i18n']);
      const text = p.at(-1) || (i ? `${i.name} ${Object.values(i.values || {}).join(' ')}` : '');
      if (/correctly logged in/i.test(text)) break;
      if (b) addMessage(b, L.fromIrc(l, text)); else system(cur(), text);
      break;
    }
    case '353': {
      const x = state.buffers.get(key(p[2]));
      if (!x) break;
      for (const w of p[3].split(' ').filter(Boolean)) {
        const [, pre, nick] = /^([~@%+]*)(.*)$/.exec(w);
        x.users.set(key(nick), { ...x.users.get(key(nick)), nick, modes: [...pre].map(c => PREFIX[c]).join('') });
      }
      if (x === cur()) usersSoon();
      break;
    }
    case 'JOIN':
      if (!b) break;
      b.users.set(key(l.nick), { nick: l.nick, modes: '', uid: +t['poorchat.net/user-id'] || null });
      if (prefs.joins && l.nick !== 'Guest') system(b, `${l.nick} wchodzi`);
      if (b === cur()) usersSoon();
      break;
    case 'PART':
    case 'QUIT':
      for (const x of l.cmd === 'QUIT' ? state.buffers.values() : [b]) {
        if (!x?.users.delete(key(l.nick))) continue;
        if (prefs.joins && l.nick !== 'Guest') system(x, `${l.nick} wychodzi`);
      }
      usersSoon();
      break;
    case 'KICK': b?.users.delete(key(p[1])); if (b) system(b, `${p[1]} wyrzucony przez ${l.nick}: ${p[2] || ''}`); usersSoon(); break;
    case 'MODE': {
      if (!b) break;
      let on = true, i = 2;
      for (const c of p[1] || '') {
        if (c === '+' || c === '-') on = c === '+';
        else if ('qohv'.includes(c)) {
          const u = b.users.get(key(p[i++] || ''));
          if (u) u.modes = on ? u.modes + (u.modes.includes(c) ? '' : c) : u.modes.replace(c, '');
        }
      }
      if (b === cur()) usersSoon();
      break;
    }
    case 'EMBED': {
      const m = b?.msgs.get(t.msgid), e = L.parseJson(p.at(-1));
      if (m && e) { m.embeds.push(e); addEmbed(b, m, e); }
      break;
    }
    case 'ATTACHMENT': {
      const m = b?.msgs.get(t.msgid), e = L.parseJson(p.at(-1));
      if (m && e) { m.attachments.push(e); addEmbed(b, m, e); }
      break;
    }
    case 'VOTEMESSAGE': {
      const v = L.parseJson(t['poorchat.net/vote']);
      if (!v?.user_name) break;
      for (const m of [b?.msgs.get(p[1]), panel?.msgs.get(p[1])]) {
        if (!m?.score || m.type === 'NOTICE') continue;
        if (v.vote) m.votes[v.user_name] = v.vote; else delete m.votes[v.user_name];
        drawScore(m);
      }
      break;
    }
    case 'POLLSTATE': {
      const s = L.parseJson(p.at(-1));
      for (const m of [b?.msgs.get(p[1]), panel?.msgs.get(p[1])]) if (m?.media && s) { m.poll = { ...m.poll, ...s }; drawPoll(b, m); }
      break;
    }
    case 'CLEARMESSAGE': if (b) removeMessage(b, p[1], L.parseJson(t['poorchat.net/clear'])?.creator_name); break;
    case 'CLEAR': if (b) for (const m of [...b.msgs.values()]) if (m.body && key(m.nick) === key(p[1] || '')) removeMessage(b, m.id, 'moderatora'); break;
    case 'PINMESSAGE': {
      if (!b) break;
      const m = p[1] === 'pin' && L.parseJson(p[3]);
      b.pins = b.pins.filter(x => x.id !== p[2]);
      if (m) { b.pins.unshift(L.fromHistory(m)); b.pin = 0; }
      if (b === cur()) drawPins();
      break;
    }
    case 'EMOTICON': {
      const e = L.parseJson(p.at(-1));
      if (b && e?.file) setEmotes(b, [...b.ownEmotes.filter(x => x.file !== e.file), ...(p[1] === 'remove' ? [] : [e])]);
      break;
    }
    case 'BLOCKS':
      state.blocked = new Map(L.parseJson(p.at(-1), []).map(x => [key(x.name), L.closesAt(x.expires_at)]));
      refreshBlocked();
      break;
    case 'BLOCK':
    case 'UNBLOCK': {
      const x = L.parseJson(p.at(-1)), name = x?.name || p[0];
      if (!name) break;
      if (l.cmd === 'BLOCK') state.blocked.set(key(name), L.closesAt(x?.expires_at)); else state.blocked.delete(key(name));
      refreshBlocked();
      break;
    }
    case 'BAN': {
      const x = L.parseJson(p.at(-1));
      if (b) system(b, !x ? 'Blokada pisania zdjęta' : x.ttl ? `Nie możesz pisać przez ${x.ttl} s` : 'Masz bana na tym kanale', !!x);
      break;
    }
    case '403': case '404': case '421': case '471': case '473': case '474': case '482': case 'FAIL':
      // Brak uprawnień do trybów i podobne odpowiedzi techniczne nie są ciekawe, reszta tak.
      if (l.cmd !== '421' && l.cmd !== '482') system(state.buffers.get(key(p[1] || '')) || cur(), p.at(-1), true);
      break;
  }
}

function onMessage(l, target, text) {
  if (l.tags.label) { clearTimeout(state.sent.get(l.tags.label)); state.sent.delete(l.tags.label); }
  if (key(target) === 'poorchat' || (isMe(l.nick) && /^\.(pollvote|votemessage|removemessage|pinmessage|mute|ban|unban) /.test(text))) return;
  const channel = /^[#&]/.test(target);
  if (!channel && isBlocked(l.nick)) return;
  const b = channel ? state.buffers.get(key(target)) : isMe(l.nick) ? buffer(target) : buffer(l.nick, +l.tags['poorchat.net/user-id'] || null);
  if (b) addMessage(b, L.fromIrc(l, text));
}

// ---------- Pisanie ----------

const input = $('input');
function needLogin() {
  if (state.auth !== 'guest') return false;
  openLogin();
  return true;
}
function drawComposer() {
  const guest = state.auth === 'guest';
  input.placeholder = guest ? 'Zaloguj się, żeby pisać' : `Napisz na ${cur()?.name || ''}`;
  grow();
  $('login-btn').hidden = !guest;
  $('logout').hidden = guest;
}
function grow() { input.style.height = 'auto'; input.style.height = `${input.scrollHeight + 2}px`; }
addEventListener('resize', grow);
function insert(text) {
  const [s, e] = [input.selectionStart, input.selectionEnd];
  const pad = s > 0 && !/\s$/.test(input.value.slice(0, s)) ? ' ' : '';
  input.setRangeText(pad + text, s, e, 'end');
  input.focus();
  grow();
}
function toggleSide(which) {
  for (const c of ['nav-open', 'users-open']) document.body.classList.toggle(c, c === which && !document.body.classList.contains(c));
  if (which === 'users-open') drawUsers();
}
function setReply(m) {
  state.reply = m;
  $('reply').hidden = !m;
  if (m) { $('reply-text').replaceChildren('Odpowiadasz: ', el('strong', '', m.nick), ': ', summary(cur(), m)); input.focus(); }
}

async function submit() {
  const b = cur(), text = input.value.replace(/\r/g, '').trim();
  if (!b || (!text && !state.files.length)) return;
  if (text[0] === '/' && text[1] !== '/') { if (command(text)) { input.value = ''; grow(); } return; }
  if (needLogin()) return;
  if (!state.ready) return system(b, 'Brak połączenia, wiadomość została w polu', true);
  const label = rid(), tags = { label, '+reply': state.reply?.id };
  if (state.files.length) {
    if (!b.id) return system(b, 'Pliki można wysyłać tylko na kanał', true);
    $('send').disabled = true;
    input.placeholder = 'Wysyłam plik…';
    try {
      const done = [];
      for (const f of state.files) {
        done.push(await invoke('upload', new Uint8Array(await f.arrayBuffer()), { headers: { 'x-channel': String(b.id), 'x-name': encodeURIComponent(f.name), 'x-mime': encodeURIComponent(f.type || 'application/octet-stream') } }));
      }
      tags['+attachments'] = JSON.stringify(done);
    } catch (e) { return system(b, `Plik nie został wysłany: ${e}`, true); }
    finally { $('send').disabled = false; drawComposer(); }
  }
  try {
    for (const line of L.buildMessage(b.name, text.replace(/^\/\//, '/'), tags, rid())) await invoke('irc_send', { line });
  } catch (e) { return system(b, String(e), true); }
  state.sent.set(label, setTimeout(() => { state.sent.delete(label); system(b, 'Serwer nie potwierdził ostatniej wiadomości', true); }, 8000));
  b.sent = text;
  setFiles([]);
  // W trakcie wysyłania pliku można już pisać coś nowego albo być na innym kanale.
  if (cur() !== b) b.draft = '';
  else if (input.value.trim() === text) { input.value = ''; setReply(null); }
  grow();
  b.stick = true;
  b.log.scrollTop = b.log.scrollHeight;
}

function command(text) {
  const [, name, arg] = /^\/(\S*)\s*([\s\S]*)$/.exec(text), b = cur();
  switch (name.toLowerCase()) {
    case 'join': case 'j': join(arg); break;
    case 'part': case 'leave': closeBuffer(b); break;
    case 'me': if (!needLogin() && arg) send(`PRIVMSG ${b.name} :\x01ACTION ${arg.replace(/\n/g, ' ')}\x01`); break;
    case 'msg': case 'query': {
      const [, nick, body] = /^(\S*)\s*([\s\S]*)$/.exec(arg);
      if (key(nick) === 'poorchat') { system(b, 'Do logowania użyj przycisku „Zaloguj się”', true); break; }
      if (nick && !needLogin()) { openQuery(nick); if (body) send(`PRIVMSG ${nick} :${body.replace(/\n/g, ' ')}`); }
      break;
    }
    case 'login': openLogin(); break;
    case 'logout': invoke('logout').then(afterAuth); break;
    case 'ignore': if (arg && !needLogin()) send(`BLOCK ${arg.split(/\s/)[0]}`); break;
    case 'unignore': if (arg && !needLogin()) send(`UNBLOCK ${arg.split(/\s/)[0]}`); break;
    case 'clear': b.msgs.clear(); b.last = null; b.rows.replaceChildren(); break;
    case 'szukaj': case 'find': openSearch(); break;
    case 'hot': $('hot-btn').click(); break;
    case 'przypiete': case 'przypięte': openPins(); break;
    case 'help': system(b, 'Komendy: /hot, /szukaj, /przypiete, /join #kanał, /part, /me, /msg nick tekst, /ignore nick, /unignore nick, /clear, /login, /logout'); break;
    default: system(b, `Nie znam komendy /${name}. Wpisz /help. Tekst zaczynający się od „/” wyślesz jako „//tekst”.`, true); return false;
  }
  return true;
}

// Podpowiedzi pod Tab: nicki i emotki.
let comp = null;
function complete(step) {
  if (!comp) {
    const at = input.selectionStart, word = /\S*$/.exec(input.value.slice(0, at))[0];
    if (!word) return;
    const q = key(word.replace(/^@/, '')), b = cur();
    const hits = (list, get) => list.filter(x => key(get(x)).startsWith(q));
    const nicks = hits([...b.users.values()], u => u.nick).map(u => ({ text: u.nick + (at === word.length ? ', ' : ' '), label: u.nick }));
    const emotes = hits([...b.emotes.keys()], n => n).map(n => ({ text: `${n} `, label: n, file: b.emotes.get(n) }));
    const items = [...nicks, ...emotes].slice(0, 8);
    if (!items.length) return;
    comp = { items, i: -1, start: at - word.length, end: at };
  }
  comp.i = (comp.i + step + comp.items.length) % comp.items.length;
  const it = comp.items[comp.i];
  input.setRangeText(it.text, comp.start, comp.end, 'end');
  comp.end = comp.start + it.text.length;
  $('complete').hidden = comp.items.length < 2;
  $('complete').replaceChildren(...comp.items.map((x, i) => {
    const img = x.file ? el('img') : null;
    if (img) img.src = `${STATIC}/emoticons/${encodeURIComponent(x.file)}/1x`;
    return el('button', i === comp.i ? 'on' : '', img, x.label);
  }));
}
const endComplete = () => { comp = null; $('complete').hidden = true; };

input.onkeydown = e => {
  if (e.key === 'Tab') { e.preventDefault(); complete(e.shiftKey ? -1 : 1); return; }
  if (e.key !== 'Shift') endComplete();
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); if (!$('send').disabled) submit(); }
  else if (e.key === 'ArrowUp' && !input.value && cur().sent) { e.preventDefault(); insert(cur().sent); }
  else if (e.key === 'PageUp' || e.key === 'PageDown') { e.preventDefault(); cur().log.scrollBy(0, (e.key === 'PageUp' ? -0.8 : 0.8) * cur().log.clientHeight); }
};
input.oninput = grow;
$('composer').onsubmit = e => { e.preventDefault(); submit(); };
$('reply-x').onclick = () => setReply(null);
$('jump').onclick = () => { const b = cur(); b.stick = true; b.log.scrollTop = b.log.scrollHeight; };

function setFiles(list) {
  state.files = list.slice(0, 3);
  if (list.length > 3) system(cur(), 'Naraz można wysłać najwyżej 3 pliki', true);
  $('files').hidden = !state.files.length;
  $('files').replaceChildren(...state.files.map((f, i) => {
    const x = ghost('close', 'Usuń plik', () => setFiles(state.files.filter((_, j) => j !== i)));
    const img = f.type.startsWith('image/') ? el('img') : null;
    if (img) { img.src = URL.createObjectURL(f); img.onload = () => URL.revokeObjectURL(img.src); }
    return el('figure', '', img, `${f.name} (${fileSize(f.size)})`, x);
  }));
  if (state.files.length) input.focus();
}
const addFiles = fs => { if (fs.length && !needLogin()) setFiles([...state.files, ...fs]); };
$('attach').onclick = () => needLogin() || $('file').click();
$('file').onchange = e => { addFiles([...e.target.files]); e.target.value = ''; };
addEventListener('paste', e => { const f = [...(e.clipboardData?.files || [])]; if (f.length) { e.preventDefault(); addFiles(f); } });
addEventListener('dragover', e => e.preventDefault());
addEventListener('drop', e => { e.preventDefault(); addFiles([...e.dataTransfer.files]); });

function drawPicker() {
  const q = key($('picker-q').value), b = cur();
  b.names ||= [...b.emotes.keys()].sort(byNick);
  const button = n => {
    const i = el('img');
    i.loading = 'lazy';
    i.alt = n;
    i.src = `${STATIC}/emoticons/${encodeURIComponent(b.emotes.get(n))}/2x`;
    const x = el('button', '', i);
    x.type = 'button';
    x.title = n;
    x.onclick = () => { insert(`${n} `); prefs.recent = [n, ...prefs.recent.filter(o => o !== n)].slice(0, 16); savePrefs(); };
    return x;
  };
  const recent = q ? [] : prefs.recent.filter(n => b.emotes.has(n));
  $('picker-list').replaceChildren(...recent.length ? [el('h4', '', 'Ostatnio używane'), ...recent.map(button), el('h4', '', 'Wszystkie')] : [], ...b.names.filter(n => key(n).includes(q)).map(button));
}
$('emote-btn').onclick = () => { const p = $('picker'); p.hidden = !p.hidden; if (!p.hidden) { $('picker-q').value = ''; drawPicker(); if (!touch) $('picker-q').focus(); } };
$('picker-q').oninput = drawPicker;

// ---------- Skróty i wstecz ----------

/** Zamyka to, co jest na wierzchu. Tego samego używa Esc i przycisk „wstecz” w Androidzie. */
function closeTop() {
  const side = ['nav-open', 'users-open'].some(c => document.body.classList.contains(c));
  const dialog = [...document.querySelectorAll('dialog[open]')].at(-1);
  if (dialog) dialog.close();
  else if (!$('menu').hidden) $('menu').hidden = true;
  else if (!$('picker').hidden) $('picker').hidden = true;
  else if (side) toggleSide();
  else if (state.reply) setReply(null);
  else if (panel) closePanel();
  else return false;
  return true;
}
window.zabancernikBack = closeTop;
addEventListener('wheel', e => {
  if (!e.ctrlKey) return;
  e.preventDefault();
  setSize(+prefs.size - Math.sign(e.deltaY));
}, { passive: false });
let pinch = null;
const spread = t => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
addEventListener('touchstart', e => { pinch = e.touches.length === 2 ? { from: spread(e.touches), size: +prefs.size } : null; }, { passive: true });
addEventListener('touchmove', e => {
  if (!pinch || e.touches.length !== 2) return;
  const px = pinch.size * spread(e.touches) / pinch.from;
  if (Math.abs(px - prefs.size) >= 1) setSize(px);
}, { passive: true });
addEventListener('touchend', () => { pinch = null; });
addEventListener('keydown', e => {
  if (document.querySelector('dialog[open]')) return;
  const k = e.key.toLowerCase(), typing = e.target.matches?.('input, textarea, select') && e.target.value;
  if (e.key === 'Escape') { if (closeTop() && !touch) input.focus(); }
  else if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && (k === 'f' || k === 't')) { e.preventDefault(); $(k === 'f' ? 'search-btn' : 'hot-btn').click(); }
  else if ((e.ctrlKey || e.metaKey) && !e.altKey && '=+-0'.includes(e.key)) { e.preventDefault(); setSize(e.key === '0' ? TEXT_SIZE : +prefs.size + (e.key === '-' ? -1 : 1)); }
  else if (panel && !typing && !e.altKey && !e.ctrlKey && e.key === 'ArrowLeft') turnPage(-1);
  else if (panel && !typing && !e.altKey && !e.ctrlKey && e.key === 'ArrowRight') turnPage(1);
});

// ---------- Tworzenie ankiety ----------

$('p-opts').append(...[1, 2, 3, 4, 5, 6].map(i => { const x = el('input'); x.maxLength = 100; return el('label', '', `Opcja ${i}`, x); }));
$('poll-btn').onclick = () => {
  if (needLogin()) return;
  if (!cur().channel) return system(cur(), 'Ankiety działają tylko na kanale');
  $('poll-form').reset();
  $('p-err').textContent = '';
  $('poll-dlg').showModal();
};
$('p-cancel').onclick = () => $('poll-dlg').close();
$('poll-form').onsubmit = e => {
  e.preventDefault();
  const question = $('p-q').value.trim(), opts = [...$('p-opts').querySelectorAll('input')].map(i => i.value.trim()).filter(Boolean);
  const err = !question ? 'Wpisz pytanie' : opts.length < 2 ? 'Podaj co najmniej dwie opcje' : new Set(opts).size < opts.length ? 'Opcje muszą się różnić' : '';
  $('p-err').textContent = err;
  if (err) return;
  const poll = { question, options: opts.map(label => ({ label })), results_visibility: $('p-vis').value };
  if ($('p-end').value) poll.closes_at = Math.floor(Date.now() / 1000) + +$('p-end').value;
  send(L.buildMessage(cur().name, '', { label: rid(), '+poll': JSON.stringify(poll) }, rid())[0]);
  $('poll-dlg').close();
};

// ---------- Logowanie ----------

let codeEmail = null;
function openLogin(error = '') {
  codeEmail = null;
  $('step-pass').hidden = false;
  $('step-code').hidden = true;
  $('l-err').textContent = error;
  $('l-irc').hidden = true;
  if (!$('login').open) $('login').showModal();
  $('l-name').focus();
}
$('login-btn').onclick = () => openLogin();
$('l-cancel').onclick = () => $('login').close();
$('login').onclose = () => { $('l-pass').value = $('l-code').value = ''; };
$('login-form').onsubmit = e => { e.preventDefault(); logIn(false); };
$('l-irc').onclick = () => logIn(true);
async function logIn(viaIrc) {
  $('l-ok').disabled = true;
  $('l-err').textContent = '';
  try {
    const r = codeEmail === null
      ? await invoke('login', { name: $('l-name').value, password: $('l-pass').value, viaIrc })
      : await invoke('verify_code', { email: codeEmail, code: $('l-code').value });
    if (r.status === 'code') {
      codeEmail = r.email;
      $('step-pass').hidden = true;
      $('step-code').hidden = false;
      $('l-code').focus();
    } else {
      $('login').close();
      if (r.note) system(cur(), r.note);
      await afterAuth();
    }
  } catch (err) { $('l-err').textContent = String(err); $('l-irc').hidden = viaIrc || codeEmail !== null; }
  $('l-ok').disabled = false;
}
$('logout').onclick = async () => { await invoke('logout').catch(e => system(cur(), String(e), true)); $('settings').close(); afterAuth(); };
async function afterAuth() {
  state.auth = await invoke('auth_kind');
  for (const b of state.buffers.values()) b.older = true;
  if (state.auth === 'guest') state.blocked.clear();
  markAll();
  drawComposer();
}

// ---------- Start ----------

const status = text => { $('status').textContent = text ?? (state.auth === 'guest' ? 'czytasz jako gość' : state.me === 'Guest' ? 'loguję…' : `zalogowano: ${state.me}`); };
/** Odznaki i emotki wspólne dla wszystkich kanałów. */
async function loadGlobals() {
  const [badges, emotes] = await Promise.allSettled([api('/badges'), api('/emoticons')]);
  state.badges = badges.value || state.badges;
  state.emotes = emotes.value || state.emotes;
  for (const b of state.buffers.values()) setEmotes(b, b.ownEmotes);
}
let loginTimer;
async function onState({ state: s, detail }) {
  $('dot').className = `dot ${s}`;
  document.body.classList.toggle('off', s !== 'ready');
  state.ready = s === 'ready';
  clearTimeout(loginTimer);
  if (s === 'connecting') status('łączę…');
  else if (s === 'disconnected') status(`rozłączono: ${detail}`);
  else {
    status();
    state.batches.clear();
    for (const b of state.buffers.values()) b.users.clear();
    // Aplikacja mogła wystartować bez sieci, a wiadomości rysują się od razu z emotkami.
    if (!state.emotes.length || !state.badges.length) await loadGlobals();
    for (const b of [...state.buffers.values()]) if (b.channel) enter(b);
    // Serwer nie odpowiada na zły token ani hasło, więc cisza oznacza nieudane logowanie.
    if (state.auth !== 'guest') loginTimer = setTimeout(() => {
      if (state.me !== 'Guest') return;
      if (state.auth === 'password') invoke('logout').then(afterAuth).then(() => openLogin('Czat nie przyjął tego loginu i hasła'));
      else { status('nie udało się zalogować'); system(cur(), 'Serwer czatu nie przyjął logowania. Wyloguj się w ustawieniach i zaloguj ponownie.', true); }
    }, 10000);
  }
}

document.addEventListener('click', e => {
  if (!e.target.closest('#menu')) $('menu').hidden = true;
  if (!e.target.closest('#picker, #emote-btn, #composer')) $('picker').hidden = true;
  const a = e.target.closest('a[href]');
  if (a) { e.preventDefault(); invoke('open_url', { url: a.href }).catch(err => system(cur(), String(err), true)); }
});
document.addEventListener('auxclick', e => { if (e.target.closest('a[href]')) e.preventDefault(); });
addEventListener('focus', () => { const b = cur(); if (b?.unread && b.stick) { b.unread = 0; b.hit = false; drawBuffers(); } });
addEventListener('blur', () => markSeen(cur()));
// Telefon usypia aplikację w tle; po powrocie sprawdzamy, czy połączenie żyje.
document.addEventListener('visibilitychange', () => { if (!document.hidden) invoke('irc_wake'); });
new ResizeObserver(([x]) => $('chat').style.setProperty('--dock', `${x.borderBoxSize[0].blockSize}px`)).observe($('dock'));
$('settings-btn').onclick = () => $('settings').showModal();
$('users-btn').onclick = () => { if (narrow.matches) return toggleSide('users-open'); prefs.users = !prefs.users; savePrefs(); applyPrefs(); drawUsers(); };
$('nav-btn').onclick = () => toggleSide('nav-open');
$('shade').onclick = () => toggleSide();
narrow.onchange = () => { toggleSide(); drawUsers(); };

// Android podaje miejsce zajęte przez pasek stanu i nawigację.
window.zabancernikInsets = (...v) => ['top', 'right', 'bottom', 'left'].forEach((k, i) => document.documentElement.style.setProperty(`--${k}`, `${v[i]}px`));
if (window.ZabancernikAndroid) window.zabancernikInsets(...JSON.parse(window.ZabancernikAndroid.insets()));

fillIcons();
applyPrefs();
bindSettings();
invoke('set_theme', { theme: prefs.theme });
for (const c of prefs.channels) buffer(c);
activate(state.buffers.keys().next().value);
await afterAuth();
await loadGlobals();
await listen('irc', e => { try { onLine(e.payload); } catch (err) { console.error('Błąd obsługi linii', e.payload.cmd, err); } });
await listen('irc-state', e => onState(e.payload));
invoke('irc_start');

// Najwyżej raz na dobę pytamy GitHuba o nowsze wydanie.
if (prefs.updates && Date.now() - prefs.checked > 86400000) {
  prefs.checked = Date.now();
  savePrefs();
  invoke('newer').then(v => {
    if (!v) return;
    // Kolorowy pasek nad rozmową: wiadomość na czacie szybko by uciekła.
    const bar = $('update'), whats = link(v[1], touch ? 'Pobierz z GitHuba' : 'co nowego');
    bar.replaceChildren(el('strong', '', `Nowa wersja ${v[0]}`), whats);
    if (!touch) {
      const b = el('button', '', 'Zaktualizuj');
      b.onclick = async () => {
        b.disabled = true;
        b.textContent = 'Pobieram…';
        try { await invoke('update'); b.replaceWith(el('span', '', 'Gotowe! Zamknij i otwórz program ponownie.')); whats.remove(); } catch (e) { b.textContent = 'Spróbuj ponownie'; b.disabled = false; system(cur(), String(e), true); }
      };
      whats.before(b);
    }
    bar.append(el('span', 'grow'), ghost('close', 'Ukryj', () => { bar.hidden = true; }));
    bar.hidden = false;
  }).catch(() => {});
}
