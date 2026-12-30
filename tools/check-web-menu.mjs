// Checks the browser build's page in a hidden Chrome or Edge, with real clicks and keys: the launcher, a game, the mouse capture, the Escape
// that opens the menu, full screen, settings and edits that are kept, back to the launcher and into another game, and that nothing piles up.
// Usage (Git Bash or PowerShell): node tools/check-web-menu.mjs        about 1 min; first: bash tools/wsl.sh tools/build-web.sh   (PORT=n when 8795 is taken)
//   Also the map with a mouse that is not captured: its pointer, a marker set, named and kept.
//   Not covered: the browser's own Escape, which a script cannot press; the capture is taken away instead, which is what the page sees of it.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { serve, openBrowser } from './web-browser.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.includes('--help')) {
  console.log(readFileSync('tools/check-web-menu.mjs', 'utf8').split('\n').slice(0, 5).join('\n'));
  process.exit(0);
}
const [WIDTH, HEIGHT] = [1280, 720];
const CENTRE = [640, 300]; // away from every button
const row = (i) => [190, 177 + 34 * i]; // of the first column of the launcher and of the menu in the game; those after the gap are half a row lower
const LAUNCH = row(0), SETTINGS = row(12.5), QUIT = row(13.5); // in the launcher; a click on a way to play plays it
const WAYS = ['survival', 'hardcore', 'royale', 'zombie-royale', 'online', 'flight', 'airlift', 'sandbox', 'onslaught', 'testmap', 'squad'];
const GAME_PAGE = row(2), SETTINGS_BACK = row(4.5), TIME = [590, 177]; // in the launcher's settings: the page, and in its column the hour a game starts at
const BACK = row(6.5), QUIT_GAME = row(7.5); // "Back to the launcher" and "Quit" of the menu in the game
const VK = { Escape: 27, Tab: 9, Enter: 13, ArrowDown: 40, F1: 112, F2: 113, Space: 32 };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const server = await serve('build/web', Number(process.env.PORT || 8795)); // the same port each time: the browser keeps shaders by site
const page = await openBrowser(WIDTH, HEIGHT, { keep: 'build/web-profile' });
let failed = 0;
function check(what, good, seen = '') {
  if (!good) failed++;
  console.log(`${good ? 'PASS' : 'FAIL'} ${what}${good ? '' : `: ${typeof seen === 'string' ? seen : JSON.stringify(seen)}`}`);
}
const key = async (code, typed = code) => {
  const windowsVirtualKeyCode = VK[code] ?? code.slice(-1).charCodeAt(0);
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', code, key: typed, windowsVirtualKeyCode });
  await sleep(100);
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', code, key: typed, windowsVirtualKeyCode });
  await sleep(120);
};
const click = async ([x, y]) => {
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 });
    await sleep(90);
  }
};
// the loading line stays away for a while
const ready = async () => {
  await sleep(700);
  for (let calm = 0, i = 0; calm < 4; i++) {
    calm = (await page.evaluate("document.getElementById('loading').hidden")) ? calm + 1 : 0;
    if (i > 600) throw new Error('still loading after 90 s');
    await sleep(150);
  }
  await sleep(500);
};
const state = () => page.evaluate("({ captured: fang.input.captured, full: !!document.fullscreenElement, over: !document.getElementById('message').hidden, errors: fang.gpu.errors.slice(0, 3), objects: fang.gpu.objects.size })");
const kept = (name) => page.evaluate(`atob(localStorage.getItem('fang/${name}') ?? '')`);
const takeCapture = async () => {
  await page.evaluate('document.exitPointerLock()');
  await sleep(500);
};
const said = (from, text) => page.log.slice(from).some((l) => l.includes(text));
let mark = 0;
const since = (text) => said(mark, text);
const visit = async (query) => {
  await page.goto(`${server.url}/index.html?FANG_MENU_LOG=1${query}`);
  await ready();
};

try {
  await visit('');
  await page.evaluate('localStorage.clear()');
  mark = page.log.length;
  await visit('');
  check('the page opens the launcher', since('launcher open'));
  await key('Escape');
  await click(QUIT);
  let s = await state();
  check('quitting in the launcher stays there', since('quit (esc)') && !s.over, s);

  await click(SETTINGS);
  await click(GAME_PAGE);
  await click(TIME);
  await click(TIME);
  await click(SETTINGS_BACK);
  await click(LAUNCH);
  await ready();
  const first = await state();
  check('launch: a survival session, no errors', since('session open mode=survival') && first.errors.length === 0, first);
  await click(CENTRE);
  await sleep(500);
  check('a click captures the mouse', (await state()).captured);
  await takeCapture();
  s = await state();
  check('losing the capture as Escape does opens the menu once', page.log.slice(mark).filter((l) => l.includes('menu: open (esc)')).length === 1 && !since('resume') && !s.captured, s);

  // Graphics, into its rows, and on the second
  await key('ArrowDown');
  await key('Enter');
  await key('ArrowDown');
  await key('Enter');
  await sleep(700);
  check('full screen from the menu', (await state()).full);
  await page.evaluate('document.exitFullscreen()');
  await sleep(700);
  // six down the soft shadows, three more Save
  for (let i = 0; i < 6; i++) await key('ArrowDown');
  await key('Enter');
  for (let i = 0; i < 3; i++) await key('ArrowDown');
  await key('Enter');
  await sleep(400);
  const text = await kept('fang-settings.txt');
  check('settings are kept, and full screen that the browser left stays off', /^ao=0$/m.test(text) && /^fullscreen=0$/m.test(text) && /^time_preset=2$/m.test(text) && !(await state()).full, text);
  await key('Escape');
  check('Escape resumes', since('resume (esc)'));

  // three times round. What a game leaves behind is still there in the launcher, whose count has to be the same each time; that of a game
  // differs by a few with how much of the world has come by then (206 to 210 in eight rounds)
  const counts = [];
  for (let i = 0; i < 3; i++) {
    mark = page.log.length;
    await key('Escape');
    await sleep(300);
    await click(BACK);
    await ready();
    const launcher = (await state()).objects;
    const back = since('return to launcher') && since('launcher open') && !since('launched');
    await click(LAUNCH);
    await ready();
    s = await state();
    counts.push([back, since('session open'), launcher, s.objects, s.errors.length]);
  }
  check('back to the launcher and into a game, three times', counts.every((c) => c[0] && c[1] && c[4] === 0), counts);
  check('no graphics objects pile up', counts.every((c) => c[2] === counts[0][2] && Math.abs(c[3] - counts[0][3]) <= 8 && c[2] < c[3]), counts);

  mark = page.log.length;
  await key('Escape');
  await click(QUIT_GAME);
  await ready();
  s = await state();
  check('quitting a game leads to the launcher', since('launcher open') && !s.over, s);
  for (const mode of ['hardcore', 'airlift', 'flight', 'sandbox', 'onslaught', 'testmap', 'squad', 'royale', 'zombie-royale']) {
    mark = page.log.length;
    await click(row(WAYS.indexOf(mode)));
    await ready();
    s = await state();
    check(`mode ${mode}`, since(`session open mode=${mode}`) && s.errors.length === 0 && !s.over, s);
    await key('Escape');
    await click(BACK);
    await ready();
  }

  // the map with a mouse that is not captured: its pointer is where the browser's is, and clicks set and name a marker without a capture
  await visit('&FANG_VK_LAUNCHER=0&FANG_SURVHUD_LOG=1');
  mark = page.log.length;
  await key('KeyM');
  await sleep(500);
  const press = async ([x, y], button) => {
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
      await page.send('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : button, clickCount: 1 });
      await sleep(150);
    }
  };
  await press([760, 420], 'right');
  await press([760, 416], 'left');
  for (const c of 'mill') await key(`Key${c.toUpperCase()}`, c);
  await key('Enter');
  await sleep(300);
  const marks = page.log.slice(mark).filter((l) => l.includes('marker '));
  // 120 pixels to the right of the middle and 60 below it
  const at = (marks[0] ?? '').match(/set 1 at (-?\d+) (-?\d+)/);
  check('a free mouse points on the map, sets a marker and names it', at && Math.abs(at[1] / at[2] - 2) < 0.1 && at[1] > 0 && marks.some((l) => l.includes('named mill')) && !(await state()).captured, marks);
  check('the marker is kept', /^dead-signal .* mill$/m.test(await kept('fang-markers.txt')), await kept('fang-markers.txt'));

  // an edit, saved from the console and read again
  await visit('&FANG_VK_LAUNCHER=0');
  await click(CENTRE);
  await sleep(300);
  // (on a busy machine a frame can take longer than a click, which is then missed)
  let edits = '';
  for (let i = 0; i < 3 && !/^place /m.test(edits); i++) {
    await key('F2');
    await key('KeyE', 'e');
    await key('KeyE', 'e');
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 736, y: 348, button: 'none' });
    await sleep(300);
    await click([736, 348]);
    await key('F2');
    await key('F1');
    for (const c of 'save mine') await key(c === ' ' ? 'Space' : `Key${c.toUpperCase()}`, c);
    await key('Enter');
    await key('F1');
    await sleep(400);
    edits = await kept('mine');
  }
  check('an edit is kept', /^place /m.test(edits), edits);
  await takeCapture(); // else the page asks before it goes
  await visit('&FANG_VK_LAUNCHER=0&FANG_EDITS=mine'); // the program ends if it cannot read the file
  s = await state();
  check('and read by the next visit', !s.over && s.errors.length === 0, s);
} catch (e) {
  check('the run', false, e.message);
}
if (failed) {
  mkdirSync('build/shots', { recursive: true });
  writeFileSync('build/shots/web-menu.png', Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  console.log(page.log.slice(mark).filter((l) => /menu:|rror|panic/.test(l)).slice(-12).map((l) => l.slice(0, 160)).join('\n'));
}
await page.evaluate('localStorage.clear()').catch(() => {});
await page.close();
server.close();
console.log(failed ? `check-web-menu: FAIL (${failed})` : 'check-web-menu: PASS');
process.exitCode = failed ? 1 : 0;
