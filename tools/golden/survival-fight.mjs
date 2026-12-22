// survival-fight.mjs - checks the Rust weapon rules (examples/survival/src/weapon.rs) against the ORIGINAL JavaScript:
// public/weapons.js (the table, pellet angles), recoil.js, vertical-aim.js (head band), stamina.js (swing cost), sim/weapons.js
// (stepBullet: which zombie a bullet meets, head or body, what it does, how far it pushes), public/enemy-types.js (the vest).
//
//   node tools/golden/survival-fight.mjs --compare FILE [--root D:/Repositories/ZombieGame]
// FILE is the output of `survivalcheck golden-fight`; its lines that begin with "G " are the port's facts, numbers in millionths.
// Every fact is recomputed with the original from the same inputs. Exit 0: all agree.
// Differences on purpose, not compared here: a gun fires from an empty magazine (the original's new gun is loaded), the moving
// and from-the-hip spread of the port, and the recoil's clock starting when the gun is ready again (docs/design/survival.md).
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame', file = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--compare') file = argv[++i];
  else if (argv[i] === '--help') { console.log('usage: survival-fight.mjs --compare FILE [--root dir]'); process.exit(0); }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (file === null) { console.error('usage: survival-fight.mjs --compare FILE [--root dir]'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const { WEAPONS, pelletAngles } = await imp('public/weapons.js');
const recoil = await imp('public/recoil.js');
const aim = await imp('public/vertical-aim.js');
const { STAMINA } = await imp('public/stamina.js');
const { ENEMY_TYPES } = await imp('public/enemy-types.js');
const sim = await imp('sim/weapons.js');
const { RULES } = await imp('sim/rules.js');

// the port's weapon numbers in the original's names, and its kinds
const KEYS = ['unarmed', 'bat', 'knife', 'hatchet', 'pistol', 'shotgun', 'rifle'];
const KINDS = ['walker', 'feral', 'police', 'soldier', 'brute'];
const AMMO = { pistol: 'ammo9', shotgun: 'shells', rifle: 'ammo308' };

let checked = 0, failed = 0;
const counts = {};
function same(what, got, want, slack = 2e-6) {
  checked++;
  if (Math.abs(got - want) <= slack) return;
  if (failed++ < 12) console.log(`DIFFERENT ${what}: port ${got}, original ${want}`);
}

// One trigger pull's worth of the original's bullet, stepped as hitscan() steps it. Answers [index, zone, damage, push].
function originalShot(key, px, py, sx, sy, h0, angle, slope, zombies) {
  const weapon = WEAPONS[key];
  const list = zombies.map((z, i) => ({ id: i, x: z.x, y: z.y, kind: z.kind, radius: ENEMY_TYPES[z.kind].radius, hp: 100, floor: 0 }));
  const player = { id: 'p', x: px, y: py, floor: 0, angle, weapon: key };
  const game = {
    zombies: new Map(list.map(z => [z.id, z])), players: new Map([['p', player]]), world: { infinite: false, obstacles: [], size: 1e9 },
    bullets: new Map(), config: {}, kills: 0, time: 0, serial: 0, event() {}, awardXp() {}, random: () => 0.999
  };
  const b = { id: 'b1', owner: 'p', shot: 1, weapon: key, x: sx, y: sy, ox: sx, oy: sy, angle, damage: weapon.damage, life: weapon.life, floor: 0, pitch: Math.atan(slope), h0, sx, sy };
  const before = list.map(z => ({ x: z.x, y: z.y }));
  for (let tick = 0; tick < 200; tick++) {
    if (sim.stepBullet(game, b, 1 / RULES.tickRate, false)) break;
  }
  for (let i = 0; i < list.length; i++) {
    const z = list[i];
    if (z.hp === 100) continue;
    const done = 100 - z.hp;
    const head = Math.abs(done - weapon.damage * aim.HEADSHOT_MULT) < 1e-9;
    return [i, head ? 2 : 3, done, Math.hypot(z.x - before[i].x, z.y - before[i].y)];
  }
  return [-1, -1, 0, 0];
}

const lines = readFileSync(file, 'utf8').split('\n').map(l => l.trim()).filter(l => l.startsWith('G '));
let knock = 0, knockBrute = 0;
for (const line of lines) {
  const [, fact, ...words] = line.split(/\s+/);
  const n = words.map(Number);
  const v = n.map(x => x / 1e6);
  counts[fact] = (counts[fact] ?? 0) + 1;
  if (fact === 'const') {
    const [meleeCost, speed, headshot, figure, band, eye, fromReach, fromTop, base, step, max, recover, grace, pbReach, playerRadius, push, pushBrute] = v;
    same('melee stamina', meleeCost, STAMINA.meleeCost);
    same('bullet speed', speed, RULES.bulletSpeed);
    same('headshot', headshot, aim.HEADSHOT_MULT);
    same('figure height', figure, aim.FIGURE_HEIGHT);
    same('head band', band, aim.HEAD_BAND);
    same('eye height', eye, aim.EYE_HEIGHT);
    same('aim from reach', fromReach, aim.AIM_FROM_REACH);
    same('aim from top', fromTop, aim.AIM_FROM_TOP);
    same('bloom base', base, recoil.RECOIL.base);
    same('bloom step', step, recoil.RECOIL.step);
    same('bloom max', max, recoil.RECOIL.max);
    same('bloom recover', recover, recoil.RECOIL.recover);
    same('bloom grace', grace, recoil.RECOIL.grace);
    same('point blank reach', pbReach, sim.POINT_BLANK.reach);
    same('player radius', playerRadius, RULES.playerRadius);
    knock = push; knockBrute = pushBrute;
  } else if (fact === 'melee') {
    const w = WEAPONS[KEYS[n[0]]];
    const [, damage, reach, arc, cooldown, stamina, stagger, push] = v;
    for (const [name, got, want] of [['damage', damage, w.damage], ['reach', reach, w.reach], ['arc', arc, w.arc], ['cooldown', cooldown, w.cooldown], ['stamina', stamina, w.stamina], ['stagger', stagger, w.stagger], ['push', push, w.push]]) same(`${KEYS[n[0]]} ${name}`, got, want);
  } else if (fact === 'gun') {
    const key = KEYS[n[0]], w = WEAPONS[key];
    for (const [name, got, want] of [['damage', v[1], w.damage], ['life', v[2], w.life], ['cooldown', v[3], w.cooldown], ['magazine', n[4], w.magazine], ['reload', v[5], w.reloadSeconds], ['pellets', n[6], w.pellets], ['spread', v[7], w.spread], ['hip spread', v[8], w.hipSpread ?? 0], ['noise', v[9], w.noise]]) same(`${key} ${name}`, got, want);
    if (w.ammo !== AMMO[key]) same(`${key} ammunition`, 0, 1);
  } else if (fact === 'pellet') {
    const w = WEAPONS[KEYS[n[0]]];
    same(`${KEYS[n[0]]} pellet ${n[1]}`, v[2], pelletAngles(w, 0)[n[1]]);
  } else if (fact === 'bloom') {
    const [bloom, idle, kept, next] = v;
    same('bloom recovered', kept, recoil.bloomRecovered(bloom, idle), 3e-6);
    same('bloom after shot', next, recoil.bloomAfterShot(kept), 3e-6);
  } else if (fact === 'zone') {
    const kind = KINDS[n[0]], zone = aim.hitZone(kind, n[1] / 1e6);
    same(`zone of ${kind} at ${n[1] / 1e6}`, n[2], { under: 0, over: 1, head: 2, body: 3 }[zone], 0);
  } else if (fact === 'seg') {
    same('segment distance', v[6], sim.segmentDistance(v[0], v[1], v[2], v[3], v[4], v[5]), 1e-4);
  } else if (fact === 'shot') {
    const key = KEYS[n[0]];
    const [px, py, sx, sy, h0, angle, slope] = v.slice(1, 8);
    const at = n[8], zone = n[9], count = n[11];
    const zombies = [];
    for (let k = 0; k < count; k++) zombies.push({ kind: KINDS[n[12 + k * 3]], x: v[13 + k * 3], y: v[14 + k * 3] });
    const [i, z, done, pushed] = originalShot(key, px, py, sx, sy, h0, angle, slope, zombies);
    same(`case ${n[10]} (${key}) which zombie`, at, i, 0);
    same(`case ${n[10]} (${key}) head or body`, zone, z, 0);
    counts[at < 0 ? 'missed' : zone === 2 ? 'head hits' : 'body hits'] = (counts[at < 0 ? 'missed' : zone === 2 ? 'head hits' : 'body hits'] ?? 0) + 1;
    if (at >= 0 && i === at) {
      const kind = zombies[at].kind;
      const factor = zone === 2 ? aim.HEADSHOT_MULT : (ENEMY_TYPES[kind].bulletFactor ?? 1);
      same(`case ${n[10]} damage`, WEAPONS[key].damage * factor, done);
      same(`case ${n[10]} push`, kind === 'brute' ? knockBrute : knock, pushed, 1e-6);
    }
  } else {
    same(`unknown fact ${fact}`, 0, 1);
  }
}
if (!counts.const || !counts.gun || !counts.melee || !counts.shot) { console.log('FAIL: the dump is missing facts'); process.exit(1); }
console.log(Object.entries(counts).map(([k, c]) => `${k} ${c}`).join(', '));
console.log(failed ? `FAIL: ${failed} of ${checked} comparisons differ` : `identical: ${checked} comparisons`);
process.exit(failed ? 1 : 0);
