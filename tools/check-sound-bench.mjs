// Whether the page of tools/build-sound-bench.sh plays the very samples of the native build: the page's own host code runs its wasm under node.
// Usage (Git Bash, after that build): node tools/check-sound-bench.mjs
import { readFileSync } from 'node:fs';
const dir = new URL('../build/sound-bench/', import.meta.url);
const page = readFileSync(new URL('index.html', dir), 'utf8');
const host = page.split('/*HOST*/')[1].split('/*END*/')[0];
const engine = page.match(/const ENGINE = "([^"]+)"/)[1];
const play = await new Function(host + 'return openEngine')()(Buffer.from(engine, 'base64'));
let bad = 0;
for (const n of ['1', '2', '3', '4']) {
  const start = performance.now();
  const got = play(readFileSync(new URL(`check${n}.txt`, dir), 'utf8'));
  const ms = Math.round(performance.now() - start);
  const wav = readFileSync(new URL(`check${n}.wav`, dir));
  const want = new Int16Array(wav.buffer.slice(wav.byteOffset + 44, wav.byteOffset + wav.length));
  const same = got.length === want.length && got.length > 0 && got.every((v, i) => v === want[i]) && got.some((v) => v !== 0);
  if (!same) bad++;
  console.log(`${same ? 'PASS' : 'FAIL'} scene ${n}: ${got.length} samples as the native build has them (${ms} ms)`);
}
process.exit(bad ? 1 : 0);
