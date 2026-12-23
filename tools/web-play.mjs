// Plays the browser build in a hidden Chrome or Edge, through the real page: loads it, clicks, holds keys, and prints how long it took to
// start, the time between frames, the program's part of each frame, and anything that went wrong. Writes a picture of the page.
// Usage (Git Bash or PowerShell): node tools/web-play.mjs NAME [SECONDS] [KEYS] [FANG_NAME=value ...]      writes build/shots/play-NAME.png
//   KEYS: event codes held down, joined with + (default KeyW+ShiftLeft); SIZE=1920x1080 (environment) the page's size, default 1280x720
//   first: bash tools/wsl.sh tools/build-web.sh. The browser's profile stays in build/web-profile, and with it the compiled shaders:
//   FRESH=1 (environment) starts without it, as a first visit does.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { serve, openBrowser } from './web-browser.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
const args = process.argv.slice(2);
if (args.length === 0 || args[0] === '--help') {
  console.log(readFileSync('tools/web-play.mjs', 'utf8').split('\n').slice(0, 7).join('\n'));
  process.exit(args.length === 0 ? 1 : 0);
}
const settings = args.filter((a) => a.startsWith('FANG_'));
const [name, seconds = '10', keys = 'KeyW+ShiftLeft'] = args.filter((a) => !a.startsWith('FANG_'));
const [width, height] = (process.env.SIZE || '1280x720').split('x').map(Number);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const server = await serve('build/web', Number(process.env.PORT || 8791)); // the same port each time: the browser keeps shaders by site
const page = await openBrowser(width, height, { keep: process.env.FRESH ? null : 'build/web-profile' });
let bad = false;
try {
  const t0 = Date.now();
  await page.goto(`${server.url}/index.html?${['FANG_VK_LAUNCHER=0', ...settings].map((s) => s.split('=').map(encodeURIComponent).join('=')).join('&')}`);
  const stages = [];
  for (let last = '', up = false; !up; await sleep(100)) {
    const [text, hidden, message] = await page.evaluate("[document.getElementById('loading').textContent, document.getElementById('loading').hidden, document.getElementById('message').hidden ? '' : document.getElementById('message').innerText]");
    const stage = text.replace(/[:.\d].*$/s, '');
    if (stage !== last) stages.push(`${((Date.now() - t0) / 1000).toFixed(1)} s ${stage}`);
    last = stage;
    if (message) throw new Error(message);
    if (Date.now() - t0 > 90000) throw new Error(`still "${text}" after 90 s`);
    up = hidden;
  }
  console.log(`start: ${stages.join(', ')}, ${((Date.now() - t0) / 1000).toFixed(1)} s playing`);
  // the page's own clock: the time between two frames, and how long the program held the thread in each
  await page.evaluate(`(() => {
    const t = (window.timing = { gaps: [], work: [], samples: 0, peak: 0 });
    const push = fang.sound.push;
    fang.sound.push = (samples, frames, channels) => {
      t.samples += frames;
      for (const x of samples) t.peak = Math.max(t.peak, Math.abs(x));
      push(samples, frames, channels);
    };
    let last = 0;
    const real = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (f) => real((now) => {
      const a = performance.now();
      const before = fang.gpu.frame.submits;
      f(now);
      if (fang.gpu.frame.submits === before) return; // nothing drawn: shaders are being compiled
      if (last) { t.gaps.push(a - last); t.work.push(performance.now() - a); }
      last = a;
    });
  })()`);
  const codes = { ShiftLeft: ['Shift', 16], Space: [' ', 32], ControlLeft: ['Control', 17], Tab: ['Tab', 9] };
  const press = (type, code) => {
    const [key, vk] = codes[code] || [code.replace(/^(Key|Digit)/, '').toLowerCase(), code.at(-1).charCodeAt(0)];
    return page.send('Input.dispatchKeyEvent', { type, code, key, windowsVirtualKeyCode: vk });
  };
  for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: width / 2, y: height / 2, button: 'left', clickCount: 1 });
  const held = keys.split('+').filter(Boolean);
  for (const k of held) await press('keyDown', k);
  await sleep(2000); // the first frames around a new place are not the pace of play
  await page.evaluate('fang.gpu.frame = { draws: 0, bytes: 0, submits: 0 }; timing.gaps.length = timing.work.length = timing.samples = timing.peak = 0');
  await sleep(Number(seconds) * 1000);
  const r = await page.evaluate('({ ...timing, ...fang.gpu.frame, errors: fang.gpu.errors, locked: fang.input.captured})');
  const at = (list, p) => [...list].sort((a, b) => a - b)[Math.min(list.length - 1, Math.floor(list.length * p))].toFixed(1);
  const n = r.gaps.length;
  console.log(`${n} frames in ${seconds} s at ${width}x${height}: ${(n / Number(seconds)).toFixed(1)} a second; between frames ${at(r.gaps, 0.5)} ms (p95 ${at(r.gaps, 0.95)}, p99 ${at(r.gaps, 0.99)}, worst ${at(r.gaps, 1)}); the program's part ${at(r.work, 0.5)} ms (p95 ${at(r.work, 0.95)}, worst ${at(r.work, 1)}); ${Math.round(r.draws / n)} draws and ${Math.round(r.bytes / n / 1024)} KB a frame; mouse ${r.locked ? 'captured' : 'free'}; sound ${(r.samples / Number(seconds) / 1000).toFixed(1)} thousand samples a second, peak ${Math.round(r.peak / 327.68)}%`);
  const shot = await page.send('Page.captureScreenshot', { format: 'png' });
  mkdirSync('build/shots', { recursive: true });
  writeFileSync(`build/shots/play-${name}.png`, Buffer.from(shot.data, 'base64'));
  for (const k of held) await press('keyUp', k);
  const wrong = [...r.errors.map((e) => `WebGPU: ${e}`), ...page.log.filter((l) => /^(exception|error)/.test(l))];
  for (const w of new Set(wrong)) console.log(w.slice(0, 600));
  bad = wrong.length > 0;
} catch (e) {
  console.log(`FAIL: ${e.message}\n${page.log.slice(-10).join('\n')}`);
  bad = true;
} finally {
  await page.close();
  server.close();
}
process.exit(bad ? 1 : 0);
