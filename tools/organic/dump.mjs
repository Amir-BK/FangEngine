// Usage: node dump.mjs cases.txt out.txt
// Writes the canonical dump of the original organic-streets.js for every case of the file.
import fs from 'node:fs';
import { loadOriginal, parseCases, run, dump } from './organic-js.mjs';

const lib = await loadOriginal();
const cases = parseCases(fs.readFileSync(process.argv[2], 'utf8'));
const parts = [];
for (const c of cases) {
  const { net, rng } = run(lib, c);
  parts.push(dump(c, net, rng));
}
fs.writeFileSync(process.argv[3], parts.join(''));
