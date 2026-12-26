// Checks the server's management console (world/worldserver/console.html) in a hidden Chrome or Edge against the proved server, with scripted
// players: a wrong and the right secret, the table, saying something, the password, sending off, a restart it finds back from, what it keeps,
// a phone's width, and the vehicles of a save and sending one home. Usage (Git Bash or PowerShell): node tools/check-console.mjs     about
// 2 min (it builds netwalk for that save); writes pictures to build/console/
//   first: bash tools/wsl.sh tools/build-server.sh   (FANG_BROWSER=path for another browser)
import { spawn } from 'node:child_process';
import net from 'node:net';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { serve, openBrowser } from './web-browser.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.includes('--help')) {
  console.log(readFileSync('tools/check-console.mjs', 'utf8').split('\n').slice(0, 5).join('\n'));
  process.exit(0);
}
const OUT = 'build/console';
const WORD = 'sesame';
const SECRET = 'only for the check'; // (server-parts.sh gives the server its hash)
const PROTOCOL = +/^const PROTOCOL: u16 = (\d+);/m.exec(readFileSync(new URL('../world/worldserver/src/main.rt', import.meta.url), 'utf8'))[1];
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const here = process.cwd().replace(/\\/g, '/');
const linux = here.replace(/^([A-Za-z]):/, (_, d) => `/mnt/${d.toLowerCase()}`);
const PORT = await new Promise((r) => {
  const s = net.createServer().listen(0, '127.0.0.1', () => {
    const p = s.address().port;
    s.close(() => r(p));
  });
});

let failed = 0;
function check(what, good, seen = '') {
  if (!good) failed++;
  console.log(`${good ? 'PASS' : 'FAIL'} ${what}${good ? '' : `: ${typeof seen === 'string' ? seen : JSON.stringify(seen)}`}`);
}
async function until(what, most, f) {
  for (const end = Date.now() + most * 1000; Date.now() < end; await sleep(100)) {
    const r = await f();
    if (r) return r;
  }
  throw new Error(`waited ${most} s for ${what}`);
}

// ---- the server, in the distro (it ends by itself after 3 minutes, should this be stopped)
const children = [];
function wsl(...args) {
  const child = spawn('wsl', ['-d', 'rattle', '-u', 'root', '--', 'bash', '-l', '-c', `cd ${linux} && ${args.join(' ')}`], { windowsHide: true });
  child.text = '';
  for (const s of [child.stdout, child.stderr]) s.on('data', (d) => (child.text += d));
  child.over = new Promise((r) => child.on('close', r));
  children.push(child);
  return child;
}
const stopServer = () => wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT} forget`).over;
async function startServer() {
  const server = wsl(`bash tools/server-parts.sh ${OUT} ${PORT} ${WORD} ${180 * 30}`);
  const world = await until('the server', 30, () => /world ([0-9a-f]{8})/.exec(server.text)?.[1]);
  // (Windows takes a moment to pass a port on that a program in WSL has just opened)
  await until('its port', 20, () => new Promise((r) => {
    const s = net.connect(PORT, '127.0.0.1', () => { s.destroy(); r(true); });
    s.on('error', () => r(false));
  }));
  server.world = parseInt(world, 16);
  return server;
}

// ---- scripted players, their messages written by hand as in world/worldserver/check.mjs
const text = (s) => {
  const b = Buffer.from(s, 'utf8');
  return Buffer.concat([Buffer.from([b.length]), b]);
};
const players = [];
function player(world, name, word = WORD) {
  const ws = new WebSocket(`ws://127.0.0.1:${PORT}/`);
  ws.binaryType = 'arraybuffer';
  const p = { ws, name, welcome: false, placed: false, no: 0, notices: [], closed: false, aside: 128, ahead: 128, yaw: 0 };
  ws.onopen = () => {
    const head = Buffer.alloc(7);
    head[0] = 1;
    head.writeUInt16LE(PROTOCOL, 1);
    head.writeUInt32LE(world, 3);
    ws.send(Buffer.concat([head, text(''), text(name), text(word), text('')]));
  };
  ws.onmessage = (e) => {
    const b = Buffer.from(e.data);
    if (b[0] === 1) p.welcome = true;
    else if (b[0] === 2) p.no = b[1];
    else if (b[0] === 5) p.placed = true;
    else if (b[0] === 7) p.notices.push(b.subarray(2, 2 + b[1]).toString());
  };
  ws.onclose = () => { p.closed = true; };
  ws.onerror = () => {};
  let seq = 0;
  p.walk = setInterval(() => {
    if (ws.readyState !== 1 || !p.placed) return;
    const b = Buffer.alloc(14);
    b[0] = 2;
    b.writeUInt32LE(++seq, 1);
    b[5] = p.ahead;
    b[6] = p.aside;
    b.writeUInt16LE(p.yaw, 9);
    ws.send(b);
  }, 33);
  players.push(p);
  return p;
}

const site = await serve('world/worldserver');
let page;
const started = Date.now();
try {
  let server = await startServer();
  page = await openBrowser(1280, 900);
  // (what the Content-Security-Policy refuses is not said to the console by itself)
  await page.send('Page.addScriptToEvaluateOnNewDocument', { source: "addEventListener('securitypolicyviolation', e => console.error('policy: ' + e.violatedDirective + ' ' + e.blockedURI))" });
  const at = `${site.url}/console.html?server=${encodeURIComponent(`ws://127.0.0.1:${PORT}/`)}`;
  const js = (s) => page.evaluate(s);
  const $ = (id) => `document.getElementById('${id}')`;
  const shown = (id) => js(`!${$(id)}.hidden`);
  const textOf = (id) => js(`${$(id)}.textContent`);
  const click = (id) => js(`${$(id)}.click()`);
  const type = (id, value) => js(`(() => { const e = ${$(id)}; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const stored = () => js('JSON.stringify({ ...localStorage })');
  const open = async (secret, remember = false) => {
    await type('secret', secret);
    await js(`${$('remember')}.checked = ${remember}`);
    await click('go');
  };
  const picture = async (name, width, height, scheme) => {
    await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: width < 700 });
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] });
    await js("dispatchEvent(new Event('resize'))");
    await sleep(400);
    const all = await js('document.documentElement.scrollHeight');
    const shot = await page.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width, height: Math.max(height, all), scale: 1 } });
    writeFileSync(`${OUT}/${name}.png`, Buffer.from(shot.data, 'base64'));
  };

  await page.goto(at);
  await picture('open-phone-dark', 375, 700, 'dark');
  await picture('open-wide-light', 1280, 900, 'light');
  check('the address comes from ?server=', await js(`${$('address')}.value === 'ws://127.0.0.1:${PORT}/'`));
  await open('a wrong one', true);
  await until('an answer about the secret', 15, async () => /wrong/.test(await textOf('openSay')));
  check('a wrong secret is said to be wrong, and not kept', !(await shown('console')) && (await stored()) === '{}', await stored());
  await open(SECRET);
  await until('the console', 15, () => shown('console'));
  await until('the status', 10, async () => /Check/.test(await textOf('heading')));
  check('the right secret opens, and the page says how survival is played there', (await textOf('status')).includes('0 of 32') && (await textOf('status')).includes('Hardcore Survival'), await textOf('status'));
  check('nothing of the secret is kept unless remembered', !(await stored()).includes(SECRET) && !(await js('location.href')).includes('only'), await stored());

  const bo = player(server.world, '<b>Bo</b>');
  const others = ['Ann', 'Cid ✓', 'Somebody Long-Named', 'Eve'].map((n) => player(server.world, n));
  await until('the players to stand', 30, () => [bo, ...others].every((p) => p.placed));
  // (spread them out: each walks its own way)
  others.forEach((p, i) => { p.ahead = 255; p.yaw = 16384 * i; });
  await until('the table', 10, async () => (await textOf('here')).includes('<b>Bo</b>') && (await js(`${$('here')}.children.length`)) === 5);
  check('a player is in the table, its name with <b> shown as text', (await js(`${$('here')}.querySelector('b')`)) === null && /playing · \d+ m (north|south)/.test(await textOf('here')), await textOf('here'));

  await type('message', 'Hello, everybody ✓');
  await js(`${$('sayForm')}.requestSubmit()`);
  await until('the notice', 5, () => bo.notices.includes('Hello, everybody ✓'));
  await until('the word that it is done', 5, async () => /told/.test(await textOf('saySay')));
  check('what is said reaches the player', true);
  await until('the log', 10, async () => (await textOf('log')).includes('said: Hello'));

  await sleep(3000);
  await picture('island-light', 1280, 900, 'light');
  await click('zoom');
  await sleep(2500);
  await picture('wide-light', 1280, 900, 'light');
  await picture('wide-dark', 1280, 900, 'dark');
  await picture('phone-light', 375, 800, 'light');
  const wider = await js("(() => [...document.querySelectorAll('body *')].filter(e => !e.closest('svg') && e.getBoundingClientRect().right > 375.5).map(e => e.tagName + '#' + e.id).concat(document.documentElement.scrollWidth > 375 ? ['page ' + document.documentElement.scrollWidth] : []))()");
  check('at 375 px nothing is wider than the page', wider.length === 0 && (await js('innerWidth')) === 375, wider);
  await picture('phone-dark', 375, 800, 'dark');
  await picture('wide-light', 1280, 900, 'light');
  others.forEach((p) => { p.ahead = 128; });

  await type('newWord', 'other one');
  await js(`${$('wordForm')}.requestSubmit()`);
  await until('the change', 5, async () => /is changed/.test(await textOf('wordSay')));
  const old = player(server.world, 'Old word'), now = player(server.world, 'New word', 'Other One');
  await until('both answers', 10, () => old.no && now.welcome);
  check('a changed password holds for a new player', old.no === 2 && now.welcome);
  check('the password is hidden', (await textOf('word')) === '••••••', await textOf('word'));
  await click('show');
  await until('the new password in the status', 5, async () => (await textOf('word')) === 'other one');
  check('the password shows behind "show"', true);
  await click('show');
  now.ws.close();

  await js(`[...${$('here')}.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === 'Kill the zombies near <b>Bo</b>').click()`);
  await until('the zombies to be killed', 5, async () => /^\d+ zombies near <b>Bo<\/b> were killed\.$/.test(await textOf('offSay')));
  check('the zombies near a player are killed at a word', /^\d+$/.test((await textOf('status')).match(/Zombies dead\s*(\d+)/)?.[1] ?? ''), await textOf('status'));

  const offButton = `[...${$('here')}.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === 'Send off <b>Bo</b>')`;
  await js(`${offButton}.click()`);
  await sleep(2300); // a refresh of the table leaves the question standing
  check('sending off asks first', !bo.closed && (await js(`[...document.querySelectorAll('.confirm')].some(c => !c.hidden && c.textContent.includes('<b>Bo</b>'))`)));
  await js(`[...document.querySelectorAll('.confirm')].find(c => !c.hidden).querySelector('.danger').click()`);
  await until('the player to go', 5, () => bo.closed);
  await until('the table to lose it', 10, async () => !(await textOf('here')).includes('<b>Bo</b>') && (await textOf('gone')).includes('<b>Bo</b>'));
  check('sending off removes the player, who is told so', bo.no === 6, bo.no);

  await click('restart');
  check('restart asks first and says what it does', (await shown('restartAsk')) && /where they stood/.test(await textOf('restartAsk')) && server.exitCode === null);
  await click('restartYes');
  await server.over;
  await until('the page to notice', 10, async () => /Reconnecting/.test(await textOf('link')));
  check('after restart the page shows that it is reconnecting', (await shown('console')) && (await js(`${$('restart')}.disabled`)));
  await picture('reconnecting-phone-light', 375, 800, 'light');
  await picture('reconnecting-wide-light', 1280, 900, 'light');
  await sleep(3000);
  server = await startServer();
  await until('the page to be back', 30, async () => (await textOf('link')) === 'Connected' && /0 of 32/.test(await textOf('status')));
  check('and it is back by itself when the server is', await shown('console'));
  const old2 = player(server.world, 'Old word'), now2 = player(server.world, 'New word', 'other one');
  await until('both answers', 10, () => old2.no && now2.welcome);
  check('the changed password holds after the restart', old2.no === 2 && now2.welcome);
  now2.ws.close();

  await click('close');
  await open(SECRET, true);
  await until('the console again', 10, () => shown('console'));
  await until('it kept', 5, async () => (await stored()).includes(SECRET));
  await page.goto(at);
  check('remembered, the secret is there on the next visit', (await js(`${$('secret')}.value`)) === SECRET);
  await page.goto(`${site.url}/console.html?server=ws://127.0.0.2:1/`);
  check('and is not filled in for another address', (await js(`${$('secret')}.value`)) === '');
  await click('forget');
  check('"Forget" removes it', (await stored()) === '{}', await stored());
  await open(SECRET);
  await until('an answer about nobody', 20, async () => /Nobody answers/.test(await textOf('openSay')));
  check('an address where nobody answers is said to be that', !(await shown('console')));

  // what somebody has driven: the car and the bicycle of a save (tools/check-saves.sh's), made this island's
  await stopServer();
  const made = wsl(`bash tools/check-together.sh --build && build/together/netwalk restamp tools/fixtures/save6-vehicles.bin ${OUT}/vehicles.bin && bash tools/server-parts.sh ${OUT} load ${PORT} ${OUT}/vehicles.bin`);
  if ((await made.over) !== 0) throw new Error(`the save with vehicles was not made: ${made.text.slice(-400)}`);
  server = await startServer();
  await page.goto(at);
  await open(SECRET);
  await until('the console with vehicles', 15, async () => (await shown('console')) && (await js(`${$('vehicles')}.children.length`)) === 2);
  const lines = await textOf('vehicles');
  check('the vehicles that somebody has touched are listed: what each is, where and how', /car 1stands · \d+ m (north|south), \d+ m (west|east) · last used/.test(lines) && /bicycle 2/.test(lines), lines);
  check('and how many there are', /Vehicles touched\s*2/.test(await textOf('status')), await textOf('status'));
  await picture('vehicles-phone-light', 375, 800, 'light');
  await picture('vehicles-wide-dark', 1280, 900, 'dark');
  await js(`[...${$('vehicles')}.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === 'Send home car 1').click()`);
  await until('the car to go home', 10, async () => /car 1 goes home/.test(await textOf('homeSay')) && (await js(`${$('vehicles')}.children.length`)) === 1);
  check('one button sends a vehicle home, and it is listed no more', /bicycle 2/.test(await textOf('vehicles')), await textOf('vehicles'));
  await until('the log', 10, async () => (await textOf('log')).includes('vehicle 1 was sent home'));
  check('and the log says so', true);

  const wrong = page.log.filter((l) => /^(exception|error|warning)/.test(l));
  check('no errors in the page', wrong.length === 0, wrong.slice(0, 5));
  check('the secret is in no log line', !page.log.join('\n').includes(SECRET));
} catch (e) {
  failed++;
  console.log(`FAIL ${e.message}`);
  if (page) console.log(page.log.slice(-6).join('\n'));
} finally {
  for (const p of players) { clearInterval(p.walk); p.ws.close(); }
  await page?.close();
  site.close();
  await stopServer();
  for (const c of children) if (c.exitCode === null) c.kill();
}
console.log(`${failed ? `${failed} FAILED` : 'ALL PASS'} in ${((Date.now() - started) / 1000).toFixed(0)} s`);
process.exit(failed ? 1 : 0);
