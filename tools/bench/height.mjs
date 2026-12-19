// height.mjs - the original JavaScript doing the worldbench workload: 2000 x 2000 samples of the game's altitude + hill layer,
// printing the same checksum. The value-noise function and the constants are the game's own: vnoise and its helpers are cut out
// of terrain-height.js at run time (they are not exported) and evaluated unchanged; nothing is copied into this repository.
//   node tools/bench/height.mjs [--root D:/Repositories/ZombieGame/public]
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

process.env.ZG_GRADED_TERRAIN = '0';
process.env.ZG_ORGANIC_TOWNS = '0';
let root = 'D:/Repositories/ZombieGame/public';
const a = process.argv.slice(2);
for (let i = 0; i < a.length; i++) if (a[i] === '--root') root = a[++i];

const text = readFileSync(path.join(root, 'terrain-height.js'), 'utf8');
function sliceDecl(name) {
  const m = new RegExp(`^(?:export )?(?:const ${name}\\s*=|function ${name}\\s*\\()`, 'm').exec(text);
  if (!m) throw new Error(`${name} not found`);
  let depth = 0, seen = false, i = m.index;
  for (; i < text.length; i++) {
    const ch = text[i];
    if (ch === '{') { depth++; seen = true; }
    else if (ch === '}') { depth--; if (depth === 0 && seen && text.slice(m.index, m.index + 9) === 'function ') { i++; break; } }
    else if (ch === ';' && depth === 0) { i++; break; }
  }
  return text.slice(m.index, i);
}
const T = new Function(['hashString', 'mix', 'smooth', 'vnoise'].map(sliceDecl).join('\n') + '\nreturn { hashString, vnoise };')();
const th = await import(pathToFileURL(path.join(root, 'terrain-height.js')).href);

const sh = T.hashString('dead-signal');
const { HILL_AMP, RIDGE_AMP, FEATURE_AMP, DUNE_AMP, HILL_WAVELENGTH, DUNE_WAVELENGTH, MAX_HEIGHT, ALTITUDE_MAX_HEIGHT } = th;
const vn = T.vnoise;
const N = 2000;
let sum = 0;
for (let j = 0; j < N; j++) {
  const y = -30000 + j * 37.5;
  for (let i = 0; i < N; i++) {
    const x = -30000 + i * 37.5;
    const alt = ALTITUDE_MAX_HEIGHT * (0.62 * vn(sh, 201, x, y, 16000) + 0.38 * vn(sh, 202, x, y, 7000));
    const ridge = 1 - Math.abs(2 * vn(sh, 104, x, y, 3000) - 1);
    const hills = HILL_AMP * vn(sh, 101, x, y, HILL_WAVELENGTH) + RIDGE_AMP * ridge;
    const features = FEATURE_AMP * (2 * vn(sh, 105, x, y, 800) - 1);
    const dunes = DUNE_AMP * 1 * vn(sh, 103, x, y, DUNE_WAVELENGTH);
    const h = alt + Math.max(0, Math.min(MAX_HEIGHT, hills + features + dunes)) * 0.75;
    sum += Math.floor(h * 64);
  }
}
console.log(String(sum));
