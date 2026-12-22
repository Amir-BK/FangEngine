// survival-loot.mjs - checks the loot tables and rolls of the Rust port (examples/survival/src/loot.rs) against the ORIGINAL
// JavaScript of the game: public/loot-table.js (the residential zone, its room rows, the zombie rows), loot-rules.js rollZone,
// sim/bodies.js rollBodyContents, the loot lists of public/furniture-types.js, the zombie amounts and SEARCH in sim/search.js.
// `survivalcheck golden-loot` prints the port's tables and, for each case, the random numbers it drew with what they gave; the
// original is fed the same numbers. Nothing is tolerated. Not compared: where in a room the things end up, and the pistol, the
// floor share (both the port's own) and which food a "food" is (items' random_food).
//
//   node tools/golden/survival-loot.mjs [--root D:/Repositories/ZombieGame] -- <survivalcheck command...>   (`golden-loot` is appended)
//   node tools/golden/survival-loot.mjs --file out.txt       (compare a saved `survivalcheck golden-loot` output)
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame', file = null, cmd = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--file') file = argv[++i];
  else if (argv[i] === '--') { cmd = argv.slice(i + 1); break; }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (!file && !(cmd && cmd.length)) { console.error('usage: survival-loot.mjs [--root dir] (--file out.txt | -- survivalcheck command...)'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const { LOOT_TABLE } = await imp('public/loot-table.js');
const { rollZone } = await imp('public/loot-rules.js');
const { FURNITURE, LAB_PROPS } = await imp('public/furniture-types.js');
// sim/bodies.js and sim/search.js bring the server's game with them; importing them starts nothing.
const { rollBodyContents } = await imp('sim/bodies.js');
const { SEARCH } = await imp('sim/search.js');

let text;
if (file) text = readFileSync(file, 'utf8');
else {
  const r = spawnSync(cmd[0], [...cmd.slice(1), 'golden-loot'], { encoding: 'utf8', maxBuffer: 1 << 26 });
  if (r.status !== 0) { console.error('the command failed', r.status, r.error || r.stderr); process.exit(2); }
  text = r.stdout;
}

let bad = 0;
const counts = {};
const same = (got, want, what) => {
  if (got !== want && bad++ < 10) console.log(`MISMATCH ${what}\n  port     ${got}\n  original ${want}`);
};
const pairs = (o) => ['-', ...Object.entries(o ?? {}).map(([k, v]) => `${k}:${v}`)].join(' ');
const feed = (rolls) => {
  let i = 0;
  const next = () => (i < rolls.length ? rolls[i++] : NaN);
  next.used = () => i;
  return next;
};
const zone = LOOT_TABLE.zones['indoors.residential'];
for (const line of text.split('\n').map((l) => l.trim()).filter(Boolean)) {
  const word = line.split(' ')[0];
  counts[word] = (counts[word] ?? 0) + 1;
  const parts = line.slice(word.length + 1).split('|').map((p) => p.trim());
  if (word === 'search') {
    same(parts[0], [SEARCH.containerSeconds, SEARCH.bodySeconds, SEARCH.containerReach, SEARCH.bodyReach, SEARCH.noiseRadius, SEARCH.sneakTime, SEARCH.sneakNoise, SEARCH.moveTolerance].join(' '), 'search numbers');
  } else if (word === 'zone') {
    same(parts[0], `${zone.count[0]} ${zone.count[1]} ${pairs(zone.distribution)}`, 'zone distribution');
    same(parts[1], pairs(zone.collection), 'zone collection');
  } else if (word === 'room') {
    const name = parts[0].split(' ')[0], row = LOOT_TABLE.rooms[name];
    same(parts[0], `${name} ${row.count} ${pairs(row.weights)}`, `room ${name}`);
    same(parts[1], pairs(row.collection), `room ${name} collection`);
  } else if (word === 'zombie') {
    const [name] = parts[0].split(' '), row = LOOT_TABLE.zombie[name];
    same(parts[0], `${name} ${pairs(row.collection)}`, `zombie row ${name}`);
    same(Number(parts[1]), row.amounts.dirtyClothes, `zombie ${name}: dirty clothes`);
  } else if (word === 'list') {
    const [name, list = ''] = parts[0].split(' ');
    same(list, (FURNITURE[name] ?? LAB_PROPS[name]).loot.join(','), `loot list of ${name}`);
  } else if (word === 'roll') {
    const rng = feed(parts[1].split(' ').filter(Boolean).map(Number));
    const got = rollZone(rng, LOOT_TABLE, 'indoors.residential', parts[0]);
    same(parts[2], got.join(','), `room roll ${counts.roll} (${parts[0]})`);
    same(rng.used(), parts[1].split(' ').filter(Boolean).length, `room roll ${counts.roll}: numbers drawn`);
  } else if (word === 'body') {
    const rng = feed(parts[1].split(' ').filter(Boolean).map(Number));
    // every name is compared; an amount only where the port has an item ("?" otherwise)
    const port = parts[2].split(',').filter(Boolean);
    const want = rollBodyContents(LOOT_TABLE, parts[0], rng).map((c, i) => `${c.type}:${port[i]?.endsWith(':?') ? '?' : c.amount}`);
    same(port.join(','), want.join(','), `body roll ${counts.body} (${parts[0]})`);
    same(rng.used(), parts[1].split(' ').filter(Boolean).length, `body roll ${counts.body}: numbers drawn`);
  } else {
    console.log('unknown line', line);
    bad++;
  }
}
const total = Object.entries(counts).map(([k, v]) => `${v} ${k}`).join(', ');
if (!counts.roll || !counts.body || !counts.zone || counts.room !== 5 || counts.zombie !== 5) { console.log('FAIL: lines are missing:', total); process.exit(1); }
console.log(bad ? `FAIL: ${bad} mismatches (${total})` : `PASS: equal to the original (${total})`);
process.exit(bad ? 1 : 0);
