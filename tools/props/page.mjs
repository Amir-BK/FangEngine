// page.mjs - joins what world/propview exported now and before into the page of tools/prop-page.sh: build/props/page/index.html and props.json.
// Usage: node tools/props/page.mjs NOW [BEFORE [JUDGED]]     (paths without .json and .bin; judged.json beside this file says which are weak, and why;
// JUDGED: the props.json of the page the owner judged: what was redrawn after a note, "again" in judged.json, is compared with that)
import { readFileSync, writeFileSync, mkdirSync, copyFileSync, existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const [now, before, last] = process.argv.slice(2);
const read = (name) => {
  const list = JSON.parse(readFileSync(name + '.json', 'utf8'));
  const bin = readFileSync(name + '.bin');
  return new Map(list.map((p) => [p.id, { ...p, mesh: bin.subarray(p.from, p.from + p.tris * 22).toString('base64') }]));
};
const a = read(now);
const b = before && existsSync(before + '.json') ? read(before) : null;
const seen = new Map(last && existsSync(last) ? JSON.parse(readFileSync(last, 'utf8')).map((p) => [p.id, p]) : []);
const judged = JSON.parse(readFileSync(join(here, 'judged.json'), 'utf8'));
for (const id of Object.keys(judged)) if (!a.has(id)) { console.error('judged.json names no prop: ' + id); process.exitCode = 1; }
const out = [...a.values()].map((p) => {
  const q = { id: p.id, group: p.group, name: p.name, place: p.place, tris: p.tris, cm: p.cm };
  const o = b && b.get(p.id);
  // (another sample of what was there before is not a new prop)
  if (b && !o) q[b.has(p.id.replace(/-(\d|of-concrete)$/, '')) ? 'kin' : 'fresh'] = 1;
  // (the same number of triangles and nobody judged it: other shades or another body, not redrawn)
  if (o && (o.mesh !== p.mesh || o.scale !== p.scale) && (o.tris !== p.tris || judged[p.id])) { q.was = o.mesh; q.wasTris = o.tris; }
  const j = judged[p.id];
  if (j) { q.weak = 1; q.why = q.was ? j.now || '' : j.weak; }
  if (j && j.again) {
    q.again = j.again;
    const l = seen.get(p.id);
    if (l && l.mesh !== p.mesh) { q.was = l.mesh; q.wasTris = l.tris; q.why = j.now; }
  }
  q.mesh = p.mesh;
  return q;
});
mkdirSync('build/props/page', { recursive: true });
copyFileSync(join(here, 'index.html'), 'build/props/page/index.html');
writeFileSync('build/props/page/props.json', '[\n' + out.map((q) => JSON.stringify(q)).join(',\n') + '\n]\n');
const n = (f) => out.filter(f).length;
console.log(`build/props/page: ${out.length} props, ${n((q) => q.was)} redone, ${n((q) => q.fresh)} new, ${n((q) => q.weak && !q.was)} weak and not redone`);
