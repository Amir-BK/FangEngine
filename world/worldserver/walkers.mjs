// A full house: 32 players who walk about on a running worldserver, each its own way. Usage: node walkers.mjs PORT WORD SECONDS WORLD
// WORLD is the world's stamp as the server prints it. Prints PASS and FAIL lines, "ALL PASS" last. Used by tools/check-container.sh.
import { readFileSync } from 'node:fs';

const PORT = +process.argv[2], WORD = process.argv[3], SECONDS = +process.argv[4], WORLD = parseInt(process.argv[5], 16);
const PROTOCOL = +/^const PROTOCOL: u16 = (\d+);/m.exec(readFileSync(new URL('src/main.rt', import.meta.url), 'utf8'))[1];
const PLAYERS = 32, STEP = 1000 / 30, SPRINT = 1;
let failed = 0;
const check = (ok, text) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${text}`); if (!ok) failed++; };
const text = (s) => { const b = Buffer.from(s); return Buffer.concat([Buffer.from([b.length]), b]); };
function hello(name) {
  const head = Buffer.alloc(7);
  head[0] = 1; head.writeUInt16LE(PROTOCOL, 1); head.writeUInt32LE(WORLD, 3);
  return Buffer.concat([head, text(''), text(name), text(WORD), text('')]);
}
function step(seq, yaw, held) {
  const b = Buffer.alloc(14);
  b[0] = 2; b.writeUInt32LE(seq, 1); b[5] = 255; b[6] = 128; b.writeUInt16LE(held, 7); b.writeUInt16LE(yaw & 65535, 9); b.writeUInt16LE(16384, 11);
  return b;
}
const all = Array.from({ length: PLAYERS }, (_, k) => {
  const c = { ws: new WebSocket(`ws://127.0.0.1:${PORT}/`), seq: 0, yaw: k * 2048, reports: 0, way: 0, at: null, others: 0, bytes: 0, longest: 0, heard: 0, over: false };
  c.ws.binaryType = 'arraybuffer';
  c.ws.onopen = () => c.ws.send(hello(`W${k}`));
  c.ws.onclose = () => { c.over = true; };
  c.ws.onerror = () => {};
  c.ws.onmessage = (e) => {
    const b = Buffer.from(e.data), now = performance.now();
    c.bytes += b.length;
    if (b[0] !== 5) return;
    const at = [b.readDoubleLE(10), b.readDoubleLE(18)];
    if (c.at) { c.way += Math.hypot(at[0] - c.at[0], at[1] - c.at[1]); c.longest = Math.max(c.longest, now - c.heard); }
    c.at = at; c.heard = now; c.reports++; c.others = b[68];
  };
  return c;
});
const here = () => all.filter((c) => c.at).length;
for (const end = Date.now() + 20000; here() < PLAYERS && Date.now() < end;) await new Promise((r) => setTimeout(r, 50));
check(here() === PLAYERS, `${here()} players are in`);
for (const c of all) Object.assign(c, { reports: 0, way: 0, bytes: 0, longest: 0 });
const from = performance.now();
let sent = 0;
await new Promise((done) => {
  const timer = setInterval(() => {
    const now = performance.now() - from;
    for (; sent * STEP < now; sent++) {
      for (const [k, c] of all.entries()) {
        if (sent % 60 === k) c.yaw += Math.floor((Math.random() - 0.5) * 30000); // another way every two seconds
        if (c.at && !c.over) c.ws.send(step(++c.seq, c.yaw, k % 2 ? SPRINT : 0));
      }
    }
    if (now > SECONDS * 1000) { clearInterval(timer); done(); }
  }, 5);
});
const took = (performance.now() - from) / 1000, sum = (f) => all.reduce((n, c) => n + f(c), 0);
check(all.every((c) => !c.over), 'and none was let go');
const slow = Math.min(...all.map((c) => c.reports / took));
check(slow > 14, `everybody gets ${slow.toFixed(1)} reports a second or more`);
check(Math.max(...all.map((c) => c.longest)) < 500, `and never waited longer than ${Math.max(...all.map((c) => c.longest)).toFixed(0)} ms for one`);
check(sum((c) => c.way) * 0.03 > PLAYERS * took * 0.5, `they walked ${(sum((c) => c.way) * 0.03).toFixed(0)} m in ${took.toFixed(0)} s, seeing ${Math.max(...all.map((c) => c.others))} others at most`);
console.log(`     ${(sum((c) => c.bytes) / PLAYERS / took / 1024).toFixed(1)} KB a second to each`);
for (const c of all) c.ws.close();
console.log(failed ? `${failed} FAILED` : 'ALL PASS');
process.exit(failed ? 1 : 0);
