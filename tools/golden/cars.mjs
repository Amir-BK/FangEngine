// cars.mjs - checks the Rust/Rattle port of the cars (examples/worldlib/src/{carmodel,cardrive}.rs) against the ORIGINAL JavaScript of
// the game, number for number: the undamaged boxes and wheels of the sedan, the pickup and the police car (carParts) and a scripted
// 20 s drive with nothing in the way (stepCar, 1200 steps of 1/60 s).
//
//   node tools/golden/cars.mjs [--root D:/Repositories/ZombieGame/public] [--tolerance 0] -- <carcheck command...>   (`golden` is appended)
//   node tools/golden/cars.mjs --file out.txt            (compare a saved `carcheck golden` output instead of running it)
//
// carcheck prints every number as the decimal value of the f64's bits. The default tolerance is 0: the values must be the same to the
// last bit (the port uses V8's own sine and cosine).
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame/public', tolerance = 0, file = null, cmd = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--tolerance') tolerance = Number(argv[++i]);
  else if (argv[i] === '--file') file = argv[++i];
  else if (argv[i] === '--') { cmd = argv.slice(i + 1); break; }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (!file && !(cmd && cmd.length)) { console.error('usage: cars.mjs [--root dir] [--tolerance t] (--file out.txt | -- carcheck command...)'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const model = await imp('car-model.js');
const vehicles = await imp('vehicles.js');

let text;
if (file) text = readFileSync(file, 'utf8');
else {
  const r = spawnSync(cmd[0], [...cmd.slice(1), 'golden'], { encoding: 'utf8', maxBuffer: 1 << 26 });
  if (r.status !== 0) { console.error('the command failed', r.status, r.error || r.stderr); process.exit(2); }
  text = r.stdout;
}
const lines = text.split('\n').filter((l) => l.length);

const view = new DataView(new ArrayBuffer(8));
const fromBits = (s) => { view.setBigUint64(0, BigInt(s)); return view.getFloat64(0); };

let at = 0, compared = 0, worst = 0, exact = 0, bad = 0;
const fail = (what) => { if (bad++ < 10) console.log('MISMATCH', what); };
const num = (got, want, what) => {
  const g = fromBits(got), d = Math.abs(g - want);
  compared++;
  if (Object.is(g, want) || g === want) exact++;
  if (!(d <= worst)) worst = d;
  if (!(d <= tolerance)) fail(`${what}: port ${g}, original ${want}`);
};

// ---- the boxes ----
for (const [index, style] of ['sedan', 'pickup', 'police'].entries()) {
  const parts = model.carParts(style), ids = model.carPartIds(style);
  const head = (lines[at++] || '').split(' ');
  if (head[0] !== 'style' || Number(head[1]) !== index || Number(head[2]) !== parts.length) fail(`${style}: header ${head.join(' ')}, the original has ${parts.length} boxes`);
  for (const [k, b] of parts.entries()) {
    const f = (lines[at++] || '').split(' ');
    const what = `${style} box ${k} (${b.part} ${b.role})`;
    if (f[0] !== 'b' || Number(f[1]) !== model.CAR_ROLES.indexOf(b.role) || Number(f[2]) !== ids.indexOf(b.part) || (f[3] === '1') !== !!b.wheel) fail(`${what}: role, part or wheel: ${f.slice(0, 4).join(' ')}`);
    if (b.rot) fail(`${what}: an undamaged box with a rotation`);
    for (let i = 0; i < 3; i++) num(f[4 + i], i < b.size.length ? b.size[i] : 0, `${what} size ${i}`);
    for (let i = 0; i < 3; i++) num(f[7 + i], b.at[i], `${what} at ${i}`);
  }
}
const boxes = compared;

// ---- the drive ----
const script = (i) => {
  const s = Math.floor(i / 60);
  if (s < 3) return [1, 0];
  if (s < 5) return [1, 1];
  if (s < 7) return [1, -1];
  if (s < 8) return [0, 0.5];
  if (s < 11) return [-1, 0];
  if (s < 13) return [-1, 1];
  if (s < 15) return [1, -1];
  if (s < 17) return [0.5, 0];
  if (s < 19) return [0, -1];
  return [-0.3, 1];
};
let car = { x: 100.5, y: -200.25, angle: 0.3, speed: 0, steer: 0 };
let fastest = 0, reverse = 0;
for (let i = 0; i < 1200; i++) {
  const [throttle, steer] = script(i);
  car = vehicles.stepCar(car, { throttle, steer }, 1 / 60, []);
  fastest = Math.max(fastest, car.speed);
  reverse = Math.min(reverse, car.speed);
  const f = (lines[at++] || '').split(' ');
  if (f[0] !== 'd') { fail(`drive step ${i}: no line`); break; }
  for (const [k, key] of ['x', 'y', 'angle', 'speed', 'steer'].entries()) num(f[1 + k], car[key], `step ${i} ${key}`);
}
if (at !== lines.length) fail(`${lines.length - at} lines left over`);

console.log(`boxes and wheels: ${boxes} numbers; drive: ${compared - boxes} numbers over 1200 steps (top speed ${fastest}, reverse ${reverse})`);
console.log(`bit-identical ${exact} of ${compared}, largest difference ${worst}, tolerance ${tolerance}`);
console.log(bad ? `FAIL (${bad} mismatches)` : 'PASS');
process.exit(bad ? 1 : 0);
