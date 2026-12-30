// rivers.mjs - checks the Rust port of the river network (world/worldgen/src/rivers*.rs, civicplan.rs, coast.rs, opensimplex.rs) against
// the ORIGINAL JavaScript of the game (public/rivers.js and what it imports), every number compared by its bits.
//
//   node tools/golden/rivers.mjs [--root D:/Repositories/ZombieGame/public] [--seeds a,b,c] [--quick] [--organic] [--streets file] [--dump dir] -- <rivercheck dump command...>
//
// The original modules are imported as they are, in the configuration that is ported: grid towns (ZG_ORGANIC_TOWNS=0; the game itself ships
// organic towns on, and roads.rs has grid ones, with streets of its own: --streets) and WATER_GAME. This script writes a list of commands (nodes, flows, reaches, levels,
// lakes, the finished pieces of each region, point queries near the rivers), works out what the original answers and feeds the same list to
// rivercheck; it runs the port twice, the second time with the commands of each seed in reverse order, so that nothing may depend on what was
// asked before. It names the first differing line, and prints what the cases exercised. --organic runs the original with organic towns on
// instead, to count how far the game as shipped is from the port (differences are then expected).
import { spawnSync } from 'node:child_process';
import { useStreets } from './streets.mjs';
import { writeFileSync, mkdirSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

process.env.ZG_ORGANIC_TOWNS = '0';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame/public', dump = null, cmd = null, seeds = ['dead-signal', 'ashfall', 'mirelands', 'cinder-fork'], quick = false, organic = false;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--dump') dump = argv[++i];
  else if (argv[i] === '--seeds') seeds = argv[++i].split(',');
  else if (argv[i] === '--quick') quick = true;
  else if (argv[i] === '--organic') organic = true;
  else if (argv[i] === '--streets') useStreets(argv[++i]); // our street plans, which are not the original's (streets.mjs)
  else if (argv[i] === '--') { cmd = argv.slice(i + 1); break; }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (organic) process.env.ZG_ORGANIC_TOWNS = '1';
if (!(cmd && cmd.length)) { console.error('usage: rivers.mjs [--root dir] [--seeds a,b] [--quick] [--organic] [--dump dir] -- command...'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const [rv, macro, town, civic, biomes] = await Promise.all([imp('rivers.js'), imp('macro-biome.js'), imp('town-roads.js'), imp('civic.js'), imp('biomes.js')]);
const { OMT, roadCells, inTownFootprint, regionOf, townAt } = town;
const RANK = { dry: 0, brook: 1, stream: 2, river: 3, wide: 4 };

// ---- formatting, as rivercheck does it ----
const view = new DataView(new ArrayBuffer(8));
const h = (v) => { view.setFloat64(0, v); return ' ' + view.getBigUint64(0).toString(16).padStart(16, '0'); };
const hs = (a) => { let s = ''; for (const v of a) s += h(v); return s; };
const b = (v) => (v ? ' 1' : ' 0');
const cells = (c) => ` ${c.length}` + c.map(([i, j]) => ` ${i},${j}`).join('');
const optCell = (c) => (c ? ` ${c[0]},${c[1]}` : ' -');
const levelRows = (rows) => ` ${rows.length}\n` + rows.map((r) => 'l' + hs(r) + '\n').join('');
const endLake = (l, level) => `end-lake${h(l.x)}${h(l.y)} ${l.rx} ${l.ry} ${l.kind}${h(l.r)}${h(l.shore)} ${l.chain} ${l.wanted} ${l.inflows}${h(l.nodeX)}${h(l.nodeY)}${h(level)}\n`;
const riverLake = (l) => (l ? `river-lake${h(l.x)}${h(l.y)}${h(l.r)}${h(l.shore)}${h(l.level)}${h(l.depth)} ${l.cls} ${l.reach[0]},${l.reach[1]} ${l.cell} ${l.region[0]},${l.region[1]}\n` : 'river-lake -\n');
const linesOut = (ls) => `lines ${ls.length}\n` + ls.map((l) => `line${h(l.halfW)}${b(l.out)} ${l.pts.length}${hs(l.pts)}\n`).join('');
const passCode = ([qx, qy, k]) => (qx === 'spawn' ? `1:0,0,${k}` : qx === 'spawnBrook' ? `2:0,0,${k}` : `0:${qx},${qy},${k}`);
const hit = (a) => `hit${h(a.dist)} ${a.cls}${h(a.halfWidth)}${b(a.water)}${h(a.dx)}${h(a.dy)}${b(a.road)}${h(a.along)}${h(a.side)}${h(a.level)}${h(a.levelMin)}${h(a.downstream)}\n`;

// ---- what the cases exercised ----
const seen = {};
const count = (k, n = 1) => { seen[k] = (seen[k] ?? 0) + n; };
for (const k of ['node', 'node in the sea', 'node lost', 'node moved off a road or the spawn', 'flow', 'reach: brook', 'reach: stream', 'reach: river', 'reach: wide', 'dry cell on a reach',
  'reach into the sea', 'joins an outflow', 'joins across a diagonal', 'joins on the node', 'tree end: pond', 'tree end: small', 'tree end: lake', 'tree end: great',
  'tree-end lake', 'tree end without a lake', 'lake on a river', 'levels capped where two reaches merge', 'spawn lake', 'no spawn lake', 'spawn stream', 'spawn stream joins an outflow', 'spawn brook into the lake',
  'spawn brook to a node', 'river mouth', 'road crossing', 'piece shared by passes', 'piece that follows the trunk (downPass)', 'query with a river', 'query in water',
  'query on a road cell', 'query without a river', 'level below a lake ramp']) seen[k] = 0;

// ---- one command on the original ----
function civicCells(seed, cache, tx, ty) {
  const key = tx + ',' + ty; let c = cache.get(key); if (c) return c;
  c = new Set();
  const t = townAt(seed, tx, ty);
  if (t) {
    const p = civic.civicPlan(seed, t);
    for (const k of p.removed) c.add(k);
    for (const l of [...p.lots, ...(p.playgrounds ?? [])]) for (let i = Math.round((l.x - l.w / 2 + OMT / 2) / OMT); i <= Math.round((l.x + l.w / 2 - OMT / 2) / OMT); i++) for (let j = Math.round((l.y - l.h / 2 + OMT / 2) / OMT); j <= Math.round((l.y + l.h / 2 - OMT / 2) / OMT); j++) c.add(i + ',' + j);
  }
  cache.set(key, c); return c;
}

function answer(ctx, words) {
  const { seed, net, cn } = ctx, [op] = words;
  const int = (k) => Number(words[k]), num = (k) => { view.setBigUint64(0, BigInt('0x' + words[k])); return view.getFloat64(0); };
  let o = '';
  if (op === 'N') {
    const x = num(1), y = num(2), p = net.bareParts(x, y);
    o += `fields${h(macro.coastDistance(seed, x, y))}${h(net.drain(x, y))}${h(net.waves(x, y))}${h(cn.GetNoise(x, y))}${h(p.p)}${h(p.env)}${h(p.w)}${h(net.bare(x, y))}\n`;
  } else if (op === 'F') {
    const tx = int(1), ty = int(2);
    for (let j = 0; j < 40; j++) {
      o += 'g ';
      for (let i = 0; i < 40; i++) {
        const x = tx * 40 - 20 + i, y = ty * 40 - 20 + j, foot = inTownFootprint(seed, x, y);
        o += String.fromCharCode(48 + (net.isRoad(x, y) ? 1 : 0) + (foot ? 2 : 0) + (foot && civicCells(seed, ctx.civic, regionOf(x), regionOf(y)).has(x + ',' + y) ? 4 : 0));
      }
      o += '\n';
    }
  } else if (op === 'L') {
    const l = biomes.spawnZonesFor(seed).lake;
    if (l) { count('spawn lake'); o += `spawn-lake ${l.rx} ${l.ry}${h(l.x)}${h(l.y)}${h(l.r)}\n`; } else { count('no spawn lake'); o += 'spawn-lake -\n'; }
  } else if (op === 'n') {
    const n = net.node(int(1), int(2));
    count('node'); if (n.sea) count('node in the sea'); if (n.lost) count('node lost'); if (n.moved) count('node moved off a road or the spawn');
    o += `node ${n.i} ${n.j}${h(n.x)}${h(n.y)}${h(n.p)}${h(n.ramp)}${b(n.sea)}${b(n.town)}${b(n.road)}${b(n.lost)}${b(n.moved)}\n`;
    o += 'links' + net.links(int(1), int(2)).map(([x, y]) => ` ${x},${y}`).join('') + '\n';
  } else if (op === 'f') {
    const f = net.flow(int(1), int(2));
    if (f) { count('flow'); o += `flow ${f.to.rx},${f.to.ry} ${f.path.crossings}${cells(f.path.cells)}\n`; } else o += 'flow -\n';
  } else if (op === 'r') {
    const r = net.reach(int(1), int(2));
    if (r.end) {
      const e = r.end; count('tree end: ' + e.kind);
      o += `tree-end ${e.kind}${h(e.radius)} ${e.inflows} ${e.widest} ${e.chain}${h(e.x)}${h(e.y)}\n`;
    } else if (!r.cells) o += 'none\n';
    else {
      count('reach: ' + r.cls); count('dry cell on a reach', r.clsAt.filter((c) => c === 'dry').length); if (r.to.sea) count('reach into the sea'); if (r.joinAt > 0) count('joins an outflow'); if (r.joinBlock) count('joins across a diagonal'); if (r.joinOnNode) count('joins on the node');
      o += `reach ${r.to.rx},${r.to.ry}${b(r.to.sea)}${optCell(r.after)} ${r.joinAt}${b(r.joinBlock)}${b(r.joinOnNode)} ${r.arrive} ${r.crossings} ${r.chain} ${r.cls} ${r.fullLength}${cells(r.cells)}\n`;
      o += 'classes' + r.clsAt.map((c) => ' ' + c).join('') + '\n';
      o += 'arrivals' + r.arrivals.map((a) => (a.rx === 'spawn' ? ` spawn:${a.at}:${a.chain}` : ` ${a.rx},${a.ry}:${a.at}:${a.chain}`)).join('') + '\n';
    }
  } else if (op === 'p') {
    const p = net.profile(int(1), int(2));
    if (!p) o += 'profile -\n';
    else { o += `profile${h(p.min)} ${p.pts.length}\n`; for (let k = 0; k < p.pts.length; k++) o += 'p' + hs(p.pts[k]) + '\nb' + hs(p.bares[k]) + '\n'; }
  } else if (op === 'v') {
    o += `level${h(net.level(int(1), int(2)))}\n`;
    const lv = net.reachLevels(int(1), int(2));
    o += lv ? 'levels' + levelRows(lv) : 'levels -\n';
  } else if (op === 'k') {
    const l = net.lakeAt(int(1), int(2)), r = net.reach(int(1), int(2));
    if (l) count('tree-end lake'); else if (r.end) count('tree end without a lake');
    o += l ? endLake(l, l.level) : 'end-lake -\n';
    o += riverLake(net.riverLakeOf(int(1), int(2)));
    const kept = net.riverLakesIn(int(1), int(2))[0]; if (kept) count('lake on a river');
    o += riverLake(kept);
  } else if (op === 's') {
    const s = net.spawnStream();
    if (s) { count('spawn stream'); if (s.at > 0) count('spawn stream joins an outflow'); o += `stream ${s.to.rx},${s.to.ry}${b(s.to.sea)}${optCell(s.after)} ${s.at} ${s.first}${h(s.x)}${h(s.y)}${h(s.gap)}${h(s.near)}${b(s.lake)}${cells(s.cells)}\n`; }
    else o += 'stream -\n';
    const sl = net.spawnLevels();
    o += sl ? 'stream-levels' + levelRows(sl) : 'stream-levels -\n';
    o += biomes.spawnZonesFor(seed).lake ? `lake-level${h(net.spawnLakeLevel())}\n` : 'lake-level -\n';
    const br = net.spawnBrook();
    if (!br) o += 'brook -\n';
    else {
      count(br.lake ? 'spawn brook into the lake' : 'spawn brook to a node');
      o += `brook${b(br.lake)}${h(br.x)}${h(br.y)}${h(br.near)}${cells(br.cells)}\n`;
      if (br.to) o += `brook-to ${br.to.rx},${br.to.ry}${optCell(br.after)} ${br.at}${h(br.floor)}\n`;
    }
    const bl = net.spawnBrookLevels();
    o += bl ? 'brook-levels' + levelRows(bl) : 'brook-levels -\n';
  } else if (op === 'd') {
    const rx = int(1), ry = int(2), d = net.data(rx, ry);
    if (!d.lakes.length) o += 'end -\n';
    else {
      const e = d.lakes[0];
      o += `end ${e.kind}${h(e.radius)} ${e.inflows}\n`;
      o += e.lake ? endLake(e.lake, e.lake.level) : 'end-lake -\n';
    }
    o += 'mouths' + d.mouths.map((m) => `${h(m.x)}${h(m.y)} ${m.cls}`).join('') + '\n';
    count('river mouth', d.mouths.length); count('road crossing', d.crossings.length);
    o += 'crossings' + d.crossings.map((c) => ` ${c.i},${c.j},${c.cls}`).join('') + '\n';
    o += riverLake(d.riverLakes[0]);
    o += `cells ${d.cells.size}\n`;
    for (const list of d.cells.values()) {
      o += `cell ${list[0].i},${list[0].j} ${list.length}\n`;
      for (const p of list) {
        if (p.shared > 1) count('piece shared by passes'); if (p.downPass) count('piece that follows the trunk (downPass)');
        o += `piece${optCell(p.prev)}${optCell(p.next)} ${p.cls}${h(p.taper)}${b(p.road)} ${p.shared}${b(p.seaOut)}${b(p.mouth)}${h(p.halfW)}${h(p.len)}`;
        o += p.passes.map((q) => ' ' + passCode(q)).join('') + ` down=${p.downPass ? passCode(p.downPass) : '-'}\n`;
        o += 'p' + hs(p.pts) + '\nl' + hs(net.pieceLevels(p)) + '\n';
      }
    }
  } else if (op === 'i') {
    o += linesOut(net.inflowLines(int(1), int(2)));
    o += linesOut(net.riverLakeLines(int(1), int(2))?.lines ?? []);
  } else if (op === 'sl') {
    o += linesOut(net.spawnLakeLines());
  } else if (op === 'q') {
    const a = net.at(num(1), num(2), num(3));
    if (a) { count('query with a river'); if (a.water) count('query in water'); if (a.road) count('query on a road cell'); o += hit(a); } else { count('query without a river'); o += 'hit -\n'; }
  } else if (op === 'a') {
    const hits = net.atAll(num(1), num(2), num(3));
    o += `hits ${hits.length}\n` + hits.map(hit).join('');
  }
  return o;
}

// Seeds and regions, found by a search, where the original takes a branch the four seeds do not: a spawn stream that joins an outflow, no
// spawn lake, a reach that joins on its target's node, a tree end with no room for a lake.
const RARE = [['p22', 0, 0], ['p100', 0, 0], ['p249', -5, -5], ['p375', 4, 1], ['p347', 0, 1], ['p393', 5, 5]];

function rareCasesOf(rx0, ry0) {
  const out = ['L', 's', 'sl'];
  for (const op of ['n', 'f', 'r', 'p', 'v', 'k', 'd', 'i']) for (let ry = ry0 - 1; ry <= ry0 + 1; ry++) for (let rx = rx0 - 1; rx <= rx0 + 1; rx++) out.push(`${op} ${rx} ${ry}`);
  return out;
}

// ---- the cases of one seed; the queries near the rivers are placed from the original's own pieces ----
function casesOf(seed, net) {
  const out = [];
  let s = 2463534242;
  const next = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s >>>= 0; s ^= s << 5; s >>>= 0; return s; };
  const uni = (lo, hi) => lo + (next() % 4000001) / 4000000.0 * (hi - lo);
  for (let k = 0; k < (quick ? 60 : 300); k++) out.push(`N${h(uni(-150000, 150000))}${h(uni(-150000, 150000))}`);
  for (let k = 0; k < (quick ? 30 : 150); k++) out.push(`N${h(uni(-150000, -80000))}${h(uni(-90000, 90000))}`);
  out.push('L', 's', 'sl');
  const t = quick ? 1 : 3;
  for (let ty = -t; ty <= t; ty++) for (let tx = -t; tx <= t; tx++) out.push(`F ${tx} ${ty}`);
  // round the spawn, and a window on the coast (the western sea begins at x = -115,000: regions -15 and beyond)
  const windows = quick ? [[-3, 2, -3, 2], [-16, -14, -2, 0]] : [[-8, 7, -8, 7], [-16, -11, -5, 2]];
  const regions = [];
  for (const [x0, x1, y0, y1] of windows) for (let ry = y0; ry <= y1; ry++) for (let rx = x0; rx <= x1; rx++) regions.push([rx, ry]);
  for (const op of ['n', 'f', 'r', 'p', 'v', 'k', 'd', 'i']) for (const [rx, ry] of regions) out.push(`${op} ${rx} ${ry}`);
  // point queries: half anywhere in the windows, half near a centreline, with the reaches 0, 400 and 700
  const near = [];
  for (const [rx, ry] of regions) for (const list of net.data(rx, ry).cells.values()) for (const p of list) near.push(p);
  const total = quick ? 400 : 2500;
  for (let k = 0; k < total; k++) {
    let x, y;
    if (k % 2 === 0 || !near.length) { const [rx, ry] = regions[next() % regions.length]; x = rx * 8000 + uni(0, 8000); y = ry * 8000 + uni(0, 8000); }
    else {
      const p = near[next() % near.length], q = 2 * (next() % (p.pts.length / 2)), far = k % 6 === 1 ? 30 : k % 6 === 3 ? 400 : 1200;
      x = p.pts[q] + uni(-far, far); y = p.pts[q + 1] + uni(-far, far);
    }
    out.push(`${k % 10 === 9 ? 'a' : 'q'}${h(x)}${h(y)}${h([0, 400, 700][next() % 3])}`);
  }
  return out;
}

// ---- run ----
const FastNoiseLite = (await imp('vendor/terrain/fastnoise-lite/FastNoiseLite.js')).default;
const fnv = (s) => { let v = 2166136261; for (const c of s) v = Math.imul(v ^ c.charCodeAt(0), 16777619); return v >>> 0; };
const plan = [], expected = [];
let id = 0;
const t0 = performance.now();
for (const [seed, rare] of [...seeds.map((s) => [s, null]), ...RARE.map(([s, rx, ry]) => [s, [rx, ry]])]) {
  const net = rv.riverNetwork(seed);
  const cn = new FastNoiseLite((fnv(seed) | 0) + 991); cn.SetNoiseType(FastNoiseLite.NoiseType.OpenSimplex2S); cn.SetFrequency(1 / rv.COST_WAVELENGTH);
  const ctx = { seed, net, cn, civic: new Map() };
  const list = rare ? rareCasesOf(...rare) : casesOf(seed, net);
  const block = [];
  for (const c of list) {
    const words = c.split(/\s+/);
    block.push({ id, line: `${id} ${c}` });
    expected.push({ seed, command: c, text: answer(ctx, words) });
    id++;
  }
  plan.push({ seed, block });
  // coverage that is not visible in one answer: a merge of two reaches caps the levels
  for (const l of list) if (l.startsWith('r ')) {
    const [, rx, ry] = l.split(' ').map(Number), r = net.reach(rx, ry);
    if (r.cells && !r.to.sea) {
      const mine = new Set(r.cells.slice(0, -1).map((c) => c.join(',')));
      if (net.arrivals(r.to.rx, r.to.ry).some((a) => a.at === 0 && a.rx !== 'spawn' && !(a.rx === rx && a.ry === ry) && net.reach(a.rx, a.ry).cells.slice(0, -1).some((c) => mine.has(c.join(','))))) count('levels capped where two reaches merge');
      const lk = net.riverLakeOf(rx, ry);
      if (lk && net.riverLakesIn(lk.region[0], lk.region[1]).includes(lk)) count('level below a lake ramp');
    }
  }
}
const jsMs = performance.now() - t0;
console.log(`original: ${seeds.length} seeds and ${RARE.length} places for rare branches, ${expected.length} commands, ${(expected.reduce((a, e) => a + e.text.length, 0) / 1e6).toFixed(1)} MB of answers in ${(jsMs / 1000).toFixed(1)} s`);
if (dump) { mkdirSync(dump, { recursive: true }); writeFileSync(path.join(dump, 'expected.txt'), expected.map((e, k) => `# ${k}\n${e.text}`).join('')); }

let bad = false;
for (const reverse of [false, true]) {
  const input = plan.map((p) => `S ${p.seed}\n` + (reverse ? [...p.block].reverse() : p.block).map((c) => c.line).join('\n') + '\n').join('');
  if (dump) writeFileSync(path.join(dump, reverse ? 'cases-reverse.txt' : 'cases.txt'), input);
  const t = performance.now();
  const r = spawnSync(cmd[0], cmd.slice(1), { input, maxBuffer: 1 << 30, env: { ...process.env, MSYS_NO_PATHCONV: '1' } });
  if (r.status !== 0) { console.error('rivercheck failed:', r.status, r.signal, r.error?.message ?? '', String(r.stderr).slice(0, 2000)); process.exit(1); }
  const text = r.stdout.toString('utf8');
  const got = new Array(expected.length);
  for (const block of text.split(/^# /m)) {
    const nl = block.indexOf('\n'); if (nl < 0) continue;
    got[Number(block.slice(0, nl))] = block.slice(nl + 1);
  }
  if (dump) writeFileSync(path.join(dump, reverse ? 'got-reverse.txt' : 'got.txt'), text);
  let wrong = 0; const kinds = {};
  for (let k = 0; k < expected.length; k++) {
    if (got[k] === expected[k].text) continue;
    const op = expected[k].command.split(' ')[0];
    kinds[op] = (kinds[op] ?? 0) + 1;
    if (wrong++ === 0) {
      const a = expected[k].text.split('\n'), g = (got[k] ?? '(no answer)').split('\n');
      let l = 0; while (l < a.length && a[l] === g[l]) l++;
      const x = (a[l] ?? '').split(' '), y = (g[l] ?? '').split(' ');
      let w = 0; while (w < x.length && x[w] === y[w]) w++;
      const value = (v) => { if (!/^[0-9a-f]{16}$/.test(v ?? '')) return v; view.setBigUint64(0, BigInt('0x' + v)); return view.getFloat64(0); };
      console.log(`first difference (${reverse ? 'reverse' : 'forward'} order): seed ${expected[k].seed}, command ${k} "${expected[k].command}", line ${l}, word ${w}\n  original: ${x[0]} ... ${value(x[w])}\n  port:     ${y[0]} ... ${value(y[w])}`);
    }
  }
  console.log(`${wrong ? 'FAIL' : 'OK  '} port, ${reverse ? 'reverse' : 'forward'} order: ${expected.length - wrong}/${expected.length} answers identical to the last bit${wrong ? '  differing by command: ' + Object.entries(kinds).map(([o, n]) => `${o} ${n}`).join(', ') : ''} (${((performance.now() - t) / 1000).toFixed(1)} s)`);
  if (wrong) bad = true;
}
console.log('exercised: ' + Object.entries(seen).map(([k, n]) => `${k} ${n}`).join('; '));
const never = Object.entries(seen).filter(([, n]) => !n).map(([k]) => k);
console.log(never.length ? `NEVER EXERCISED: ${never.join('; ')}` : 'every listed case was exercised');
process.exit(bad ? 1 : 0);
