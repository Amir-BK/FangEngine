// Whether the page of tools/build-sound-bench.sh plays the very samples of the native build: the page's own host code runs its wasm under node.
// And whether what comes back of a shot only ever fades, in every place: an echo that grows louder again is heard as a swelling, not as a place.
// Whether a shot gets fainter with distance as evenly as it should: the energy of the whole of it, tail and all, as the ear weighs it (A-weighted sound exposure level),
// falls by 2 to 6 dB each time the distance doubles, and the tail by itself never rises. And whether no pitch stays on in the tail, which is heard as metal.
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
  const up = rise(play(`seconds 8\n${land}\nhush 5\nanswered 1\nwind 0\nshot rifle 0.5 800 0.2\n`), 0.5 + 800 / 342 + 0.06);
  if (up > 2.5) bad++;
  console.log(`${up > 2.5 ? 'FAIL' : 'PASS'} ${name}: a shot's answer climbs ${up.toFixed(1)} dB at most`);
}

// Four high-passes and two low-passes of the A curve, one after the other; then the energy of all samples
const energy = (s) => {
  const hp = [20.6, 20.6, 107.7, 737.9].map((f) => Math.exp((-2 * Math.PI * f) / 44100)), lp = 1 - Math.exp((-2 * Math.PI * 12194) / 44100);
  let sum = 0;
  for (const side of [0, 1]) {
    const x = [0, 0, 0, 0], y = [0, 0, 0, 0];
    let a = 0, b = 0;
    for (let i = side; i < s.length; i += 2) {
      let v = s[i];
      for (let k = 0; k < 4; k++) { const o = hp[k] * (y[k] + v - x[k]); x[k] = v; y[k] = o; v = o; }
      a += (v - a) * lp; b += (a - b) * lp; sum += b * b;
    }
  }
  return sum + 1;
};
const LOUD = page.match(/const NEW=\{gain:([\d.]+),from:([\d.]+),faint:([\d.]+),air:([\d.]+),wet:([\d.]+)/).slice(1);
const shot = (gun, m, land, wet) => play(`seconds ${(0.5 + m / 342 + 6).toFixed(2)}\n${land}\nloud ${LOUD.slice(0, 4).join(' ')} ${wet}\nhush 5\nanswered 1\nwind 0\nshot ${gun} 0.5 ${m} 0.2\n`);
const dB = (v) => 10 * Math.log10(v);
const tails = [];
for (const [name, land] of places.slice(-5, -1)) for (const gun of ['rifle', 'ak']) {
  let was = null, least = 99, most = -99, up = -99, all = 0;
  for (const m of [25, 50, 100, 200, 400, 800, 1600]) {
    const s = shot(gun, m, land, LOUD[4]), dry = shot(gun, m, land, 0), whole = dB(energy(s)), rest = s.map((v, i) => v - dry[i]), tail = dB(energy(rest));
    if (was) { least = Math.min(least, was[0] - whole); most = Math.max(most, was[0] - whole); up = Math.max(up, tail - was[1]); all += was[0] - whole; }
    was = [whole, tail];
    if (m === 400) tails.push([`${name}, ${gun}`, rest, m]);
  }
  const ok = least >= 2 && most <= 6 && up < 0;
  if (!ok) bad++;
  console.log(`${ok ? 'PASS' : 'FAIL'} ${name}, ${gun}: twice as far is ${least.toFixed(1)} to ${most.toFixed(1)} dB fainter, ${all.toFixed(0)} dB from 25 to 1600 m; the tail ${up < 0 ? 'only gets fainter' : `rises by ${up.toFixed(1)} dB`}`);
}
// A pitch that stays: what is loud in one 46 ms beside its neighbours is so in the next too. Noise that fades has none of it: about 0, give or take 0.05.
const N = 2048;
const spectrum = (x, at) => {
  const re = new Float64Array(N), im = new Float64Array(N);
  for (let i = 0, j = 0; i < N; i++) { re[j] = x[2 * (at + i)] * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / N)); let b = N >> 1; while (j & b) { j ^= b; b >>= 1; } j |= b; }
  for (let h = 1; h < N; h *= 2) for (let k = 0; k < h; k++) {
    const c = Math.cos((Math.PI * k) / h), d = -Math.sin((Math.PI * k) / h);
    for (let a = k; a < N; a += 2 * h) { const b = a + h, u = re[b] * c - im[b] * d, v = re[b] * d + im[b] * c; re[b] = re[a] - u; im[b] = im[a] - v; re[a] += u; im[a] += v; }
  }
  const l = [];
  for (let k = 0; k < 220; k++) l.push(Math.log(re[k] ** 2 + im[k] ** 2 + 1e-9));
  return l.map((v, k) => (k < 20 || k >= 200 ? 0 : v - l.slice(k - 20, k + 21).reduce((a, b) => a + b, 0) / 41)).slice(20, 200);
};
const alike = (a, b) => {
  const p = a.reduce((x, y) => x + y, 0) / a.length, q = b.reduce((x, y) => x + y, 0) / b.length;
  let ab = 0, aa = 0, bb = 0;
  a.forEach((v, i) => { ab += (v - p) * (b[i] - q); aa += (v - p) ** 2; bb += (b[i] - q) ** 2; });
  return ab / Math.sqrt(aa * bb);
};
for (const [name, x, m] of tails) {
  const from = Math.round((0.55 + m / 343) * 44100), f = [];
  for (let k = 0; k < 24; k++) f.push(spectrum(x, from + k * N));
  let stays = 0;
  for (let k = 1; k < f.length; k++) stays += alike(f[k - 1], f[k]) / (f.length - 1);
  if (stays > 0.08) bad++;
  console.log(`${stays > 0.08 ? 'FAIL' : 'PASS'} ${name}: pitches that stay in the tail ${stays.toFixed(2)} (0.08 at most)`);
}
// A round that goes past: its crack is heard before the shot, the sooner the farther the gun, as loud as that or louder from 100 m on; and close by a shot has less echo than from far off.
for (const [gun, speed, m] of [['rifle', 840, 100], ['rifle', 840, 400], ['ak', 715, 100], ['ak', 715, 300]]) {
  const f = (aside) => play(`seconds 3\nland 1 0 0 0 0\nhush 5\nanswered 1\nwind 0\nshot ${gun} 0.5 ${m} 0${aside}\n`), s = f(' 1');
  const top = (from, to) => { let v = 0; for (let i = Math.round(from * 44100) * 2; i < Math.round(to * 44100) * 2; i++) v = Math.max(v, Math.abs(s[i])); return v; };
  let on = 0;
  while (on < s.length && Math.abs(s[on]) < 1000) on++;
  const came = on / 2 / 44100 - 0.5, thump = m / 342, least = m / speed, crack = top(0.5, 0.5 + thump - 0.02), shot = top(0.5 + thump, 0.5 + thump + 0.2);
  const quiet = f(''); // fired elsewhere: nothing before the shot
  const none = quiet.slice(0, Math.round((0.5 + thump - 0.02) * 44100) * 2).every((v) => Math.abs(v) < 200);
  const ok = came > least - 0.02 && came < least * 1.35 + 0.02 && came < thump - 0.05 && crack > shot && none;
  if (!ok) bad++;
  console.log(`${ok ? 'PASS' : 'FAIL'} ${gun} from ${m} m, 1 m past the ear: the crack after ${came.toFixed(2)} s, the shot after ${thump.toFixed(2)}; the crack ${(20 * Math.log10(crack / shot)).toFixed(0)} dB higher`);
}
{
  const echo = (m) => { const land = 'land 1 0 0 0 0', s = shot('ak', m, land, LOUD[4]), dry = shot('ak', m, land, 0); return dB(energy(s.map((v, i) => v - dry[i]))) - dB(energy(dry)); };
  const [near, far] = [echo(15), echo(200)], ok = near < far - 4;
  if (!ok) bad++;
  console.log(`${ok ? 'PASS' : 'FAIL'} the echo is ${(-near).toFixed(1)} dB under a shot from 15 m, ${(-far).toFixed(1)} under one from 200 m`);
}
process.exit(bad ? 1 : 0);
