// The grid inventory on a running server, from a save that a server of before it has written (tools/fixtures/save3-full.bin): what was in
// pockets has come over with nothing lost, a full pack goes from one player to another, two who reach for one thing in the same step get it
// once, and what no game of ours would ask changes nothing. Used by tools/check-server.sh.
//   node bags.mjs save IN OUT STAMP      OUT is IN with keys of the check's own for its eight players, and what lies on the ground let go of
//                                        just now (else it is gone by the server's own rule, being older than half an hour, when it starts);
//                                        and of the island STAMP, the server's own: of another one it would keep only the players and their bags
//   node bags.mjs first PORT WORLD KEPT  plays on the server that has that save, and leaves in KEPT what there is in the end
//   node bags.mjs again PORT WORLD KEPT  after the server has been killed and started again: it is all there still
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { wait, step, helloOf, move, drop, pick, open, clientOn, HANDS, TOP, LEGS, BACK, INSIDE, LYING, TEE, JEANS, TACTICAL_PACK } from './talk.mjs';

const sha256 = b => createHash('sha256').update(b).digest();
const keyOf = i => sha256(Buffer.from(`only for the check ${i}`)).subarray(0, 16);
const PLAYERS = 8;

// ---- what is in a save of format 3 (areas' save.rt), as far as this needs it
function saveOfThree(bytes) {
  if (bytes.subarray(0, 8).toString() !== 'FANGSAVE' || bytes.readUInt16LE(8) !== 3) throw new Error('no save of format 3');
  const body = bytes.subarray(22);
  let i = 0;
  const u8 = () => body[i++], u16 = () => (i += 2, body.readUInt16LE(i - 2)), skip = n => { i += n; };
  const text = () => { const n = u8(); skip(n); return body.subarray(i - n, i); };
  const each = f => Array.from({ length: u16() }, f);
  skip(12); text(); text();
  const hashes = each(() => { u16(); const hash = text(); text(); text(); skip(1 + 58 + 4); return hash; });
  each(() => skip(8 + 8 + 2 + 2 + 2 + 1 + 2 + 1 + 8));
  text(); skip(4);
  const bags = each(() => { const who = u16(); return { who, pockets: Array.from({ length: u8() }, () => [u8(), u16()]) }; });
  each(() => { skip(8 + 8 + 2 + 2 + 4 + 8); each(() => skip(10)); });
  const things = each(() => { skip(4); const item = u8(), count = u16(); skip(2 + 2 + 12); const touched = body.subarray(i, i + 8); skip(8); return [item, count, touched]; });
  if (i !== body.length) throw new Error(`the save is ${body.length} bytes, read ${i}`);
  return { body, hashes, bags, things };
}

const [, , what, one, two, three] = process.argv;

if (what === 'save') {
  const bytes = Buffer.from(readFileSync(one));
  const save = saveOfThree(bytes);
  if (save.hashes.length !== PLAYERS) throw new Error('eight players are expected');
  save.hashes.forEach((h, i) => sha256(keyOf(i)).copy(h));
  for (const [, , touched] of save.things) touched.writeBigUInt64LE(BigInt(Math.floor(Date.now() / 1000)));
  save.body.writeUInt32LE(parseInt(three, 16), 0);
  let sum = 0xcbf29ce484222325n;
  for (const b of save.body) sum = BigInt.asUintN(64, sum * 0x100000001b3n + BigInt(b) + 1n);
  bytes.writeBigUInt64LE(sum, 14);
  writeFileSync(two, bytes);
  process.exit(0);
}

const PORT = +one, WORLD = parseInt(two, 16), KEPT = three;
const PROTOCOL = +/^const PROTOCOL: u16 = (\d+);/m.exec(readFileSync(new URL('src/main.rt', import.meta.url), 'utf8'))[1];
let failed = 0;
const check = (ok, text) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${text}`); if (!ok) failed++; };

// (items with room inside them: survival's item.rs)
const ROOMY = new Set([41, 42, 43, TACTICAL_PACK, 48, 49, 50, 51, JEANS]);

async function join(i) {
  const c = clientOn(PORT, helloOf({ protocol: PROTOCOL, world: WORLD, key: keyOf(i), name: `P${i}`, word: 'sesame' }));
  await c.until(x => x.last('bag') && x.last('now'), 15000);
  return c;
}
const bag = c => c.last('bag').pieces;
/** What lies on the ground, as that client knows it. */
function lying(c) {
  const all = new Map();
  for (const m of c.all('lies')) if (m.count === 0) all.delete(m.id); else all.set(m.id, m);
  return all;
}
/** What is in the garment `id` as that client is told when it looks, the garment first; null: it cannot. */
async function look(c, id) {
  const n = c.all('cargo').length;
  c.ws.send(open(id));
  const m = await c.until(x => x.all('cargo').slice(n).find(m => m.id === id));
  c.ws.send(open(0));
  return m && m.there ? m.pieces : null;
}
const sum = (map, item, count) => map.set(item, (map.get(item) ?? 0) + count);
const words = map => [...map].sort((a, b) => a[0] - b[0]).map(([item, count]) => `${item}x${count}`).join(' ');
const cell = p => `${p.item}x${p.count}@${p.place},${p.x},${p.y}${p.turned ? 't' : ''}`;
const listed = pieces => pieces.map(cell).sort().join(' ');

/** Everything that there is: what everybody has, and what lies on the ground, with what is in it. */
async function census(clients) {
  await wait(700);
  const total = new Map();
  for (const c of clients) for (const p of bag(c)) sum(total, p.item, p.count);
  for (const t of lying(clients[0]).values()) {
    const inside = ROOMY.has(t.item) ? await look(clients[0], t.id) : null;
    if (inside) for (const p of inside) sum(total, p.item, p.count);
    else sum(total, t.item, t.count);
  }
  return words(total);
}

/** Sends, waits until nothing more is to come of it, and gives what lies there now and did not. */
async function ask(c, message, ms = 500) {
  const before = new Set(lying(c).keys());
  c.ws.send(message);
  await wait(ms);
  return [...lying(c).values()].filter(t => !before.has(t.id));
}
const at = (c, place, x = 0, y = 0) => bag(c).find(p => p.place === place && p.x === x && p.y === y);
/** So that the next thing can be taken in the hands. */
async function freeHands(c) {
  if (at(c, HANDS)) await ask(c, drop(HANDS));
  return !at(c, HANDS);
}

const clients = [];
let steps = 0;
const alive = setInterval(() => { steps++; for (const c of clients) if (c.ws.readyState === 1) c.ws.send(step(steps)); }, 1000);
for (let i = 0; i < PLAYERS; i++) clients.push(await join(i));
// (who stand together at one cupboard, and one who is farther off than an arm reaches)
const [a, , c, , far] = clients;

if (what === 'first') {
  const fixture = saveOfThree(readFileSync(new URL('../../tools/fixtures/save3-full.bin', import.meta.url)));
  const expected = new Map();
  for (const b of fixture.bags) for (const [item, count] of b.pockets) if (count > 0) sum(expected, item, count);
  for (const [item, count] of fixture.things) sum(expected, item, count);
  for (let i = 0; i < PLAYERS; i++) for (const item of [TEE, JEANS, TACTICAL_PACK]) sum(expected, item, 1);
  // (what had no room is laid down a stack at a time)
  await wait(4000);
  check(clients.every(x => x.last('bag') && at(x, TOP)?.item === TEE && at(x, LEGS)?.item === JEANS && at(x, BACK)?.item === TACTICAL_PACK),
    'a save of before the grid inventory: everybody has a T-shirt, jeans and a tactical pack on');
  const first = await census(clients);
  check(first === words(expected), `and nothing is lost (${lying(a).size} things lie at feet and about: ${first})`);

  // ---- a full pack from one to another
  const inPack = bag(a).filter(p => p.place === INSIDE + BACK);
  const laid = (await ask(a, drop(BACK))).filter(t => t.item === TACTICAL_PACK);
  const id = laid[0]?.id;
  check(laid.length === 1 && !at(a, BACK) && !bag(a).some(p => p.place === INSIDE + BACK) && inPack.length > 0 && lying(c).has(id),
    `one lets go of a pack with ${inPack.length} things in it: it lies there, for the other too`);
  check(await c.until(x => x.all('came').filter(m => m.name === 'P0').at(-1)?.looks[3] === 0), 'and the other sees the figure without it');
  check(await look(far, id) === null, 'one who stands too far off cannot look into it');
  const farHad = listed(bag(far));
  await ask(far, pick(id));
  await ask(far, move([LYING, 0, 0], [HANDS, 0, 0], 1, id));
  check(listed(bag(far)) === farHad && lying(a).has(id), 'nor pick it up, nor take anything out of it');
  await ask(c, drop(BACK));
  check(await freeHands(c), 'the other takes off the own pack, and has the hands free');
  let n = c.all('cargo').length;
  c.ws.send(open(id));
  let inside = (await c.until(x => x.all('cargo').slice(n).at(-1)))?.pieces ?? [];
  const relabelled = inPack.map(p => ({ ...p, place: INSIDE }));
  check(inside[0]?.item === TACTICAL_PACK && listed(inside.slice(1)) === listed(relabelled), 'looks into the one that lies there, and sees what was in it, each thing where it was');
  const e = inside[1];
  if (e) {
    a.ws.send(open(id));
    await wait(300);
    n = c.all('cargo').length;
    const seenByA = a.all('cargo').length;
    await ask(c, move([LYING, e.x, e.y], [HANDS, 0, 0], e.count, id));
    const after = c.all('cargo').slice(n).at(-1)?.pieces ?? [];
    check(at(c, HANDS)?.item === e.item && after.length === inside.length - 1, 'takes one thing out of it, and is told how it is now');
    check(listed(a.all('cargo').slice(seenByA).at(-1)?.pieces ?? []) === listed(after), 'and so is the other one who has it open');
    a.ws.send(open(0));
    await ask(c, move([HANDS, 0, 0], [LYING, e.x, e.y], e.count, id, e.turned));
    check(!at(c, HANDS) && listed(c.last('cargo').pieces) === listed(inside), 'puts it back where it was');
    await ask(c, move([LYING, e.x, e.y], [HANDS, 0, 0], e.count, id));
  }
  check(await census(clients) === first, 'and the counts add up');
  const rest = (await look(c, id)).slice(1);
  c.ws.send(open(id));
  await wait(300);
  n = c.all('cargo').length;
  await ask(c, pick(id, [BACK, 0, 0]));
  check(at(c, BACK)?.item === TACTICAL_PACK && listed(bag(c).filter(p => p.place === INSIDE + BACK)) === listed(rest.map(p => ({ ...p, place: INSIDE + BACK }))) && !lying(a).has(id),
    'puts the pack on with all that is in it, and it lies there no more');
  check(c.all('cargo').slice(n).at(-1)?.there === 0, 'and the look into it is over');
  check(await a.until(x => x.all('came').filter(m => m.name === 'P2').at(-1)?.looks[3] === 4) && await census(clients) === first, 'the other sees the pack on the figure, and the counts add up');

  // ---- a change of clothes: a garment onto a place of the body that is taken
  const tees = () => [...lying(a).values()].filter(t => t.item === TEE);
  const x = (await ask(a, drop(TOP))).find(t => t.item === TEE);
  await freeHands(c);
  await ask(c, pick(x?.id, [TOP, 0, 0]));
  check(x && at(c, TOP)?.item === TEE && at(c, HANDS)?.item === TEE && !lying(a).has(x.id),
    'one puts on a T-shirt off the ground: the one worn before goes into the free hands');
  const spare = bag(c).find(p => p.item === TEE && p.place >= INSIDE);
  const y = spare && (await ask(c, drop(spare.place, spare.x, spare.y))).find(t => t.item === TEE);
  const had = new Set(tees().map(t => t.id));
  await ask(c, pick(y?.id, [TOP, 0, 0]));
  check(y && at(c, TOP)?.item === TEE && at(c, HANDS)?.item === TEE && !lying(a).has(y.id) && tees().filter(t => !had.has(t.id)).length === 1,
    'and with the hands full, the one worn before lies at its feet');
  const before = listed(bag(c));
  const about = tees().length;
  await ask(c, move([HANDS, 0, 0], [TOP, 0, 0], 1));
  check(listed(bag(c)) === before && tees().length === about, 'the one in the hands dragged onto the body changes with the one there');
  // and out of an open pack
  const open2 = (await ask(c, drop(BACK))).find(t => t.item === TACTICAL_PACK)?.id;
  let put = null;
  for (let cy = 0; cy < 6 && !put; cy++) {
    for (let cx = 0; cx < 8 && !put; cx++) {
      c.ws.send(move([HANDS, 0, 0], [LYING, cx, cy], 1, open2));
      await wait(150);
      if (!at(c, HANDS)) put = [cx, cy];
    }
  }
  const teesIn = async () => ((await look(c, open2)) ?? []).filter(p => p.item === TEE).length;
  const inIt = await teesIn();
  if (put) await ask(c, move([LYING, put[0], put[1]], [TOP, 0, 0], 1, open2));
  check(put && inIt === 1 && at(c, TOP)?.item === TEE && at(c, HANDS)?.item === TEE && await teesIn() === 0,
    'and so does one dragged out of an open pack onto the body');
  await ask(c, pick(open2, [BACK, 0, 0]));
  await freeHands(c);
  check(await census(clients) === first, 'and the counts add up');

  // ---- two reach for one garment in the same step
  let once = 0, rounds = 0;
  let holder = a, worn = at(a, LEGS);
  for (let round = 0; round < 10 && holder && worn; round++) {
    const down = (await ask(holder, drop(worn.place, worn.x, worn.y))).find(t => t.item === worn.item);
    if (!down) break;
    const had = [a, c].map(x => bag(x).filter(p => p.item === worn.item).length);
    const before = [a, c].map(x => bag(x).map(cell));
    c.ws.send(pick(down.id));
    a.ws.send(pick(down.id));
    await wait(600);
    const got = [a, c].map((x, k) => bag(x).filter(p => p.item === worn.item).length - had[k]);
    rounds++;
    if (got[0] + got[1] === 1 && !lying(a).has(down.id)) once++;
    holder = got[0] === 1 ? a : got[1] === 1 ? c : null;
    worn = holder && bag(holder).find(p => p.item === down.item && !before[holder === a ? 0 : 1].includes(cell(p)));
  }
  check(rounds === 10 && once === 10, `two reach for one pair of jeans at once, ${rounds} times: each time one of them has it (${once})`);
  check(await census(clients) === first, 'and the counts add up');
  // and for one thing in an open garment
  const packs = (await ask(c, drop(BACK))).filter(t => t.item === TACTICAL_PACK);
  const box = packs[0]?.id;
  await freeHands(a);
  await freeHands(c);
  let taken = 0, tries = 0;
  for (let round = 0; round < 5; round++) {
    const f = ((await look(c, box)) ?? [])[1];
    if (!f) break;
    c.ws.send(move([LYING, f.x, f.y], [HANDS, 0, 0], f.count, box));
    a.ws.send(move([LYING, f.x, f.y], [HANDS, 0, 0], f.count, box));
    await wait(500);
    tries++;
    const holders = [a, c].filter(x => at(x, HANDS)?.item === f.item);
    if (holders.length === 1) {
      taken++;
      await ask(holders[0], move([HANDS, 0, 0], [LYING, f.x, f.y], f.count, box, f.turned));
    }
  }
  check(tries === 5 && taken === 5, `two drag one thing out of an open pack at once, ${tries} times: one of them gets it (${taken})`);
  check(await census(clients) === first, 'and the counts add up');

  // ---- what no game of ours would ask
  await freeHands(c);
  const state = async () => [listed(bag(a)), listed(bag(c)), listed(bag(far)), listed((await look(c, box)) ?? []),
    [...lying(a).values()].map(t => `${t.id}:${t.item}x${t.count}`).sort().join(' ')].join(' | ');
  const was = await state();
  const e1 = bag(a).find(p => p.place >= INSIDE) ?? at(a, LEGS) ?? at(c, LEGS);
  // (one thing onto the cells of another, in what lies open)
  const there = ((await look(c, box)) ?? []).slice(1);
  const q = there[0], o = there.find(p => p.item !== q?.item);
  check(q && o && e1 && e1.item !== q.item, 'there are two things in the open pack to lay one onto the other');
  const own = [e1.place, e1.x, e1.y];
  const bad = [
    move(own, [200, 0, 0], e1.count), move(own, [INSIDE + 7, 255, 255], e1.count), move(own, [HANDS, 9, 9], e1.count), move([255, 255, 255], [HANDS, 0, 0], 1),
    move(own, [HANDS, 0, 0], 0), move(own, [HANDS, 0, 0], 65535), move(own, [TOP, 0, 0], e1.count),
    move([TOP, 0, 0], [INSIDE + TOP, 0, 0], 1), move([LEGS, 0, 0], [INSIDE + LEGS, 0, 0], 1),
    move([LYING, 0, 0], [HANDS, 0, 0], 1, 999999), move([LYING, 200, 200], [HANDS, 0, 0], 1, box), move(own, [LYING, 0, 0], e1.count, 999999),
    move([LYING, 0, 0], [LYING, 0, 0], 65535, box), drop(200, 200, 200), drop(HANDS), drop(LYING), pick(999999), pick(box, [200, 0, 0]),
    move([LYING, o?.x, o?.y], [LYING, q?.x, q?.y], o?.count, box), move(own, [LYING, q?.x, q?.y], e1.count, box),
    // (a full pack into a grid: into the pocket of one's own jeans, and into the hands of nobody who has no room)
    pick(box, [INSIDE + LEGS, 0, 0]), pick(box, [INSIDE + BACK, 0, 0]), open(999999),
  ];
  for (const m of bad) await ask(a, m, 120);
  for (const m of bad) await ask(c, m, 120);
  await ask(far, pick(box));
  check(await state() === was, `${bad.length} things that cannot be, from two who are there, and one out of reach: nothing changes`);
  // a pack with things in it into its own room
  await ask(c, pick(box, [BACK, 0, 0]));
  // (and in one's own room, one thing onto the cells of another)
  const stowed = bag(c).filter(p => p.place === INSIDE + BACK);
  const w = stowed[0], v = stowed.find(p => p.item !== w?.item);
  const neat = listed(bag(c));
  await ask(c, move([INSIDE + BACK, v?.x, v?.y], [INSIDE + BACK, w?.x, w?.y], v?.count));
  check(w && v && listed(bag(c)) === neat, 'one thing does not go onto the cells of another');
  const full = await state();
  await ask(c, move([BACK, 0, 0], [INSIDE + BACK, 0, 0], 1));
  await ask(c, move([BACK, 0, 0], [INSIDE + LEGS, 0, 0], 1));
  check(at(c, BACK)?.item === TACTICAL_PACK && await state() === full, 'a full pack does not go into itself, nor into a pocket');
  check(clients.every(x => !x.closed && !x.error), 'and all eight are still there');
  const end = await census(clients);
  check(end === first, `in the end there is what there was in the beginning`);
  writeFileSync(KEPT, JSON.stringify({ end, bags: clients.map(x => listed(bag(x))), lying: [...lying(a).keys()].sort((x, y) => x - y) }));
  // (the server saves every half minute: it is killed after that, without a last word)
  await wait(32000);
} else {
  const kept = JSON.parse(readFileSync(KEPT, 'utf8'));
  await wait(1500);
  check(clients.every((x, i) => x.last('bag') && listed(bag(x)) === kept.bags[i]), 'killed and started again: everybody has what they had, each thing where it was');
  check([...lying(a).keys()].sort((x, y) => x - y).join() === kept.lying.join() && await census(clients) === kept.end, 'what lay there lies there, with what is in it, and the counts add up');
}
clearInterval(alive);
for (const x of clients) x.ws.close();
console.log(failed ? `${failed} FAILED` : 'ALL PASS');
process.exit(failed ? 1 : 0);
