// bench.mjs - the height-field benchmark: the same 4M-sample workload (2000 x 2000 samples of the game's altitude + hill layer,
// checksum of the quantised heights) in the original JavaScript under Node, and in the Rattle (-O3 and dev) and rustc -O builds
// of examples/worldbench. Each is timed from outside, best of 3 wall-clock runs, and must print the same checksum.
//   node tools/bench/bench.mjs [--root D:/Repositories/ZombieGame/public] [--runs 3]
// Build first:  tools/build.sh -O3 with OUT_SUFFIX=-o3, tools/build.sh, tools/build-rustc.sh  (see README).
// Node runs on Windows and the other three inside WSL, so each side's own start-up cost is measured with an empty command and
// printed too (the times in the table are the raw ones, start-up included).
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame/public', runs = 3;
for (let i = 0; i < argv.length; i++) { if (argv[i] === '--root') root = argv[++i]; else if (argv[i] === '--runs') runs = Number(argv[++i]); }
const env = { ...process.env, MSYS_NO_PATHCONV: '1' };
const wsl = (p) => ['wsl', '-d', 'rattle', '-u', 'root', '--', p];

function time(cmd) {
  const t = performance.now();
  const r = spawnSync(cmd[0], cmd.slice(1), { env, encoding: 'utf8', maxBuffer: 1 << 24 });
  const ms = performance.now() - t;
  if (r.status !== 0) throw new Error(`${cmd.join(' ')} failed: ${r.stderr}`);
  return { ms, out: r.stdout.trim() };
}
function best(cmd) {
  let b = null;
  for (let i = 0; i < runs; i++) { const r = time(cmd); if (!b || r.ms < b.ms) b = r; }
  return b;
}

const rows = [
  ['Node (original JS)', ['node', path.join(here, 'height.mjs'), '--root', root]],
  ['Rattle -O3', wsl('/mnt/d/Rattlesnake/build/worldbench-o3')],
  ['Rattle (dev build)', wsl('/mnt/d/Rattlesnake/build/worldbench')],
  ['rustc -O', wsl('/mnt/d/Rattlesnake/build/worldbench-rustc')],
];
const nodeIdle = best(['node', '-e', '0']);
const wslIdle = best([...wsl('/bin/true')]);
const results = rows.map(([name, cmd]) => ({ name, ...best(cmd) }));
const ref = results[0].out;
console.log('| implementation | best of ' + runs + ' (s) | checksum | matches JS |');
console.log('|---|---|---|---|');
for (const r of results) console.log(`| ${r.name} | ${(r.ms / 1000).toFixed(3)} | ${r.out} | ${r.out === ref ? 'yes' : 'NO'} |`);
console.log(`start-up of an empty command: node ${(nodeIdle.ms / 1000).toFixed(3)} s, wsl ${(wslIdle.ms / 1000).toFixed(3)} s`);
process.exit(results.every((r) => r.out === ref) ? 0 : 1);
