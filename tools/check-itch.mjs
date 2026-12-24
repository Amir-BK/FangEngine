// Plays build/fang-itch.zip in a hidden Chrome or Edge the way itch.io shows a game: unpacked in a folder of another site, in a frame.
// Checks the zip itself, the launcher, a game, the mouse capture and that settings can be kept. Writes build/shots/itch.png.
// Usage (Git Bash or PowerShell): node tools/check-itch.mjs        about 20 s; first: node tools/pack-itch.mjs
//   The host here is stricter than itch says it is: names count to the letter, and an ending it does not list is sent as plain bytes.
//   Not covered: itch itself (nothing is uploaded) and full screen.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openBrowser } from './web-browser.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.length > 2) {
  console.log(readFileSync('tools/check-itch.mjs', 'utf8').split('\n').slice(0, 5).join('\n'));
  process.exit(process.argv[2] === '--help' ? 0 : 1);
}
const ZIP = 'build/fang-itch.zip', FOLDER = '/html/12345/';
const [WIDTH, HEIGHT] = [1280, 720];
const CENTRE = [640, 300], LAUNCH = [640, 468]; // as in check-web-menu.mjs
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.json': 'application/json', '.wasm': 'application/wasm' };
if (!existsSync(ZIP)) {
  console.error('check-itch: no zip, run: node tools/pack-itch.mjs');
  process.exit(1);
}
let failed = 0;
function check(what, good, seen = '') {
  if (!good) failed++;
  console.log(`${good ? 'PASS' : 'FAIL'} ${what}${good ? '' : `: ${typeof seen === 'string' ? seen : JSON.stringify(seen)}`}`);
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// unpacked by a program that is not ours, which also compares the checksums
const files = new Map();
const folder = mkdtempSync(join(tmpdir(), 'fang-itch-'));
try {
  if (process.platform === 'win32') execFileSync('C:/Windows/System32/tar.exe', ['-xf', ZIP, '-C', folder]);
  else execFileSync('unzip', ['-q', ZIP, '-d', folder]);
  for (const n of readdirSync(folder, { recursive: true })) {
    if (statSync(join(folder, n)).isFile()) files.set(n.replaceAll('\\', '/'), readFileSync(join(folder, n)));
  }
} finally {
  rmSync(folder, { recursive: true, force: true });
}
check('the zip holds the page and the licences', ['index.html', 'LICENSE.txt', 'THIRD-PARTY-NOTICES.txt', 'RIG-LICENSE.txt'].every((n) => files.has(n)), [...files.keys()]);
check('and neither .mjs files nor what only the checks need', ![...files.keys()].some((n) => n.endsWith('.mjs') || n.startsWith('probe')), [...files.keys()]);

// the page is of another site than its frame, so it cannot be asked: a script added on the way tells the outer page how it stands
const TELL = `<script>setInterval(() => {
  const at = (id) => document.getElementById(id);
  let kept = null;
  try { kept = Object.keys(localStorage).length; } catch (e) { kept = e.name; }
  parent.postMessage({ loading: !at('loading').hidden && at('loading').textContent, message: at('message').hidden ? '' : at('message').innerText, submits: window.fang?.gpu.frame.submits ?? 0,
    errors: window.fang?.gpu.errors.slice(0, 3) ?? [], captured: !!document.pointerLockElement, kept }, '*');
}, 100)</script>`;
const refused = [];
let inner = '';
const host = createServer((req, res) => {
  const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (path === '/outer') {
    res.writeHead(200, { 'content-type': 'text/html' }).end(`<!doctype html><body style="margin:0;overflow:hidden"><script>window.told = null; addEventListener('message', (e) => (told = e.data));</script>
<iframe src="${inner}" width="${WIDTH}" height="${HEIGHT}" style="border:0;display:block" allowfullscreen allow="autoplay; fullscreen *; gamepad"></iframe>`);
    return;
  }
  const name = path.startsWith(FOLDER) ? path.slice(FOLDER.length) : '';
  const bytes = files.get(name);
  if (!bytes) {
    if (path !== '/favicon.ico') refused.push(path);
    res.writeHead(403).end();
    return;
  }
  res.writeHead(200, { 'content-type': TYPES[extname(name)] ?? 'application/octet-stream' });
  res.end(name === 'index.html' ? bytes + TELL : bytes);
});
await new Promise((done, bad) => host.once('error', bad).listen(0, '127.0.0.1', done));
const { port } = host.address();
inner = `http://127.0.0.1:${port}${FOLDER}index.html`;
const page = await openBrowser(WIDTH, HEIGHT);
const told = () => page.evaluate('window.told');
const click = async ([x, y]) => {
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 });
    await sleep(90);
  }
};
// the loading line stays away for a while, or a message says why not
const ready = async () => {
  await sleep(700);
  let t = null;
  for (let calm = 0, i = 0; calm < 5; i++) {
    t = await told();
    if (t?.message) return t;
    calm = t && t.loading === false && t.submits > 0 ? calm + 1 : 0;
    if (i > 400) throw new Error(`not up after 60 s: ${JSON.stringify(t)}, refused: ${refused}`);
    await sleep(150);
  }
  return t;
};
const fine = (t) => !t.message && t.errors.length === 0;
try {
  await page.goto(`http://localhost:${port}/outer`); // "localhost" and "127.0.0.1" are two sites to a browser
  let t = await ready();
  check('the launcher opens in the frame', fine(t), t);
  await click(LAUNCH);
  t = await ready();
  check('a game starts', fine(t) && t.kept > 0, t);
  await click(CENTRE);
  await sleep(500);
  t = await told();
  check('a click captures the mouse', t.captured, t);
  const before = t.submits;
  await sleep(1000);
  t = await told();
  check('and the game goes on', t.submits > before && fine(t), t);
  check('nothing the page asks for is missing', refused.length === 0, refused);
} catch (e) {
  check('the run', false, e.message);
}
mkdirSync('build/shots', { recursive: true });
await page.send('Page.captureScreenshot', { format: 'png' }).then((s) => writeFileSync('build/shots/itch.png', Buffer.from(s.data, 'base64')), () => {});
await page.close();
host.close();
console.log(failed ? `check-itch: FAIL (${failed})` : 'check-itch: PASS');
process.exitCode = failed ? 1 : 0;
