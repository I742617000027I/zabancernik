// Ikony liniowe w jednym stylu; kolor biorą z tekstu.
const PATHS = {
  flame: 'M12 3c1 3.5 5.5 5.5 5.5 10.5a5.5 5.5 0 0 1-11 0c0-2 1-3.5 2-4.5.3 1.5 1 2.2 1.8 2.500C10 8.5 10.5 5.5 12 3Z',
  users: 'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM2.5 20c.3-3.5 3-5.5 6.5-5.500s6.2 2 6.5 5.500M16 4.500a3.2 3.2 0 0 1 0 6M18 15c2 .7 3.3 2.4 3.5 5',
  gear: 'M4 7h9M17 7h3M4 12h3M11 12h9M4 17h11M19 17h1M15 5v4M9 10v4M17 15v4',
  search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14ZM16.5 16.5 21 21',
  clip: 'M20 11.5 12 19.500a5 5 0 0 1-7-7l8.5-8.500a3.3 3.3 0 0 1 4.7 4.700L10 17a1.7 1.7 0 0 1-2.4-2.400l7-7',
  poll: 'M5 20v-7M12 20V4M19 20v-11',
  smile: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM8.5 14.500c1.8 2.3 5.2 2.3 7 0M9 9.500v.1M15 9.500v.1',
  send: 'M4 12 20 4l-5 16-3.5-6.500L4 12ZM11.5 13.5 20 4',
  pin: 'M9 4h6l-1 6 3 3v2H7v-2l3-3-1-6ZM12 15v6',
  trash: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
  reply: 'M9 7 4 12l5 5M4 12h9c4 0 6 2 7 6',
  goto: 'M7 17 17 7M9 7h8v8',
  plus: 'M12 5v14M5 12h14',
  minus: 'M5 12h14',
  close: 'M6 6l12 12M18 6 6 18',
  menu: 'M4 7h16M4 12h16M4 17h16',
  down: 'M12 5v14M6 13l6 6 6-6',
  left: 'M14 6l-6 6 6 6',
  right: 'M10 6l6 6-6 6',
};

const NS = 'http://www.w3.org/2000/svg';
export function icon(name) {
  const s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path');
  s.setAttribute('viewBox', '0 0 24 24');
  s.setAttribute('class', 'icon');
  s.setAttribute('aria-hidden', 'true');
  p.setAttribute('d', PATHS[name]);
  s.append(p);
  return s;
}

/** Wstawia ikony w miejsca oznaczone `data-icon` w HTML. */
export const fillIcons = () => document.querySelectorAll('[data-icon]').forEach(n => n.prepend(icon(n.dataset.icon)));
