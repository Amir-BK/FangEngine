// Checks that worldlib's modules depend on each other in one direction only: world/worldlib/layers.txt puts every module into a layer, and a
// module may use its own layer and those below it. Links that go up and are there already are listed in that file; a new one fails, and so does a listed one that is gone.
// Usage: node tools/check-layers.mjs [--list]     1 s, needs no build     --list: every module's links into other layers
// What it reads is `crate::NAME` and `use crate::{...}` outside comments. It does not see what goes through a type's fields and methods without naming the module.
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', 'world', 'worldlib');
if (process.argv.includes('--help')) {
  console.log(readFileSync(fileURLToPath(import.meta.url), 'utf8').split('\n').slice(0, 4).map((l) => l.slice(3)).join('\n'));
  process.exit(0);
}

const problems = [];
const layers = []; // names, the lowest first
const layerOf = new Map(); // module -> index into layers
const allowed = new Map(); // 'a > b' -> times met
readFileSync(join(root, 'layers.txt'), 'utf8').split('\n').forEach((raw, i) => {
  const line = raw.replace(/#.*/, '').trim();
  if (!line) return;
  const layer = line.match(/^layer (\w+)$/);
  const up = line.match(/^up (\w+) > (\w+)$/);
  if (layer) layers.push(layer[1]);
  else if (up) {
    const key = `${up[1]} > ${up[2]}`;
    if (allowed.has(key)) problems.push(`layers.txt:${i + 1}: ${key} is listed twice`);
    allowed.set(key, 0);
  } else if (layers.length && /^[\w ]+$/.test(line)) {
    for (const m of line.split(/ +/)) {
      if (layerOf.has(m)) problems.push(`layers.txt:${i + 1}: ${m} is listed twice`);
      layerOf.set(m, layers.length - 1);
    }
  } else problems.push(`layers.txt:${i + 1}: expected "layer NAME", names of modules, or "up A > B": ${line}`);
});

const src = join(root, 'src');
const modules = readdirSync(src).filter((f) => f.endsWith('.rs') && f !== 'lib.rs').map((f) => f.slice(0, -3));
for (const m of modules) if (!layerOf.has(m)) problems.push(`${m}.rs is in no layer: add it to world/worldlib/layers.txt, as low as what it uses allows`);
for (const m of layerOf.keys()) if (!modules.includes(m)) problems.push(`layers.txt names ${m}, and there is no ${m}.rs`);

let along = 0;
const list = [];
for (const a of modules) {
  const seen = new Map(); // module -> the first line that uses it
  const text = readFileSync(join(src, `${a}.rs`), 'utf8').replace(/\/\/[^\n]*/g, '');
  const note = (name, at) => {
    if (name !== a && modules.includes(name) && !seen.has(name)) seen.set(name, text.slice(0, at).split('\n').length);
  };
  for (const m of text.matchAll(/\bcrate::(\w+)/g)) note(m[1], m.index);
  for (const m of text.matchAll(/\bcrate::\{([^;]*)\}\s*;/g)) for (const n of m[1].matchAll(/(?:^|,)\s*(\w+)/g)) note(n[1], m.index);
  for (const [b, line] of seen) {
    const [la, lb] = [layerOf.get(a), layerOf.get(b)];
    if (la === undefined || lb === undefined) continue;
    if (la !== lb) list.push(`${a} (${layers[la]}) > ${b} (${layers[lb]})`);
    if (lb <= la) along++;
    else if (allowed.has(`${a} > ${b}`)) allowed.set(`${a} > ${b}`, 1);
    else problems.push(`world/worldlib/src/${a}.rs:${line}: ${a} (${layers[la]}) uses ${b} (${layers[lb]}), which is a layer above it`);
  }
}
for (const [key, met] of allowed) if (!met) problems.push(`"up ${key}" is not needed any more: take it out of world/worldlib/layers.txt`);

if (process.argv.includes('--list')) console.log(list.sort().join('\n'));
for (const p of problems) console.log(`FAIL ${p}`);
if (problems.length) console.log('What may use what, and what to do about a link that goes up: world/worldlib/layers.txt');
else console.log(`PASS ${modules.length} modules in ${layers.length} layers: ${along} links go along or down, ${allowed.size} listed ones go up`);
process.exit(problems.length ? 1 : 0);
