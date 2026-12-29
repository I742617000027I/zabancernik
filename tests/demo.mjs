// Zmyślony czat na tym komputerze: do testów i zrzutów ekranu bez łączenia z prawdziwym serwisem.
// Osoby, rozmowy i obrazki są wymyślone. Uruchomienie: node tests/demo.mjs, potem cargo run -p zabancernik --features demo
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';

const STATIC = 'https://static.poorchat.net', ME = 'NocnyTramwaj', CHANNEL = '#pancernik';
const EMOTES = { Smuteczek: 'smuteczek', Ryczy: 'ryczy', Lapka: 'lapka', Smutas: 'smutas', Zalamany: 'zalamany', Kulka: 'kulka', Cwaniak: 'cwaniak', Szok: 'szok', Szef: 'szef', Turlak: 'turlak', Lezka: 'lezka', Profil: 'profil' };
const PEOPLE = {
  WielkiBorsuk: ['q', '#ff7a59', 24], RoboKret: ['o', '#7ed957', 0], ciocia_Halinka: ['o', '#ff66c4', 24], KapitanPierog: ['h', '#ffb300', 12], turbo_slimak: ['h', '#22c3e6', 6],
  Zenon3000: ['v', '#5b8cff', 6], zgubiony_widelec: ['v', '#b388ff', 1], Marchewa64: ['v', '#ff8c1a', 12], NocnyTramwaj: ['v', '#4da3ff', 6], kaktus_w_kapciach: ['v', '#39d98a', 1],
  mgla_nad_rzeka: ['v', '#c0c7d6', 1], PanOgorek: ['', '#8bc34a', 0], LodowkaMarzen: ['', '#f06292', 0], stary_kaloryfer: ['', '#d4a373', 0], trzy_skarpetki: ['', '#90caf9', 0],
};
// Identyfikator czatu to UUID v1 z zaszytym czasem.
let seq = 0;
function uuid(ms) {
  const t = (BigInt(ms) * 10000n + 0x01b21dd213814000n + BigInt(seq++ % 9999)).toString(16).padStart(16, '0');
  return `${t.slice(8)}-${t.slice(4, 8)}-1${t.slice(1, 4)}-a000-0000000000${(seq % 256).toString(16).padStart(2, '0')}`;
}
const picture = (file, width, height) => ({ type: 'image', url: `${STATIC}/demo/${file}.png`, name: `${file}.png`, size: 90000, image: [{ url: `${STATIC}/demo/${file}.png`, width, height }] });
const video = { type: 'video', url: 'https://youtu.be/pancernik00', title: 'Pancernik uczy się pływać, odcinek 3', provider: 'YouTube', color: '#ff0000', image: [{ url: `${STATIC}/demo/basen.png`, width: 640, height: 360 }] };
const poll = { question: 'Co dziś na kolację?', options: [{ id: 1, label: 'Pierogi', votes: 14, is_selected: true }, { id: 2, label: 'Naleśniki', votes: 9, is_selected: false }, { id: 3, label: 'Zupa z niczego', votes: 4, is_selected: false }], total_votes: 27, closes_at: null, results_visibility: 'public' };

const start = Date.now(), all = [];
function say(minutesAgo, nick, message, extra = {}) {
  const [status, user_color, months] = PEOPLE[nick], at = start - minutesAgo * 60000, { plus = 0, reply, gift, ...rest } = extra;
  const parent = reply === undefined ? null : all.at(reply);
  all.push({
    id: uuid(at), type: 'PRIVMSG', user: { name: nick }, user_id: 100 + Object.keys(PEOPLE).indexOf(nick), user_color, user_status: status, message, created_at: new Date(at).toISOString(),
    tags: { ...(months && { 'poorchat.net/subscription': { months, badge: null } }), ...(gift && { 'poorchat.net/subscriptiongifter': { months: gift, badge: null } }) },
    attachments: [], embeds: [], poll: null, votes: Object.keys(PEOPLE).filter(n => n !== nick).slice(0, plus).map(n => ({ vote: 1, user: { name: n } })),
    parent: parent && { id: parent.id, user: parent.user, message: parent.message, attachments: parent.attachments, embeds: [], poll: null }, ...rest,
  });
}
say(41, 'Zenon3000', 'dzień dobry wszystkim, kto dziś w góry?');
say(40, 'ciocia_Halinka', 'ja zawsze Szef', { gift: 5 });
say(39, 'turbo_slimak', 'dotarłem! widok ze szczytu:', { attachments: [picture('gory', 640, 400)], plus: 9 });
say(37, 'KapitanPierog', 'piękne, tylko mina taka jakaś Smuteczek', { reply: -1, plus: 3 });
say(36, 'kaktus_w_kapciach', 'bo zapomniał kanapek');
say(35, 'kaktus_w_kapciach', 'Ryczy');
say(33, 'zgubiony_widelec', 'https://youtu.be/pancernik00', { embeds: [video], plus: 6 });
say(31, 'PanOgorek', 'on naprawdę pływa Szok');
say(30, ME, 'trzeci odcinek najlepszy, polecam z napisami');
say(24, 'WielkiBorsuk', '', { poll, plus: 2 });
say(22, 'Marchewa64', 'pierogi, bez dyskusji', { gift: 25 });
say(21, 'LodowkaMarzen', 'zupa z niczego to klasyka, u mnie co wtorek Turlak', { plus: 4 });
say(17, 'KapitanPierog', 'proszę bardzo, świeża dostawa', { attachments: [picture('pierogi', 640, 400)], plus: 11 });
say(16, 'mgla_nad_rzeka', `${ME}, ty też głosowałeś na pierogi?`);
say(15, ME, 'oczywiście, z cebulką Cwaniak', { reply: -1, plus: 2 });
say(15, ME, 'i dokładką');
say(12, 'stary_kaloryfer', 'a ja się tylko grzeję i słucham');
say(9, 'RoboKret', 'Przypominam: herbata stygnie po 7 minutach.');
say(6, 'trzy_skarpetki', 'gdzie jest czwarta Lezka');
say(3, 'ciocia_Halinka', 'pod kanapą, jak zawsze Kulka', { reply: -1, plus: 5 });
const pinned = [{ ...all[9], id: uuid(start - 9e6), poll: null, message: 'W piątek wspólne lepienie pierogów, zapisy u KapitanPierog' }];
const hot = [12, 2, 6, 19, 11, 3, 9, 14].map(i => all[i]);

const json = (res, body) => { res.writeHead(200, { 'content-type': 'application/json', 'access-control-allow-origin': '*' }); res.end(JSON.stringify(body)); };
http.createServer((req, res) => {
  const u = new URL(req.url, 'http://x'), p = u.pathname;
  const file = /^\/(?:emoticons|badges|demo)\/([a-z0-9]+)(?:\.png)?(?:\/[12]x)?$/.exec(p)?.[1];
  if (file) {
    const f = path.join(import.meta.dirname, 'demo', `${file}.png`);
    if (!fs.existsSync(f)) { res.writeHead(404); return res.end(); }
    res.writeHead(200, { 'content-type': 'image/png' });
    return res.end(fs.readFileSync(f));
  }
  if (p === '/api/badges') return json(res, [{ mode: 'q', file: 'wlasciciel' }, { mode: 'o', file: 'moderator' }, { mode: 'h', file: 'wyrozniony' }, { mode: 'g', badges: [{ gifts: 1, file: 'prezent' }] }]);
  if (p === '/api/emoticons') return json(res, Object.entries(EMOTES).map(([name, f]) => ({ name, file: f })));
  if (p === '/api/channels') return json(res, [{ id: 1, name: CHANNEL.slice(1) }]);
  if (p === '/api/channels/1/badges') return json(res, { subscriber: [1, 6, 12, 24].map(months => ({ months, file: `sub${months}` })) });
  if (p === '/api/channels/1/emoticons') return json(res, []);
  if (p === '/api/channels/1/messages/pinned') return json(res, pinned);
  if (p === '/api/channels/1/messages/hot') return json(res, { data: hot, current_page: +u.searchParams.get('page') || 1, last_page: 12, total: 300 });
  if (p === '/api/channels/1/messages') return json(res, u.searchParams.has('uuid') ? [] : all);
  res.writeHead(404);
  res.end('{}');
}).listen(8797, '127.0.0.1');

net.createServer(s => {
  const out = l => s.write(`${l}\r\n`);
  let rest = '';
  s.on('error', () => {});
  s.on('data', d => {
    const lines = (rest + d).split('\r\n');
    rest = lines.pop();
    for (const l of lines) {
      const [cmd, a, ...b] = l.replace(/^@\S+ /, '').split(' ');
      if (cmd === 'CAP' && a === 'LS') out(':demo CAP * LS :message-tags server-time');
      else if (cmd === 'CAP' && a === 'REQ') out(`:demo CAP * ACK ${b.join(' ')}`);
      else if (cmd === 'USER') out(':demo 001 Guest :Demo');
      else if (cmd === 'AUTHORIZATION') out(`:Guest NICK ${ME}`);
      else if (cmd === 'PING') out(`:demo PONG ${a}`);
      else if (cmd === 'JOIN') out(`:demo 353 ${ME} = ${a} :${Object.entries(PEOPLE).map(([n, [m]]) => (({ q: '~', o: '@', h: '%', v: '+' })[m] || '') + n).join(' ')}`);
      // Wiadomość wraca do nadawcy tak jak z prawdziwego serwera.
      else if (cmd === 'PRIVMSG') {
        out(`@msgid=${uuid(Date.now())};poorchat.net/color=${PEOPLE[ME][1]} :${ME} PRIVMSG ${a} ${b.join(' ')}`);
        setTimeout(() => out(`@msgid=${uuid(Date.now())};poorchat.net/status=o;poorchat.net/color=${PEOPLE.RoboKret[1]} :RoboKret PRIVMSG ${a} :${ME}, zapisano w zeszycie.`), 2000);
      }
    }
  });
}).listen(8798, '127.0.0.1');
console.log('Demo działa: http 8797, irc 8798. Ctrl+C kończy.');
