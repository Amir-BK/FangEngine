// online-page - what the checks of online play in a browser share (check-online.mjs, check-online-window.mjs): a script of this checkout
// run in the distro, waiting until something is so, how a player stands from the lines of its page's log, and the inventory window driven by
// mouse and keys where its log says its things are (worldvk's onlinebag.rs, with FANG_SURVHUD_LOG=1).
import { spawn } from 'node:child_process';

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const here = () => process.cwd().replace(/\\/g, '/');
const linux = () => here().replace(/^([A-Za-z]):/, (_, d) => `/mnt/${d.toLowerCase()}`);
export const children = [];

export function watch(child) {
  child.text = '';
  for (const s of [child.stdout, child.stderr]) s.on('data', (d) => (child.text += d));
  child.over = new Promise((r) => child.on('close', r)); // (at its exit the last of what it said may still be on the way)
  children.push(child);
  return child;
}
// a script of this checkout, or a program of it, in the distro; its output as it comes
export function wsl(...args) {
  const child = spawn('wsl', ['-d', 'rattle', '-u', 'root', '--', 'bash', '-l', '-c', `cd ${linux()} && ${args.join(' ')}`], { windowsHide: true });
  return watch(child);
}
// What a program there says. (On a busy machine Windows sometimes does not reach the distro: its message then has a zero after every letter)
export async function answer(command) {
  let asked;
  for (let i = 0; i < 3; i++) {
    asked = wsl(command);
    await asked.over;
    if (!asked.text.includes('\0')) break;
    await sleep(2000);
  }
  return asked.text;
}
export async function until(what, most, f) {
  for (const end = Date.now() + most * 1000; Date.now() < end; await sleep(100)) {
    const r = await f();
    if (r) return r;
  }
  throw new Error(`waited ${most} s for ${what}`);
}

// how things stand for a player, from the last line of its log (world/worldvk/src/online.rs)
export function standing(line) {
  const m = /online: (\w+) who (\d+) at (\S+) facing (\S+) (\w+) corrected (\d+) waiting (\d+) door (\w+) hand (\S+) bag (\S+) others((?: \d+:\S+)*)(?: zombies (\d+)((?: \d+:\S+)*))? ground (\d+)/.exec(line ?? '');
  if (!m) return null;
  const others = new Map([...m[11].matchAll(/ (\d+):(\S+)/g)].map((o) => [Number(o[1]), o[2].split(',').map(Number)]));
  // the zombies that it draws: how many, and where the nearest three are
  const zombies = { count: Number(m[12] ?? 0), near: new Map([...(m[13] ?? '').matchAll(/ (\d+):(\S+)/g)].map((o) => [Number(o[1]), o[2].split(',').map(Number)])) };
  return { stage: m[1], who: Number(m[2]), at: m[3].split(',').map(Number), facing: Number(m[4]), indoors: m[5] === 'indoors', corrected: Number(m[6]), waiting: Number(m[7]), door: m[8], hand: m[9], bag: m[10], others, zombies, ground: Number(m[14]) };
}
export const last = (lines) => standing(lines.findLast((l) => /worldvk: online: \w+ who /.test(l)));

// ---- what a page shows, from the last lines of its log
export function shown(p) {
  const line = p.log.findLast((l) => l.includes('worldvk: window: bag'));
  const m = /window: bag(.*?) \| keys(.*?) \| mark (\S+) open (\d)(?: at (.+?) scroll (\S+) pointer (\S+))? \| near(.*?)((?: \| open \d+:\w+.*?)*) \| asked (\d+) done (\d+) dropped (\d+) said (\d)/.exec(line ?? '');
  if (!m) return null;
  const things = (text) => [...(text ?? '').matchAll(/ (\S+?):([a-z_0-9]+)x(\d+)( turned)?/g)].map((t) => ({ at: t[1], word: t[2], n: Number(t[3]) }));
  // the sections of the window, a garment that lies there each
  const sections = [...m[9].matchAll(/ \| open (\d+):(\w+)([^|]*)/g)].map((o) => ({ id: Number(o[1]), word: o[2], things: things(o[3]) }));
  return {
    bag: things(m[1]),
    keys: new Map([...m[2].matchAll(/ (\d):(\w+)/g)].map((k) => [k[2], Number(k[1])])),
    mark: m[3], open: m[4] === '1', spot: m[5], pointer: m[7]?.split(',').map(Number),
    near: things(m[8]).map((t) => ({ id: Number(t.at), word: t.word, n: t.n })),
    sections, looking: sections[0] ?? null, // (the first of them: the check of the window has one at most)
    asked: Number(m[10]), done: Number(m[11]), dropped: Number(m[12]), said: m[13] === '1',
  };
}
export function laid(p) {
  const m = /window: layout cell (\d+) panel (\S+)(.*)$/.exec(p.log.findLast((l) => l.includes('window: layout ')) ?? '');
  if (!m) return null;
  return { cell: Number(m[1]), panel: m[2].split(',').map(Number), at: new Map([...m[3].matchAll(/ (\S+)=(-?\d+),(-?\d+)/g)].map((a) => [a[1], [Number(a[2]), Number(a[3])]])) };
}

// The middle of a cell or a box of the window, by the name the log has for it.
export function middle(p, name) {
  const l = laid(p);
  const c = l.cell;
  const grid = /^(.*)@(\d+),(\d+)$/.exec(name);
  const base = l.at.get(grid ? `${grid[1]}@0,0` : name);
  if (!base) throw new Error(`the window has no ${name}: ${[...l.at.keys()].join(' ')}`);
  return [base[0] + Math.floor(c * (grid ? Number(grid[2]) + 0.5 : 0.5)), base[1] + Math.floor(c * (grid ? Number(grid[3]) + 0.5 : 0.5))];
}
export async function pointTo(p, [x, y]) {
  for (let i = 0; i < 4; i++) {
    const at = shown(p).pointer;
    if (at[0] === x && at[1] === y) return;
    await p.evaluate(`fang.input.move(${x - at[0]}, ${y - at[1]})`);
    await until('the pointer', 3, () => shown(p).pointer[0] === x && shown(p).pointer[1] === y).catch(() => {});
  }
  throw new Error(`the pointer is at ${shown(p).pointer}, not at ${x},${y}`);
}
// The pointer onto a box; a column that has scrolled it away is turned back by the wheel.
export async function onto(p, name) {
  for (let turns = 0; turns < 40; turns++) {
    const [x, y] = middle(p, name);
    const { panel, at } = laid(p);
    const top = panel[1];
    const high = (name.startsWith('in-') ? at.get('foot')[1] : top + panel[3]) - top;
    if (y > top && y < top + high) return pointTo(p, [x, y]);
    await pointTo(p, [x, top + Math.floor(high / 2)]);
    await p.evaluate(`fang.input.wheel(${y < top ? -120 : 120})`);
    await sleep(120);
  }
  throw new Error(`${name} cannot be scrolled to`);
}
export const button = (p, down) => p.evaluate(`fang.input.button(0, ${down})`);
// Nothing is under way any more, and the server's word has come.
export async function settled(p) {
  await sleep(250);
  await until('the server to have done what was asked', 8, () => shown(p).asked === 0);
  await sleep(350);
}
export async function click(p, name) {
  await onto(p, name);
  await button(p, true);
  await sleep(80);
  await button(p, false);
  await settled(p);
}
export async function twice(p, name) {
  await onto(p, name);
  for (let i = 0; i < 2; i++) {
    await button(p, true);
    await sleep(60);
    await button(p, false);
    await sleep(60);
  }
  await settled(p);
}
export async function drag(p, from, to, { half = false } = {}) {
  await onto(p, from);
  if (half) await p.evaluate("fang.input.keyDown('ControlLeft')");
  await button(p, true);
  await sleep(100);
  await onto(p, to);
  await sleep(100);
  await button(p, false);
  await sleep(100);
  if (half) await p.evaluate("fang.input.keyUp('ControlLeft')");
  await settled(p);
}
export async function tap(p, key) {
  await p.evaluate(`fang.input.keyDown('${key}')`);
  await sleep(110);
  await p.evaluate(`fang.input.keyUp('${key}')`);
  await settled(p);
}
export async function hold(p, key, ms) {
  await p.evaluate(`fang.input.keyDown('${key}')`);
  await sleep(ms);
  await p.evaluate(`fang.input.keyUp('${key}')`);
  await sleep(400);
}
