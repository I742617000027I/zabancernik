import test from 'node:test';
import assert from 'node:assert/strict';
import * as L from '../app/ui/lib.js';

const emotes = new Map([['EZ', 'a'], ['Wokege', 'b'], ['haHAA', 'c'], [':)', 'd'], ['HA', 'e']]);
const opt = { emotes, regex: L.emoteRegex(emotes.keys()), emoji: { joy: '😂' } };
const kinds = s => L.tokenize(s, opt).map(t => t.type === 'link' ? t.url : t.name || t.text);

test('czas z UUID v1 zgadza się z historią', () => {
  assert.equal(new Date(L.uuidTime('5375571e-030b-11f2-a704-5130cfc7d989')).toISOString().slice(0, 19), '2026-12-28T22:09:18');
  assert.equal(L.uuidTime('zle'), null);
});
test('emotki: całe słowa, wielkość liter', () => {
  assert.deepEqual(kinds('EZ clap'), ['EZ', ' clap']);
  assert.deepEqual(kinds('EZbeka haHAA hahaa'), ['EZbeka ', 'haHAA', ' hahaa']);
  assert.deepEqual(kinds(':) :joy: :nieznane:'), [':)', ' ', ':joy:', ' :nieznane:']);
});
test('linki bez interpunkcji i kodów formatowania', () => {
  assert.deepEqual(kinds('(https://a.pl/x_(y)) ok'), ['(', 'https://a.pl/x_(y)', ') ok']);
  assert.deepEqual(kinds('zob. https://a.pl/b, EZ'), ['zob. ', 'https://a.pl/b', ', ', 'EZ']);
  assert.deepEqual(kinds('\x02https://tipply.pl/@w\x02'), ['https://tipply.pl/@w']);
  assert.equal(L.tokenize('<https://a.pl>', opt)[1].quiet, true);
});
test('spoiler to ten sam kolor tekstu i tła', () => {
  assert.equal(L.tokenize('\x0314,14tajne\x03 jawne', opt)[0].spoiler, true);
  assert.equal(L.tokenize('\x0314,14tajne\x03 jawne', opt)[1].spoiler, false);
});
test('rozpoznawanie filmów i obrazków', () => {
  const id = 'dQw4w9WgXcQ';
  for (const u of [`https://youtu.be/${id}?t=1m5s`, `https://www.youtube.com/watch?v=${id}&t=65`, `https://m.youtube.com/watch?v=${id}&t=65s`])
    assert.match(L.mediaFor(u).src, new RegExp(`/embed/${id}\\?.*start=65`));
  assert.equal(L.mediaFor(`https://youtube.com/shorts/${id}`).short, true);
  assert.equal(L.mediaFor('https://streamable.com/moo').src, 'https://streamable.com/e/moo?autoplay=1');
  assert.equal(L.mediaFor('https://i.imgur.com/abc.gifv').url, 'https://i.imgur.com/abc.mp4');
  assert.equal(L.mediaFor('https://7tv.app/emotes/01ABC').url, 'https://cdn.7tv.app/emote/01ABC/4x.webp');
  assert.equal(L.mediaFor('https://cdn.7tv.app/emote/01ABC').kind, 'image');
  assert.equal(L.mediaFor('https://static.klipy.com/a/b.gif').kind, 'image');
  assert.equal(L.mediaFor('https://imgur.com/a/abc'), null);
  assert.equal(L.mediaFor('https://youtube.com.zly.pl/watch?v=' + id), null);
  assert.equal(L.mediaFor('javascript:alert(1)'), null);
});
test('odznaki: progi i kolejność', () => {
  const g = [{ mode: 'h', file: 'h' }, { mode: 'o', file: 'o' }, { mode: 'g', badges: [{ file: 'g1', gifts: 1 }, { file: 'g5', gifts: 100 }] }];
  const c = { subscriber: [{ months: 1, file: 's1' }, { months: 24, file: 's24' }, { months: 60, file: 's60' }] };
  const files = x => L.badgesFor(x, g, c).map(b => b.file);
  assert.deepEqual(files({ modes: 'hv', sub: { months: 59 }, gifter: { months: 221 } }), ['h', 's24', 'g5']);
  assert.deepEqual(files({ modes: 'v', sub: { months: 62, badge: 1 } }), ['s1']);
  assert.deepEqual(files({}), []);
});
test('wysyłanie: escapowanie i wiele wierszy', () => {
  assert.deepEqual(L.buildMessage('#k', 'hej', { label: 'x', '+reply': 'a;b c' }, 'i'), ['@label=x;+reply=a\\:b\\sc PRIVMSG #k :hej']);
  const long = L.buildMessage('#k', 'ą'.repeat(300) + '\nb', {}, 'i');
  assert.deepEqual([long[0], long.at(-2), long.at(-1)], ['BATCH +i multiline #k', '@batch=i PRIVMSG #k :b', 'BATCH -i']);
  assert.ok(long.every(l => L.bytes(l) < 510));
  assert.equal(long.slice(1, -2).map(l => l.split(' :')[1]).join(''), 'ą'.repeat(300));
});
test('kolory są czytelne w obu motywach', () => {
  assert.notEqual(L.readableColor('#000080', true), 'rgb(0, 0, 128)');
  assert.equal(L.readableColor('#000080', false), 'rgb(0, 0, 128)');
  assert.equal(L.readableColor('red;x', true), null);
});
test('wzmianki, ankiety, odpowiedzi', () => {
  assert.ok(L.mentions('siema Jarzyna, co tam', 'jarzyna'));
  assert.ok(!L.mentions('jarzynas', 'jarzyna'));
  assert.equal(L.closesAt(1700000000), 1700000000000);
  assert.equal(L.closesAt(null), null);
  const m = L.fromIrc({ cmd: 'PRIVMSG', nick: 'a', tags: { msgid: 'x', replymessage: JSON.stringify({ id: 'y', user_name: 'b', message: btoa('hej') }) } }, 'odp');
  assert.deepEqual([m.parent.nick, m.parent.text], ['b', 'hej']);
  assert.deepEqual(L.fromHistory({ id: 'q', tags: [], user: null, type: 'PRIVMSG' }).votes, {});
});
test('numery stron', () => {
  const p = (a, b) => L.pager(a, b).map(n => n ?? '…').join(' ');
  assert.equal(p(1, 57), '1 2 3 4 … 57');
  assert.equal(p(5, 57), '1 … 4 5 6 … 57');
  assert.equal(p(57, 57), '1 … 54 55 56 57');
  assert.equal(p(1, 1), '1');
  assert.equal(p(2, 5), '1 2 3 4 5');
});
test('własne słowa do wyróżniania', () => {
  const r = L.wordsRegex(['Ja', ' szachy', '', 'c++']);
  for (const t of ['hej ja', 'gramy w Szachy?', 'uczę się C++ dziś']) assert.ok(r.test(t), t);
  for (const t of ['jajko', 'szachyści']) assert.ok(!r.test(t), t);
  assert.equal(L.wordsRegex(['', ' ']), null);
});
