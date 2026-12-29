// Podglądy: obrazki, GIF-y, filmy, karty linków. Treść z czatu trafia wyłącznie do textContent i atrybutów.
import { mediaFor } from './lib.js';
import { icon } from './icons.js';

export function el(tag, cls, ...kids) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.append(...kids.filter(k => k !== null && k !== undefined && k !== false));
  return e;
}

export const link = (url, text, cls = 'link') => {
  const a = el('a', cls, text ?? url);
  a.href = url;
  a.title = url;
  return a;
};

const webUrl = u => (typeof u === 'string' && /^https:\/\//i.test(u) ? u : null);
const IFRAMES = ['schedule.pancernik.info'];
const MAX_W = 420, MAX_H = 320;

export const fileSize = n => (n > 1048576 ? `${(n / 1048576).toFixed(1)} MB` : n > 1024 ? `${Math.round(n / 1024)} kB` : `${n || 0} B`);

function image(src, original, w, h, name) {
  const img = el('img', 'pic');
  if (w && h) {
    const k = Math.min(1, MAX_W / w, MAX_H / h);
    img.width = Math.round(w * k);
    img.height = Math.round(h * k);
    img.style.setProperty('--w', `${img.width}px`);
  }
  img.loading = 'lazy';
  img.alt = name || 'obrazek';
  img.onclick = () => lightbox(src, original);
  img.onerror = () => img.replaceWith(link(original, `obrazek niedostępny: ${name || original}`, 'broken'));
  img.src = src;
  return img;
}

function lightbox(src, original) {
  const big = el('img');
  big.src = src;
  const d = el('dialog', 'lightbox', big, link(original, 'Otwórz oryginał w przeglądarce'));
  d.onclick = e => { if (e.target.tagName !== 'A') d.close(); };
  d.onclose = () => d.remove();
  document.body.append(d);
  d.showModal();
  d.tabIndex = -1;
  d.focus();
}

function video(src, poster, loop) {
  const v = el('video', 'pic');
  v.controls = !loop;
  v.preload = loop ? 'auto' : 'metadata';
  if (loop) Object.assign(v, { autoplay: true, loop: true, muted: true });
  if (poster) { v.poster = poster; v.preload = 'none'; }
  v.playsInline = true;
  v.onerror = () => v.replaceWith(link(src, 'film niedostępny, otwórz w przeglądarce', 'broken'));
  v.src = src;
  return v;
}

function frame(src, short) {
  const f = el('iframe', short ? 'player short' : 'player');
  f.allow = 'autoplay; fullscreen; encrypted-media; picture-in-picture';
  f.allowFullscreen = true;
  f.referrerPolicy = 'strict-origin-when-cross-origin';
  f.src = src;
  return f;
}

/** Miniatura z przyciskiem; po kliknięciu film gra w tym samym miejscu. */
function player(m, { url, title, thumb }) {
  const box = el('div', 'video-card');
  const head = el('div', 'video-head', el('span', 'provider', m.site), link(url, title || url, 'title'));
  const btn = el('button', m.short ? 'thumb short' : 'thumb', el('span', 'play', '▶'));
  btn.title = 'Odtwórz w czacie';
  if (thumb) {
    const img = el('img');
    img.alt = '';
    img.onerror = () => img.remove();
    img.src = thumb;
    btn.prepend(img);
  }
  btn.onclick = () => {
    const close = el('button', 'mini', '✕ zamknij film');
    const f = frame(m.src, m.short);
    close.onclick = () => { f.replaceWith(btn); close.remove(); };
    btn.replaceWith(f);
    head.append(close);
  };
  box.append(head, btn);
  return box;
}

function card(e) {
  const pic = e.image?.[0], src = webUrl(pic?.signed_url) || webUrl(pic?.url);
  const c = el('div', 'card',
    el('div', 'card-text',
      e.provider && el('div', 'provider', e.provider),
      link(e.url, e.title || e.url, 'title'),
      e.description && el('div', 'desc', e.description)));
  if (/^#[0-9a-f]{3,8}$/i.test(e.color || '')) c.style.borderLeftColor = e.color;
  if (src) {
    const i = el('img', 'card-pic');
    i.alt = '';
    i.loading = 'lazy';
    i.onerror = () => i.remove();
    i.onclick = () => lightbox(src, e.url);
    i.src = src;
    c.append(i);
  }
  return c;
}

/** Osadzenie z serwera albo załącznik (ten sam schemat). */
export function renderEmbed(e, quote) {
  if (!e || typeof e !== 'object') return null;
  const pic = e.image?.[0], src = webUrl(pic?.signed_url) || webUrl(pic?.url);
  const url = e.url || pic?.url || e.video?.[0]?.url;
  if (!/^https?:\/\//i.test(url || '')) return null;
  const known = mediaFor(url);
  if (known?.kind === 'player') return player(known, { url, title: e.title, thumb: src || known.thumb });
  if (/^SPOILER_/.test(e.name || '')) {
    const b = el('button', 'mini', 'Spoiler: pokaż');
    b.onclick = () => b.replaceWith(renderEmbed({ ...e, name: e.name.slice(8) }, quote) || '');
    return b;
  }
  const vid = webUrl(e.video?.[0]?.url);
  if (e.type === 'image') return image(src || url, url, pic?.width, pic?.height, e.name);
  if ((e.type === 'gifv' || e.type === 'video') && (vid || webUrl(url))) return video(vid || url, e.type === 'video' ? src : null, e.type === 'gifv');
  if (e.type === 'audio') { const a = el('audio'); a.controls = true; a.preload = 'none'; a.src = webUrl(e.audio?.[0]?.url) || url; return a; }
  if (e.type === 'file') return el('div', 'file', icon('clip'), ' ', link(url, e.name || url), ` (${fileSize(e.size)})`);
  if (e.type === 'message' && e.message) return quote(e.message);
  if (e.type === 'iframe') {
    const f = webUrl(e.iframe?.[0]?.url);
    if (f && IFRAMES.includes(new URL(f).hostname)) {
      const b = el('button', 'mini', `Pokaż: ${new URL(f).hostname}`);
      b.onclick = () => b.replaceWith(frame(f));
      return b;
    }
  }
  return card({ ...e, url });
}

/** Gdy serwer nie dał podglądu, a sami rozpoznajemy link. */
export function renderFallback(url, oembed) {
  const m = mediaFor(url);
  if (!m) return null;
  if (m.kind === 'image') return image(m.url, url);
  if (m.kind === 'audio') return renderEmbed({ type: 'audio', url: m.url });
  if (m.kind !== 'player') return video(m.url, null, m.kind === 'gifv');
  const slot = el('div', '', player(m, { url, thumb: m.thumb }));
  oembed(url).then(o => {
    if (!slot.querySelector('iframe')) slot.replaceChildren(player(m, { url, title: o.title, thumb: m.thumb || webUrl(o.thumbnail_url) }));
  }).catch(() => {});
  return slot;
}
