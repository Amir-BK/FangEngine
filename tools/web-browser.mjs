// A hidden browser for the web build's checks: starts Chrome (or Edge) headless with its GPU, talks to it over the DevTools protocol, and
// serves a folder to it on a port of its own. No packages, no window. Used by tools/check-web.mjs and tools/web-play.mjs.
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { extname, join, normalize, resolve, sep } from 'node:path';

const BROWSERS = [
  process.env.FANG_BROWSER,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
];
// nothing of the person's in it: a new Edge profile signs in by itself and fetches their extensions, which open pages of their own
const CLEAN = ['--disable-extensions', '--disable-component-extensions-with-background-pages', '--disable-sync', '--disable-features=msImplicitSignin'];
const TYPES = { '.html': 'text/html', '.mjs': 'text/javascript', '.js': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.json': 'application/json' };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Serves `folder` on localhost, at a free port or the one given; resolves to { url, close }.
export async function serve(folder, port = 0) {
  const server = createServer((req, res) => {
    const path = normalize(join(folder, decodeURIComponent(new URL(req.url, 'http://x').pathname)));
    if (!path.startsWith(normalize(folder)) || !existsSync(path) || path.endsWith(sep)) {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { 'content-type': TYPES[extname(path)] || 'application/octet-stream', 'cache-control': 'no-store' }).end(readFileSync(path));
  });
  await new Promise((done, fail) => server.once('error', fail).listen(port, '127.0.0.1', done));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => server.close() };
}

// Opens a page of width x height; `keep`: a folder for the browser's profile, which stays (and with it the compiled shaders), instead of a
// fresh one. Resolves to { send, evaluate, log, goto, close, pid }. `log` collects the console, exceptions included.
// Nothing here waits for ever: when the browser ends or hangs up, every call still waiting fails at once and says so, and a call that gets no
// answer fails after `limit` ms (send and evaluate take one of their own as their last argument).
export async function openBrowser(width, height, { keep = null, limit = 120000 } = {}) {
  const exe = BROWSERS.find((b) => b && existsSync(b));
  if (!exe) throw new Error('no Chrome or Edge found (set FANG_BROWSER)');
  const profile = keep ? resolve(keep) : mkdtempSync(join(tmpdir(), 'fang-web-'));
  rmSync(join(profile, 'DevToolsActivePort'), { force: true });
  const child = spawn(exe, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', ...CLEAN, '--mute-audio', '--autoplay-policy=no-user-gesture-required', '--disable-background-timer-throttling', '--disable-renderer-backgrounding', '--force-device-scale-factor=1', `--window-size=${width},${height}`, 'about:blank'], { stdio: 'ignore' });
  let last = 0;
  let gone = null; // why the browser can no longer be asked
  const waiting = new Map();
  const lost = (why) => {
    gone ??= new Error(why);
    for (const w of waiting.values()) w.reject(gone);
    waiting.clear();
  };
  child.on('exit', (code, signal) => lost(`the browser ended by itself (${signal ?? `exit code ${code}`})`));
  const portFile = join(profile, 'DevToolsActivePort');
  for (let i = 0; i < 100 && !existsSync(portFile) && !gone; i++) await sleep(100);
  await sleep(100);
  if (!existsSync(portFile)) {
    child.kill();
    throw gone ?? new Error('the browser did not start in 10 s');
  }
  const port = readFileSync(portFile, 'utf8').split('\n')[0];
  let page;
  for (let i = 0; i < 50 && !page; i++) {
    page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === 'page');
    if (!page) await sleep(100);
  }
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r, j) => {
    socket.onopen = r;
    socket.onerror = () => j(new Error('cannot talk to the browser'));
  });
  socket.onclose = () => lost('the browser hung up');
  const log = [];
  socket.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.id) {
      const w = waiting.get(d.id);
      if (!w) return; // answered after its limit
      waiting.delete(d.id);
      if (d.error) w.reject(new Error(d.error.message));
      else w.resolve(d.result);
    } else if (d.method === 'Runtime.consoleAPICalled') {
      log.push(`${d.params.type}: ${d.params.args.map((a) => a.value ?? a.description ?? '').join(' ')}`);
    } else if (d.method === 'Runtime.exceptionThrown') {
      const e = d.params.exceptionDetails;
      log.push(`exception: ${e.exception?.description || e.text}`);
    }
  };
  const send = (method, params = {}, most = limit) => {
    if (gone) return Promise.reject(gone);
    const id = ++last;
    let timer;
    return new Promise((resolve, reject) => {
      waiting.set(id, { resolve, reject });
      timer = setTimeout(() => {
        waiting.delete(id);
        reject(new Error(`the browser gave no answer to ${method} in ${most / 1000} s`));
      }, most);
      socket.send(JSON.stringify({ id, method, params }));
    }).finally(() => clearTimeout(timer));
  };
  await send('Runtime.enable');
  await send('Page.enable');
  // a page in front that thinks it has the focus: without both, it gets no pointer lock
  await send('Page.bringToFront');
  await send('Emulation.setFocusEmulationEnabled', { enabled: true });
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  const evaluate = async (expression, most = limit) => {
    const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, most);
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const goto = async (url) => {
    await send('Page.navigate', { url });
    for (const end = Date.now() + 30000; Date.now() < end; ) {
      if (await evaluate(`location.href === ${JSON.stringify(url)} && document.readyState === 'complete'`, 10000).catch(() => false)) return;
      if (gone) throw gone;
      await sleep(50);
    }
    throw new Error(`${url} does not load`);
  };
  const close = async () => {
    const ended = () => child.exitCode !== null || child.signalCode !== null;
    const over = new Promise((r) => (ended() ? r() : child.on('exit', r)));
    await send('Browser.close', {}, 5000).catch(() => {}); // it may be gone before it answers
    await Promise.race([over, sleep(5000)]);
    if (!ended()) child.kill();
    for (let i = 0; i < 20 && !keep; i++) {
      try {
        rmSync(profile, { recursive: true, force: true });
        break;
      } catch {
        await sleep(100); // Windows still holds a file
      }
    }
  };
  return { send, evaluate, log, goto, close, pid: child.pid };
}
