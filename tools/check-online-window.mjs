// Drives the inventory window in online play, hidden: the proved server with a save that gives two players full packs, and two browsers that
// are these players, by mouse and by keys where the window says its things are (worldvk's onlinebag.rs). Dragging, wearing what lies there,
// changing a full pack for another, taking in hand with full hands, splitting, dropping a part, a full pack opened on the ground (one out,
// one in, all out), walking out of reach, another taking what one has open; in the end everything is there that was there.
// Usage (Git Bash or PowerShell): node tools/check-online-window.mjs     about a minute; pictures to build/online/window-*.png
//   first: bash tools/wsl.sh tools/build-server.sh and bash tools/wsl.sh tools/build-web.sh. check-online.mjs runs it at its end.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { serve, openBrowser } from './web-browser.mjs';
import { sleep, children, wsl, answer, until, last, shown, laid, button, onto, click, twice, drag, tap, hold } from './online-page.mjs';
import { wait, step, helloOf, open, clientOn } from '../world/worldserver/talk.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.includes('--help')) {
  console.log(readFileSync('tools/check-online-window.mjs', 'utf8').split('\n').slice(0, 6).join('\n'));
  process.exit(0);
}
const OUT = 'build/online';
const WORD = 'sesame';
const PORT = 20000 + Math.floor(Math.random() * 20000);
const SERVER = `ws://127.0.0.1:${PORT}/`;
mkdirSync(OUT, { recursive: true });

const WORDS = [...readFileSync('world/survival/src/item.rs', 'utf8').match(/pub const WORDS[^=]*= \[([^\]]*)\]/)[1].matchAll(/"(\w+)"/g)].map((m) => m[1]);
// (items with room inside them)
const ROOMY = new Set(['daypack', 'field_pack', 'hiking_pack', 'tactical_pack', 'jacket', 'hoodie', 'vest', 'cargo_pants', 'jeans']);

let failed = 0;
function check(what, good, seen = '') {
  if (!good) failed++;
  console.log(`${good ? 'PASS' : 'FAIL'} ${what}${good ? '' : `: ${typeof seen === 'string' ? seen : JSON.stringify(seen)}`}`);
}

// ---- the save: the fixture of before the grid inventory (its players stand together), with keys of the check's own and pockets of its own
const sha256 = (b) => createHash('sha256').update(b).digest();
const keyOf = (i) => sha256(Buffer.from(`only for the check ${i}`)).subarray(0, 16);
const [ANN, SEES, BOB] = [0, 1, 2]; // which of the save's players: Ann, one that only looks on and counts, and Bob
const POCKETS = { [ANN]: [['nails', 40], ['bandage', 3], ['water', 1], ['apple', 1], ['beanie', 1]], [BOB]: [['cap', 1], ['vest', 1], ['field_pack', 1]] };

// A save of format 3 (areas' save.rt): the head is 8 bytes of name, the format, the body's length and checksum.
// It becomes one of the island `stamp`, the server's own: of another one it would keep the bags, but not where the players stand.
function prepared(stamp) {
  const bytes = readFileSync('tools/fixtures/save3-full.bin');
  if (bytes.subarray(0, 8).toString() !== 'FANGSAVE' || bytes.readUInt16LE(8) !== 3) throw new Error('no save of format 3');
  const body = Buffer.from(bytes.subarray(22));
  body.writeUInt32LE(stamp, 0);
  let i = 0;
  const u8 = () => body[i++], u16 = () => (i += 2, body.readUInt16LE(i - 2)), skip = (n) => { i += n; };
  const text = () => { const n = u8(); skip(n); return body.subarray(i - n, i); };
  const each = (f) => Array.from({ length: u16() }, (_, k) => f(k));
  skip(12); text(); text();
  each((k) => { u16(); sha256(keyOf(k)).copy(text()); text(); text(); skip(1 + 58 + 4); });
  each(() => skip(8 + 8 + 2 + 2 + 2 + 1 + 2 + 1 + 8));
  text(); skip(4);
  const count = i;
  const bags = each(() => { const who = u16(); const n = u8(); skip(3 * n); return who; });
  const after = i;
  each(() => { skip(8 + 8 + 2 + 2 + 4 + 8); each(() => skip(10)); });
  const now = BigInt(Math.floor(Date.now() / 1000));
  each(() => { skip(4 + 1 + 2 + 2 + 2 + 12); body.writeBigUInt64LE(now, i); skip(8); });
  const given = bags.map((who, k) => {
    const things = POCKETS[k] ?? [];
    const out = Buffer.alloc(3 + 3 * things.length);
    out.writeUInt16LE(who, 0);
    out[2] = things.length;
    things.forEach(([word, n], j) => { out[3 + 3 * j] = WORDS.indexOf(word); out.writeUInt16LE(n, 4 + 3 * j); });
    return out;
  });
  const how = Buffer.alloc(2);
  how.writeUInt16LE(bags.length, 0);
  const whole = Buffer.concat([body.subarray(0, count), how, ...given, body.subarray(after)]);
  const head = Buffer.from(bytes.subarray(0, 22));
  head.writeUInt32LE(whole.length, 10);
  let sum = 0xcbf29ce484222325n;
  for (const b of whole) sum = BigInt.asUintN(64, sum * 0x100000001b3n + BigInt(b) + 1n);
  head.writeBigUInt64LE(sum, 14);
  return Buffer.concat([head, whole]);
}

// Turns towards a spot and walks to it, as near as a step goes.
async function walkTo(p, [x, y]) {
  for (let i = 0; i < 40; i++) {
    const s = last(p.log);
    const far = Math.hypot(s.at[0] - x, s.at[1] - y);
    if (far < 12) return;
    const off = Math.atan2(s.at[0] - x, s.at[1] - y) - s.facing;
    await p.evaluate(`fang.input.move(${Math.round(-Math.atan2(Math.sin(off), Math.cos(off)) / 0.0025)}, 0)`);
    await sleep(150);
    await hold(p, 'KeyW', Math.max(60, Math.min(250, far * 2)));
  }
}
const picture = async (p, name) => {
  const shot = await p.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(`${OUT}/window-${name}.png`, Buffer.from(shot.data, 'base64'));
};

const of = (s, word) => s.bag.filter((t) => t.word === word);
const inside = (s, place) => s.bag.filter((t) => t.at.startsWith(`in-${place}@`));
const on = (s, place) => s.bag.find((t) => t.at === place)?.word;
const words = (list) => list.map((t) => `${t.word}x${t.n}`).sort().join(' ');
const said = (s) => `${s.bag.map((t) => `${t.at}:${t.word}x${t.n}`).join(' ')} | near ${s.near.map((t) => `${t.id}:${t.word}x${t.n}`).join(' ')} | open ${s.looking ? `${s.looking.word} ${words(s.looking.things)}` : 'none'}`;
const lies = (s, word) => s.near.find((t) => t.word === word);
// A cell of a grid that nothing named lies in or near (things take some cells to the right and down of the one that names them): the last
// of the rows first.
function freeCell(list, place, wide, high) {
  const taken = list.filter((t) => t.at.startsWith(`${place}@`)).map((t) => t.at.split('@')[1].split(',').map(Number));
  for (let y = high - 1; y >= 0; y--) {
    for (let x = wide - 1; x >= 0; x--) {
      if (!taken.some(([a, b]) => x >= a - 1 && x <= a + 2 && y >= b - 1 && y <= b + 2)) return `${place}@${x},${y}`;
    }
  }
  throw new Error(`no free cell in ${place}`);
}

// ---- the one that only looks on: what it is told of the ground, and of what is in what lies there
const PROTOCOL = +/^const PROTOCOL: u16 = (\d+);/m.exec(readFileSync('world/worldserver/src/main.rt', 'utf8'))[1];
function lying(c) {
  const all = new Map();
  for (const m of c.all('lies')) if (m.count === 0) all.delete(m.id); else all.set(m.id, m);
  return all;
}
async function census(clients, others) {
  await wait(800);
  const total = new Map();
  const add = (word, n) => total.set(word, (total.get(word) ?? 0) + n);
  for (const s of others) for (const t of s.bag) add(t.word, t.n);
  for (const c of clients) for (const t of c.last('bag').pieces) add(WORDS[t.item], t.count);
  for (const t of lying(clients[0]).values()) {
    let pieces = null;
    if (ROOMY.has(WORDS[t.item])) {
      const c = clients[0];
      const n = c.all('cargo').length;
      c.ws.send(open(t.id));
      const m = await c.until((x) => x.all('cargo').slice(n).find((m) => m.id === t.id));
      c.ws.send(open(0));
      pieces = m && m.there ? m.pieces : null;
      if (!pieces) throw new Error(`the one that counts cannot look into a ${WORDS[t.item]} that lies there`);
    }
    for (const p of pieces ?? [t]) add(WORDS[p.item], p.count);
  }
  return [...total].sort().map(([w, n]) => `${w}x${n}`).join(' ');
}

const site = await serve('build/web', 0);
let pages = [], server = null, watcher = null, alive = null;
const started = Date.now();
try {
  const save = `${OUT}/window.bin`;
  // (a server that has only begun and ended says which island is its own)
  await wsl(`bash tools/server-parts.sh ${OUT} ${PORT} ${WORD} 1`).over;
  const stamp = parseInt(await answer(`bash tools/server-parts.sh ${OUT} stamp ${PORT}`), 16);
  writeFileSync(save, prepared(stamp));
  await wsl(`bash tools/server-parts.sh ${OUT} load ${PORT} ${save}`).over;
  server = wsl(`bash tools/server-parts.sh ${OUT} ${PORT} ${WORD} ${300 * 30}`);
  await until('the server', 30, () => / from \/tmp\//.test(server.text));
  const world = parseInt(/^worldserver:.* world ([0-9a-f]+) /m.exec(server.text)[1], 16);

  watcher = clientOn(PORT, helloOf({ protocol: PROTOCOL, world, key: keyOf(SEES), name: 'Sees', word: WORD }));
  let steps = 0;
  alive = setInterval(() => watcher.ws.readyState === 1 && watcher.ws.send(step(++steps)), 1000);
  await watcher.until((c) => c.last('bag') && c.last('now'), 15000);

  pages = await Promise.all(['build/web-profile', 'build/web-profile-2'].map((keep) => openBrowser(1280, 720, { keep })));
  const [ann, bob] = pages;
  const query = `FANG_VK_LAUNCHER=0&FANG_ONLINE=1&FANG_ONLINE_LOG=15&FANG_SURVHUD_LOG=1&FANG_SERVER=${encodeURIComponent(SERVER)}`;
  for (const [p, name, who] of [[ann, 'Ann', ANN], [bob, 'Bob', BOB]]) {
    await p.goto(`${site.url}/files.json`);
    const kept = `name=${name}\nserver=${SERVER}\nat=${SERVER}\nword=${WORD}\nkey=${keyOf(who).toString('hex')}\n`;
    await p.evaluate(`localStorage.clear(); localStorage.setItem('fang/fang-online.txt', btoa(${JSON.stringify(kept)}))`);
    await p.goto(`${site.url}/index.html?${query}`);
  }
  for (const p of pages) await until('a player with its bag', 60, () => last(p.log)?.stage === 'here' && last(p.log).bag !== 'empty' && shown(p));
  // (the page takes the mouse's motion only while it is captured)
  for (const p of pages) {
    for (const type of ['mousePressed', 'mouseReleased']) await p.send('Input.dispatchMouseEvent', { type, x: 640, y: 360, button: 'left', clickCount: 1 });
  }
  await until('the mouse', 10, async () => (await Promise.all(pages.map((p) => p.evaluate('fang.input.captured')))).every(Boolean));
  await sleep(3000); // (what had no room in the new pockets is laid down a stack at a time)
  const count = () => census([watcher], pages.map((p) => shown(p)));
  const first = await count();
  console.log(`     there is: ${first}`);

  let a;
  const see = () => (a = shown(ann));
  see();
  check('who has had a water, a bandage or a food has it on a key', ['water', 'bandage', 'apple'].every((w) => a.keys.has(w)), [...a.keys]);
  await tap(ann, 'KeyI');
  see();
  check('I opens the window, with the things on the body and in the pack', a.open && laid(ann)?.at.has('in-back@0,0') && on(a, 'back') === 'tactical_pack' && inside(a, 'back').length + inside(a, 'legs').length >= 4, said(a));

  // ---- by mouse: a drag within the bag, a part of a stack to another cell, and a part to the ground
  const nails = of(a, 'nails')[0];
  const there = freeCell(a.bag, 'in-back', 7, 9);
  await drag(ann, nails.at, there);
  see();
  check('a drag puts a thing into another cell of the bag', of(a, 'nails').length === 1 && of(a, 'nails')[0].at === there, [there, said(a)]);
  const other = freeCell(a.bag, 'in-back', 7, 9);
  await drag(ann, there, other, { half: true });
  see();
  check('with Ctrl half of a stack goes: split', of(a, 'nails').map((t) => t.n).join() === '20,20' && of(a, 'nails').some((t) => t.at === other), said(a));
  await drag(ann, other, 'ground', { half: true });
  see();
  check('half of a stack dragged to the ground falls, and the rest stays', lies(a, 'nails')?.n === 10 && of(a, 'nails').reduce((n, t) => n + t.n, 0) === 30, said(a));

  // ---- in hand: with the hands free, with them full, by a number key, and by the arrows and X
  await twice(ann, of(a, 'water')[0].at);
  see();
  check('a double click takes a thing in hand', on(a, 'hands') === 'water', said(a));
  await twice(ann, of(a, 'apple')[0].at);
  see();
  check('with full hands: what was there goes back and the other comes, in two wishes', on(a, 'hands') === 'apple' && of(a, 'water').length === 1 && of(a, 'water')[0].at !== 'hands', said(a));
  await tap(ann, `Digit${a.keys.get('water')}`);
  see();
  check('its key takes the water in hand', on(a, 'hands') === 'water', said(a));
  await tap(ann, `Digit${a.keys.get('water')}`);
  see();
  check('and puts it away', on(a, 'hands') === undefined && of(a, 'water').length === 1, said(a));
  // (a click marks; X drops what is marked)
  await click(ann, of(a, 'apple')[0].at);
  await tap(ann, 'KeyX');
  see();
  check('X drops the marked thing', of(a, 'apple').length === 0 && lies(a, 'apple'), said(a));
  await drag(ann, `near${lies(a, 'apple').id}`, freeCell(a.bag, 'in-back', 7, 9));
  see();
  check('and it is dragged back out of the vicinity', of(a, 'apple').length === 1 && !lies(a, 'apple'), said(a));

  // ---- Bob lets a cap, a vest and an empty pack fall
  await tap(bob, 'KeyI');
  let b = shown(bob);
  await drag(bob, 'head', 'ground');
  await drag(bob, 'vest', 'ground');
  await drag(bob, of(b, 'field_pack')[0].at, 'ground');
  await tap(bob, 'KeyI');
  see();
  b = shown(bob);
  check('what another drops is in the vicinity', ['cap', 'vest', 'field_pack'].every((w) => lies(a, w)) && on(b, 'head') === undefined && on(b, 'vest') === undefined, [said(a), said(b)]);

  // ---- wearing what is found, and a change of a full pack for another
  await drag(ann, `near${lies(a, 'vest').id}`, 'vest');
  see();
  check('a garment found on the ground is dragged onto the body and worn', on(a, 'vest') === 'vest' && !lies(a, 'vest'), said(a));
  const packed = words([...inside(a, 'back')]);
  await drag(ann, `near${lies(a, 'field_pack').id}`, 'back');
  see();
  check('a worn pack with things in it changes with another: it goes into the hands, with all that is in it', on(a, 'back') === 'field_pack' && on(a, 'hands') === 'tactical_pack' && words(inside(a, 'hands')) === packed && inside(a, 'back').length === 0, [packed, said(a)]);

  // ---- no room: to take something out of the pack in the hands, the pack would have to go away, and it goes into no cell
  const before = said(a);
  await onto(ann, inside(a, 'hands').find((t) => t.word === 'apple').at);
  await button(ann, true);
  await sleep(60);
  await button(ann, false);
  await sleep(60);
  await button(ann, true);
  await sleep(60);
  await button(ann, false);
  await until('"No room for that"', 3, () => shown(ann).said).catch(() => {});
  see();
  check('what has nowhere to go is said to have no room, and nothing is asked of the server', a.said && a.asked === 0 && said(a) === before, [before, said(a)]);

  // ---- the full pack on the ground: open, one out, one in, pictures, all out
  await drag(ann, 'hands', 'ground');
  see();
  const pack = lies(a, 'tactical_pack');
  check('the full pack is put down, and what is in it goes with it', pack && on(a, 'hands') === undefined && inside(a, 'hands').length === 0, said(a));
  if (a.looking?.id !== pack.id) await click(ann, `near${pack.id}`);
  see();
  check('a click opens it where it lies: what is in it is shown', a.looking?.id === pack.id && words(a.looking.things) === packed, [packed, said(a)]);
  const apple = a.looking.things.find((t) => t.word === 'apple');
  await drag(ann, `lying@${apple.at}`, freeCell(a.bag, 'in-back', 6, 7));
  see();
  check('one thing is dragged out of it', of(a, 'apple').length === 1 && !a.looking.things.some((t) => t.word === 'apple'), said(a));
  // (a bottle is tall, and lies turned in the jeans: the pack's upper left has room for it either way)
  await drag(ann, of(a, 'water')[0].at, 'lying@0,0');
  see();
  check('and something is put into it', of(a, 'water').length === 0 && a.looking.things.some((t) => t.word === 'water'), said(a));
  await sleep(400);
  await picture(ann, '1280x720');
  await ann.send('Emulation.setDeviceMetricsOverride', { width: 500, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(1500);
  await picture(ann, '500x900');
  await ann.send('Emulation.clearDeviceMetricsOverride');
  await sleep(1500);
  await tap(ann, 'KeyE');
  see();
  check('E takes all of it', a.looking?.id === pack.id && a.looking.things.length === 0 && ['water', 'apple', 'nails'].every((w) => of(a, w).length > 0) && of(a, 'nails').reduce((n, t) => n + t.n, 0) === 30, said(a));

  // ---- out of reach (the figure stands while the window is open, as in single player: it is shut, walked off, and opened again)
  await tap(ann, 'KeyI');
  // (backwards, or whichever way there is no wall; each way undone before the next)
  const from = last(ann.log).at;
  const facing = last(ann.log).facing;
  for (const out of ['KeyS', 'KeyA', 'KeyD', 'KeyW']) {
    for (let i = 0; i < 14 && lies(shown(ann), 'tactical_pack'); i++) await hold(ann, out, 250);
    if (!lies(shown(ann), 'tactical_pack')) break;
    await walkTo(ann, from);
  }
  const gone = Math.hypot(last(ann.log).at[0] - from[0], last(ann.log).at[1] - from[1]) * 0.03;
  await tap(ann, 'KeyI');
  see();
  check('walked out of reach, the pack is neither open nor in the vicinity', !a.looking && !lies(a, 'tactical_pack'), [`${gone.toFixed(1)} m`, facing, said(a)]);
  await tap(ann, 'KeyI');
  await walkTo(ann, from);
  await tap(ann, 'KeyI');
  see();
  check('and back again it is there', lies(a, 'tactical_pack')?.id === pack.id, said(a));

  // ---- another takes what one has open
  if (a.looking?.id !== pack.id) await click(ann, `near${pack.id}`);
  see();
  const had = a.looking?.id === pack.id;
  await tap(bob, 'KeyI');
  await drag(bob, `near${pack.id}`, 'hands');
  await sleep(600);
  see();
  b = shown(bob);
  check('when another takes the garment that is open, it shuts', had && !a.looking && !a.near.some((t) => t.id === pack.id) && on(b, 'hands') === 'tactical_pack', [had, said(a), said(b)]);
  await picture(bob, 'bob');

  // ---- by keys: M picks up what is marked, the arrows carry it, M puts it down
  see();
  const moved = of(a, 'apple')[0];
  await click(ann, moved.at);
  await tap(ann, 'KeyM');
  for (let i = 0; i < 12; i++) {
    await tap(ann, 'ArrowUp');
    if (shown(ann).spot !== moved.at && shown(ann).spot?.startsWith('in-')) break;
  }
  const spot = shown(ann).spot;
  await tap(ann, 'KeyM');
  see();
  check('by keys a thing is picked up, carried and put down', spot !== moved.at && a.bag.some((t) => t.word === moved.word && t.at === spot), [moved.at, spot, said(a)]);

  await tap(ann, 'KeyI');
  await tap(bob, 'KeyI');
  check('no wish was given up', pages.every((p) => shown(p).dropped === 0), pages.map((p) => shown(p).dropped));
  const at = await count();
  check('in the end everything is there that was there, over both players and the ground', at === first, [first, at]);
  const wrong = (await Promise.all(pages.map((p) => p.evaluate('window.fang.gpu.errors')))).flat().concat(pages.flatMap((p) => p.log.filter((l) => /^(exception|error)/.test(l))));
  check('no errors in the pages', wrong.length === 0, wrong.slice(0, 3));

  // ---- the line drops with the window open: nothing hangs, and it comes back
  await tap(ann, 'KeyI');
  const mark = ann.log.length;
  await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT}`).over;
  await server.over;
  await until('the page to notice', 15, () => ann.log.slice(mark).some((l) => / online: (away|greeted|welcome) /.test(l)));
  await until('the window to shut', 5, () => !shown(ann).open).catch(() => {});
  see();
  check('the line drops with the window open: it shuts, and nothing is under way', !a.open && a.asked === 0, said(a));
  server = wsl(`bash tools/server-parts.sh ${OUT} ${PORT} ${WORD} ${120 * 30}`);
  await until('to be back', 45, () => last(ann.log).stage === 'here');
  await sleep(1500);
  await tap(ann, 'KeyI');
  see();
  check('and opens again when the line is back, with the keys as they were', a.open && a.keys.has('water') && a.bag.length > 0, said(a));
} catch (e) {
  failed++;
  console.log(`FAIL ${e.message}`);
  for (const p of pages) console.log(p.log.filter((l) => l.includes('window:')).slice(-3).join('\n'));
  if (pages[0]) await picture(pages[0], 'failed').catch(() => {});
} finally {
  clearInterval(alive);
  if (watcher) watcher.ws.close();
  pages.forEach((p, i) => writeFileSync(`${OUT}/window-page-${i + 1}.txt`, p.log.join('\n')));
  if (server) writeFileSync(`${OUT}/window-server.txt`, server.text);
  await Promise.all(pages.map((p) => p.close()));
  site.close();
  await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT} forget`).over;
  for (const c of children) if (c.exitCode === null) c.kill();
}
console.log(`${failed ? `${failed} FAILED` : 'ALL PASS'} in ${((Date.now() - started) / 1000).toFixed(0)} s`);
process.exit(failed ? 1 : 0);
