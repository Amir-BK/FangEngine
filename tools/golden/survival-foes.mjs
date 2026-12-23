// survival-foes.mjs - checks the Rust port of ZombieGame's zombie senses, minds and tables (world/survival/src/senses.rs, foe.rs)
// against the ORIGINAL JavaScript (senses.js, public/enemy-types.js, public/zombie-attack.js, population.js, public/macro-biome.js,
// public/structure-attack.js, public/damage-stage.js, public/door-reach.js, public/vehicles.js, sim/vehicles.js, sim/bodies.js, sim/knockdown.js).
//
//   node tools/golden/survival-foes.mjs [--root D:/Repositories/ZombieGame] --compare FILE     FILE: what `survivalcheck golden` prints
//
// Every line of FILE carries its inputs and the Rust answer; the answer is worked out again from the inputs by the original and the two
// are compared. The lives of a zombie are replayed step by step through updateZombieSenses with the Rust's dice. One difference is on
// purpose (senses.rs): the undisturbed stand 1.5 to 4 s and stroll 3 to 7 (the original: 3 to 7 and 1.5 to 3); after each step of the
// original the times it has just drawn are remapped from the same dice. Numbers must agree
// exactly, but for a zombie's place after many steps (0.01 units: the Rust takes a stroll's direction with single precision).
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame', file = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--compare') file = argv[++i];
  else if (argv[i] === '--help') { console.log('usage: survival-foes.mjs [--root dir] --compare FILE'); process.exit(0); }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (!file) { console.error('usage: survival-foes.mjs [--root dir] --compare FILE'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const senses = await imp('senses.js');
const { ENEMY_TYPES, liveKind } = await imp('public/enemy-types.js');
const attack = await imp('public/zombie-attack.js');
const population = await imp('population.js');
const { BIOME_RULES } = await imp('public/macro-biome.js');
const { zombieImpactDamage, CAR_RULES } = await imp('public/vehicles.js');
const { carThrow } = await imp('sim/vehicles.js');
const { BODIES } = await imp('sim/bodies.js');
const structure = await imp('public/structure-attack.js');
const { GENERATED_DOOR_HP } = await imp('public/damage-stage.js');
const { DOOR_RANGE } = await imp('public/door-reach.js');
const { KNOCKDOWN } = await imp('sim/knockdown.js');

const BIOMES = ['temperate', 'desert', 'swamp'];
const HABITATS = ['wild', 'isolated', 'fringe', 'dense'];
// nothing stands in this world: walls are the check binary's business
const emptyWorld = () => ({ obstacles: [], buildings: [], senseScale: 1 });

let lines = 0, bad = 0, first = null;
const counts = new Map();
const num = Number, flag = (s) => s === 'true';
function check(tag, ok, line, got) {
  counts.set(tag, (counts.get(tag) ?? 0) + 1);
  if (!ok) { bad++; first ??= `${line}\n      the original says: ${got}`; }
}
const same = (tag, words, rust, js, line) => check(tag, rust.length === js.length && rust.every((v, i) => String(v) === String(js[i])), line, js.join(' '));
const zombie = (kind) => ENEMY_TYPES[kind];

let life = null, basher = null;
for (const line of readFileSync(file, 'utf8').split('\n')) {
  const w = line.trim().split(' ');
  if (w[0] !== 'G') continue;
  lines++;
  const tag = w[1], a = w.slice(2);
  if (tag === 'kind') {
    const k = a[0], t = zombie(k), r = attack.ZOMBIE_ATTACK[k];
    same(tag, a, a.slice(1), [t.hp, t.bulletFactor ?? 1, t.radius, t.scale, t.damage, t.speed, t.speedVariation, t.statuses.bleeding,
      r.startRange, r.windup, r.lungeDistance, r.lungeTime, r.hitDelay, r.recoverHit, r.recoverMiss, r.interruptible], line);
  } else if (tag === 'attack') {
    same(tag, a, a, [attack.ZOMBIE_ATTACK_DEFAULTS.biteGap, attack.ZOMBIE_ATTACK_DEFAULTS.interruptDelay], line);
  } else if (tag === 'habitats') {
    same(tag, a, a, HABITATS.map((h) => population.HABITAT_BASE[h]), line);
  } else if (tag === 'people') {
    same(tag, a, a, [population.INDOOR_SHARE, population.BUILDING_OCCUPIED_CHANCE, 600, BODIES.cap, BODIES.lifeSeconds], line);
  } else if (tag === 'carrules') {
    check(tag, num(a[0]) === CAR_RULES.minHitSpeed && Math.abs(num(a[1]) - CAR_RULES.zombieDamagePerSpeed) < 1e-12 && num(a[2]) === CAR_RULES.hitCooldown
      && num(a[3]) === KNOCKDOWN.downSeconds && num(a[4]) === KNOCKDOWN.getUpSeconds, line, JSON.stringify([CAR_RULES.minHitSpeed, CAR_RULES.hitCooldown, KNOCKDOWN]));
  } else if (tag === 'doors') {
    same(tag, a, a, [GENERATED_DOOR_HP, DOOR_RANGE, structure.BLOCKED_DELAY, structure.BLOCKED_GRACE, senses.HUNT.keepRange], line);
  } else if (tag === 'basher') {
    basher = { kind: a[0] };
  } else if (tag === 'bash') {
    same(tag, a, [a[2]], [structure.stepStructureAttack(basher, a[1] === 'true' ? { id: 1, kind: 'door' } : null, num(a[0]), 1 / 60)], line);
  } else if (tag === 'noises') {
    // the footstep radii are written out in sim/players.js, not exported
    same(tag, a, a, [senses.HUNT.memory, 0.65, 25, 110, 160, 0.6], line);
  } else if (tag === 'scale') {
    const scale = BIOME_RULES[BIOMES[num(a[0])]].zombieScale;
    same(tag, a, [a[2]], [num(a[1]) === 0 ? scale.wilderness : scale.town], line);
  } else if (tag === 'roll') {
    same(tag, a, [a[1]], [population.rollZombieKind(() => num(a[0]), false)], line);
  } else if (tag === 'count') {
    const scale = BIOME_RULES[BIOMES[num(a[1])]].zombieScale;
    const base = population.HABITAT_BASE[HABITATS[num(a[0])]] * (num(a[0]) === 0 ? scale.wilderness : scale.town);
    same(tag, a, [a[3]], [population.chunkZombieTarget(base, 1, null, 0, () => num(a[2]))], line);
  } else if (tag === 'car') {
    const v = num(a[0]);
    check(tag, Math.abs(num(a[1]) - zombieImpactDamage(v)) < 1e-9 && Math.abs(num(a[2]) - carThrow(Math.abs(v))) < 1e-9, line, `${zombieImpactDamage(v)} ${carThrow(Math.abs(v))}`);
  } else if (tag === 'see') {
    const [dx, dy, fx, fy] = a.slice(0, 4).map(num);
    const world = { ...emptyWorld(), senseScale: num(a[5]) };
    const js = senses.canSeePlayer(world, { x: 0, y: 0, angle: Math.atan2(fy, fx), kind: 'walker' }, { x: dx, y: dy, hp: 100, sneaking: flag(a[4]) });
    check(tag, js === flag(a[6]), line, js);
  } else if (tag === 'hear') {
    const d = num(a[0]);
    const js = senses.noiseHeard(d * d, num(a[1]), 1, () => flag(a[2]));
    check(tag, js === flag(a[3]), line, js);
  } else if (tag === 'life') {
    const start = num(a[1]);
    life = { time: 0, noise: 0, world: emptyWorld(), z: { x: 0, y: 0, angle: 0, kind: 'walker', speed: 75, state: 'idle', stateUntil: 1.5 + start * 2.5 }, broken: false };
  } else if (tag === 'step') {
    if (life.broken) continue;
    const [px, py] = [num(a[0]), num(a[1])];
    const [nx, ny, nr, roll1, roll2] = a.slice(4, 9).map(num);
    life.time += 0.125;
    const dice = [roll1, roll2];
    const noises = nr > 0 ? [{ id: ++life.noise, x: nx, y: ny, radius: nr, expiresAt: life.time + 0.01 }] : [];
    const player = { id: 'p', x: px, y: py, hp: flag(a[2]) ? 100 : 0, sneaking: flag(a[3]) };
    const stood = life.z.stateUntil, strolled = life.z.wanderUntil;
    const move = senses.updateZombieSenses(life.world, life.z, [player], noises, life.time, 0.125, () => dice.shift());
    // ours stand and stroll for other times than the original, from the same dice
    if (life.z.stateUntil !== stood) life.z.stateUntil = life.time + 1.5 + ((life.z.stateUntil - life.time - 3) / 4) * 2.5;
    if (life.z.wanderUntil !== strolled && life.z.wanderUntil) life.z.wanderUntil = life.time + 3 + ((life.z.wanderUntil - life.time - 1.5) / 1.5) * 4;
    life.z.x += move.dx;
    life.z.y += move.dy;
    const mind = life.z.hunt ? 'hunt' : life.z.state;
    const ok = mind === a[9] && Math.abs(life.z.x - num(a[10])) < 0.01 && Math.abs(life.z.y - num(a[11])) < 0.01;
    check(tag, ok, line, `${mind} ${life.z.x} ${life.z.y}`);
    if (!ok) life.broken = true;   // the rest of this life would only repeat it
  } else {
    check(tag, false, line, 'an unknown line');
  }
}

console.log([...counts].map(([k, v]) => `${k} ${v}`).join(', '));
if (!lines) { console.log('FAIL: no G lines in the file'); process.exit(1); }
if (bad) { console.log(`FAIL: ${bad} of ${lines} differ; the first:\n      ${first}`); process.exit(1); }
console.log(`PASS: ${lines} cases agree with the original`);
