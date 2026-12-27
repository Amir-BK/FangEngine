// film.mjs - the part of tools/film.sh that talks to the game: plays its frames at a fixed step and pipes them to ffmpeg.
// Usage: node tools/film.mjs OUT.mp4 FPS HOLD FROM TO COMMAND [ARG ...]     TO 0: to the end of the scene, which the game says
import { spawn } from 'node:child_process';
import { spawnGame } from '../bridge/gameproc.mjs';

const [out, fpsText, holdText, fromText, toText, cmd, ...args] = process.argv.slice(2);
const fps = Number(fpsText);
const ms = 1000 / fps;
if (!cmd || !Number.isInteger(ms) || ms > 100) {
  console.error('film: FPS has to go into 1000 evenly, and be 10 or more: 50, 40, 25, 20, 10');
  process.exit(2);
}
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
  console.error(`film: ${e.message}`);
  process.exit(1);
};
const size = await game.ready.catch(fail);
for (let i = 0; i < Number(holdText); i++) await game.step(0, ms).catch(fail);
if (!length) fail(new Error('the game does not say how long the scene is'));
const from = Math.round(Number(fromText) * fps);
const to = Math.round((Number(toText) || length) * fps);
const enc = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${size.width}x${size.height}`, '-r', String(fps), '-i', '-',
  '-c:v', 'libx264', '-preset', 'medium', '-crf', '17', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out], { stdio: ['pipe', 'inherit', 'inherit'], windowsHide: true });
enc.on('error', fail);
enc.stdin.on('error', () => {}); // (its exit status says it)
const ended = new Promise((res) => enc.on('close', res));
for (let i = 0; i < to; i++) {
  const frame = await game.step(0, ms).catch(fail);
  if (i >= from && !enc.stdin.write(frame)) {
    await Promise.race([new Promise((res) => enc.stdin.once('drain', res)), ended]);
  }
}
enc.stdin.end();
const status = await ended;
game.close();
await game.exited;
if (status) fail(new Error(`ffmpeg: exit status ${status}`));
console.log(`film: ${to - from} frames of ${size.width}x${size.height}, ${((to - from) / fps).toFixed(2)} s`);
