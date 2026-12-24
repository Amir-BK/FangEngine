// Plays clients against a running worldserver: good ones, strangers, floods and noise. Usage: node check.mjs PORT WORD SECONDS WORLD
// Prints PASS and FAIL lines and "ALL PASS" last. SECONDS is how long the random bytes go on, WORLD the world's stamp as the server prints it. Used by tools/check-server.sh.
import net from 'node:net';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';

const PORT = +process.argv[2], WORD = process.argv[3], SECONDS = +process.argv[4];
const PROTOCOL = 2, WORLD = parseInt(process.argv[5], 16);
const wait = ms => new Promise(r => setTimeout(r, ms));
let failed = 0;
const check = (ok, text) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${text}`); if (!ok) failed++; };

// ---- messages, written by hand from docs/design/multiplayer.md's layout, so that a mistake in both ends of `wire` shows
const text = s => { const b = Buffer.isBuffer(s) ? s : Buffer.from(s, 'utf8'); return Buffer.concat([Buffer.from([b.length]), b]); };
function hello({ protocol = PROTOCOL, world = WORLD, key = '', name = 'Ann', word = WORD } = {}) {
  const head = Buffer.alloc(7);
  head[0] = 1; head.writeUInt16LE(protocol, 1); head.writeUInt32LE(world, 3);
  return Buffer.concat([head, text(key), text(name), text(word)]);
}
function step(seq) {
  const b = Buffer.alloc(13);
  b[0] = 2; b.writeUInt32LE(seq >>> 0, 1); b[5] = 128; b[6] = 128;
  return b;
}
function read(b) {
  let i = 1;
  const u8 = () => b[i++], u16 = () => (i += 2, b.readUInt16LE(i - 2)), u32 = () => (i += 4, b.readUInt32LE(i - 4));
  const str = () => { const n = u8(); i += n; return b.subarray(i - n, i); };
  let m;
  if (b[0] === 1) m = { is: 'welcome', who: u16(), step: u32(), key: Buffer.from(str()), seed: str().toString(), island: u32(), options: u16() };
  else if (b[0] === 2) m = { is: 'no', why: u8() };
  else if (b[0] === 3) m = { is: 'came', who: u16(), name: str().toString() };
  else if (b[0] === 4) m = { is: 'left', who: u16() };
  else if (b[0] === 5) { m = { is: 'now', step: u32(), answered: u32(), waiting: u8() }; i += 58; m.others = u8(); i += 20 * m.others; }
  else throw new Error('unknown message ' + b[0]);
  if (i !== b.length) throw new Error(`message ${b[0]}: ${b.length} bytes, read ${i}`);
  return m;
}

// ---- a client through node's own WebSocket (an implementation that is not ours)
function client(first) {
  const ws = new WebSocket(`ws://127.0.0.1:${PORT}/`);
  ws.binaryType = 'arraybuffer';
  const c = { ws, got: [], closed: false, error: null };
  ws.onmessage = e => { try { c.got.push({ at: Date.now(), ...read(Buffer.from(e.data)) }); } catch (x) { c.error = x; console.error(x.message); } };
  ws.onclose = () => { c.closed = true; };
  ws.onerror = () => {};
  ws.onopen = () => { if (first) ws.send(first); };
  c.all = is => c.got.filter(m => m.is === is);
  c.until = async (f, ms = 3000) => { const t = Date.now(); while (Date.now() - t < ms) { const r = f(c); if (r) return r; await wait(5); } return null; };
  c.last = is => c.all(is).at(-1);
  return c;
}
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
const b = client(hello({ name: 'Bö ✓', key: randomBytes(16) }));
const wb = await b.until(c => c.last('welcome'));
check(wb && wb.key.length === 0 && wb.who !== wa.who, 'one that has a key gets none, and another number');
check(await a.until(c => c.last('came')?.name === 'Bö ✓') && await b.until(c => c.last('came')?.name === 'Ann'), 'both hear of each other by name');
for (const [why, what, h] of [[1, 'another protocol', { protocol: 1 }], [1, 'another world', { world: 99 }], [2, 'a wrong word', { word: 'x' }], [2, 'no word', { word: '' }],
  [3, 'a name of spaces', { name: '  ' }], [3, 'a name with a control character', { name: 'a\u0007b' }], [3, 'a name that is no text', { name: Buffer.from([0xff, 0xfe]) }]]) {
  const c = client(hello(h));
  await c.until(x => x.closed);
  check(c.closed && c.last('no')?.why === why && !c.last('welcome'), `${what} is told no, reason ${why}, and let go`);
}
for (const [what, first] of [['a step before the hello', step(1)], ['a name of 25 bytes', hello({ name: 'x'.repeat(25) })], ['a byte too many', Buffer.concat([hello(), Buffer.from([0])])], ['an empty message', Buffer.alloc(0)]]) {
  const c = client(first);
  await c.until(x => x.closed);
  check(c.closed && c.got.length === 0, `${what}: let go without a word`);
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
check(seq - f1.answered >= 0 && seq - f1.answered < 12 && f1.answered > 60, 'the last input is answered soon');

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
clearInterval(walking);
check(!a.closed && !b.closed && !a.error && !b.error && a.last('now').at > Date.now() - 500, 'the first two are still there, and could read all they got');
console.log(failed ? `${failed} FAILED` : 'ALL PASS');
process.exit(failed ? 1 : 0);
