// golden.mjs - checks the Rust/Rattle port in world/worldgen against the ORIGINAL JavaScript of the game.
//
//   node tools/golden/golden.mjs [--root D:/Repositories/ZombieGame/public] [--dump expected.bin] -- <worldcheck command...>
//   node tools/golden/golden.mjs --file out.bin        (compare a saved worldcheck output instead of running it)
//
// The original modules are imported as they are (legacy height field and grid towns: ZG_GRADED_TERRAIN=0, ZG_ORGANIC_TOWNS=0).
// Their private helpers (hashString, mix, vnoise, latticeNoise) are not exported, so the script cuts their source text out of the
// original files at run time and evaluates it unchanged (sliceDecl); nothing is copied into this repository.
// --streets FILE: the original with our street plans, which are not its own (streets.mjs). check-golden.sh always gives it.
// worldcheck prints the same samples as little-endian f64 in the order of the sections below; keep both in step.
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import { useStreets } from './streets.mjs';

process.env.ZG_GRADED_TERRAIN = '0';
process.env.ZG_ORGANIC_TOWNS = '0';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame/public', dump = null, file = null, cmd = null, streets = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--dump') dump = argv[++i];
  else if (argv[i] === '--file') file = argv[++i];
  else if (argv[i] === '--streets') streets = argv[++i];
  else if (argv[i] === '--') { cmd = argv.slice(i + 1); break; }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (streets) useStreets(streets);
if (!file && !(cmd && cmd.length)) { console.error('usage: golden.mjs [--root dir] [--dump f] (--file out.bin | -- command...)'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const src = (f) => readFileSync(path.join(root, f), 'utf8');

// Cuts the top-level declaration of `name` (const arrow function or function) out of source text.
function sliceDecl(text, name) {
  const re = new RegExp(`^(?:export )?(?:const ${name}\\s*=|function ${name}\\s*\\()`, 'm');
  const m = re.exec(text);
  if (!m) throw new Error(`declaration of ${name} not found`);
  let depth = 0, seen = false, i = m.index;
  for (; i < text.length; i++) {
    const ch = text[i];
    if (ch === '{') { depth++; seen = true; }
    else if (ch === '}') { depth--; if (depth === 0 && seen && text.slice(m.index, m.index + 9) === 'function ') { i++; break; } }
    else if (ch === ';' && depth === 0) { i++; break; }
  }
  return text.slice(m.index, i);
}
const privateFns = (file, names) => new Function(names.map((n) => sliceDecl(src(file), n)).join('\n') + `\nreturn { ${names.join(', ')} };`)();

const wf = await imp('water-field.js');
const [gc, art, tree, seeded, loot, macro, town, biomes, th] = await Promise.all([
  imp('ground-colour.js'), imp('art-style.js'), imp('tree-style.js'), imp('seeded-random.js'), imp('zone-loot.js'),
  imp('macro-biome.js'), imp('town-roads.js'), imp('biomes.js'), imp('terrain-height.js'),
]);
const T = privateFns('terrain-height.js', ['hashString', 'mix', 'smooth', 'vnoise']);      // vnoise(sh, salt, x, y, wave): a*(1-fx) + b*fx
const W = privateFns('world-chunk.js', ['hashInt']);                                        // hashInt(x, y): the scatter's tile hash (int32)
const M = privateFns('macro-biome.js', ['hashString', 'mix', 'smooth', 'vnoise']);          // vnoise(sh, salt, x, y, wave): a + (b-a)*fx
const B = privateFns('biomes.js', ['mix', 'latticeNoise']);                                  // latticeNoise(salt, x, y)

// ---- the inputs: xorshift32, as in worldcheck ----
let s = 2463534242;
const next = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s >>>= 0; s ^= s << 5; s >>>= 0; return s; };
const coord = (lim) => (next() % 4000001) / 4000000.0 * 2.0 * lim - lim;
const small = (n) => next() % n;
const SEEDS = ['dead-signal', 'ashfall', 'mirelands', 'cinder-fork', 'x', 'Zombie Seed 42'];
const N = 1500;

// ---- the expected values, section by section ----
const sections = [];           // { name, start, count, exact }
const out = [];
const begin = (name, exact) => sections.push({ name, start: out.length, count: 0, exact });
const end = () => { const sec = sections[sections.length - 1]; sec.count = out.length - sec.start; };
const put = (...v) => { for (const x of v) out.push(x); };
const look = gc.groundLook(art.PALETTE.ground, art.PALETTE.desert, art.PALETTE.swamp, art.PALETTE.coast);
const classIdx = { hamlet: 0, village: 1, town: 2 };
const zoneIdx = { plain: 0, forest: 1, lake: 2 };

begin('fnv (seedNumber of "seed|a|b|x")', true);
for (let k = 0; k < N; k++) { const name = SEEDS[small(6)]; const a = next() | 0, b = small(100000) - 50000; put(gc.seedNumber(`${name}|${a}|${b}|x`)); }
end();
begin('mix', true);
for (let k = 0; k < N; k++) { const a = next(), b = next() | 0; put(T.mix(a, b)); }
end();
begin('hash2 (ground-colour.js)', false);
for (let k = 0; k < N; k++) { const x = small(200001) - 100000, y = small(200001) - 100000, sl = small(2000) - 1000; put(gc.hash2(x, y, sl)); }
end();
const waves = [95000, 40000, 12000, 3000, 800, 300];
begin('vnoise terrain-height.js', false);
for (let k = 0; k < N; k++) { const sh = T.hashString(SEEDS[k % 6]), x = coord(150000), y = coord(150000), salt = small(300); put(T.vnoise(sh, salt, x, y, waves[k % 6])); }
end();
begin('vnoise macro-biome.js', false);
for (let k = 0; k < N; k++) { const sh = M.hashString(SEEDS[k % 6]), x = coord(150000), y = coord(150000), salt = small(300); put(M.vnoise(sh, salt, x, y, waves[k % 6])); }
end();
begin('latticeNoise biomes.js', false);
for (let k = 0; k < N; k++) { const sh = T.hashString(SEEDS[k % 6]), x = coord(900), y = coord(900), salt = (sh ^ (next() & 0xffff)) >>> 0; put(B.latticeNoise(salt, x, y)); }
end();
begin('vnoise ground-colour.js', false);
for (let k = 0; k < N; k++) { const x = coord(3000), y = coord(3000), salt = small(60); put(gc.vnoise(x, y, salt)); }
end();
begin('mulberry32 streams (seededRandom, makeRng)', false);
for (let i = 0; i < 6; i++) {
  const g = seeded.seededRandom(SEEDS[i]); for (let k = 0; k < 8; k++) put(g());
  const m = loot.makeRng(SEEDS[i], 3, -4, 'outdoors'); for (let k = 0; k < 8; k++) put(m());
}
end();
begin('colours (hexRGB, grassTone, grassColour, coverColour, reliefColour)', false);
for (let k = 0; k < 300; k++) {
  const seed = SEEDS[k % 6], x = coord(60000), y = coord(60000);
  put(...gc.hexRGB(art.PALETTE.ground.grass[k % 3]), ...gc.hexRGB(art.PALETTE.building.walls[k % 4]), ...gc.hexRGB(art.PALETTE.building.roofs[k % 4]));
  put(gc.grassTone(seed, x, y));
  const g = gc.grassColour(seed, x, y, look.tones); put(...g);
  const c = gc.coverColour(seed, x, y, g, look); put(...c);
  const h = coord(300), slope = (next() % 1000) / 1000;
  put(...gc.reliefColour(c, h, slope, look));
  put(...gc.hexRGB(art.PALETTE.nature.canopy[k % 3]));
}
end();
begin('trees (treeKind, treeStyle)', false);
for (let k = 0; k < 500; k++) {
  const x = coord(80000), y = coord(80000), hs = k % 3 === 0 ? 1.45 : 1.0, t = tree.treeStyle(x, y, hs);
  put(({ pine: 0, leafy: 1, autumn: 2 })[tree.treeKind(x, y, hs)], t.height, t.trunkH, t.trunkR, t.layers[0].r, t.tint, t.layers[1].r, t.layers[2].z);
}
end();
begin('biome weights (biomeAt)', false);
for (let k = 0; k < 300; k++) { const seed = SEEDS[k % 6], x = coord(150000), y = coord(150000), w = macro.biomeAt(seed, x, y).weights; put(w.temperate, w.desert, w.swamp); }
end();
begin('towns, hubs, connectors, streets', true);
for (let si = 0; si < 2; si++) {
  const seed = SEEDS[si];
  for (let ty = -3; ty < 4; ty++) for (let tx = -3; tx < 4; tx++) {
    const t = town.townAt(seed, tx, ty);
    put(t ? 1 : 0, t ? t.cx : 0, t ? t.cy : 0, t ? t.size : 0, t ? classIdx[t.sizeClass] : 0);
    const h = town.hub(seed, tx, ty), e = town.hub(seed, tx + 1, ty);
    put(h[0], h[1]);
    const cells = town.connector(seed, h[0], h[1], e[0], e[1], true);
    let sum = 0; for (const [x, y] of cells) sum += x * 7 + y * 13 + 1000;
    put(cells.length, sum);
    if (t && tx >= -1 && tx <= 1 && ty >= -1 && ty <= 1) {
      const set = town.buildTown(seed, t); let n = 0, cs = 0;
      for (const key of set) { const [x, y] = key.split(',').map(Number); if (x >= tx * 40 - 20 && x <= tx * 40 + 20 && y >= ty * 40 - 20 && y <= ty * 40 + 20) { n++; cs += x * 31 + y * 17 + 5000; } }
      put(n, cs);
    } else put(-1, -1);
  }
}
end();
begin('lattice windows (road cells, lots)', true);
for (let si = 0; si < 2; si++) {
  const seed = SEEDS[si];
  for (let k = 0; k < 6; k++) {
    const ox = small(80) - 40, oy = small(80) - 40, x0 = k === 0 ? -6 : ox, y0 = k === 0 ? -6 : oy;
    const cells = town.roadCells(seed, town.regionOf(x0 - 1), town.regionOf(y0 - 1), town.regionOf(x0 + 13), town.regionOf(y0 + 13));
    const lots = town.buildingLots(seed, cells);
    let streets = 0, conns = 0, nl = 0, ls = 0;
    for (let j = 0; j < 13; j++) for (let i = 0; i < 13; i++) { const kd = cells.get(`${x0 + i},${y0 + j}`); if (kd === 'street') streets++; else if (kd === 'conn') conns++; }
    for (const l of lots) if (l.x >= x0 && l.x < x0 + 13 && l.y >= y0 && l.y < y0 + 13) { nl++; ls += l.front + ((l.x - x0) * 5 + (l.y - y0) * 3); }
    put(streets, conns, nl, ls);
  }
}
end();
begin('lakes of regions, zones of chunks (spawn regions differ: forced zones not ported)', true);
for (let si = 0; si < 3; si++) {
  const seed = SEEDS[si];
  for (let ry = -4; ry < 5; ry++) for (let rx = -4; rx < 5; rx++) { const l = biomes.lakeForRegion(seed, rx, ry); l ? put(1, l.x, l.y, l.r) : put(0, 0, 0, 0); }
  for (let cy = -12; cy < 13; cy++) for (let cx = -12; cx < 13; cx++) put(zoneIdx[biomes.zoneForChunk(seed, cx, cy)]);
}
end();
begin('height layers (altitude, hills: noise + constants)', false);
for (let k = 0; k < N; k++) {
  const seed = SEEDS[k % 6], sh = T.hashString(seed), x = coord(120000), y = coord(120000);
  put(th.ALTITUDE_MAX_HEIGHT * (0.62 * T.vnoise(sh, 201, x, y, 16000) + 0.38 * T.vnoise(sh, 202, x, y, 7000)));
  const dune = next() & 1, factor = (next() % 1000) / 1000;
  const ridge = 1 - Math.abs(2 * T.vnoise(sh, 104, x, y, 3000) - 1);
  const hills = th.HILL_AMP * T.vnoise(sh, 101, x, y, th.HILL_WAVELENGTH) + th.RIDGE_AMP * ridge;
  const features = th.FEATURE_AMP * (2 * T.vnoise(sh, 105, x, y, 800) - 1);
  const dunes = th.DUNE_AMP * dune * T.vnoise(sh, 103, x, y, th.DUNE_WAVELENGTH);
  put(Math.max(0, Math.min(th.MAX_HEIGHT, hills + features + dunes)) * factor);
}
end();
begin('groundHeight (whole legacy field: roads, lots, lakes approximated)', false);
const heightPoints = [];
for (let k = 0; k < 90; k++) {
  const seed = SEEDS[k % 3], x = coord(60000), y = coord(60000);
  const cx = Math.floor(x / 1000), cy = Math.floor(y / 1000);
  const lakes = biomes.lakesInChunks(seed, cx - 9, cy - 9, cx + 9, cy + 9).length;
  heightPoints.push({ seed, x, y, lakes });
  put(x, y, th.groundHeight(seed, x, y));
}
end();
begin('hashInt (world-chunk.js)', true);
for (let k = 0; k < N; k++) { const x = next() | 0, y = k % 2 ? small(2000) - 1000 : next() | 0; put(W.hashInt(x, y) >>> 0); }
end();
const lakeSpots = [];
begin('lake cover rectangles (shapeLake allRects: count, checksum)', true);
for (let si = 0; si < 3; si++) for (let ry = -3; ry < 4; ry++) for (let rx = -3; rx < 4; rx++) {
  if ((rx === 0 || rx === -1) && (ry === 0 || ry === -1)) continue;
  const l = biomes.lakeForRegion(SEEDS[si], rx, ry);
  if (!l) { put(0, 0, 0); continue; }
  let cs = 0; l.allRects.forEach((q, i) => { cs += (i + 1) * (q[0] * 3 + q[1] * 5 + q[2] * 7 + q[3] * 11); });
  put(1, l.allRects.length, cs); lakeSpots.push(l);
}
end();
begin('lake depth and state (water-field lakeDepth, lakeState)', false);
for (const l of lakeSpots) for (let k = 0; k < 8; k++) {
  const px = l.x + ((k % 4) - 1.5) * 0.45 * l.r, py = l.y + (Math.floor(k / 4) - 0.5) * 0.7 * l.r;
  put(wf.lakeDepth(l.field, px, py), wf.lakeState(l.field, px, py));
}
end();
const expected = Float64Array.from(out);
if (dump) writeFileSync(dump, Buffer.from(expected.buffer));

// ---- the port's output ----
let buf;
if (file) buf = readFileSync(file);
else {
  const r = spawnSync(cmd[0], cmd.slice(1), { maxBuffer: 1 << 28, env: { ...process.env, MSYS_NO_PATHCONV: '1' } });
  if (r.status !== 0) { console.error('worldcheck failed:', r.status, String(r.stderr)); process.exit(1); }
  buf = r.stdout;
}
const got = new Float64Array(buf.buffer.slice(buf.byteOffset, buf.byteOffset + buf.length - (buf.length % 8)));
console.log(`expected ${expected.length} values, port wrote ${got.length}`);
if (got.length !== expected.length) { console.error('LENGTH MISMATCH: the sections of golden.mjs and worldcheck are out of step'); process.exit(1); }

let bad = 0;
for (const sec of sections) {
  let maxAbs = 0, maxRel = 0, mism = 0, first = [];
  const exactNeeded = sec.exact;
  const step = sec.name.startsWith('groundHeight') ? 3 : 1;
  for (let i = sec.start; i < sec.start + sec.count; i++) {
    if (step === 3 && (i - sec.start) % 3 !== 2) continue;
    const a = expected[i], b = got[i], d = Math.abs(a - b), rel = d / Math.max(1, Math.abs(a), Math.abs(b));
    if (!(d <= maxAbs)) maxAbs = d;
    if (!(rel <= maxRel)) maxRel = rel;
    const ok = exactNeeded ? a === b : rel <= 1e-6;
    if (!ok) { mism++; if (first.length < 3) first.push(`#${i - sec.start}: js ${a} vs port ${b}`); }
  }
  const n = step === 3 ? sec.count / 3 : sec.count;
  const known = sec.name.startsWith('lakes of') || sec.name.startsWith('groundHeight');
  if (sec.name.startsWith('lakes of')) continue;
  if (mism && !known) bad++;
  console.log(`${mism === 0 ? 'OK  ' : known ? 'diff' : 'FAIL'} ${sec.name}: ${n} values, mismatches ${mism}, max abs diff ${maxAbs.toExponential(2)}, max rel diff ${maxRel.toExponential(2)}${exactNeeded ? ' (exact)' : ''}${first.length ? '\n       ' + first.join('\n       ') : ''}`);
}
// the whole-field height: how many of the points agree, and how many of those where the original has no lake near
{
  const sec = sections.find((q) => q.name.startsWith('groundHeight'));
  let all = 0, ok = 0, quiet = 0, quietOk = 0, swampBad = 0; const wrong = [];
  for (let p = 0; p < heightPoints.length; p++) {
    const i = sec.start + p * 3 + 2, a = expected[i], b = got[i], good = Math.abs(a - b) <= 1e-6 * Math.max(1, Math.abs(a));
    all++; if (good) ok++;
    if (heightPoints[p].lakes === 0) { quiet++; if (good) quietOk++; }
    if (!good) { const w = macro.biomeAt(heightPoints[p].seed, heightPoints[p].x, heightPoints[p].y).weights; if (w.swamp > 0) swampBad++; if (wrong.length < 14) wrong.push(`(${heightPoints[p].x.toFixed(1)}, ${heightPoints[p].y.toFixed(1)}) ${heightPoints[p].seed}: js ${a.toFixed(4)} port ${b.toFixed(4)}${heightPoints[p].lakes ? ' [lake near]' : ''} [swamp ${w.swamp.toFixed(2)}]`); }
  }
  console.log(`groundHeight agreement (<= 1e-6 relative): ${ok}/${all} points; ${quietOk}/${quiet} where the original has no lake within 9 chunks`);
  console.log(`   of the ${all - ok} differing points, ${swampBad} lie in a swamp (swamp pools are not ported)`);
  for (const w of wrong) console.log('   differs at ' + w);
}
// lakes of regions (exact apart from the four spawn regions) and zones of chunks (compared where neither side has a lake)
{
  const sec = sections.find((q) => q.name.startsWith('lakes of'));
  let regions = 0, regionOk = 0, regionSpawn = 0, zones = 0, zoneOk = 0, lakeChunks = 0, forestJs = 0, forestOk = 0, portForestJsPlain = 0, portPlainJsForest = 0;
  const per = 81 * 4 + 625, firstBad = [];
  for (let si = 0; si < 3; si++) {
    const base = sec.start + si * per;
    for (let q = 0; q < 81; q++) {
      const rx = (q % 9) - 4, ry = Math.floor(q / 9) - 4, spawn = (rx === 0 || rx === -1) && (ry === 0 || ry === -1);
      let same = true; for (let c = 0; c < 4; c++) if (Math.abs(expected[base + q * 4 + c] - got[base + q * 4 + c]) > 1e-9 * Math.max(1, Math.abs(expected[base + q * 4 + c]))) same = false;
      if (spawn) { regionSpawn++; continue; }
      regions++; if (same) regionOk++; else if (firstBad.length < 3) firstBad.push(`seed ${si} region (${rx}, ${ry}): js ${[0,1,2,3].map((c) => expected[base + q * 4 + c].toFixed(1))} port ${[0,1,2,3].map((c) => got[base + q * 4 + c].toFixed(1))}`);
    }
    for (let q = 0; q < 625; q++) {
      const a = expected[base + 324 + q], b = got[base + 324 + q];
      if (a === 2 || b === 2) { lakeChunks++; continue; }
      zones++; if (a === b) zoneOk++; else if (b === 1) portForestJsPlain++; else if (a === 1) portPlainJsForest++;
      if (a === 1) { forestJs++; if (b === 1) forestOk++; }
    }
  }
  console.log(`lakes of regions (3 seeds, spawn regions excluded): ${regionOk}/${regions} identical (x, y, radius)${firstBad.length ? '\n       ' + firstBad.join('\n       ') : ''}`);
  console.log(`zones of chunks, where neither side has a lake: ${zoneOk}/${zones} agree (forest chunks of the original found by the port: ${forestOk}/${forestJs}); chunks with a lake on either side: ${lakeChunks}\n       disagreements: port forest / original plain ${portForestJsPlain}, port plain / original forest ${portPlainJsForest} (the original keeps a grid town's square footprint open)`);
}
console.log(bad ? `${bad} section(s) FAILED` : 'all exact/primitive sections agree');
process.exit(bad ? 1 : 0);
