// motion.mjs - tools/check-pop.sh --motion (usage there): popping in time. Plays a scripted flight with build/worldvk-rustc, offscreen and
// deterministic, and looks in every frame for what the camera's own motion does not explain.
//
// The program prints where its camera is each frame (FANG_VK_POSE) and puts every pixel's distance in the frame's alpha bytes
// (FANG_VK_RANGE=alpha). Nothing is written to disk but the report's crops.
//
// A pixel of frame t+1 is *explained* by another frame when its colour is found there where the camera's motion puts its surface: the pixel is
// sent out to its distance (give or take DEPTH_SLACK; several distances in that span are tried) and projected into the other
// camera, and near that place a 2 x 2 block of pixels brackets the colour, channel by channel, within THRESHOLD (so a thin line that lands
// between pixels, and so shows blended, is no difference). A pixel has *appeared* between t and t+1 when neither frame t nor frame t-HOLD
// explains it and frames t+2 and t+1+HOLD do (it stays: what flickers does not); a pixel of frame t has *vanished* the same way backwards.
// Both are pops; those within a few pixels of each other are one event. So the test does not mind how fast the picture moves.
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnGame } from '../../bridge/gameproc.mjs';
import { CLASSES, RANGE_END, THRESHOLD, UNIT_M, classify, png } from './compare.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const OUT = resolve(ROOT, 'build/pop');
const SIZE = '640x360';
const DT_MS = 16;
const PREFILL = 200;       // frames that build the whole view at once (FANG_VK_PREFILL): the start of the game is not what is measured
const FIRST = PREFILL + 10; // the first frame looked at
const HOLD = 6;            // frames before and after the step over which the old and the new state must hold (0.1 s): flicker does neither
const DEPTH_SLACK = 20;    // metres: how far off a distance may be (8-bit colours in a fog 2.4 km long)
const NEAREST_M = 3;       // nothing is nearer the camera than this
const MIN_PIXELS = 12;     // an event smaller than this is noise
const MIN_BLOCKS = 3;      // and so is one with fewer 2 x 2 blocks of popped pixels than this: lines one pixel thin shimmer, they do not pop
const MERGE = 2;           // popped pixels at most twice this and one apart are one event
const WHOLE = 0.25;        // a change of this share of the frame at once is a cut of the whole view, not a pop
const PLANE_M = 40;        // nearer than this, in the middle of the frame, is the aircraft (and its propeller)
const PLANE_BOX = [0.15, 0.25, 0.85, 0.95]; // x0, y0, x1, y1 as shares of the frame
const PLANE_GROW = 7;      // pixels round the aircraft that are left out too (the propeller's blades turn inside its disc)
const WORST = 10;
const CHUNKS_M = 1100;     // nearer than this is chunks and their swaps: it has a crop sheet of its own, or the far ground's events hide it
const BANDS = [0, 300, 450, 660, 1100, 2390]; // metres: where the events are (the last: farther than the range reaches, or sky)

const THRUST = 16, BRAKE = 128; // key bits (fang/src/host.rs): the free camera climbs and sinks
const CIRCUIT = { FANG_AUTOPILOT: 'circuit', FANG_FLIGHT_CAM: 'chase', FANG_VK_START: '1595953,-212432,280,272,3' };

// The flights: env on top of the base, the input ([frames, keys, dx] segments), and the length.
const FLIGHTS = {
  // the standard circuit of the scripted pilot: taxi, take-off, a left-hand circuit, landing and roll-out
  circuit: { env: CIRCUIT, script: [[11400, 0, 0]] },
  // --null: nothing can pop. A free camera over a village that hovers, looks round, climbs and sinks, with everything built every frame
  'null-look': {
    env: { FANG_VK_FILL: '1', FANG_VK_TREES_RATE: '4000', FANG_VK_START: '1642010,-255223,2500,297,-10' },
    script: [[500, 0, 0], [300, 0, 1], [300, 0, -1], [200, THRUST, 0], [200, BRAKE, 1], [300, 0, 0]],
  },
  // --null: the circuit itself without anything that switches: no stand-ins, every chunk detailed and built at once, the view's edge in full fog
  'null-circuit': { env: { ...CIRCUIT, FANG_VK_FILL: '1', FANG_VK_DETAIL: '4000', FANG_VK_VIEW: '32', FANG_VK_FAR: '0', FANG_VK_TREES: '0' }, script: [[3000, 0, 0]] },
};

function wslPath(p) {
  const m = /^([A-Za-z]):(.*)$/.exec(p.replace(/\\/g, '/'));
  return m ? `/mnt/${m[1].toLowerCase()}${m[2]}` : p;
}

// One program. Its stderr is read by lines: the camera's poses are kept by frame, the rest is the log.
function spawnRender(env) {
  const args = ['-d', 'rattle', '-u', 'root', '--', 'env', ...Object.entries(env).map(([k, v]) => `${k}=${v}`), `${wslPath(ROOT)}/build/worldvk-rustc`];
  const poses = new Map();
  let rest = '', wake = null;
  const out = { log: '' };
  const onStderr = (text) => {
    const lines = (rest + text).split('\n');
    rest = lines.pop();
    for (const l of lines) {
      if (l.startsWith('worldvk: pose ')) {
        const v = l.slice(14).split(' ').map(Number);
        poses.set(v[0], { e: v.slice(1, 4), f: v.slice(4, 7), r: v.slice(7, 10), u: v.slice(10, 13) });
      } else out.log = `${out.log}${l}\n`.slice(-20000);
    }
    wake?.();
  };
  out.game = spawnGame('wsl', args, { onStderr });
  // the pose of a frame whose picture has arrived (stderr is a pipe of its own, so it may be a moment behind)
  out.pose = async (n) => {
    const limit = Date.now() + 5000;
    while (!poses.has(n)) {
      if (Date.now() > limit) throw new Error(`no pose of frame ${n}: build/worldvk-rustc has no FANG_VK_POSE (rebuild: bash tools/wsl.sh tools/build-vk-rustc.sh)`);
      await new Promise((res) => { const t = setTimeout(res, 100); wake = () => { clearTimeout(t); res(); }; });
    }
    const p = poses.get(n);
    poses.delete(n);
    return p;
  };
  return out;
}

// ---- one transition ----

// The distance in metres of pixel i of a frame: its alpha byte.
const metres = (img, i) => img[i * 4 + 3] / 255 * RANGE_END * UNIT_M;

const TAN_Y = Math.tan(Math.PI / 6); // 60 degrees of vertical field of view (fang's camera)

// Does the colour of from[j..] lie, channel by channel, within THRESHOLD of the span of the 2 x 2 pixels of `to` at k?
function brackets(to, k, row, from, j) {
  for (let c = 0; c < 3; c++) {
    const a = to[k + c], b = to[k + 4 + c], d = to[k + row + c], e = to[k + row + 4 + c], v = from[j + c];
    if (v < Math.min(a, b, d, e) - THRESHOLD || v > Math.max(a, b, d, e) + THRESHOLD) return false;
  }
  return true;
}

// Is pixel (x, y) of `from` found in `to` where the camera's motion puts it? a and b are their cameras' poses { e: eye, f, r, u }.
function explained(from, to, x, y, w, h, a, b) {
  const tanX = TAN_Y * w / h;
  const nx = ((x + 0.5) / w * 2 - 1) * tanX, ny = ((y + 0.5) / h * 2 - 1) * TAN_Y;
  let dx = a.f[0] + nx * a.r[0] - ny * a.u[0], dy = a.f[1] + nx * a.r[1] - ny * a.u[1], dz = a.f[2] + nx * a.r[2] - ny * a.u[2];
  const len = Math.hypot(dx, dy, dz);
  dx /= len; dy /= len; dz /= len;
  // the span of distances here and next door (at a silhouette the pixel may be either side's)
  let lo = Infinity, hi = 0;
  for (let yy = Math.max(0, y - 1); yy <= Math.min(h - 1, y + 1); yy++) {
    for (let xx = Math.max(0, x - 1); xx <= Math.min(w - 1, x + 1); xx++) {
      const m = metres(from, yy * w + xx);
      lo = Math.min(lo, m);
      hi = Math.max(hi, m);
    }
  }
  // the span as inverse distances in renderer units (0: at infinity, the sky)
  const u1 = hi >= BANDS[BANDS.length - 1] ? 0 : UNIT_M / (hi + DEPTH_SLACK);
  const u0 = UNIT_M / Math.max(NEAREST_M, lo - DEPTH_SLACK);
  const mx = a.e[0] - b.e[0], my = a.e[1] - b.e[1], mz = a.e[2] - b.e[2];
  const place = (k) => { // in `to`'s picture, the point at inverse distance k; null if behind
    const vx = dx + k * mx, vy = dy + k * my, vz = dz + k * mz;
    const z = vx * b.f[0] + vy * b.f[1] + vz * b.f[2];
    if (z <= 0) return null;
    return [((vx * b.r[0] + vy * b.r[1] + vz * b.r[2]) / z / tanX + 1) / 2 * w - 0.5,
      (1 - (vx * b.u[0] + vy * b.u[1] + vz * b.u[2]) / z / TAN_Y) / 2 * h - 0.5];
  };
  const p = place(u1), q = place(u0);
  if (!p || !q) return true; // cannot tell
  const steps = Math.min(60, Math.ceil(Math.hypot(q[0] - p[0], q[1] - p[1]) / 1.5)) || 1;
  const j = (y * w + x) * 4;
  // is the colour at the place of inverse distance k? (or cannot it be told)
  const found = (k) => {
    const at = place(k);
    if (!at) return true;
    const cx = Math.round(at[0]), cy = Math.round(at[1]);
    if (cx < 1 || cy < 1 || cx >= w - 1 || cy >= h - 1) return true; // out of that picture: cannot tell
    for (let yy = cy - 1; yy <= cy; yy++) {
      for (let xx = cx - 1; xx <= cx; xx++) {
        if (brackets(to, (yy * w + xx) * 4, w * 4, from, j)) return true;
      }
    }
    return false;
  };
  // the pixel's own distance first: that is where it nearly always is
  const own = UNIT_M / Math.max(NEAREST_M, metres(from, y * w + x));
  if (own > u1 && own < u0 && found(own)) return true;
  for (let s = 0; s <= steps; s++) {
    if (found(u1 + (u0 - u1) * s / steps)) return true;
  }
  return false;
}

// Marks the square of half-width r round every set pixel.
function grow(src, w, h, r) {
  const rows = new Uint8Array(w * h), out = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) {
    if (!src[i]) continue;
    const x = i % w, row = i - x;
    for (let dx = Math.max(0, x - r); dx <= Math.min(w - 1, x + r); dx++) rows[row + dx] = 1;
  }
  for (let i = 0; i < w * h; i++) {
    if (!rows[i]) continue;
    const x = i % w, y = (i - x) / w;
    for (let dy = Math.max(0, y - r); dy <= Math.min(h - 1, y + r); dy++) out[dy * w + x] = 1;
  }
  return out;
}

const median = (v) => v.sort((a, b) => a - b)[v.length >> 1];

// The pop events between frames t and t+1, from f = frames t-HOLD .. t+1+HOLD and the cameras' poses of the same.
async function events(f, cam, w, h) {
  const B = HOLD, C = HOLD + 1, b = f[B], c = f[C];
  // is pixel (x, y) of frame `of` explained by frame `in_`?
  const holds = (of, in_, x, y) => explained(f[of], f[in_], x, y, w, h, cam[of], cam[in_]);
  // appeared: frame t+1 shows what t and t-HOLD do not, and t+2 and t+1+HOLD still do; vanished: the same backwards
  const appeared = (x, y) => !holds(C, B, x, y) && !holds(C, 0, x, y) && holds(C, C + 1, x, y) && holds(C, C + HOLD, x, y);
  const vanished = (x, y) => !holds(B, C, x, y) && !holds(B, C + HOLD, x, y) && holds(B, B - 1, x, y) && holds(B, 0, x, y);
  const pix = new Int32Array(w * h), strength = new Uint8Array(w * h);
  let n = 0;
  for (let y = 0, i = 0; y < h; y++) {
    // let the next frame's pipe drain meanwhile, or the program waits for this loop
    if (y % 24 === 0) await new Promise(setImmediate);
    for (let x = 0; x < w; x++, i++) {
      const j = i * 4;
      const s = Math.max(Math.abs(b[j] - c[j]), Math.abs(b[j + 1] - c[j + 1]), Math.abs(b[j + 2] - c[j + 2]));
      if (s <= THRESHOLD) continue;
      if (!appeared(x, y) && !vanished(x, y)) continue;
      pix[n++] = i;
      strength[i] = s;
    }
  }
  if (n < MIN_PIXELS) return [];
  // the aircraft and its propeller out
  const plane = new Uint8Array(w * h);
  for (let y = Math.floor(PLANE_BOX[1] * h); y < PLANE_BOX[3] * h; y++) {
    for (let x = Math.floor(PLANE_BOX[0] * w); x < PLANE_BOX[2] * w; x++) {
      const i = y * w + x;
      if (f.some((img) => metres(img, i) < PLANE_M)) plane[i] = 1;
    }
  }
  const body = grow(plane, w, h, PLANE_GROW);
  const popped = new Uint8Array(w * h);
  let left = 0;
  for (let k = 0; k < n; k++) {
    if (!body[pix[k]]) { popped[pix[k]] = 1; left++; }
  }
  if (left < MIN_PIXELS) return [];
  const whole = left > WHOLE * w * h;
  const near = grow(popped, w, h, MERGE);
  const seen = new Uint8Array(w * h);
  const out = [];
  const stack = [];
  for (let start = 0; start < w * h; start++) {
    if (!near[start] || seen[start]) continue;
    seen[start] = 1;
    stack.push(start);
    const own = [];
    while (stack.length) {
      const i = stack.pop(), x = i % w, y = (i - x) / w;
      if (popped[i]) own.push(i);
      for (let yy = Math.max(0, y - 1); yy <= Math.min(h - 1, y + 1); yy++) {
        for (let xx = Math.max(0, x - 1); xx <= Math.min(w - 1, x + 1); xx++) {
          const k = yy * w + xx;
          if (near[k] && !seen[k]) { seen[k] = 1; stack.push(k); }
        }
      }
    }
    if (own.length < MIN_PIXELS) continue;
    let blocks = 0;
    for (const i of own) {
      if (i % w < w - 1 && i + w < w * h && popped[i + 1] && popped[i + w] && popped[i + w + 1]) blocks++;
    }
    if (blocks < MIN_BLOCKS) continue;
    let sx = 0, sy = 0, sum = 0, x0 = w, y0 = h, x1 = 0, y1 = 0;
    const count = new Array(CLASSES.length).fill(0);
    const before = [], after = [];
    for (const i of own) {
      const x = i % w, y = (i - x) / w, j = i * 4;
      sx += x; sy += y; sum += strength[i];
      x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y);
      // the more particular thing of the two names the kind (the order of CLASSES, as in compare.mjs)
      const p = classify(b[j], b[j + 1], b[j + 2]), q = classify(c[j], c[j + 1], c[j + 2]);
      count[p === 0 || q === 0 ? 0 : p === 2 || q === 2 ? 2 : p === 1 || q === 1 ? 1 : p === 3 || q === 3 ? 3 : 4]++;
      before.push(metres(b, i));
      after.push(metres(c, i));
    }
    out.push({
      x: Math.round(sx / own.length), y: Math.round(sy / own.length), box: [x0, y0, x1 - x0 + 1, y1 - y0 + 1],
      pixels: own.length, strength: sum, metres: Math.round(Math.min(median(before), median(after))),
      kind: whole ? 'whole view' : CLASSES[count.indexOf(Math.max(...count))], list: own,
    });
  }
  return out;
}

// ---- crops ----

const CROP_W = 128, CROP_H = 72, CROP_K = 3;

// The event's surroundings: before, after, and after in grey with the popped pixels in red; all CROP_K * CROP_W wide.
function crop(ev, before, after, w, h) {
  const zoom = Math.max(1, ev.box[2] * 1.3 / CROP_W, ev.box[3] * 1.3 / CROP_H); // a big event is shrunk to fit
  const sw = Math.min(w, Math.round(CROP_W * zoom)), sh = Math.min(h, Math.round(CROP_H * zoom));
  const x0 = Math.max(0, Math.min(w - sw, ev.x - (sw >> 1))), y0 = Math.max(0, Math.min(h - sh, ev.y - (sh >> 1)));
  const popped = new Set(ev.list);
  const tw = CROP_W * CROP_K, th = CROP_H * CROP_K, gap = 6, width = 3 * tw + 2 * gap;
  const out = Buffer.alloc(width * th * 3, 255);
  for (let y = 0; y < th; y++) {
    for (let x = 0; x < tw; x++) {
      const px = x0 + Math.min(sw - 1, Math.floor(x * sw / tw)), py = y0 + Math.min(sh - 1, Math.floor(y * sh / th));
      const i = py * w + px, j = i * 4, at = y * width + x;
      before.copy(out, at * 3, j, j + 3);
      after.copy(out, (at + tw + gap) * 3, j, j + 3);
      const grey = (after[j] * 3 + after[j + 1] * 6 + after[j + 2]) / 20;
      const d = (at + 2 * (tw + gap)) * 3;
      out[d] = popped.has(i) ? 255 : grey;
      out[d + 1] = out[d + 2] = popped.has(i) ? 30 : grey;
    }
  }
  return { width, height: th, rgb: out };
}

function stack(crops) {
  const gap = 10, width = crops[0].width;
  const height = crops.reduce((a, c) => a + c.height + gap, -gap);
  const out = Buffer.alloc(width * height * 3, 0);
  let at = 0;
  for (const c of crops) {
    c.rgb.copy(out, at * width * 3);
    at += c.height + gap;
  }
  return png(width, height, out);
}

// The WORST strongest events, of different places or times.
function keep(worst, ev, make) {
  const same = worst.findIndex((o) => Math.abs(o.ev.frame - ev.frame) < 60 && Math.abs(o.ev.x - ev.x) < 80 && Math.abs(o.ev.y - ev.y) < 60);
  if (same >= 0) {
    if (worst[same].ev.strength < ev.strength) worst[same] = { ev, picture: make() };
  } else if (worst.length < WORST || worst[worst.length - 1].ev.strength < ev.strength) {
    worst.push({ ev, picture: make() });
  }
  worst.sort((a, b) => b.ev.strength - a.ev.strength);
  if (worst.length > WORST) worst.pop();
}

// ---- a flight ----

async function fly(name, flight, opt) {
  const env = {
    VK_ICD_FILENAMES: '/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json', LD_LIBRARY_PATH: '/usr/lib/wsl/lib',
    FANG_RELIEF: '1', FANG_VK_FAR: '1', FANG_VK_TREES: '1', FANG_VK_PREFILL: String(PREFILL), ...flight.env, ...opt.env,
    FANG_VK_SIZE: SIZE, FANG_VK_HUD: '0', FANG_VK_POSE: '1', FANG_VK_RANGE: 'alpha',
  };
  const script = [];
  let total = 0;
  for (const [n, keys, dx] of flight.script) {
    const take = Math.min(n, (opt.frames || Infinity) - total);
    if (take > 0) script.push([take, keys, dx]);
    total += Math.max(0, take);
  }
  const main = spawnRender(env);
  const all = [], worst = [], near = [];
  let size, checked = 0;
  try {
    size = await main.game.ready;
    const f = [], cam = [];
    let seg = 0, used = 0, frame = 0;
    const send = () => {
      while (used >= script[seg][0]) { seg++; used = 0; }
      used++;
      const [, keys, dx] = script[seg];
      return main.game.step(keys, DT_MS, { dx });
    };
    let next = send();
    for (frame = 1; frame <= total; frame++) {
      const got = await next;
      f.push(Buffer.from(got));
      cam.push(await main.pose(frame));
      if (frame < total) next = send(); // the program draws the next frame while this one is looked at
      if (f.length > 2 * HOLD + 2) { f.shift(); cam.shift(); }
      const t = frame - 1 - HOLD; // the step t -> t + 1 has all its frames
      if (f.length < 2 * HOLD + 2 || t < FIRST) continue;
      checked++;
      for (const ev of await events(f, cam, size.width, size.height)) {
        ev.frame = t + 1; // the first frame that shows the new state
        const picture = () => crop(ev, f[HOLD], f[HOLD + 1], size.width, size.height);
        keep(worst, ev, picture);
        if (ev.metres < CHUNKS_M) keep(near, ev, picture);
        delete ev.list;
        all.push(ev);
      }
      if (frame % 2000 === 0) process.stderr.write(`check-pop: ${name}: frame ${frame} of ${total}, ${all.length} events\n`);
    }
  } catch (e) {
    throw new Error(`${e.message}\n${main.log}`);
  } finally {
    await main.game.close();
  }
  // the far maps swapped in this flight (frame numbers, from the program's own report at exit): an event there is the swap
  const swaps = (/frames of each bake \(started-swapped[^)]*\): (.*)/.exec(main.log)?.[1] ?? '').split(', ').map((p) => Number(p.split('-')[1])).filter((n) => n > 1);
  for (const ev of all) ev.farSwap = swaps.includes(ev.frame);
  return { name, width: size.width, height: size.height, frames: total, checked, swaps, events: all, worst, near };
}

function summary(res) {
  const ev = res.events;
  const band = (m) => BANDS.reduce((k, from, i) => (m >= from ? i : k), 0);
  const label = (i) => (i === BANDS.length - 1 ? `over ${BANDS[i]}` : `${BANDS[i]}-${BANDS[i + 1]}`);
  const tally = (key, keys) => keys.map((k) => {
    const of = ev.filter((e) => key(e) === k);
    return { key: k, events: of.length, pixels: of.reduce((a, e) => a + e.pixels, 0) };
  });
  return {
    events: ev.length,
    pixels: ev.reduce((a, e) => a + e.pixels, 0),
    framesWithEvents: new Set(ev.map((e) => e.frame)).size,
    perThousandFrames: res.checked ? Math.round(ev.length / res.checked * 10000) / 10 : 0,
    byMetres: tally((e) => label(band(e.metres)), BANDS.map((_, i) => label(i))),
    byKind: tally((e) => e.kind, [...CLASSES, 'whole view']),
  };
}

function report(res, prefix) {
  const s = summary(res);
  console.log(`${res.name}: frames ${FIRST} to ${res.frames - 1 - HOLD} looked at (${(res.checked * DT_MS / 1000).toFixed(0)} s of flight), ${res.width}x${res.height}: ${s.events} pop events in ${s.framesWithEvents} frames (${s.perThousandFrames} per 1000 frames), ${s.pixels} pixels; far-map swaps: ${res.swaps.length ? res.swaps.join(' ') : 'none'}`);
  console.log(`  by distance (m), events/pixels: ${s.byMetres.map((b) => `${b.key} ${b.events}/${b.pixels}`).join('  ')}`);
  console.log(`  by kind, events/pixels: ${s.byKind.map((b) => `${b.key} ${b.events}/${b.pixels}`).join('  ')}`);
  sheet(res.worst, resolve(OUT, `${prefix}-crops.png`), 'worst ten');
  sheet(res.near, resolve(OUT, `${prefix}-near-crops.png`), `worst ten nearer than ${CHUNKS_M} m`);
  return { flight: res.name, frames: res.frames, firstFrame: FIRST, checked: res.checked, width: res.width, height: res.height, farSwaps: res.swaps, ...s, worst: res.worst.map((o) => o.ev), near: res.near.map((o) => o.ev), all: res.events };
}

function sheet(list, picture, title) {
  rmSync(picture, { force: true });
  if (!list.length) return;
  writeFileSync(picture, stack(list.map((o) => o.picture)));
  console.log(`  ${title}, top to bottom, before | after | popped: ${picture}`);
  list.forEach((o, k) => {
    const e = o.ev;
    console.log(`  #${String(k + 1).padStart(2)} frame ${String(e.frame).padStart(5)} at ${e.x},${e.y}  ${String(e.pixels).padStart(5)} px (box ${e.box[2]}x${e.box[3]})  ${e.metres >= BANDS[BANDS.length - 1] ? `over ${BANDS[BANDS.length - 1]}` : e.metres} m  ${e.kind}${e.farSwap ? ' (far-map swap)' : ''}`);
  });
}

export async function motion(argv) {
  const opt = { json: false, nul: false, frames: 0, env: {} };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--json') opt.json = true;
    else if (a === '--null') opt.nul = true;
    else if (a === '--frames') {
      opt.frames = Number(argv[++i]);
      if (!Number.isInteger(opt.frames) || opt.frames < FIRST + 4) throw new Error(`--frames wants a whole number of at least ${FIRST + 4}`);
    } else if (/^FANG_[A-Z_]+=\S*$/.test(a)) opt.env[a.slice(0, a.indexOf('='))] = a.slice(a.indexOf('=') + 1);
    else throw new Error(`--motion takes --json, --null, --frames N and FANG_X=value, not ${a}`);
  }
  if (!existsSync(resolve(ROOT, 'build/worldvk-rustc'))) throw new Error('build/worldvk-rustc is missing: bash tools/wsl.sh tools/build-vk-rustc.sh');
  mkdirSync(OUT, { recursive: true });
  const todo = opt.nul ? ['null-look', 'null-circuit'] : ['circuit'];
  const set = Object.entries(opt.env).map(([k, v]) => `${k}=${v}`).join(' ');
  console.log(`check-pop --motion: ${todo.join(', ')}${set ? `, with ${set}` : ''}; a pop: at least ${MIN_PIXELS} pixels that the camera's motion does not explain (over ${THRESHOLD}/255) and that stay${opt.nul ? '; --null: there must be none' : ''}`);
  const t0 = Date.now();
  const out = [];
  for (const name of todo) {
    // a run with settings of its own keeps its own files, so that it does not overwrite the plain run's
    const prefix = opt.nul ? name : `motion${set ? '-set' : ''}`;
    out.push(report(await fly(name, FLIGHTS[name], opt), prefix));
  }
  if (opt.json) {
    const file = resolve(OUT, opt.nul ? 'null-motion.json' : `motion${set ? '-set' : ''}.json`);
    writeFileSync(file, JSON.stringify({ threshold: THRESHOLD, depthSlack: DEPTH_SLACK, minPixels: MIN_PIXELS, minBlocks: MIN_BLOCKS, env: opt.env, flights: out }));
    console.log(`json: ${file}`);
  }
  console.log(`done in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
}
