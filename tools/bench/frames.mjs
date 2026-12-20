// frames.mjs - per-frame timing of a Fang program run headless through the bridge: frames per second, the slowest frames (so
// stalls show up), and a hash of the last frame.
//   node tools/bench/frames.mjs --script s.json -- <game command...>
//   node tools/bench/frames.mjs --frames 600 --keys 0x24 -- <game command...>
// The time of a frame includes the pipe round trip through wsl.exe (a few hundred microseconds), so the figures are for the
// program as the bridge runs it, not for the bare renderer.
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const { spawnGame, parseScript } = await import(pathToFileURL(path.join(here, '../../bridge/gameproc.mjs')).href);

const argv = process.argv.slice(2);
let frames = 600, keys = 0, script = null, cmd = null, dump = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--frames') frames = Number(argv[++i]);
  else if (argv[i] === '--keys') keys = Number(argv[++i]);
  else if (argv[i] === '--script') script = argv[++i];
  else if (argv[i] === '--dump') dump = argv[++i];
  else if (argv[i] === '--') { cmd = argv.slice(i + 1); break; }
}
if (!cmd || !cmd.length) { console.error('usage: frames.mjs [--frames N --keys 0xNN | --script f.json] -- command...'); process.exit(2); }
const segs = parseScript(script ? JSON.parse(readFileSync(script, 'utf8')) : [[frames, keys]]);

const game = spawnGame(cmd[0], cmd.slice(1));
await game.ready;
const times = [];
let frame = null;
for (const seg of segs) {
  for (let i = 0; i < seg.frames; i++) {
    const t = performance.now();
    frame = await game.step(seg.keys, 16, seg);
    times.push(performance.now() - t);
  }
}
await game.close();
const sorted = [...times].sort((a, b) => a - b);
const total = times.reduce((a, b) => a + b, 0);
const q = (p) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))];
const worst = [...times.keys()].sort((a, b) => times[b] - times[a]).slice(0, 5).map((i) => `#${i}: ${times[i].toFixed(1)} ms`);
console.log(`frames ${times.length}, ${(times.length / (total / 1000)).toFixed(1)} fps (mean ${(total / times.length).toFixed(2)} ms)`);
console.log(`median ${q(0.5).toFixed(2)} ms, p99 ${q(0.99).toFixed(2)} ms, worst ${sorted[sorted.length - 1].toFixed(1)} ms`);
console.log(`slowest frames: ${worst.join(', ')}`);
if (dump) writeFileSync(dump, frame);
console.log(`last frame sha1 ${createHash('sha1').update(frame).digest('hex')}`);
