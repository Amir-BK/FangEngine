// Whether the page of tools/build-sound-bench.sh plays the very samples of the native build: the page's own host code runs its wasm under node.
// And whether what comes back of a shot only ever fades, in every place: an echo that grows louder again is heard as a swelling, not as a place.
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
// The loudness of 60 ms, of what is above 300 Hz (the ear hardly counts less), after the last shot: how far it climbs above the faintest it has been, down to 45 dB under the shot.
const rise = (s, from) => {
  const e = [];
  let l = 0, r = 0;
  for (let i = 0; i + 1 < s.length; i += 2) {
    l += (s[i] - l) * 0.0418; r += (s[i + 1] - r) * 0.0418;
    const k = Math.floor(i / 2 / 441);
    e[k] = (e[k] || 0) + (s[i] - l) ** 2 + (s[i + 1] - r) ** 2;
  }
  const d = e.map((_, k) => 10 * Math.log10(e.slice(Math.max(0, k - 3), k + 3).reduce((a, b) => a + b, 1)));
  const top = Math.max(...d);
  let low = top, most = 0;
  for (const v of d.slice(Math.round(from * 100))) { const w = Math.max(v, top - 45); low = Math.min(low, w); most = Math.max(most, w - low); }
  return most;
};
const places = readFileSync(new URL('places.txt', dir), 'utf8').trim().split('\n').map((l) => JSON.parse(l)).map((p) => [p.id, `land ${p.land}\n${p.traced}`]);
['open', 'woods', 'town', 'hills', 'room'].forEach((n, i) => places.push([n, 'land ' + [0, 1, 2, 3, 4].map((k) => +(k === i)).join(' ')]));
for (const [name, land] of places) {
  const up = rise(play(`seconds 8\n${land}\nloud 2.4 10 0.13 700 0.45\nhush 5\nanswered 1\nwind 0\nshot rifle 0.5 800 0.2\n`), 0.5 + 800 / 342 + 0.06);
  if (up > 2.5) bad++;
  console.log(`${up > 2.5 ? 'FAIL' : 'PASS'} ${name}: a shot's answer climbs ${up.toFixed(1)} dB at most`);
}
process.exit(bad ? 1 : 0);
