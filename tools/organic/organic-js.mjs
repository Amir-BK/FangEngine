// Loads the ORIGINAL organic-streets.js and makeRng from the ZombieGame checkout (read-only, by absolute path) and dumps a
// layout as canonical text. The one thing the original does not give is its internal state (streets, cuts, courts), which
// the Rust port also checks: a copy of organic-streets.js is written to build/organic/ with one line changed (the return
// statement also returns `streets`, `courts` and `all`) and its import of organic-roads.js pointed at the original.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

export const GAME = process.env.ZOMBIEGAME_PUBLIC || 'D:/Repositories/ZombieGame/public';
const here = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.resolve(here, '../../build/organic');

export async function loadOriginal() {
  let src = fs.readFileSync(`${GAME}/organic-streets.js`, 'utf8');
  const ret = 'return { segments, approaches, frontages };';
  const imp = "from './organic-roads.js'";
  if (!src.includes(ret) || !src.includes(imp)) throw new Error('organic-streets.js changed: the dump patch no longer applies');
  src = src.replace(ret, 'return { segments, approaches, frontages, streets, courts: [...courts], all };');
  src = src.replace(imp, `from '${pathToFileURL(`${GAME}/organic-roads.js`).href}'`);
  fs.mkdirSync(outDir, { recursive: true });
  const file = path.join(outDir, 'organic-streets.patched.mjs');
  fs.writeFileSync(file, src);
  const { layoutTownStreets, COURT_MIN } = await import(pathToFileURL(file).href);
  const { makeRng } = await import(pathToFileURL(`${GAME}/zone-loot.js`).href);
  return { layoutTownStreets, makeRng, COURT_MIN };
}

// ---- cases: one per line of cases.txt ----
// name seed limit urban spokes openEnds nGates (x y dx dy cls){nGates} nNoCourts (x y){nNoCourts}
export function parseCases(text) {
  const out = [];
  for (const line of text.split('\n')) {
    const t = line.trim();
    if (!t || t.startsWith('#')) continue;
    const w = t.split(/\s+/);
    let i = 0;
    const c = { name: w[i++], seed: w[i++], limit: Number(w[i++]), urban: Number(w[i++]), spokes: Number(w[i++]), openEnds: w[i++] === '1', gates: [], noCourts: [] };
    const ng = Number(w[i++]);
    for (let g = 0; g < ng; g++) c.gates.push({ x: Number(w[i++]), y: Number(w[i++]), dx: Number(w[i++]), dy: Number(w[i++]), cls: w[i++] });
    const nn = Number(w[i++]);
    for (let g = 0; g < nn; g++) c.noCourts.push([Number(w[i++]), Number(w[i++])]);
    out.push(c);
  }
  return out;
}

export function caseLine(c) {
  const p = [c.name, c.seed, c.limit, c.urban, c.spokes, c.openEnds ? 1 : 0, c.gates.length];
  for (const g of c.gates) p.push(g.x, g.y, g.dx, g.dy, g.cls);
  p.push(c.noCourts.length);
  for (const [x, y] of c.noCourts) p.push(x, y);
  return p.join(' ');
}

export function run(lib, c) {
  const rng = lib.makeRng(c.seed, 'wfc-organic-roadnet');
  const noCourts = new Set(c.noCourts.map(([x, y]) => `${x},${y}`));
  const net = lib.layoutTownStreets({ rng, gates: c.gates.map(g => ({ ...g })), limit: c.limit, urban: c.urban, spokes: c.spokes, openEnds: c.openEnds, noCourts });
  return { net, rng };
}

const f = v => (Number.isFinite(v) ? v.toFixed(6) : String(v));

export function dump(c, net, rng) {
  const o = [];
  o.push(`case ${c.name}`);
  o.push(`gates ${net.all.length}`);
  net.all.forEach((g, i) => o.push(`gate ${i} ${f(g.x)} ${f(g.y)} ${f(g.dx)} ${f(g.dy)} ${g.cls} ${f(g.a)} ${g.real ? 1 : 0}`));
  o.push(`streets ${net.streets.length}`);
  net.streets.forEach((s, i) => {
    const e = s.ends.map(g => (g ? net.all.indexOf(g) : -1));
    o.push(`street ${i} ${s.cls} ${f(s.lo)} ${f(s.hi)} ${s.dead ? 1 : 0} ${e[0]} ${e[1]} ${s.v} ${f(s.path.length)} ${s.path.pts.length} ${s.cuts.length}`);
    for (const p of s.path.pts) o.push(`p ${f(p.x)} ${f(p.y)}`);
    for (const k of s.cuts) o.push(`cut ${f(k.s)} ${f(k.x)} ${f(k.y)}`);
  });
  o.push(`courts ${net.courts.length}`);
  for (const k of net.courts) { const [x, y] = k.split(','); o.push(`court ${f(Number(x))} ${f(Number(y))}`); }
  o.push(`segments ${net.segments.length}`);
  for (const s of net.segments) o.push(`seg ${f(s.x1)} ${f(s.y1)} ${f(s.x2)} ${f(s.y2)} ${f(s.w)} ${s.class}`);
  o.push(`approaches ${net.approaches.length}`);
  for (const s of net.approaches) o.push(`app ${f(s.x1)} ${f(s.y1)} ${f(s.x2)} ${f(s.y2)} ${f(s.w)} ${s.class}`);
  o.push(`frontages ${net.frontages.length}`);
  for (const s of net.frontages) {
    o.push(`frontage ${f(s.x1)} ${f(s.y1)} ${f(s.x2)} ${f(s.y2)} ${f(s.w)} ${s.class} ${s.side} ${s.pts.length}`);
    for (const p of s.pts) o.push(`fp ${f(p.x)} ${f(p.y)}`);
  }
  o.push(`rng ${f(rng())}`);
  return o.join('\n') + '\n';
}
