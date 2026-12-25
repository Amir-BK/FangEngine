// survival-needs.mjs - checks the Rust port of the needs and the items (world/survival/src/{needs,item}.rs) against the ORIGINAL
// JavaScript of ZombieGame, number for number:
//   - the tables: the rule constants, every item of the first playable (name, pickup, food, water, heal, bleeding, kind) and the food
//     weights of each context (resolveFood) for 1000 rolls each;
//   - 2000 seeded random sequences of 100 operations each: a tick of the player's needs (sprinting or not, a dt of 16 ms to 15 s),
//     a blow of damage, a bleed, eating or drinking something, a swing (the stamina cost of a weapon). After each operation the food,
//     water, health, stamina, winded and bleeding must agree.
// What is carried is NOT compared any more: single player has an inventory of our own (clothes and a grid, docs/design/inventory.md),
// so the operations of the bag (adding loot, moving, dropping, spending ammunition, the hotbar), the hand, the pockets and the stack
// sizes left the comparison on purpose. survivalcheck checks them.
//
//   node tools/golden/survival-needs.mjs [--root D:/Repositories/ZombieGame] [--tolerance 1e-9] -- <survivalcheck command...>
//     (`golden-needs` is appended: `survivalcheck golden-needs` prints only the "G" lines)
//   node tools/golden/survival-needs.mjs --file out.txt   (compare a saved output instead of running it)
//
// The original functions are called as they are: tickSurvival, tickStatuses, tickRegen, spendStamina, regenStamina, consumeItem,
// resolveFood, applyStatus. What is written here, from the places named in the comments, is only the composition of one step
// (sim/players.js updatePlayers and predictStep, the stamina part) and the damage (a stand-in for damagePlayer: hp = max(0, hp -
// amount), lastHurtAt = now), and the swing's cost test (sim/weapons.js startMelee). The random numbers are xorshift32 on both sides,
// so the sequences match.
//
// Differences on purpose (the game is not the original yet): no heat (the thirst factor is 1); no nausea (no cooking, no raw meat);
// no body or wounds (health.advanced); no endurance (AH-1); no skills, traits or rest (the multipliers are 1); no serum (healOver);
// the pistol is an item here (the original keeps it always owned, so it has no row in ITEM_TYPES and is not drawn in the sequences).
// Each is written down in docs/design/survival.md.
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame', tolerance = 1e-9, file = null, cmd = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--tolerance') tolerance = Number(argv[++i]);
  else if (argv[i] === '--file') file = argv[++i];
  else if (argv[i] === '--') { cmd = argv.slice(i + 1); break; }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (!file && !(cmd && cmd.length)) { console.error('usage: survival-needs.mjs [--root dir] [--tolerance t] (--file out.txt | -- survivalcheck command...)'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const survival = await imp('survival.js');
const foods = await imp('public/foods.js');
const stamina = await imp('public/stamina.js');
const statuses = await imp('public/status-effects.js');
const backpacks = await imp('public/backpacks.js');
const { ITEM_TYPES, tickSurvival, tickRegen, consumeItem } = survival;
const { STAMINA, spendStamina, regenStamina, canSprint, meleeCost } = stamina;
const { STATUS_TYPES, applyStatus, tickStatuses } = statuses;
const { FOODS, resolveFood, isFood } = foods;
const { POCKET_SLOTS } = backpacks; // (the original's consumeItem takes from a pocket)

let text;
if (file) text = readFileSync(file, 'utf8');
else {
  const r = spawnSync(cmd[0], [...cmd.slice(1), 'golden-needs'], { encoding: 'utf8', maxBuffer: 1 << 29 });
  if (r.status !== 0) { console.error('the command failed', r.status, r.error || r.stderr); process.exit(2); }
  text = r.stdout;
}
const lines = text.split('\n').filter((l) => l.startsWith('G '));

// ---- the same generator as survivalcheck's Rng (xorshift32; seeded by a multiply, eight steps to warm up) ----
const U32 = 4294967296;
function xnext(r) { let x = r.x | 0; x ^= x << 13; x ^= x >>> 17; x ^= x << 5; r.x = x >>> 0; return r.x; }
function rngFor(seed) {
  let x = Math.imul(0x9e3779b9 | 0, (seed + 1) | 0) >>> 0;
  if (x === 0) x = 1;
  const r = { x };
  for (let k = 0; k < 8; k++) xnext(r);
  return r;
}
const unit = (r) => xnext(r) / U32;
const below = (r, n) => Math.floor(unit(r) * n);

// ---- the ids of the Rust side, and their names in the original (the pistol has none) ----
const TYPES = ['food', 'soup', 'rationBar', 'chips', 'chocolate', 'crackers', 'apple', 'peanutButter', 'soda', 'cereal', 'mre', 'water',
  'bandage', 'medkit', 'bat', 'knife', 'hatchet', 'pistol', 'shotgun', 'rifle', 'ammo9', 'shells', 'ammo308', 'wood', 'nails', 'cloth',
  'scrapMetal', 'dirtyClothes'];
const PISTOL = 17;
const WEAPON_TYPES = new Set(['bat', 'knife', 'hatchet', 'shotgun', 'rifle']);
const AMMO_TYPES = new Set(['ammo9', 'shells', 'ammo308']);
const ITEM_DRAWS = TYPES.filter((_, id) => id !== PISTOL);   // ITEMS in survivalcheck (27 of them)
const DT_MS = [16, 17, 250, 1000, 4000, 15000];
const AMOUNTS = [1, 2, 3, 5, 8, 13, 21, 40];
const SWING = [0.5, 0.8, 1, 1.3];
const FOOD_CTX = ['general', 'shop', 'zombie'];

// ---- what the original says about an item, in the Rust row's terms ----
function rowOf(type) {
  const row = ITEM_TYPES[type];
  const food = row.nutrition ? row.nutrition.hunger : 0;
  const water = row.nutrition ? row.nutrition.thirst : (row.stat === 'thirst' ? row.restore : 0);
  const heal = row.heal ?? 0;
  const stops = row.cures && row.cures.includes('bleeding') ? 1 : 0;
  const kind = row.nutrition ? 0 : type === 'water' ? 1 : row.heal !== undefined ? 2
    : WEAPON_TYPES.has(type) ? 3 : AMMO_TYPES.has(type) ? 4 : 5;
  return { name: row.label.replace(/ /g, '_'), pickup: row.amount, food, water, heal, stops, kind };
}
const kindOf = (type) => (isFood(type) ? 1 : type === 'water' ? 2 : (type === 'bandage' || type === 'medkit') ? 3 : 0);

// ---- the player of the original (createSurvival's fields and the stamina ones of ensureStamina) ----
function newPlayer() {
  return { hunger: 100, thirst: 100, hp: 100, stamina: 100, staminaMax: 100, staminaRegenAt: 0, winded: false,
    inventory: Array(POCKET_SLOTS).fill(null), statuses: {}, deprivation: 0, regenTick: 0, lastHurtAt: undefined, moveClock: 0 };
}
// damagePlayer's effect on hp (a stand-in: no armour, no god mode)
function hurt(p, amount) {
  if (p.hp <= 0 || !(amount > 0)) return;
  p.hp = Math.max(0, p.hp - amount);
  p.lastHurtAt = p.moveClock;
}
// sim/players.js updatePlayers (starve, bleed, regen) and predictStep (the stamina of a step). Answers the damage of the step.
function tick(p, dt, wantSprint, moving, out) {
  out.starve = 0; out.bleed = 0;
  if (p.hp <= 0) return 0;
  const now = p.moveClock;
  out.starve = tickSurvival(p, dt, 1);
  if (out.starve > 0) { hurt(p, out.starve); if (p.hp <= 0) return out.starve; }
  out.bleed = tickStatuses(p, dt);
  if (out.bleed > 0) { hurt(p, out.bleed); if (p.hp <= 0) return out.starve + out.bleed; }
  tickRegen(p, dt, now);
  const sprinting = wantSprint && moving && canSprint(p);
  if (sprinting) spendStamina(p, STAMINA.sprintDrain * dt); else regenStamina(p, dt);
  p.moveClock = now + dt;
  return out.starve + out.bleed;
}
// ---- the records the two sides must agree on: each is an array of a string and numbers ----
const expected = [];
const tally = { starve: 0, bleed: 0, regen: 0, winded: 0, refused: 0, ate: 0, drank: 0, healed: 0, dead: 0 };

// constants: the original's named numbers, or the literal of the code that uses them
const constants = {
  MAX: 100, FOOD_SECONDS: 12, WATER_SECONDS: 9, STARVE_DAMAGE: 3, SPRINT_DRAIN: STAMINA.sprintDrain, STAMINA_REGEN: STAMINA.regen,
  REGEN_DELAY: STAMINA.regenDelay, WINDED_UNTIL: STAMINA.resume, SWING_COST: STAMINA.meleeCost, THIRST_BELOW: STAMINA.thirstBelow,
  THIRST_MULT: STAMINA.thirstMult, HEAL_EVERY: survival.REGEN.interval, HEAL_QUIET: survival.REGEN.quiet, REGEN_MIN: survival.REGEN.minHunger,
  BLEED_INTERVAL: STATUS_TYPES.bleeding.interval, BLEED_CLOT: STATUS_TYPES.bleeding.clot, BLEED_STACKS: STATUS_TYPES.bleeding.maxStacks,
};
for (const [name, value] of Object.entries(constants)) expected.push(['c', name, value]);
const constantNames = new Set(Object.keys(constants));

// items: every id, the pistol excepted (no row in the original)
for (let id = 0; id < TYPES.length; id++) {
  if (id === PISTOL) continue;
  const r = rowOf(TYPES[id]);
  expected.push(['i', id, r.name, r.pickup, r.food, r.water, r.heal, r.stops, r.kind]);
}

// food weights: 1000 rolls per context, from the original's resolveFood
for (let ctx = 0; ctx < 3; ctx++) {
  const r = rngFor(90000 + ctx);
  for (let k = 0; k < 1000; k++) {
    const roll = unit(r);
    const type = resolveFood(() => roll, FOOD_CTX[ctx]);
    expected.push(['f', ctx, roll, TYPES.indexOf(type)]);
  }
}

// the random sequences
const SEQS = 2000, OPS = 100;
for (let seq = 0; seq < SEQS; seq++) {
  const r = rngFor(seq);
  const p = newPlayer();
  p.hunger = unit(r) * 100;
  p.thirst = unit(r) * 100;
  p.stamina = unit(r) * 100;
  p.hp = 1 + below(r, 100);
  const out = { starve: 0, bleed: 0 };
  for (let i = 0; i < OPS; i++) {
    const pick = below(r, 100);
    const op = pick < 45 ? 0 : pick < 52 ? 1 : pick < 57 ? 2 : pick < 87 ? 3 : 4;
    const wasWinded = p.winded, hpBefore = p.hp, dead = p.hp <= 0;
    let res = 0;
    if (op === 0) {
      const dt = DT_MS[below(r, 6)] / 1000;
      const sprint = unit(r) < 0.5;
      const moving = unit(r) < 0.7;
      res = tick(p, dt, sprint, moving, out);
      if (out.starve > 0) tally.starve++;
      if (out.bleed > 0) tally.bleed++;
      if (p.hp > hpBefore) tally.regen++;
    } else if (op === 1) {
      const a = AMOUNTS[below(r, 8)];
      if (!dead) { hurt(p, a); res = 1; }
    } else if (op === 2) {
      if (!dead) { applyStatus(p, 'bleeding', 1); res = 1; }
    } else if (op === 3) {
      const type = ITEM_DRAWS[below(r, ITEM_DRAWS.length)];
      p.inventory[0] = { type, count: 1 };
      const ok = consumeItem(p, 0);
      res = ok ? kindOf(type) : 0;
      if (ok) { if (type === 'water') tally.drank++; else if (isFood(type)) tally.ate++; else tally.healed++; }
      if (!ok) tally.refused++;
    } else {
      const f = SWING[below(r, 4)];
      if (!dead) {
        const cost = meleeCost(p, true) * f;
        if (p.stamina < cost) res = 0;
        else { spendStamina(p, cost); res = 1; }
      }
    }
    if (!wasWinded && p.winded) tally.winded++;
    if (p.hp <= 0 && !dead) tally.dead++;
    const rec = ['q', seq, i, op, res, p.hunger, p.thirst, p.hp, p.stamina, p.winded ? 1 : 0,
      p.statuses.bleeding && p.statuses.bleeding.stacks > 0 ? p.statuses.bleeding.stacks : 0];
    expected.push(rec);
  }
}

// ---- the Rust side, parsed the same way ----
const got = [];
for (const l of lines) {
  const t = l.trim().split(/\s+/);
  const kind = t[1];
  if (kind === 'c') got.push(['c', t[2], Number(t[3])]);
  else if (kind === 'i') got.push(['i', Number(t[2]), t[3], ...t.slice(4).map(Number)]);
  else if (kind === 'f') got.push(['f', Number(t[2]), Number(t[3]), Number(t[4])]);
  else if (kind === 'q') got.push(['q', ...t.slice(2).map(Number)]);
  else { console.log('unknown line', l.slice(0, 80)); process.exit(2); }
}

let compared = 0, exact = 0, worst = 0, bad = 0;
const fail = (what) => { if (bad++ < 12) console.log('MISMATCH', what); };
if (got.length !== expected.length) fail(`records: port ${got.length}, original ${expected.length}`);
const n = Math.min(got.length, expected.length);
for (let k = 0; k < n; k++) {
  const a = expected[k], b = got[k];
  const where = `record ${k} (${a[0]})`;
  if (a[0] !== b[0] || a.length !== b.length) { fail(`${where}: shape`); continue; }
  for (let j = 1; j < a.length; j++) {
    if (a[0] === 'c' && j === 1) { if (a[1] !== b[1]) fail(`${where}: name ${b[1]} vs ${a[1]}`); continue; }
    if (a[0] === 'i' && j === 2) { if (a[2] !== b[2]) fail(`${where}: name ${b[2]} vs ${a[2]}`); continue; }
    const x = a[j], y = b[j];
    if (typeof x !== 'number' || typeof y !== 'number') { if (x !== y) fail(`${where} field ${j}`); continue; }
    compared++;
    const d = Math.abs(x - y);
    if (x === y) exact++;
    if (d > worst) worst = d;
    if (!(d <= tolerance)) fail(`${where} field ${j}: port ${y}, original ${x}`);
  }
}

// the lines of the constants must include every name
for (const name of constantNames) if (!got.some((g) => g[0] === 'c' && g[1] === name)) fail(`constant ${name} missing`);

// every behaviour the sequences must reach
const zero = Object.entries(tally).filter(([, v]) => v === 0).map(([k]) => k);
console.log(`records ${expected.length}: constants ${constantNames.size}, items ${TYPES.length - 1}, food rolls 3000, sequences ${SEQS} x ${OPS} operations`);
console.log(`events: ${Object.entries(tally).map(([k, v]) => `${k} ${v}`).join(', ')}`);
console.log(`numbers compared ${compared}, bit-identical ${exact}, largest difference ${worst}, tolerance ${tolerance}`);
if (zero.length) { console.log(`no event of: ${zero.join(', ')}`); bad++; }
console.log(bad ? `FAIL (${bad} mismatches or missing events)` : 'PASS');
process.exit(bad ? 1 : 0);
