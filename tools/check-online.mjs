// Plays the multiplayer game as people would, all hidden: the proved server, two browsers and the Windows exe. The first browser joins through the
// launcher with real key presses (mode, name, the server of the list, its password), the second by its address, and both walk into one house, steered by
// key and mouse along ways of tools/check-together.sh's path finder; each has to draw the other where that one is. One empties a cupboard there, and drops
// a thing that the other picks up. Then a page loaded again and an exe started again are the same players, and when the server is started again the pages
// find back to it by themselves, and to where they stood.
// Then tools/check-online-window.mjs: the whole inventory window, between two players with full packs.
// And tools/check-online-vehicles.mjs: two in one car, and a third who looks on.
// Usage (Git Bash or PowerShell): node tools/check-online.mjs     five minutes, up to seven beside others, three more when cupboards are empty; writes pictures to
//   build/online/. Exit status 3: nothing failed, but no cupboard with something in it was found in two worlds, so what needs one is not judged. That is chance.
//   first: bash tools/wsl.sh tools/build-server.sh, bash tools/wsl.sh tools/build-web.sh and bash tools/wsl.sh tools/build-vk-win.sh
import { spawn, spawnSync } from 'node:child_process';
import { sleep, children, watch, wsl, answer, until, standing, last, shown, drag, button } from './online-page.mjs';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { serve, openBrowser } from './web-browser.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.includes('--help')) {
  console.log(readFileSync('tools/check-online.mjs', 'utf8').split('\n').slice(0, 10).join('\n'));
  process.exit(0);
}
const OUT = 'build/online';
const WORD = 'sesame';
const PORT = 20000 + Math.floor(Math.random() * 20000);
const SERVER = `ws://127.0.0.1:${PORT}/`;
const METRE = 1 / 0.03; // in the game's units
const SEARCH = 180; // seconds that they look for a cupboard with something in it
const VK = { Enter: 13, ArrowRight: 39, ArrowDown: 40 };
mkdirSync(OUT, { recursive: true });
rmSync(`${OUT}/fang-online.txt`, { force: true }); // what the exe of the last run kept

// what each has chosen to wear: the lines of a settings file, and the words that a log has for it (Outfit::summary)
const people = readFileSync('world/worldlib/src/people.rs', 'utf8');
const names = (list) => [...new RegExp(`const ${list}_NAMES[^=]*= \\[([^\\]]*)\\]`).exec(people)[1].matchAll(/"([^"]*)"/g)].map((m) => m[1]);
function outfit(top, color, pants, pack, hat, hair, hairColor, skin) {
  const n = (list, i) => names(list)[i];
  return {
    settings: `outfit_top=${top}\noutfit_color=${color}\noutfit_pants=${pants}\noutfit_pack=${pack}\noutfit_hat=${hat}\noutfit_hair=${hair}\noutfit_hair_color=${hairColor}\noutfit_skin=${skin}\n`,
    words: `${n('TOP_COLOR', color)} ${n('TOP', top)}  ${n('PANTS', pants)}  pack: ${n('PACK', pack)}  hat: ${n('HAT', hat)}  hair: ${n('HAIR_COLOR', hairColor)} ${n('HAIR', hair)}  skin: ${n('SKIN', skin)}`,
  };
}
const WEARS = { Ann: outfit(1, 6, 4, 3, 2, 1, 2, 1), Bob: outfit(2, 7, 2, 0, 3, 4, 1, 4), Cid: outfit(3, 3, 5, 1, 0, 2, 3, 2) };
// What is seen of a choice on the server: the colours, hair and skin and the trousers chosen; the top, pack and hat are what is worn, at the start a T-shirt
// and jeans and no more (jeans are drawn as the trousers chosen, unless those are cargo trousers or none).
const SEEN = { Ann: outfit(3, 6, 4, 0, 0, 1, 2, 1), Bob: outfit(3, 7, 2, 0, 0, 4, 1, 4), Cid: outfit(3, 3, 5, 0, 0, 2, 3, 2) };
// (something found on the way may be worn on the head, the chest or the back)
const dressed = (words) => (words ?? '').split('  ').filter((w) => !/^(pack|hat|vest):/.test(w)).join('  ');
// The bag as the log has it, without the clothes of the start: what the checks mean by having something. Each thing is place.x.y:item x count.
const held = (bag) => (bag === 'empty' ? [] : bag.split(',').filter((p) => !['2.0.0:54x1', '4.0.0:55x1'].includes(p)));
const what = (thing) => thing.split(':')[1];
// (the word for a thing, as the label of what would be taken has it, which is not the short one of item.rs: survive_loot.rs, `word`)
const WORDS = [...readFileSync('world/worldlib/src/survive_loot.rs', 'utf8').match(/const SHORT[^=]*= \[([^\]]*)\]/)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1].replaceAll(' ', '_'));
// What does not go into the jeans' 5 by 2 cells as it lies (gamerules' things.rt; a drag here does not turn it), as a medkit, a hoodie or a bottle of
// water, has no other place to go from the hands of one who wears nothing else with pockets.
const BULKY = [9, 10, 11, 13, 14, 16, 18, 19, 23, 28, 29, 30, 41, 42, 43, 44, 48, 49, 50, 51, 52, 56, 57, 60, 61, 64, 65, 66, 67, 68];
const stuck = (bag) => held(bag).some((p) => p.startsWith('0.0.0:') && BULKY.includes(Number(what(p).split('x')[0])));
writeFileSync(`${OUT}/cid-settings.txt`, WEARS.Cid.settings);
let failed = 0, unlucky = false, unjudged = false;
function check(what, good, seen = '') {
  if (!good) failed++;
  console.log(`${good ? 'PASS' : 'FAIL'} ${what}${good ? '' : `: ${typeof seen === 'string' ? seen : JSON.stringify(seen)}`}`);
}
// How often a player was put right without a reason. There is one: when the page stands still for a moment, it then sends more inputs at once than the
// twelve that the server lets wait, and that one drops the oldest. So it is when the server has stood still, on a busy computer: then twelve and more are
// unanswered. Only a pause that the page has measured itself just before counts, or so many unanswered.
function unexplained(lines) {
  let was = null, pause = -1e9, n = 0;
  // (without the lines that say the vehicles, one beside each of a player: the pause is so many lines of the others back)
  lines.filter((l) => !l.includes('online: wheels ')).forEach((l, i) => {
    if (l.includes('check: pause ')) pause = i;
    const s = standing(l);
    if (s?.stage !== 'here') return;
    if (s.waiting >= 12) pause = i;
    if (was !== null && s.corrected > was && i - pause > 40) n++;
    was = s.corrected;
  });
  return n;
}
// Runs in the page from its start: it says when it has stood still
const PAUSES = `{ let was = performance.now(); const look = () => { const now = performance.now(); if (now - was > 250) console.warn('check: pause ' + Math.round(now - was) + ' ms'); was = now; requestAnimationFrame(look); }; requestAnimationFrame(look); }`;
const pausesOf = (lines) => lines.slice(lines.findIndex((l) => standing(l)?.stage === 'here')).filter((l) => l.includes('check: pause ')).map((l) => / pause (\d+)/.exec(l)[1]);

// Runs in the page: walks along `way`, looking at every line of the log; window.arrived when it is there.
function steer(way) {
  const input = window.fang.input;
  window.arrived = false;
  let pressed = 0; // when E was last pressed
  window.opened = 0;
  const real = console.warn;
  console.warn = (...a) => {
    real(...a);
    const m = /online: here who \d+ at (\S+) facing (\S+)/.exec(a.join(' '));
    if (!m || window.arrived) return;
    const [x, y] = m[1].split(',').map(Number);
    // a shut door in front is opened
    if (/ door shut /.test(a.join(' ')) && Date.now() - pressed > 1500) {
      pressed = Date.now();
      window.opened++;
      input.keyDown('KeyE');
      setTimeout(() => input.keyUp('KeyE'), 120);
    }
    while (way.length > 0 && Math.hypot(way[0][0] - x, way[0][1] - y) < 14) way.shift();
    if (way.length === 0) {
      input.keyUp('KeyW');
      window.arrived = true;
      console.warn = real;
      return;
    }
    // (forward is -sin, -cos; the mouse to the right turns the other way round)
    const want = Math.atan2(x - way[0][0], y - way[0][1]);
    const off = Math.atan2(Math.sin(want - Number(m[2])), Math.cos(want - Number(m[2])));
    input.move(Math.round((-off / 0.0025) * 0.6), 0);
    if (Math.abs(off) < 0.6) input.keyDown('KeyW');
    else input.keyUp('KeyW');
  };
}

const site = await serve('build/web', Number(process.env.PORT || 8796));
let pages = [];
const servers = [];
const started = Date.now();
try {
  const builder = wsl('bash tools/check-together.sh --build');
  const serve = () => {
    servers.push(wsl(`bash tools/server-parts.sh ${OUT} ${PORT} ${WORD} ${900 * 30}`)); // (stopped at the end; the steps are only for when that fails, and more than the slowest run needs)
    return servers.at(-1);
  };
  let server = serve();
  pages = await Promise.all(['build/web-profile', 'build/web-profile-2'].map((keep) => openBrowser(960, 540, { keep })));
  for (const p of pages) await p.send('Page.addScriptToEvaluateOnNewDocument', { source: PAUSES });
  const [ann, bob] = pages;
  await until('the server', 30, () => server.text.includes('worldserver: protocol'));
  const query = `FANG_MENU_LOG=1&FANG_ONLINE_LOG=30&FANG_SURVHUD_LOG=1&FANG_SERVER=${encodeURIComponent(SERVER)}`;
  // nothing kept from the last run
  for (const p of pages) {
    await p.goto(`${site.url}/files.json`);
    await p.evaluate('localStorage.clear()');
  }
  // (as the page keeps its files, web/main.mjs)
  for (const [p, who] of [[ann, 'Ann'], [bob, 'Bob']]) await p.evaluate(`localStorage.setItem('fang/fang-settings.txt', btoa(${JSON.stringify(WEARS[who].settings)}))`);

  // ---- the first through the launcher
  const press = async (code) => {
    const text = /^Key/.test(code) ? code.slice(3).toLowerCase() : code;
    const windowsVirtualKeyCode = VK[code] ?? code.charCodeAt(code.length - 1);
    for (const type of ['keyDown', 'keyUp']) {
      await ann.send('Input.dispatchKeyEvent', { type, code, key: text, windowsVirtualKeyCode });
      await sleep(50);
    }
  };
  const type = async (text) => {
    for (const c of text) await press(`Key${c.toUpperCase()}`);
  };
  await ann.goto(`${site.url}/index.html?${query}`);
  await until('the launcher', 60, () => ann.log.some((l) => l.includes('launcher open')));
  await sleep(1000);
  await until('the mode Online', 20, async () => {
    await press('ArrowRight');
    await sleep(150);
    return ann.log.some((l) => l.includes('Game Mode -> Online'));
  });
  // the name; then the page of servers: the one the page knows is found, chosen, and its password typed
  await press('ArrowDown');
  await press('Enter');
  await type('ann');
  await press('Enter');
  await sleep(150);
  for (let i = 0; i < 4; i++) await press('ArrowDown');
  await press('Enter');
  await until('the server in the list', 20, () => ann.log.some((l) => l.includes('menu: server 0 there Check 0/32')));
  await press('Enter');
  await type(WORD);
  await sleep(300);
  const launcher = await ann.send('Page.captureScreenshot', { format: 'png' });
  writeFileSync(`${OUT}/launcher.png`, Buffer.from(launcher.data, 'base64'));
  await press('Enter'); // and in
  const a0 = await until('the first player', Number(process.env.WAIT || 60), () => {
    const s = last(ann.log);
    return s?.stage === 'here' && s;
  });
  check('through the launcher, name typed, the server chosen and its password typed, onto the island', true);

  // ---- the second by its address, the third in the Windows exe
  await bob.goto(`${site.url}/index.html?FANG_VK_LAUNCHER=0&FANG_ONLINE=1&FANG_NAME=Bob&FANG_WORD=${WORD}&${query}`);
  const play = (more) => watch(spawn('build/worldvk.exe', ['--window'], {
    windowsHide: true,
    env: {
      // (with what tools/play.cmd sets: the island is the server's all the same)
      ...process.env, FANG_REPORT: '0', FANG_ONLINE: '1', FANG_ONLINE_LOG: '10', FANG_SERVER: SERVER, FANG_SETTINGS: `${OUT}/cid-settings.txt`, FANG_VK_HEADLESS: '1', FANG_VK_SOUND: '0',
      FANG_VK_SIZE: '960x540', ...more,
    },
  }));
  const b0 = await until('the second player', 60, () => {
    const s = last(bob.log);
    return s?.stage === 'here' && s;
  });
  const exe = play({ FANG_NAME: 'Cid', FANG_WORD: WORD, FANG_VK_SECONDS: '25', FANG_VK_SCRIPT_MS: '1', FANG_VK_SCRIPT: '[[8000,0],[2500,20],[2500,18],[1700,0,0,0,1],[60000,0]]', FANG_VK_CAPTURE: `${OUT}/cid.ppm` });
  const apart = Math.hypot(a0.at[0] - b0.at[0], a0.at[1] - b0.at[1]) / METRE;
  // (when six places so far from the first have a zombie within 30 m, it is by the landing instead, where the first is, too: island.rt, `somewhere`.
  // So nearer than 60 m only when there are zombies about)
  const foe = Math.min(...[...last(ann.log).zombies.near.values()].map((z) => Math.hypot(z[0] - a0.at[0], z[1] - a0.at[1]))) / METRE;
  check(`the second arrives 60 to 150 m from the first, or nearer when zombies are about there (${apart.toFixed(0)} m; a zombie at ${foe.toFixed(0)} m)`, apart < 151 && (apart > 59 || foe < 180), [apart, foe]);
  await until('each other', 15, () => last(ann.log).others.has(b0.who) && last(bob.log).others.has(a0.who));

  // ---- into one house
  await builder.over;
  const asked = await answer(`build/together/netwalk way ${a0.at.join(' ')} ${b0.at.join(' ')}`);
  const ways = asked.trim().split('\n').map((l) => l.split(' ').map((p) => p.split(',').map(Number)));
  if (ways.length !== 2) throw new Error(`no ways: ${asked}`);
  ways[1].splice(-4); // the second stops a little before the first, and not in the same spot
  // (the page takes the mouse's motion only while it is captured)
  for (const p of pages) {
    for (const kind of ['mousePressed', 'mouseReleased']) await p.send('Input.dispatchMouseEvent', { type: kind, x: 480, y: 270, button: 'left', clickCount: 1 });
  }
  await until('the mouse', 10, async () => (await Promise.all(pages.map((p) => p.evaluate('fang.input.captured')))).every(Boolean));
  const setOut = Date.now();
  await Promise.all(pages.map((p, i) => p.evaluate(`(${steer})(${JSON.stringify(ways[i])})`)));
  // (a picture of the first door that one of them comes to)
  const atDoor = until('a door', 60, async () => {
    for (const p of pages) if (last(p.log)?.door === 'shut') return p;
  }).then((p) => p.send('Page.captureScreenshot', { format: 'png' })).then((shot) => writeFileSync(`${OUT}/door.png`, Buffer.from(shot.data, 'base64')), () => {});
  await until('both to be in the house', 70, async () => (await Promise.all(pages.map((p) => p.evaluate('window.arrived')))).every(Boolean));
  await atDoor;
  await sleep(1200);
  let [a1, b1] = pages.map((p) => last(p.log));
  const gone = [[a0, a1], [b0, b1]].map(([p, q]) => Math.hypot(p.at[0] - q.at[0], p.at[1] - q.at[1]) / METRE);
  console.log(`     they went ${gone.map((g) => g.toFixed(0)).join(' and ')} m in ${((Date.now() - setOut) / 1000).toFixed(0)} s, and stand ${(Math.hypot(a1.at[0] - b1.at[0], a1.at[1] - b1.at[1]) / METRE).toFixed(1)} m apart`);
  check('two browsers in one house', a1.indoors && b1.indoors && Math.hypot(a1.at[0] - b1.at[0], a1.at[1] - b1.at[1]) < 15 * METRE, [a1, b1]);
  const off = [[a1, b1], [b1, a1]].map(([p, q]) => Math.hypot(...p.others.get(q.who).map((v, k) => v - q.at[k])) / METRE);
  check('each draws the other where that one stands', off.every((d) => d < 0.05), off);
  // (a line of the log is up to half a second old: one that is after somebody makes 3 m a second, and one may have come or gone at the edge)
  const both = [...a1.zombies.near].filter(([id]) => b1.zombies.near.has(id)).map(([id, p]) => Math.hypot(p[0] - b1.zombies.near.get(id)[0], p[1] - b1.zombies.near.get(id)[1]) / METRE);
  check('both draw the same zombies', a1.zombies.count > 0 && Math.abs(a1.zombies.count - b1.zombies.count) <= 3 && both.length > 0 && both.every((d) => d < 3), [a1.zombies.count, b1.zombies.count, both]);
  // (the button held as long as three blows take: world/worldlib's standin.rs)
  const [mark, blows] = [bob.log.length, () => bob.log.slice(mark).filter((l) => /online: ann strikes/i.test(l)).length];
  await button(ann, true);
  await sleep(1700);
  await button(ann, false);
  await sleep(900);
  check('one strikes with the left mouse button, and the other sees it', blows() >= 2 && blows() <= 4, blows());
  const opened = await Promise.all(pages.map((p) => p.evaluate('window.opened')));
  check('the doors on the way were shut, and E opened them', opened[0] + opened[1] > 0 && opened[0] + opened[1] < 12, opened);
  console.log(`     pauses of the pages, in ms: ${pages.map((p) => pausesOf(p.log).join(', ') || 'none').join(' and ')}; corrected ${a1.corrected} and ${b1.corrected} times`);
  check('no step was corrected without such a pause', pages.every((p) => unexplained(p.log) === 0), [a1.corrected, b1.corrected]);
  // (the server is on this computer: an input is answered within some frames, and a queue of them is a player's own delay)
  // Without the moments about a server or page that stood still, on a busy computer, as above: there it is that which is measured. They may not be many.
  const stays = pages.map((p) => p.log.map(standing).filter((q) => q?.stage === 'here').map((q) => q.waiting));
  const waits = stays.map((w) => w.filter((_, i) => !w.slice(Math.max(0, i - 60), i + 60).some((n) => n >= 12)).sort((x, y) => x - y));
  const middle = waits.map((w) => w[Math.floor(w.length / 2)]), high = waits.map((w) => w[Math.floor(w.length * 0.95)]);
  console.log(`     inputs unanswered: ${middle.join(' and ')} in the middle, ${high.join(' and ')} 19 of 20 times at most, ${stays.map((w) => Math.max(...w)).join(' and ')} ever; left out ${stays.map((w, i) => `${Math.round((100 * (w.length - waits[i].length)) / w.length)} %`).join(' and ')}`);
  check('the inputs do not queue at the server', high.every((n, i) => n <= 6 && waits[i].length > 0.8 * stays[i].length), high);

  // ---- to a cupboard: the first opens it and takes what is in it, and it is gone for the second. What lies where is by chance: from one to the next, in
  // this house and then in those round it, until there is something
  const wants = await answer(`build/together/netwalk cupboards ${a1.at.join(' ')} ${b1.at.join(' ')}`);
  const face = async (p, [x, y]) => {
    const s = last(p.log);
    const want = Math.atan2(s.at[0] - x, s.at[1] - y);
    await p.evaluate(`fang.input.move(${Math.round(-Math.atan2(Math.sin(want - s.facing), Math.cos(want - s.facing)) / 0.0025)}, 0)`);
  };
  const tap = async (p, key) => {
    await p.evaluate(`fang.input.keyDown('${key}')`);
    await sleep(110);
    await p.evaluate(`fang.input.keyUp('${key}')`);
    await sleep(420);
  };
  const hands = () => pages.map((p) => last(p.log).hand);
  let looked = 0, empty = 0, full = null;
  const giveUp = Date.now() + SEARCH * 1000;
  for (const line of wants.trim().split('\n').filter((l) => l.includes(' | '))) {
    if (Date.now() > giveUp) break;
    const [front, ...ways] = line.split('|').map((w) => w.split(' ').filter(Boolean).map((p) => p.split(',').map(Number))); // (a way may be none: already there)
    looked++;
    await Promise.all(pages.map((p, i) => p.evaluate(`(${steer})(${JSON.stringify(ways[i])})`)));
    // (a point of a way is 0.3 m from the next)
    await until('both to be at a cupboard', 30 + Math.max(...ways.map((w) => w.length)) * 0.3, async () => (await Promise.all(pages.map((p) => p.evaluate('window.arrived')))).every(Boolean));
    await sleep(500);
    for (const p of pages) await face(p, front[0]);
    await sleep(700);
    // (something may lie on top: that is not what is wanted here)
    if (!hands().every((h) => h.startsWith('Open_'))) continue;
    await tap(ann, 'KeyE');
    await sleep(600);
    if (hands().every((h) => h.startsWith('Take_'))) { full = front[0]; break; }
    if (hands().every((h) => h.startsWith('Close_'))) empty++;
    if (looked === 1) check('one opens a cupboard, and it stands open for the other', hands().every((h) => h.startsWith('Close_') || h.startsWith('Take_')), hands());
  }
  // (what lies where is by the world's own secret: now and then there is nothing in all that they get to. Then everything once more, in another world, and
  // when there is nothing either, what needs a thing is not judged. That they opened none at all would be no chance)
  const nothing = !full && empty > 0;
  unlucky = nothing && !failed && process.env.FANG_AGAIN !== '1';
  if (unlucky) throw new Error(`nothing in the ${empty} cupboards that they opened`);
  unjudged = nothing;
  if (nothing) console.log(`NOT JUDGED a cupboard with something in it, what one takes and drops, and the window of the bag: nothing in the ${empty} cupboards that they opened`);
  else check('a cupboard with something in it, which one opened and both can reach into', full, `${looked} looked at; ${hands()}; ${wants.slice(0, 200)}`);
  if (full) {
    const shot = await bob.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(`${OUT}/cupboard.png`, Buffer.from(shot.data, 'base64'));
    let taps = 0;
    while (hands()[0].startsWith('Take_') && taps++ < 9) await tap(ann, 'KeyE');
    await sleep(300);
    const [x, y] = pages.map((p) => last(p.log));
    check('the first takes it all, and it is gone for the second', held(x.bag).length > 0 && held(y.bag).length === 0 && hands().every((h) => h.startsWith('Close_')), [taps, x.bag, y.bag, hands()]);
    console.log(`     ${looked} cupboards looked at; in the bag now: ${x.bag}`);
    // (a thing that cannot be moved tells little about the window: then once more, in another world)
    unlucky = stuck(x.bag) && !failed && process.env.FANG_AGAIN !== '1';
    if (unlucky) throw new Error('all that was found has no other place to go');
    // the bag's window, single player's own (check-online-window.mjs has the rest of it): with it open M is not for the map, and a thing
    // that was found is dragged to another place
    const map = () => /map open (\w+)/.exec(ann.log.findLast((l) => l.includes('map open ')) ?? '')?.[1];
    await tap(ann, 'KeyM');
    const wasMap = map();
    await tap(ann, 'KeyI');
    const maps = [wasMap, map()];
    await tap(ann, 'KeyM');
    maps.push(map());
    // (a thing that was found: one in the hands or a pocket, else one that was put on)
    const found = (p) => shown(p).bag.find((t) => t.at === 'hands' || t.at.startsWith('in-')) ?? shown(p).bag.find((t) => !['top', 'legs'].includes(t.at));
    const thing = found(ann);
    // (into the hands, or out of them into the first of the jeans' cells that takes it)
    for (const to of thing.at === 'hands' ? [0, 1, 2, 3, 4].map((x) => `in-legs@${x},0`) : ['hands']) {
      await drag(ann, thing.at, to);
      if (!shown(ann).bag.some((t) => t.at === thing.at && t.word === thing.word)) break;
    }
    const open = await ann.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(`${OUT}/bag.png`, Buffer.from(open.data, 'base64'));
    await tap(ann, 'KeyI');
    const now = last(ann.log).bag;
    check('M shows the map, the bag takes its place, and there M is not for the map', maps.join() === 'true,false,false', maps);
    // (one drags a thing to the ground, the window shut before and after)
    const letGo = async (p) => {
      await tap(p, 'KeyI');
      await drag(p, found(p).at, 'ground');
      await tap(p, 'KeyI');
    };
    const sorted = (bag) => held(bag).sort().join();
    const things = (bag) => held(bag).map(what).sort().join();
    check('in the window of the bag a thing goes into another cell', (stuck(x.bag) || sorted(now) !== sorted(x.bag)) && things(now) === things(x.bag), [x.bag, now]);

    // ---- what one drops, the other sees lie there and picks up
    await letGo(ann);
    await until('a thing on the ground', 5, () => pages.every((p) => last(p.log).ground === 1)).catch(() => {});
    const lies = pages.map((p) => last(p.log));
    const gone = held(now).filter((p) => !held(lies[0].bag).includes(p));
    const dropped = gone.length === 1 ? what(gone[0]) : null;
    check('one drops a thing, and it lies there for both', lies.every((s) => s.ground === 1) && dropped && held(lies[1].bag).length === 0, lies.map((s) => [s.ground, s.bag]));
    // (pictures of it: the first steps back from it and looks past it on either side, or its own back would hide it)
    await ann.evaluate("fang.input.keyDown('KeyS')");
    await sleep(700);
    await ann.evaluate("fang.input.keyUp('KeyS')");
    await ann.evaluate('fang.input.move(-260, 160)');
    for (const side of ['left', 'right']) {
      await sleep(700);
      const ground = await ann.send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(`${OUT}/ground-${side}.png`, Buffer.from(ground.data, 'base64'));
      if (side === 'left') await ann.evaluate('fang.input.move(520, 0)');
    }
    await ann.evaluate('fang.input.move(-260, -160)');
    // (the cupboard is empty, so what can be taken now is what lies there: the second turns about until it has it before it, and steps nearer if it does not)
    let turns = 0;
    const wanted = dropped && `Take_${WORDS[+dropped.split('x')[0]]}`;
    const from = lies[1];
    const beside = () => Math.atan2(from.at[0] - lies[0].at[0], from.at[1] - lies[0].at[1]);
    const seek = async () => {
      // (what lies there, not some other thing of the house that can be taken on the way)
      for (let n = 0; n < 24 && last(bob.log).hand !== wanted; n++, turns++) {
        if (n === 12) {
          // nearer: to where the first stands
          await face(bob, lies[0].at);
          await sleep(200);
          await bob.evaluate("fang.input.keyDown('KeyW')");
          await sleep(350);
          await bob.evaluate("fang.input.keyUp('KeyW')");
        } else {
          const s = last(bob.log), a = beside() + (n * Math.PI) / 6;
          await face(bob, [s.at[0] - 100 * Math.sin(a), s.at[1] - 100 * Math.cos(a)]);
        }
        await sleep(400);
      }
    };
    await seek();
    const before = last(bob.log).hand;
    await tap(bob, 'KeyE');
    await until('it to be picked up', 5, () => pages.every((p) => last(p.log).ground === 0)).catch(() => {});
    const [x2, y2] = pages.map((p) => last(p.log));
    const picked = x2.ground === 0 && y2.ground === 0 && held(y2.bag).map(what).join() === dropped;
    check('the other picks it up, and it is gone for both', picked, [turns, before, x2.ground, y2.ground, y2.bag, dropped, hands()]);
    // the second drops it again, for when the server is started again
    if (picked) await letGo(bob);
    await until('a thing on the ground', 5, () => pages.every((p) => last(p.log).ground === 1)).catch(() => {});
    check('and drops it again', picked && last(bob.log).ground === 1 && held(last(bob.log).bag).length === 0, last(bob.log).bag);
  }
  [a1, b1] = pages.map((p) => last(p.log));

  // they look at each other
  for (const [p, me, you] of [[ann, a1, b1], [bob, b1, a1]]) {
    const want = Math.atan2(me.at[0] - you.at[0], me.at[1] - you.at[1]);
    const turn = Math.atan2(Math.sin(want - me.facing), Math.cos(want - me.facing));
    await p.evaluate(`fang.input.move(${Math.round(-turn / 0.0025)}, 0)`);
  }
  await sleep(1500);
  for (const [name, p] of [['ann', ann], ['bob', bob]]) {
    const shot = await p.send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(`${OUT}/${name}.png`, Buffer.from(shot.data, 'base64'));
  }

  // ---- the exe
  await exe.over;
  writeFileSync(`${OUT}/cid-1.txt`, exe.text);
  const lines = exe.text.split(/\r?\n/);
  const c = last(lines), c0 = standing(lines.find((l) => l.includes('online: here')));
  // (on and then to the side: it may have arrived right before a wall)
  const far = Math.max(...lines.map(standing).filter((s) => s?.stage === 'here').map((s) => Math.hypot(s.at[0] - c0.at[0], s.at[1] - c0.at[1]))) / METRE;
  check('the Windows exe joins, walks and sees both', c?.stage === 'here' && c.others.has(a0.who) && c.others.has(b0.who) && far > 5 && c.corrected === 0, c ? { ...c, far, others: [...c.others.keys()] } : lines.slice(-5).join(' | '));
  const seen = ann.log.map(standing).findLast((s) => s?.others.has(c.who));
  check('and is seen where it is', seen && Math.hypot(...seen.others.get(c.who).map((v, k) => v - c.at[k])) < 0.05 * METRE, seen);

  // ---- the weather goes by the server's clock, for all of them
  const skies = [ann.log, bob.log, lines].map((log) => log.map((l) => /shared weather: (\S+) rain (\S+) wet (\S+) at (\S+) server (\S+)/.exec(l)).filter(Boolean).at(-1));
  check('all three have the weather of the server\'s clock', skies.every((m) => m && Math.abs(m[4] - m[5]) < 0.5), skies.map((m) => m?.[0]));

  // ---- what they wear is what each has chosen
  const sees = (log, name) => log.findLast((l) => l.includes(`online: ${name} wears `))?.split(' wears ')[1].trim();
  const cids = ann.log.filter((l) => /online: Cid strikes/.test(l)).length;
  check('and the button does the same in the Windows exe', cids >= 2 && cids <= 4, cids);
  const seenWearing = [['Ann', lines], ['Bob', lines], ['Bob', ann.log], ['Cid', ann.log], ['Cid', bob.log], ['Ann', bob.log]];
  check('each is seen dressed: in the colours, trousers, hair and skin it has chosen, and in a T-shirt', seenWearing.every(([who, log]) => dressed(sees(log, who)) === dressed(SEEN[who].words)), seenWearing.map(([who, log]) => [SEEN[who].words, sees(log, who)]));
  check('and one who has found nothing, with no pack and nothing on the head', sees(ann.log, 'Cid') === SEEN.Cid.words, [sees(ann.log, 'Cid'), SEEN.Cid.words]);

  // ---- the exe and a page again, without name and word: these and the key are kept
  const again = play({ FANG_VK_SECONDS: '12' });
  for (const p of pages) await p.evaluate('document.exitPointerLock()'); // (a page that has the mouse asks before it goes)
  await sleep(500);
  const from = bob.log.length;
  await bob.goto(`${site.url}/index.html?FANG_VK_LAUNCHER=0&FANG_ONLINE=1&${query}`);
  const b2 = await until('the second player again', 60, () => {
    // (only what the new page says, from its own start on: the old one may still have had lines to say)
    const begins = bob.log.findIndex((l, i) => i >= from && l.includes('fangvk: WebGPU'));
    const s = begins >= 0 && last(bob.log.slice(begins));
    return s && s.stage === 'here' && s;
  });
  check('a page loaded again is the same player, where it stood', b2.who === b0.who && Math.hypot(b2.at[0] - b1.at[0], b2.at[1] - b1.at[1]) < 2, [b1, b2]);
  await again.over;
  writeFileSync(`${OUT}/cid-2.txt`, again.text);
  const c2 = last(again.text.split(/\r?\n/));
  check('the exe started again is the same player, where it stood', c2?.stage === 'here' && c2.who === c.who && Math.hypot(c2.at[0] - c.at[0], c2.at[1] - c.at[1]) < 2, [c, c2]);

  // ---- the server started again, from what it has saved, while the pages play on
  const [a4, b4] = pages.map((p) => last(p.log));
  const marks = pages.map((p) => p.log.length);
  await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT}`).over;
  await server.over;
  await until('the pages to notice', 15, () => pages.every((p, i) => p.log.slice(marks[i]).some((l) => standing(l) && standing(l).stage !== 'here')));
  server = serve();
  await until('both to be back on the new server', 45, () => pages.every((p) => last(p.log).stage === 'here') && last(ann.log).others.has(last(bob.log).who) && last(bob.log).others.has(last(ann.log).who));
  await sleep(1500);
  const [a3, b3] = pages.map((p) => last(p.log));
  const off3 = [[a3, b3], [b3, a3]].map(([p, q]) => Math.hypot(...p.others.get(q.who).map((v, k) => v - q.at[k])) / METRE);
  check('the server started again: both find back by themselves and see each other', off3.every((d) => d < 0.05), off3);
  const back = [[a3, a4], [b3, b4]].map(([p, q]) => Math.hypot(...p.at.map((v, k) => v - q.at[k])) / METRE);
  check('as the same players, where they stood', a3.who === a4.who && b3.who === b4.who && back.every((d) => d < 0.05), back);
  check('with the same in their bags', a3.bag === a4.bag && b3.bag === b4.bag, [a4.bag, a3.bag, b4.bag, b3.bag]);
  if (full) check('and on the ground', a4.ground === 1 && a3.ground === 1 && b3.ground === 1, [a4.ground, a3.ground, b3.ground]);
  check('with the doors as they were', / [1-9]\d* doors and [1-9]\d* houses from /.test(server.text), server.text.split('\n').slice(-3));
  check('and are not corrected without a pause', pages.every((p, i) => unexplained(p.log.slice(marks[i])) === 0), [a3, b3]);

  const wrong = (await Promise.all(pages.map((p) => p.evaluate('window.fang.gpu.errors')))).flat().concat(pages.flatMap((p) => p.log.filter((l) => /^(exception|error)/.test(l))));
  check('no errors in the pages', wrong.length === 0, wrong.slice(0, 3));
  check('the server still runs', server.exitCode === null, server.text);
} catch (e) {
  failed++;
  console.log(unlucky ? `     (${e.message}: once more, in another world)` : `FAIL ${e.message}`);
  for (const p of unlucky ? [] : pages) {
    const loading = await p.evaluate("document.getElementById('loading').hidden ? '' : document.getElementById('loading').textContent", 5000).catch(() => '');
    console.log(`${p.log.slice(-4).join('\n')}\n${loading}`);
  }
} finally {
  pages.forEach((p, i) => writeFileSync(`${OUT}/page-${i + 1}.txt`, p.log.join('\n')));
  writeFileSync(`${OUT}/server.txt`, servers.map((c) => c.text).join('\n'));
  for (const l of servers.flatMap((c) => c.text.split('\n')).filter((l) => l.startsWith('step '))) console.log(`     ${l}`);
  await Promise.all(pages.map((p) => p.close()));
  site.close();
  await wsl(`bash tools/server-parts.sh ${OUT} stop ${PORT} forget`).over;
  for (const c of children) if (c.exitCode === null) c.kill();
}
if (unlucky) process.exit(spawnSync(process.execPath, ['tools/check-online.mjs'], { stdio: 'inherit', windowsHide: true, env: { ...process.env, FANG_AGAIN: '1' } }).status ?? 1);
// the whole inventory window, on a server with a save of its own (the browsers above are closed: it takes the same two)
if (spawnSync(process.execPath, ['tools/check-online-window.mjs'], { stdio: 'inherit', windowsHide: true }).status !== 0) failed++;
// two in one car and a third who looks on
if (spawnSync(process.execPath, ['tools/check-online-vehicles.mjs'], { stdio: 'inherit', windowsHide: true }).status !== 0) failed++;
if (unjudged) console.log('NOT JUDGED twice: there was nothing to be found, which is chance (not a failure of the game, and not a pass)');
console.log(`${failed ? `${failed} FAILED` : unjudged ? 'NOT ALL JUDGED' : 'ALL PASS'} in ${((Date.now() - started) / 1000).toFixed(0)} s`);
process.exit(failed ? 1 : unjudged ? 3 : 0);
