// houses.mjs - checks the Rust port of ZombieGame's house planner (examples/worldgen/src/house*.rs) against the ORIGINAL JavaScript
// (public/floorplan.js planHouse, plus plan-walls.js planTemplate, stairs.js planStairs), plan for plan, as a text dump.
//
//   node tools/golden/houses.mjs [--root D:/Repositories/ZombieGame/public]          prints the JavaScript text
//   node tools/golden/houses.mjs [--root ...] --compare FILE                          compares it with FILE (housecheck golden) and names the first difference
//
// Cases: (2,2 bungalow), (3,2 bungalow), (3,2 family), seeds 0..199 each. The plan's generator is makeRng(String(seed), 'house');
// the stair's is makeRng(String(seed), 'house', 'stairs'), as a family house's stair is planned in the game with its own stream.
// Every number is an integer, so the text must be identical. Nothing is tolerated and no seed is skipped.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame/public', file = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--compare') file = argv[++i];
  else if (argv[i] === '--help') { console.log('usage: houses.mjs [--root dir] [--compare FILE]'); process.exit(0); }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const fp = await imp('floorplan.js');
const pw = await imp('plan-walls.js');
const stairs = await imp('stairs.js');
const zl = await imp('zone-loot.js');

const CASES = [[2, 2, 'bungalow'], [3, 2, 'bungalow'], [3, 2, 'family']];
const SEEDS = 200;
const NAMES = (v) => (v == null ? '.' : String(v));
const pts = (list) => (list.length ? list.map((p) => p.join(',')).join(';') : '-');

function dumpFloor(out, label, p) {
  out.push(`${label} mw ${p.mw} mh ${p.mh} cw ${p.cw} ch ${p.ch} floor ${p.floor ?? '-'} fallback ${p.fallback ? 1 : 0} restarts ${p.restarts ?? '-'}`);
  for (const row of p.modules) out.push(`  modules ${row.join(' ')}`);
  out.push(`  rooms ${p.rooms.length}`);
  for (const r of p.rooms) {
    out.push(`  room ${r.id} ${r.type} half ${r.half ? 1 : 0} modules ${pts(r.modules ?? [])} units ${pts(r.units ?? [])}`);
  }
  out.push(`  roomOf ${p.roomOf.map((row) => row.map(NAMES).join(' ')).join(' / ')}`);
  out.push(`  fineOf ${p.fineOf.map((row) => row.map(NAMES).join(' ')).join(' / ')}`);
  out.push(`  doors ${p.doors.length}`);
  for (const d of p.doors) {
    out.push(`  door ${d.kind} ${d.a} ${NAMES(d.b)} ${d.cellX} ${d.cellY} ${d.rotation} ${d.w}`);
  }
  const t = pw.planTemplate(p);
  out.push(`  template ${t.cw} ${t.ch} pieces ${t.pieces.length}`);
  for (const q of t.pieces) {
    let flags = q.outer ? 'outer' : q.inner ? 'inner' : '-';
    if (q.stub) flags += ' stub';
    if (q.window) flags += ` window room=${q.room} len=${q.len} floor=${q.floor} locked=${q.locked ? 1 : 0}`;
    out.push(`  piece ${q.type} ${q.cellX} ${q.cellY} ${q.rotation} box ${q.box.join(' ')} ${flags}`);
  }
}

function dumpPlan(out, mw, mh, arch, seed) {
  const rng = zl.makeRng(String(seed), 'house');
  const p = fp.planHouse(mw, mh, rng, { archetype: arch });
  out.push(`plan ${mw} ${mh} ${arch} seed ${seed} fallback ${p.fallback ? 1 : 0} floors ${p.floors} upper ${p.upper.length}`);
  dumpFloor(out, 'ground', p);
  p.upper.forEach((u, k) => dumpFloor(out, `upper ${k + 1}`, u));
  let stair = null;
  if (p.floors > 1) stair = stairs.planStairs(p, pw.planTemplate(p), zl.makeRng(String(seed), 'house', 'stairs'));
  if (!stair) out.push('stair none');
  else out.push(`stair ${stair.i} ${stair.j} ${stair.w} ${stair.h} lo ${stair.lo.i} ${stair.lo.j} hi ${stair.hi.i} ${stair.hi.j}`);
}

const out = [];
for (const [mw, mh, arch] of CASES) for (let seed = 0; seed < SEEDS; seed++) dumpPlan(out, mw, mh, arch, seed);
const text = out.join('\n') + '\n';

if (file === null) {
  process.stdout.write(text);
} else {
  const want = readFileSync(file, 'utf8').split('\n');
  const got = text.split('\n');
  for (let k = 0; k < Math.max(want.length, got.length); k++) {
    if (want[k] !== got[k]) {
      console.log(`FIRST DIFFERENCE at line ${k + 1}`);
      console.log(`  original: ${got[k] ?? '(end)'}`);
      console.log(`  port:     ${want[k] ?? '(end)'}`);
      process.exit(1);
    }
  }
  console.log(`identical: ${got.length} lines, ${CASES.length * SEEDS} plans`);
}
