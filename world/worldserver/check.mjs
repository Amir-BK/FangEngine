// Plays clients against a running worldserver: good ones, strangers, floods and noise. Usage: node check.mjs PORT WORD SECONDS WORLD
// Prints PASS and FAIL lines and "ALL PASS" last. SECONDS is how long the random bytes go on, WORLD the world's stamp as the server prints it. Used by tools/check-server.sh.
import net from 'node:net';
import { readFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { wait, text, step, WHO, helloOf, move, drop, pick, open, dress, clientOn, TEE, JEANS, TOP, LEGS } from './talk.mjs';

const PORT = +process.argv[2], WORD = process.argv[3], SECONDS = +process.argv[4];
const PROTOCOL = +/^const PROTOCOL: u16 = (\d+);/m.exec(readFileSync(new URL('src/main.rt', import.meta.url), 'utf8'))[1], WORLD = parseInt(process.argv[5], 16);
const SECRET = 'only for the check'; // (server-parts.sh gives the server its hash)
let failed = 0;
const check = (ok, text) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${text}`); if (!ok) failed++; };

// ---- messages (talk.mjs)
const hello = ({ protocol = PROTOCOL, world = WORLD, key = '', name = 'Ann', word = WORD, looks = '' } = {}) => helloOf({ protocol, world, key, name, word, looks });
const looksOf = (...n) => Buffer.concat([Buffer.from([3]), text(Buffer.from(n))]);
function door(x, y, n, opens) {
  const b = Buffer.alloc(20);
  b[0] = 6; b.writeDoubleLE(x, 1); b.writeDoubleLE(y, 9); b.writeUInt16LE(n, 17); b[19] = opens;
  return b;
}
const lotOf = (kind, x, y, more = Buffer.alloc(0)) => { const b = Buffer.alloc(17); b[0] = kind; b.writeDoubleLE(x, 1); b.writeDoubleLE(y, 9); return Buffer.concat([b, more]); };
const house = (x, y) => lotOf(7, x, y);
function take(x, y, id, want) { const b = Buffer.alloc(9); b.writeBigUInt64LE(BigInt(id)); b[8] = want; return lotOf(8, x, y, b); }
const keep = (line, secret = SECRET) => Buffer.concat([Buffer.from([5]), text(secret), text(line)]);
const client = first => clientOn(PORT, first);
// What the others are told: hair, skin and colours as chosen, the rest as dressed (worldlib's people.rs): a T-shirt, jeans or the chosen
// trousers, no pack, no hat, no vest, and as the body, the beard and the eyes are not chosen here, a man without one and with brown ones.
const dressed = ([, topColor, pants, , , hair, hairColor, skin]) => [3, topColor, pants === 1 || pants === 6 ? 0 : pants, 0, 0, hair, hairColor, skin, 0, 0, 0, 0].join();
// ---- and one by hand, for what a browser would never send
const GREETING = 'GET /x HTTP/1.1\r\nHost: a\r\nUpgrade: WebSocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ';
function raw(greeting = GREETING + randomBytes(16).toString('base64') + '\r\n\r\n') {
  const c = { closed: false, got: Buffer.alloc(0) };
  c.s = net.connect(PORT, '127.0.0.1', () => { if (greeting) c.s.write(greeting); });
  c.s.on('data', d => { c.got = Buffer.concat([c.got, d]); });
  c.s.on('close', () => { c.closed = true; });
  c.s.on('error', () => { c.closed = true; });
  c.until = async (f, ms = 3000) => { const t = Date.now(); while (Date.now() - t < ms) { if (f(c)) return true; await wait(5); } return false; };
  return c;
}
function frame(opcode, body, { masked = true, fin = true, long = false } = {}) {
  const n = body.length, head = [(fin ? 128 : 0) | opcode], m = masked ? 128 : 0;
  if (n < 126 && !long) head.push(m | n); else head.push(m | 126, n >> 8, n & 255);
  if (!masked) return Buffer.concat([Buffer.from(head), body]);
  const mask = randomBytes(4), out = Buffer.from(body);
  for (let i = 0; i < n; i++) out[i] ^= mask[i % 4];
  return Buffer.concat([Buffer.from(head), mask, out]);
}

// ---- the noise, in a process of its own (below)
if (process.argv[6] === 'noise') {
  const from = Date.now();
  let lines = 0, bytes = 0;
  const noisy = async i => {
    while (Date.now() - from < SECONDS * 1000) {
      const kind = lines++ % 4, c = raw(kind === 0 ? '' : undefined);
      if (kind) await c.until(x => x.closed || x.got.includes('\r\n\r\n'), 500);
      if (kind === 3) c.s.write(frame(2, hello({ name: 'N' + i })));
      for (let k = 0; k < 6 && !c.closed; k++) {
        const r = randomBytes(1 + Math.floor(Math.random() * 1500));
        // noise in good frames comes further than plain noise
        const out = kind >= 2 ? frame(2, r.subarray(0, 1 + r[0] % 40)) : r;
        bytes += out.length;
        c.s.write(out);
        await wait(3);
      }
      c.s.destroy();
    }
  };
  await Promise.all(Array.from({ length: 8 }, (_, i) => noisy(i)));
  console.log(`${lines} lines with ${bytes} random bytes`);
  process.exit(0);
}
// (Windows takes a moment to pass a port on that a program in WSL has just opened)
for (let i = 0; i < 100; i++) {
  if (await new Promise(r => { const s = net.connect(PORT, '127.0.0.1', () => { s.destroy(); r(true); }); s.on('error', () => r(false)); })) break;
  await wait(100);
}

// ---- who is let in
const a = client(hello({ name: 'Ann' }));
const wa = await a.until(c => c.last('welcome'));
check(wa && wa.key.length === 16 && wa.seed.length > 0 && wa.who > 0, `a new player is welcome and gets a key (${wa?.key.length} bytes)`);
check(wa?.options === 3, 'and is told that it is hardcore there');
const b = client(hello({ name: 'Bö ✓', key: randomBytes(16) }));
const wb = await b.until(c => c.last('welcome'));
check(wb && wb.key.length === 0 && wb.who !== wa.who, 'one that has a key gets none, and another number');
check(await a.until(c => c.last('came')?.name === 'Bö ✓') && await b.until(c => c.last('came')?.name === 'Ann'), 'both hear of each other by name');
for (const [why, what, h] of [[1, 'another protocol', { protocol: 1 }], [1, 'another world', { world: 99 }], [2, 'a wrong word', { word: 'x' }], [2, 'no word', { word: '' }], [2, 'a part of the word', { word: WORD.slice(1) }],
  [3, 'a name of spaces', { name: '  ' }], [3, 'a name with a control character', { name: 'a\u0007b' }], [3, 'a name that is no text', { name: Buffer.from([0xff, 0xfe]) }]]) {
  const c = client(hello(h));
  await c.until(x => x.closed);
  check(c.closed && c.last('no')?.why === why && !c.last('welcome'), `${what} is told no, reason ${why}, and let go`);
}
for (const [what, first] of [['a step before the hello', step(1)], ['new clothes before the hello', looksOf(1, 2)], ['a door before the hello', door(0, 0, 0, 1)],
  ['a house before the hello', house(0, 0)], ['a wish before the hello', take(0, 0, 1, 1)], ['a move before the hello', move([TOP, 0, 0], [0, 0, 0])], ['a look into a garment before the hello', open(1)]]) {
  const c = client(first);
  await c.until(x => x.closed);
  check(c.closed && c.got.length === 0, `${what}: let go without a word`);
}
for (const [what, first] of [['a name of 25 bytes', hello({ name: 'x'.repeat(25) })], ['a byte too many', Buffer.concat([hello(), Buffer.from([0])])], ['an empty message', Buffer.alloc(0)],
  ['a hello of protocol 2, which had no looks', hello({ protocol: 2 }).subarray(0, -1)], ['a hello of protocol 3, which had no doors', hello({ protocol: 3 })], ['a hello of protocol 4, which had no bags', hello({ protocol: 4 })], ['a hello of protocol 6, which had pockets', hello({ protocol: 6 })]]) {
  const c = client(first);
  await c.until(x => x.closed);
  check(c.closed && c.got.length === 1 && c.last('no')?.why === 1, `${what}: told that it is of another version, and let go`);
}
{
  const c = client(hello({ name: 'Loud', word: `  ${WORD.toUpperCase()} ` }));
  check(await c.until(x => x.last('welcome')), 'the password in large letters and with spaces round it is the password');
  c.ws.close();
}

// ---- what a list of servers asks, and clothes
{
  const c = client(WHO);
  const s = await c.until(x => x.last('here'));
  check(s && s.protocol === PROTOCOL && s.world === WORLD && s.most === 32 && s.players >= 2 && s.options === 3 && s.title === 'Check', `who is there: ${s?.players} of ${s?.most} on "${s?.title}", a password is asked for, and it is hardcore (options ${s?.options})`);
  c.ws.send(WHO);
  check(await c.until(x => x.all('here').length === 2) && !c.closed, 'and again on the same line');
  check(await c.until(x => x.closed, 12000) && !a.closed, 'which is let go after ten seconds all the same');
}
{
  const chosen = [1, 2, 3, 0, 1, 2, 3, 1];
  const c = client(hello({ name: 'Dressed', looks: Buffer.from(chosen) }));
  await c.until(x => x.last('welcome'));
  const worn = name => a.all('came').filter(m => m.name === name).map(m => m.looks.join());
  check(await a.until(() => worn('Dressed').at(-1) === dressed(chosen)), `what somebody wears is told with the name, as dressed and not as asked (${worn('Dressed').at(-1)})`);
  const n = worn('Dressed').length;
  const chosenAt = i => [0, i % 8, 0, 0, 0, i % 5, i % 6, (i + 1) % 5];
  for (let i = 0; i < 40; i++) { c.ws.send(looksOf(...chosenAt(i))); await wait(25); }
  await wait(1200);
  const more = worn('Dressed').slice(n);
  check(more.at(-1) === dressed(chosenAt(39)) && more.length <= 3, `new looks are told, and not more than once a second (${more.length} times for 40 changes in a second)`);
  const late = client(hello({ name: 'Late one' }));
  check(await late.until(x => x.all('came').some(m => m.name === 'Dressed' && m.looks.join() === dressed(chosenAt(39)))), 'and to one who comes later');
  late.ws.close(); c.ws.close();
}

// ---- one key on twenty lines, one after another, each sending all the while: every one hears why it has to go, or its game would come back by itself
{
  let line = client(hello({ name: 'Relay' }));
  const key = (await line.until(c => c.last('welcome'))).key;
  let told = 0;
  for (let i = 0; i < 20; i++) {
    const old = line;
    let seq = 0;
    const sends = setInterval(() => { if (old.ws.readyState === 1) old.ws.send(step(++seq)); }, 4);
    await wait(50);
    line = client(hello({ name: 'Relay', key }));
    await line.until(c => c.last('welcome'));
    await old.until(c => c.last('no') || c.closed);
    await wait(20);
    clearInterval(sends);
    if (old.last('no')?.why === 5) told++;
    old.ws.close();
  }
  check(told === 20, `a line that has to go while its player still walks hears why (${told} of 20)`);
  line.ws.close();
}

// ---- houses and bags. (That two get what is in a cupboard once is for netwalk and check-online: they know where one is.)
{
  const c = client(hello({ name: 'Finder' }));
  const here = await c.until(x => x.last('now'), 10000);
  const bag = await c.until(x => x.last('bag'));
  check(bag && bag.pieces.map(p => `${p.item}x${p.count}@${p.place}`).join() === `${TEE}x1@${TOP},${JEANS}x1@${LEGS}`, 'a new player has a T-shirt and jeans on, and nothing else');
  const lots = [[here.x + 100.5, here.y], [here.x - 700.25, here.y + 300]];
  for (const l of [...lots, lots[0]]) c.ws.send(house(...l));
  await c.until(x => x.all('house').length === 3);
  const told = c.all('house');
  check(told.length === 3 && told[0].seed === told[2].seed && told[0].seed !== told[1].seed && told.every(m => m.marks === 0), 'a house is told the same each time, and another one otherwise');
  const n = c.got.length;
  for (const [x, y] of [[here.x + 9000, here.y], [NaN, 0], [Infinity, -Infinity], [1e300, -1e300], [-0, 4e9]]) { c.ws.send(house(x, y)); c.ws.send(take(x, y, 1, 1)); }
  for (const id of [0n, 1n, 1n << 62n, (1n << 63n) + 5n, (1n << 64n) - 1n]) for (const want of [0, 1, 255]) c.ws.send(take(...lots[0], id, want));
  for (const [from, to, count] of [[[0, 0, 0], [TOP, 0, 0], 1], [[TOP, 0, 0], [TOP, 0, 0], 0], [[TOP, 0, 0], [200, 9, 9], 1], [[255, 255, 255], [0, 0, 0], 65535]]) c.ws.send(move(from, to, count));
  await wait(300);
  // (four wishes wait at most)
  for (const m of [drop(0), drop(255, 255, 255), drop(24), pick(0)]) c.ws.send(m);
  await wait(300);
  for (const m of [pick(1), pick(4294967295, [200, 9, 9]), move([24, 0, 0], [0, 0, 0], 1, 77), move([TOP, 0, 0], [24, 0, 0], 1, 0)]) c.ws.send(m);
  await wait(500);
  const after = c.got.slice(n).filter(m => m.is !== 'now' && m.is !== 'herd' && m.is !== 'fauna' && m.is !== 'came' && m.is !== 'left');
  check(after.length === 0 && !c.closed, `houses far away or nowhere, things that are not there, in a house or on the ground, and empty cells: nothing happens (${after.map(m => m.is)})`);
  c.ws.send(open(12345));
  check((await c.until(x => x.last('cargo')))?.there === 0 && !c.closed, 'and a look into a garment that is not there is answered with that');
  c.ws.close();
}

// ---- the keeper
const answer = async (c, line, secret) => {
  const n = c.all('kept').length;
  c.ws.send(keep(line, secret));
  if (!await c.until(x => x.closed || x.all('kept').slice(n).at(-1)?.line === '')) return null;
  return c.all('kept').slice(n, -1).map(m => m.line);
};
{
  for (const [what, secret] of [['a wrong secret', 'guess'], ['no secret', ''], ['the password', WORD], ['a secret of 64 bytes', 'x'.repeat(64)]]) {
    const c = client(keep('status', secret));
    await c.until(x => x.closed);
    check(c.closed && c.got.length === 0, `the console with ${what}: let go without a word`);
  }
  const sly = client(hello({ name: 'Sly' }));
  await sly.until(x => x.last('now'), 10000);
  sly.ws.send(keep('off 1', 'guess'));
  check(await sly.until(x => x.closed) && !a.closed, 'a player who tries the console is let go');
  const k = client();
  await k.until(x => x.ws.readyState === 1);
  const status = Object.fromEntries((await answer(k, 'status')).map(l => l.split('\t')));
  check(status.title === 'Check' && status.mode === 'Hardcore Survival' && +status.players >= 1 && +status.most === 32 && status.word === WORD && +status.memory > 10000 && status.world === WORLD.toString(16).padStart(8, '0'), `status: ${status.players} players, ${status.memory} KB`);
  const row = async name => (await answer(k, 'players')).map(l => l.split('\t')).find(p => p[1] === name);
  const mine = await row('Ann');
  check(mine && +mine[0] === wa.who && mine[2] === 'here' && Math.hypot(+mine[3], +mine[4]) < 10500 && mine.length === 8, `players: ${mine?.join(' ')}`);
  await answer(k, 'say Hello, all ✓');
  check(await a.until(x => x.last('notice')?.text === 'Hello, all ✓') && await b.until(x => x.last('notice')), 'what the keeper says comes to everybody');
  const c = client(hello({ name: 'Rude' }));
  const w = await c.until(x => x.last('welcome'));
  await c.until(x => x.last('now'), 10000);
  check((await answer(k, `off ${w.who}`))[0] === 'sent off' && await c.until(x => x.closed) && c.last('no')?.why === 6, 'a player who is sent off is told so');
  check(await a.until(x => x.all('left').some(m => m.who === w.who), 1000), 'and is gone from the island at once');
  check((await answer(k, 'off 60000'))[0] === 'no such player is here' && (await answer(k, 'off x'))[0] === 'no such player is here', 'nobody is sent off for a number that is none');
  await answer(k, 'word  Other One ');
  const old = client(hello()), now = client(hello({ name: 'Newer', word: 'other one' }));
  check(await old.until(x => x.last('no')?.why === 2) && await now.until(x => x.last('welcome')), 'a changed password is asked for at once');
  await answer(k, 'word');
  const free = client(hello({ name: 'Free', word: 'whatever' })), who = client(WHO);
  check((await who.until(x => x.last('here')))?.options === 2, 'without a password the list says so, and still that it is hardcore');
  await free.until(x => x.closed || x.last('welcome'));
  check(free.last('welcome'), 'and any word is let in');
  await answer(k, `word ${WORD}`);
  for (const x of [now, free, who]) x.ws.close();
  const log = await answer(k, 'log');
  check(['Rude was sent off', 'tried the console', 'the password was changed', 'Ann joined'].every(t => log.some(l => l.includes(t))), `the log has it (${log.length} lines)`);
  check(/^\d+$/.test(status.zombies) && status.dead === '0', `it has ${status.zombies} zombies about and none dead`);
  let none = true;
  for (const line of ['clear', 'clear 0', 'clear 65535', 'clear -1', 'clear 99999999999', 'clear x y']) none &&= (await answer(k, line))[0] === '0 dead';
  check(none, 'zombies round nobody cannot be killed');
  check((await answer(k, 'dance'))[0].startsWith('status, players'), 'an unknown word is answered with those there are');
  await wait(10500);
  check(!k.closed && (await answer(k, 'status')).length > 5, 'the keeper may stay longer than ten seconds without a player');
  k.ws.close();
}

// ---- time and answers
let seq = 0;
await a.until(c => c.last('now'), 10000);
const f0 = a.last('now'), t0 = Date.now();
const walking = setInterval(() => { a.ws.send(step(++seq)); if (seq % 30 === 0) b.ws.send(step(seq)); }, 33);
await wait(3000);
const f1 = a.last('now'), secs = (f1.at - f0.at) / 1000, rate = (f1.step - f0.step) / secs;
check(Math.abs(rate - 30) < 0.6, 'thirty steps a second');
check(Math.abs(a.all('now').filter(m => m.at > t0).length / secs - 15) < 1.5, 'fifteen reports a second');
{
  const herds = a.all('herd').filter(m => m.at > t0), nows = new Map(a.all('now').map(m => [m.step, m]));
  const chunk = v => Math.floor(v / 1000) + 32768;
  check(Math.abs(herds.length / secs - 15) < 1.5 && herds.every(h => { const n = nows.get(h.step); return n && Math.abs(chunk(n.x) - h.area[0]) <= 1 && Math.abs(chunk(n.y) - h.area[1]) <= 1; }),
    'and each says which zombies are round the player');
  const faunas = a.all('fauna').filter(m => m.at > t0);
  check(Math.abs(faunas.length / secs - 15) < 1.5 && faunas.every(f => { const n = nows.get(f.step); return n && Math.abs(chunk(n.x) - f.area[0]) <= 1 && Math.abs(chunk(n.y) - f.area[1]) <= 1; }),
    'and each says which animals are round the player');
  a.ws.send(dress(999999));
}
check(seq - f1.answered >= 0 && seq - f1.answered < 12 && f1.answered > 60, 'the last input is answered soon');

// ---- doors that are none, or far away
{
  const c = client(hello({ name: 'Doors' }));
  await c.until(x => x.last('now'), 10000);
  const n0 = a.last('now'), odd = [NaN, Infinity, -Infinity, 1e300, 5e-324, 0, 12345.5];
  for (const x of odd) for (const y of odd) for (const n of [0, 65535]) for (const opens of [0, 255]) c.ws.send(door(x, y, n, opens));
  await wait(1500);
  const n1 = a.last('now');
  check(!c.closed && c.all('door').length === 0 && a.all('door').length === 0 && Math.abs((n1.step - n0.step) / ((n1.at - n0.at) / 1000) - 30) < 1, 'doors that are none, by the hundred: nothing happens, and the steps go on');
  c.ws.close();
}

// ---- what no client of ours sends
for (const [what, bytes] of [['a text', frame(1, Buffer.from('hi'))], ['a frame without a mask', frame(2, step(1), { masked: false })], ['a fragment', frame(2, step(1), { fin: false })],
  ['a continuation', frame(0, step(1))], ['a payload of 5000 bytes', frame(2, randomBytes(5000))], ['a ping of 200 bytes', frame(9, randomBytes(200))]]) {
  const c = raw();
  await c.until(x => x.got.includes('\r\n\r\n'));
  c.s.write(bytes);
  check(await c.until(x => x.closed), `${what}: let go`);
}
for (const [what, greeting] of [['another version of WebSocket', GREETING.replace('13', '12') + 'AAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n'], ['a plain request', 'GET / HTTP/1.1\r\nHost: a\r\n\r\n'],
  ['a request of 5000 bytes', 'GET / HTTP/1.1\r\n' + 'A: b\r\n'.repeat(1000)], ['a key of 500 bytes', GREETING + 'A'.repeat(500) + '\r\n\r\n']]) {
  const c = raw(greeting);
  check(await c.until(x => x.closed) && c.got.length === 0, `${what}: let go without an answer`);
}
{
  const c = raw('');
  for (const ch of GREETING.toUpperCase().replace('GET /X HTTP', 'GET /x HTTP') + 'dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n') { c.s.write(ch); if (Math.random() < 0.1) await wait(1); }
  check(await c.until(x => x.got.includes('Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n')), "a greeting byte by byte gets the RFC's own answer");
  c.got = Buffer.alloc(0);
  const all = Buffer.concat([frame(9, Buffer.from('are you there')), frame(10, Buffer.alloc(0)), frame(2, hello({ name: 'Slow' }), { long: true })]);
  for (const x of all) { c.s.write(Buffer.from([x])); if (Math.random() < 0.2) await wait(1); }
  check(await c.until(x => x.got.includes('are you there')) && c.got[0] === 138, 'a ping byte by byte is answered with its own text');
  check(await c.until(x => x.got.includes(Buffer.from([130, 4 + 5 + 1 + 16 + 1 + wa.seed.length + 6 - 2]))), 'and the hello behind it with a welcome');
  c.s.write(frame(8, Buffer.alloc(0)));
  check(await c.until(x => x.closed), 'a close closes');
}

// ---- a flood: 20,000 steps at once from one client; the others do not feel it
{
  const c = client(hello({ name: 'Flood' }));
  await c.until(x => x.last('welcome'));
  const n0 = a.last('now');
  for (let i = 1; i <= 20000; i++) c.ws.send(step(i));
  await wait(2000);
  const n1 = a.last('now'), done = c.last('now')?.answered ?? 0;
  check(done > 0 && done <= 240 + 4 * 30 * 3, 'of 20000 inputs at once only the allowance is used');
  check(Math.abs((n1.step - n0.step) / ((n1.at - n0.at) / 1000) - 30) < 1, 'and the steps go on as before');
  check(await c.until(x => x.closed, 5000), 'one that goes on sending too much is let go');
}

let crowdWent = 0;
const crowdWho = [];
// ---- no room: 32 players, and no more than 8 lines that a proxy says are of one address
{
  const crowd = Array.from({ length: 30 }, (_, i) => client(hello({ name: 'P' + i })));
  await wait(700);
  const late = client(hello({ name: 'Late' }));
  await late.until(x => x.closed);
  const inside = crowd.filter(c => c.last('welcome')).length + 2;
  check(inside === 32 && late.last('no')?.why === 4, `32 players fit, and the next is told that there is no room`);
  check(new Set(crowd.map(c => c.last('welcome')?.who)).size === 30, 'every one with a number of its own');
  crowd.forEach(c => c.ws.close());
  crowdWent = Date.now();
  crowd.forEach(c => crowdWho.push(c.last('welcome')?.who));
  await wait(300);
  const next = client(hello({ name: 'Next' }));
  check(await next.until(x => x.last('now'), 5000), 'when they go there is room again at once, though their figures still stand there');
  next.ws.close();
  const from = n => GREETING.replace('Host: a', `Host: a\r\nX-Forwarded-For: 6.6.6.6, 1.2.3.${n}`) + randomBytes(16).toString('base64') + '\r\n\r\n';
  const same = Array.from({ length: 12 }, () => raw(from(4)));
  const other = raw(from(5));
  await wait(700);
  check(same.filter(c => !c.closed).length === 8 && !other.closed, 'eight lines of one address stay, and one of another');
  [...same, other].forEach(c => c.s.destroy());
}

// one that says hello and nothing more, for the end of a run of a minute
const mute = client(hello({ name: 'Mute' })), muteFrom = Date.now();

// ---- random bytes, before the greeting and after it, on 8 lines at a time. They come from a process of their own, so that this one
// keeps its time (and not on more lines: Windows runs out of ports after some 16,000)
{
  const quiet = raw(''), pinging = raw(), from = Date.now(), n0 = a.last('now');
  const pings = setInterval(() => { if (!pinging.closed) pinging.s.write(frame(9, Buffer.from('still here'))); }, 500);
  const noise = spawn(process.execPath, [process.argv[1], PORT, WORD, SECONDS, WORLD.toString(16), 'noise'], { stdio: ['ignore', 'pipe', 'inherit'], windowsHide: true });
  let said = '';
  noise.stdout.on('data', d => { said += d; });
  await new Promise(r => noise.on('close', r));
  const n1 = a.last('now'), lines = +said.split(' ')[0];
  console.error(`(${said.trim()} in ${SECONDS} s)`);
  check(lines > 20 * SECONDS && Math.abs((n1.step - n0.step) / ((n1.at - n0.at) / 1000) - 30) < 1, 'random bytes on 8 lines at a time: the steps go on as before');
  const seen = a.all('now').filter(m => m.at >= n0.at && m.at <= n1.at);
  const gap = Math.max(...seen.slice(1).map((m, k) => m.at - seen[k].at));
  check(gap < 500, 'and nobody waits half a second for a report');
  await wait(Math.max(0, 11000 - (Date.now() - from)));
  clearInterval(pings);
  check(quiet.closed, 'a line that says nothing is let go after ten seconds');
  check(pinging.closed && pinging.got.includes('still here'), 'and so is one that only sends pings');
}
{
  await wait(Math.max(0, 16500 - (Date.now() - crowdWent)));
  const gone = new Set(a.all('left').map(m => m.who));
  check(crowdWho.every(who => gone.has(who)), 'and after 15 seconds they are gone, and it is told');
}
if (SECONDS >= 60) {
  await mute.until(c => c.closed, 65000 - (Date.now() - muteFrom));
  const who = mute.last('welcome')?.who;
  check(mute.closed && await a.until(c => c.all('left').some(m => m.who === who && m.at - muteFrom > 55000)), 'a player who is silent for a minute is let go, and not before');
}
{
  const k = client();
  await k.until(x => x.ws.readyState === 1);
  const status = Object.fromEntries((await answer(k, 'status')).map(l => l.split('\t')));
  check(status.doors === '0' && /^\d+$/.test(status.saved) && +status.saved < 45, `the world was saved ${status.saved} s ago`);
}
clearInterval(walking);
check(!a.closed && !b.closed && !a.error && !b.error && a.last('now').at > Date.now() - 500, 'the first two are still there, and could read all they got');
console.log(failed ? `${failed} FAILED` : 'ALL PASS');
process.exit(failed ? 1 : 0);
