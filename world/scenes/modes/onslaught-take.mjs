// onslaught-take.mjs - the trailer's Onslaught clips (O1.json to O4-b.json). Films a played take: a long run-up played in coarse steps of 100 ms (cheap, and the same in a rehearsal and in the final), then the clip.
// Usage, from the checkout's root, after the Windows build (needs ffmpeg):
//   FANG_VK_FILL=1 FANG_VK_SIZE=1920x1080 BLUR=5 [FANG_VK_SOUND=1 FANG_VK_SOUND_WAV=D:/.../raw.wav] node world/scenes/modes/onslaught-take.mjs SPEC.json OUT.mp4 build/worldvk.exe
//   The clip's sound is the wav from the second printed as "pre" on. BLUR=1 at 640x360 is the rehearsal (dx, dy follow the width with "scale");
//   O1.json and O3.json have no "scale": they are the delivered takes only at 1920 wide.
// SPEC: {"cmd":"FANG_CMD", "pre":[rows], "from":N, "take":[rows], "scale":bool, "drop":[pictures]}; a row [pictures, keys, dx, dy, buttons, wheel];
//   pre rows count pictures of 100 ms, take rows pictures of 20 ms (the film's 50 a second). BLUR=5 as tools/film.mjs.
import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
const { parseScript, spawnGame } = await import(pathToFileURL(process.cwd() + '/bridge/gameproc.mjs'));
const [spec, out, cmd] = process.argv.slice(2);
const { cmd: fang, pre, take, from = 0, scale = false, drop = [] } = JSON.parse(readFileSync(spec, 'utf8'));
if (fang) process.env.FANG_CMD = fang;
const blur = Number(process.env.BLUR || 1);
const game = spawnGame(cmd, [], { onStderr: (t) => process.stderr.write(t) });
const size = await game.ready;
const play = async (rows, each) => {
  for (const r of parseScript(rows)) {
    if (scale) { r.dx = Math.round(r.dx * size.width / 640); r.dy = Math.round(r.dy * size.width / 640); }
    const still = { dx: 0, dy: 0, buttons: r.buttons, wheel: 0 };
    for (let i = 0; i < r.frames; i++) await each(r.keys, i === 0 ? r : still, still);
  }
};
let ms = 0;
await play(pre, async (k, m) => { await game.step(k, 100, m); ms += 100; });

const toLight = new Uint32Array(256);
for (let i = 0; i < 256; i++) { const c = i / 255; toLight[i] = Math.round(65535 * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)); }
const fromLight = new Uint8Array(65536);
for (let i = 0, k = 0; i < 65536; i++) { while (k < 255 && toLight[k + 1] - i <= i - toLight[k]) k++; fromLight[i] = k; }
const n = size.width * size.height;
const sum = new Uint32Array(n * 3);
const add = (f) => { for (let i = 0, k = 0; k < n * 3; i += 4, k += 3) { sum[k] += toLight[f[i]]; sum[k + 1] += toLight[f[i + 1]]; sum[k + 2] += toLight[f[i + 2]]; } };
const enc = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${size.width}x${size.height}`, '-r', '50', '-i', '-',
  '-c:v', 'libx264', '-preset', 'medium', '-crf', '17', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out], { stdio: ['pipe', 'inherit', 'inherit'], windowsHide: true });
const ended = new Promise((res) => enc.on('close', res));
let pictures = 0;
let last;
let seen = 0;
await play(take, async (k, m, still) => {
  if (seen++ < from) { await game.step(k, 20, m); ms += 20; return; }
  if (!pictures) console.log(`pre ${ms / 1000}`);
  let f;
  if (blur === 1) f = Buffer.from(await game.step(k, 20, m));
  else {
    const step = 10 / blur;
    for (let b = 0; b < blur; b++) add(await game.step(k, step, b ? still : m));
    await game.step(k, 10, still);
    f = Buffer.alloc(n * 4, 255);
    for (let i = 0, j = 0; j < n * 3; i += 4, j += 3) { f[i] = fromLight[Math.round(sum[j] / blur)]; f[i + 1] = fromLight[Math.round(sum[j + 1] / blur)]; f[i + 2] = fromLight[Math.round(sum[j + 2] / blur)]; }
    sum.fill(0);
  }
  // "drop": a level's cards that flashed for one substep; the picture before stands in
  if (drop.includes(pictures)) f = last;
  last = f;
  pictures++;
  if (!enc.stdin.write(f)) await new Promise((res) => enc.stdin.once('drain', res));
});
enc.stdin.end();
await ended;
game.close();
await game.exited;
console.log(`film: ${pictures} frames, ${pictures / 50} s`);
