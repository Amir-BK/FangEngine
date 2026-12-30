// Two in one car, and a third who looks on, all hidden: the proved server, two browsers and the Windows exe. The three are put beside a car
// of a town in the server's save (netwalk's rides-carry); the first browser walks up to the driver's door, presses F and drives off, the
// second sits beside him, and the exe looks on; all three have to have the car in one place, with the same two in it.
// tools/check-online.mjs runs it at its end. An aircraft is taken the same way once netwalk can put the three beside one (air-carry).
// Usage (Git Bash or PowerShell): node tools/check-online-vehicles.mjs     two to three minutes; writes a picture to build/online/.
//   first: bash tools/wsl.sh tools/build-server.sh, bash tools/wsl.sh tools/build-web.sh and bash tools/wsl.sh tools/build-vk-win.sh
import { spawn } from 'node:child_process';
import { sleep, children, watch, wsl, answer, until, standing, last, hold } from './online-page.mjs';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { serve, openBrowser } from './web-browser.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.includes('--help')) {
  console.log(readFileSync('tools/check-online-vehicles.mjs', 'utf8').split('\n').slice(0, 6).join('\n'));
  process.exit(0);
}
const OUT = 'build/online';
const WORD = 'sesame';
const PORT = 20000 + Math.floor(Math.random() * 20000);
const SERVER = `ws://127.0.0.1:${PORT}/`;
const METRE = 1 / 0.03; // in the game's units
const WORLD = `/tmp/fang-check-${PORT}-world`; // (where tools/server-parts.sh keeps it)
const KEPT = `${OUT}/vehicles-kept.txt`;
mkdirSync(OUT, { recursive: true });

let failed = 0;
function check(what, good, seen = '') {
  if (!good) failed++;
  console.log(`${good ? 'PASS' : 'FAIL'} ${what}${good ? '' : `: ${typeof seen === 'string' ? seen : JSON.stringify(seen)}`}`);
}
// What one sits in, the vehicles with a record that are drawn and who is in the air, from the last such line of a log
// (world/worldvk/src/onlinefleet.rs): sits=ID:PLACE@X,Y or sits=-, then car=ID@X,Y:WHO+WHO (bike=, plane=, heli=) for each and diver=WHO@X,Y.
function wheels(lines) {
  const line = lines.findLast((l) => l.includes('online: wheels '));
  if (!line) return null;
  const text = line.split('online: wheels ')[1].trim();
  const s = /^sits=(\d+):(\d)@(-?\d+),(-?\d+)/.exec(text);
  const drawn = new Map([...text.matchAll(/ (car|bike|plane|heli)=(\d+)@(-?\d+),(-?\d+):(\S+)/g)].map((m) => [Number(m[2]), { kind: m[1], at: [Number(m[3]), Number(m[4])], who: /^\d/.test(m[5]) ? m[5].split('+').map(Number) : [] }]));
  const divers = [...text.matchAll(/ diver=(\d+)@(-?\d+),(-?\d+)/g)].map((m) => ({ who: Number(m[1]), at: [Number(m[2]), Number(m[3])] }));
  return { sits: s ? { id: Number(s[1]), place: Number(s[2]), at: [Number(s[3]), Number(s[4])] } : null, drawn, divers };
}

// Runs in the page: walks towards `to`, looking at every line of the log, and stops beside it; window.arrived when it is there.
function walkUp([to, near]) {
  const input = window.fang.input;
  window.arrived = false;
  // (the mouse turns while the right button is down too: a page that was opened anew may not get the mouse)
  input.button(2, true);
  const real = console.warn;
  console.warn = (...a) => {
    real(...a);
    const m = /online: here who \d+ at (\S+) facing (\S+)/.exec(a.join(' '));
    if (!m || window.arrived) return;
    const [x, y] = m[1].split(',').map(Number);
    // (from the car's middle: its side is some 30 from it, and F reaches 60 from the side; an aircraft is wider, and F reaches 6 m from the
    // axis of its fuselage)
    if (Math.hypot(to[0] - x, to[1] - y) < near) {
      input.keyUp('KeyW');
      input.button(2, false);
      window.arrived = true;
      console.warn = real;
      return;
    }
    // (forward is -sin, -cos; the mouse to the right turns the other way round)
    const want = Math.atan2(x - to[0], y - to[1]);
    const off = Math.atan2(Math.sin(want - Number(m[2])), Math.cos(want - Number(m[2])));
    input.move(Math.round((-off / 0.0025) * 0.6), 0);
    if (Math.abs(off) < 0.6) input.keyDown('KeyW');
    else input.keyUp('KeyW');
  };
}

const site = await serve('build/web', Number(process.env.PORT || 8796));
let pages = [];
const started = Date.now();
try {
  await wsl('bash tools/check-together.sh --build').over;
  const server = () => wsl(`bash tools/server-parts.sh ${OUT} ${PORT} ${WORD} ${600 * 30}`);
  let up = server();
  await until('the server', 30, () => up.text.includes('worldserver: protocol'));
  const came = await answer(`build/together/netwalk come ${SERVER} ${WORD} ${KEPT} 4`);
  await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT}`).over;
  await up.over;
  const carried = await answer(`build/together/netwalk rides-carry ${WORLD} ${KEPT}`);
  const car = /a car at (-?\d+) (-?\d+)/.exec(carried);
  if (!/PASS 4 of them/.test(carried) || !car) throw new Error(`nobody was put beside a car: ${came} ${carried}`);
  const keys = readFileSync(KEPT, 'utf8').split('\n').map((l) => l.split(' ')[0]);
  const file = (i) => `at=${SERVER}\nword=${WORD}\nkey=${keys[i]}\n`;
  up = server();
  await until('the server again', 30, () => up.text.includes('worldserver: protocol'));

  // the first two are the browsers: the first farther out on the driver's side, the second at the other front door; the third, on a side of its
  // own, is the Windows exe
  pages = await Promise.all(['build/web-profile', 'build/web-profile-2'].map((keep) => openBrowser(960, 540, { keep })));
  const names = ['Ann', 'Bob'];
  for (let i = 0; i < 2; i++) {
    const p = pages[i];
    await p.goto(`${site.url}/files.json`);
    await p.evaluate(`localStorage.clear(); localStorage.setItem('fang/fang-online.txt', btoa(${JSON.stringify(file(i))}))`);
    await p.goto(`${site.url}/index.html?FANG_VK_LAUNCHER=0&FANG_ONLINE=1&FANG_NAME=${names[i]}&FANG_WORD=${WORD}&FANG_ONLINE_LOG=10&FANG_SERVER=${encodeURIComponent(SERVER)}`);
    await until(`${names[i]} on the island`, 60, () => last(p.log)?.stage === 'here');
  }
  mkdirSync(`${OUT}/vehicles-cid`, { recursive: true });
  writeFileSync(`${OUT}/vehicles-cid/fang-online.txt`, file(2));
  const exe = watch(spawn('build/worldvk.exe', ['--window'], {
    windowsHide: true,
    env: { ...process.env, FANG_REPORT: '0', FANG_ONLINE: '1', FANG_ONLINE_LOG: '10', FANG_SERVER: SERVER, FANG_SETTINGS: `${OUT}/vehicles-cid/settings.txt`, FANG_NAME: 'Cid', FANG_WORD: WORD, FANG_VK_HEADLESS: '1', FANG_VK_SOUND: '0', FANG_VK_SIZE: '960x540', FANG_VK_SECONDS: '40', FANG_VK_CAPTURE: `${OUT}/vehicles-cid.ppm` },
  }));
  const cid = () => exe.text.split(/\r?\n/);
  const c0 = await until('Cid on the island', 60, () => standing(cid().findLast((l) => /online: here who /.test(l))));
  const [a0, b0] = pages.map((p) => last(p.log));
  const apart = [b0, c0].map((s) => Math.hypot(s.at[0] - a0.at[0], s.at[1] - a0.at[1]) / METRE);
  check(`the three come beside a car (${apart.map((d) => d.toFixed(0)).join(' and ')} m from the first)`, apart.every((d) => d < 30), apart);

  // ---- from here on it takes piece one
  for (const p of pages) {
    for (const kind of ['mousePressed', 'mouseReleased']) await p.send('Input.dispatchMouseEvent', { type: kind, x: 480, y: 270, button: 'left', clickCount: 1 });
  }
  await sleep(800);
  await pages[0].evaluate(`(${walkUp.toString()})(${JSON.stringify([[Number(car[1]), Number(car[2])], 75])})`);
  await until('the first at the car', 20, () => pages[0].evaluate('window.arrived'));
  await sleep(800);
  await hold(pages[0], 'KeyF', 110);
  await sleep(1500);
  await hold(pages[1], 'KeyF', 110);
  await sleep(1500);
  const sat = pages.map((p) => wheels(p.log)?.sits);
  check('F at the doors: the first sits at the wheel, the second beside him', sat[0]?.place === 0 && sat[1]?.place === 1 && sat[0].id === sat[1].id, sat);
  const stood = sat[0]?.at;
  await hold(pages[0], 'KeyW', 2500);
  await hold(pages[0], 'KeyS', 1500);
  const id = sat[0]?.id;
  // (a car that still rolls is at three places in three logs, each half a second or so old)
  let was = '';
  await until('the car to stand', 20, async () => {
    const at = String(wheels(pages[0].log)?.drawn.get(id)?.at);
    const same = at === was;
    was = at;
    await sleep(900);
    return same;
  }).catch(() => {});
  await sleep(1000);
  const seen = [wheels(pages[0].log), wheels(pages[1].log), wheels(cid())];
  const cars = seen.map((w) => w?.drawn.get(id));
  const off = cars.map((c) => c && cars[0] && Math.hypot(c.at[0] - cars[0].at[0], c.at[1] - cars[0].at[1]) / METRE);
  check('the first drives off', stood && cars[0] && Math.hypot(cars[0].at[0] - stood[0], cars[0].at[1] - stood[1]) > 3 * METRE, [stood, cars[0]]);
  check('all three have the car in one place, with the same two in it', off.every((d) => d !== undefined && d < 0.5) && cars.every((c) => c.who.join() === cars[0].who.join() && c.who.length === 2), seen.map((w) => w && [w.sits, [...w.drawn]]));
  check('and the one that looks on sits in none', seen[2] && seen[2].sits === null, seen[2]?.sits);
  await exe.over;
  writeFileSync(`${OUT}/vehicles-cid.txt`, exe.text);
  const shot = await pages[1].send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(`${OUT}/vehicles-bob.png`, Buffer.from(shot.data, 'base64'));

  // ---- an aircraft: it takes a server that lets one in (the server's piece) and netwalk's `air-carry`, which puts the four beside one as
  // rides-carry does beside a car and prints `a plane at X Y`
  const lane = readdirSync('world/netwalk/src').some((f) => readFileSync(`world/netwalk/src/${f}`, 'utf8').includes('"air-carry"'));
  if (!lane) {
    console.log('SKIP the aircraft: netwalk has no air-carry yet');
  } else {
    // a new world and new keys: whoever has driven is not where the save that `netwalk` writes in was told
    // (a page that has the mouse asks whether to leave, and nobody here answers: the mouse is let go first)
    for (const p of pages) {
      await p.evaluate('document.exitPointerLock()');
      await sleep(500);
      await p.goto(`${site.url}/files.json`);
    }
    await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT} forget`).over;
    await up.over;
    up = server();
    await until('the server anew', 30, () => up.text.includes('worldserver: protocol'));
    await answer(`build/together/netwalk come ${SERVER} ${WORD} ${KEPT} 4`);
    await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT}`).over;
    await up.over;
    const put = await answer(`build/together/netwalk air-carry ${WORLD} ${KEPT}`);
    const plane = /a plane at (-?\d+) (-?\d+)/.exec(put);
    if (!/PASS 4 of them/.test(put) || !plane) throw new Error(`nobody was put beside an aircraft: ${put}`);
    const anew = readFileSync(KEPT, 'utf8').split('\n').map((l) => l.split(' ')[0]);
    for (const [i, p] of pages.entries()) await p.evaluate(`localStorage.setItem('fang/fang-online.txt', btoa(${JSON.stringify(`at=${SERVER}\nword=${WORD}\nkey=${anew[i]}\n`)}))`);
    up = server();
    await until('the server once more', 30, () => up.text.includes('worldserver: protocol'));
    for (const [i, p] of pages.entries()) {
      const before = p.log.length; // (its log still says that it was on the island, from the round with the car)
      await p.goto(`${site.url}/index.html?FANG_VK_LAUNCHER=0&FANG_ONLINE=1&FANG_NAME=${names[i]}&FANG_WORD=${WORD}&FANG_ONLINE_LOG=10&FANG_SERVER=${encodeURIComponent(SERVER)}`);
      await until(`${names[i]} on the island`, 60, () => last(p.log.slice(before))?.stage === 'here');
      for (const kind of ['mousePressed', 'mouseReleased']) await p.send('Input.dispatchMouseEvent', { type: kind, x: 480, y: 270, button: 'left', clickCount: 1 });
    }
    await sleep(800);
    await pages[0].evaluate(`(${walkUp.toString()})(${JSON.stringify([[Number(plane[1]), Number(plane[2])], 150])})`);
    await until('the first at the aircraft', 20, () => pages[0].evaluate('window.arrived'));
    await sleep(800);
    await hold(pages[0], 'KeyF', 110);
    await sleep(1500);
    await hold(pages[1], 'KeyF', 110);
    await sleep(1500);
    const aboard = pages.map((p) => wheels(p.log)?.sits);
    check('F at its doors: the first at the stick, the second behind or beside him', aboard[0]?.place === 0 && aboard[1]?.place > 0 && aboard[0].id === aboard[1].id, aboard);
    await hold(pages[0], 'ShiftLeft', 6000); // (the engine starts first)
    await sleep(1500);
    const both = pages.map((p) => wheels(p.log)?.drawn.get(aboard[0]?.id));
    check('both have the aircraft, with the same two in it', both.every((c) => c && (c.kind === 'plane' || c.kind === 'heli') && c.who.length === 2) && Math.hypot(both[1].at[0] - both[0].at[0], both[1].at[1] - both[0].at[1]) < 3 * METRE, both);
  }
} catch (e) {
  failed++;
  console.log(`FAIL ${e.message}`);
} finally {
  pages.forEach((p, i) => writeFileSync(`${OUT}/vehicles-page-${i + 1}.txt`, p.log.join('\n')));
  await Promise.all(pages.map((p) => p.close()));
  site.close();
  await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT} forget`).over;
  for (const c of children) if (c.exitCode === null) c.kill();
}
console.log(`${failed ? `${failed} FAILED` : 'ALL PASS'} in ${((Date.now() - started) / 1000).toFixed(0)} s`);
process.exitCode = failed ? 1 : 0;
