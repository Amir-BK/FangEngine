#!/usr/bin/env node
// Fetches the GLB models a program names (examples/NAME/models.txt) from Horrd's copy of NVIDIA's SimReady collection (CC BY 4.0), with their credits.
// Usage: node tools/fetch-models.mjs LIST [--to DIR] [--dry]     LIST: lines "name id"; DIR: default D:/FangAssets/simready, or FANG_ASSETS
//   --dry  only says what would be fetched and how much it is
// What is there already is kept. Every file is checked against the sha256 of the site's index. The site gives an address 100 files a day.
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
const args = process.argv.slice(2);
if (!args.length || args[0] === '--help') { console.log(fs.readFileSync(new URL(import.meta.url), 'utf8').split('\n').slice(1, 6).join('\n')); process.exit(0); }
const at = args.indexOf('--to');
const dir = at >= 0 ? args[at + 1] : path.join(process.env.FANG_ASSETS || 'D:/FangAssets', 'simready');
const want = fs.readFileSync(args[0], 'utf8').split('\n').map(l => l.replace(/#.*/, '').trim()).filter(Boolean).map(l => l.split(/\s+/));
const site = 'https://horrd.com';
const index = await (await fetch(site + '/nvidia/browse.json')).json();
const by = new Map(index.items.map(m => [m.id, m]));
fs.mkdirSync(dir, { recursive: true });
let total = 0;
const todo = [];
for (const [name, id] of want) {
  if (!/^[a-z0-9_]+$/.test(name) || !/^[0-9a-f]{16}$/.test(id)) throw new Error('bad line: ' + name + ' ' + id);
  const m = by.get('sr-nvidia-' + id);
  if (!m) { console.log('not in the index: ' + name + ' ' + id); continue; }
  const lod = m.visual.levels[0], to = path.join(dir, name + '.glb');
  if (fs.existsSync(to) && fs.statSync(to).size === lod.bytes) continue;
  total += lod.bytes;
  todo.push({ name, m, lod, to });
}
console.log(`${todo.length} models to fetch, ${(total / 1e6).toFixed(0)} MB, to ${dir}`);
if (!args.includes('--dry')) for (const { name, m, lod, to } of todo) {
  const r = await fetch(site + lod.url);
  if (!r.ok) { console.log(`${name}: ${r.status}`); if (r.status === 429) break; continue; }
  const b = Buffer.from(await r.arrayBuffer());
  const sum = crypto.createHash('sha256').update(b).digest('hex');
  if (sum !== lod.sha256) { console.log(`${name}: wrong sha256, not kept`); continue; }
  fs.writeFileSync(to, b);
  fs.writeFileSync(path.join(dir, name + '.credits.txt'), await (await fetch(site + m.visual.credits)).text());
  console.log(`${name}  ${(b.length / 1e6).toFixed(1)} MB  ${lod.triangles} triangles  ${m.boundsMeters.map(x => x.toFixed(2)).join(' x ')} m  ${m.name}`);
}
