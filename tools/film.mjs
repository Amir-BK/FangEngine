// film.mjs - the part of tools/film.sh that talks to the game: plays its frames at a fixed step and pipes them to ffmpeg.
// Usage: node tools/film.mjs OUT.mp4 FPS HOLD FROM TO COMMAND [ARG ...]     TO 0: to the end of the scene, which the game says
//   BLUR=5: a picture is the mean of so many moments in the first half of its time, as behind a film camera's shutter (light is added, not
//   the numbers of the picture, so a bright thing keeps its brightness in its trail)     SUPER=2: the game's picture is so many times as wide and high
//   KEYS=FILE.json: somebody plays: rows [pictures, keys, dx, dy, buttons, wheel] as for bridge/snapshot.mjs, but counted in pictures of the film; the mouse moves once a row.
//     Without a scene that is how long it lasts too.
//   SPANS="1-3,14-16.4": only these seconds are wanted; what lies between them is played and left black, so that the seconds of the film stay the scene's
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { parseScript, spawnGame } from '../bridge/gameproc.mjs';

const [out, fpsText, holdText, fromText, toText, cmd, ...args] = process.argv.slice(2);
const fps = Number(fpsText);
const ms = 1000 / fps;
if (!cmd || !Number.isInteger(ms) || ms > 100) {
  console.error('film: FPS has to go into 1000 evenly, and be 10 or more: 50, 40, 25, 20, 10');
  process.exit(2);
}
const blur = Math.max(1, Number(process.env.BLUR || 1));
const sup = Math.max(1, Number(process.env.SUPER || 1));
const step = ms / 2 / blur; // between two moments of a picture
if (blur > 1 && !Number.isInteger(step)) {
  console.error(`film: BLUR=${blur} does not go into half a picture's ${ms} ms evenly`);
  process.exit(2);
}
const rows = process.env.KEYS ? parseScript(JSON.parse(readFileSync(process.env.KEYS, 'utf8'))) : [];
let length = 0;
let text = '';
const game = spawnGame(cmd, args, {
  onStderr: (t) => {
    process.stderr.write(t);
    text = (text + t).slice(-65536);
    const m = /scene: length ([\d.]+)/.exec(text);
    if (m) length = Number(m[1]);
  },
});
const fail = (e) => {
  console.error(`film: ${e.message.split(': ')[0]}`); // (what the game said is there already)
  process.exit(1);
};
const size = await game.ready.catch(fail);
for (let i = 0; i < Number(holdText); i++) await game.step(0, ms).catch(fail);
if (rows.length) length = length || rows.reduce((n, r) => n + r.frames, 0) / fps;
if (!length) fail(new Error('the game does not say how long the scene is'));
if (size.width % sup || size.height % sup) fail(new Error('SUPER does not go into the size of the picture'));
const wide = size.width / sup;
const high = size.height / sup;

// From the numbers of a picture to light, in 1/65535, and back.
const toLight = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  const c = i / 255;
  toLight[i] = Math.round(65535 * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
}
const fromLight = new Uint8Array(65536);
for (let i = 0, k = 0; i < 65536; i++) {
  while (k < 255 && toLight[k + 1] - i <= i - toLight[k]) k++;
  fromLight[i] = k;
}
const plain = blur === 1 && sup === 1;
const sum = plain ? null : new Uint32Array(wide * high * 3);
const add = (f) => {
  for (let y = 0, i = 0; y < size.height; y++) {
    const row = Math.floor(y / sup) * wide * 3;
    for (let x = 0, k = row; x < wide; x++, k += 3) {
      for (let s = 0; s < sup; s++, i += 4) {
        sum[k] += toLight[f[i]];
        sum[k + 1] += toLight[f[i + 1]];
        sum[k + 2] += toLight[f[i + 2]];
      }
    }
  }
};
const mean = () => {
  const out = Buffer.alloc(wide * high * 4, 255);
  const n = blur * sup * sup;
  for (let k = 0, i = 0; k < sum.length; k += 3, i += 4) {
    out[i] = fromLight[Math.round(sum[k] / n)];
    out[i + 1] = fromLight[Math.round(sum[k + 1] / n)];
    out[i + 2] = fromLight[Math.round(sum[k + 2] / n)];
  }
  sum.fill(0);
  return out;
};
// The next picture of the film; `kept` false: only played.
let row = 0;
let done = 0;
const pressed = () => {
  while (row < rows.length && done >= rows[row].frames) {
    row++;
    done = 0;
  }
  const r = rows[row];
  if (!r) return [0, undefined, undefined];
  const still = { dx: 0, dy: 0, buttons: r.buttons, wheel: 0 };
  return [r.keys, done++ === 0 ? r : still, still];
};
const picture = async (kept) => {
  const [keys, mouse, still] = pressed();
  if (plain || !kept) return game.step(keys, ms, mouse).catch(fail);
  if (blur === 1) {
    add(await game.step(keys, ms, mouse).catch(fail));
    return mean();
  }
  for (let b = 0; b < blur; b++) add(await game.step(keys, step, b ? still : mouse).catch(fail));
  await game.step(keys, ms / 2, still).catch(fail);
  return mean();
};
const from = Math.round(Number(fromText) * fps);
const spans = (process.env.SPANS || '').split(',').filter(Boolean).map((t) => t.split('-').map((v) => Number(v) * fps));
if (spans.some((s) => s.length !== 2 || !(s[0] < s[1]))) fail(new Error('SPANS has to be FROM-TO[,FROM-TO ...] in seconds'));
// (a picture more at each end: a cut may fall between two)
const wanted = (i) => i >= from && (!spans.length || spans.some((s) => i >= s[0] - 1 && i <= s[1] + 1));
const black = Buffer.alloc(wide * high * 4);
const to = Math.round((Number(toText) || length) * fps);
const enc = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${wide}x${high}`, '-r', String(fps), '-i', '-',
  '-c:v', 'libx264', '-preset', 'medium', '-crf', '17', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out], { stdio: ['pipe', 'inherit', 'inherit'], windowsHide: true });
enc.on('error', fail);
enc.stdin.on('error', () => {}); // (its exit status says it)
const ended = new Promise((res) => enc.on('close', res));
for (let i = 0; i < to; i++) {
  const kept = wanted(i);
  const played = await picture(kept);
  const frame = kept ? played : black;
  if (i >= from && !enc.stdin.write(frame)) {
    await Promise.race([new Promise((res) => enc.stdin.once('drain', res)), ended]);
  }
}
enc.stdin.end();
const status = await ended;
game.close();
await game.exited;
if (status) fail(new Error(`ffmpeg: exit status ${status}`));
console.log(`film: ${to - from} frames of ${wide}x${high}, ${((to - from) / fps).toFixed(2)} s`);
