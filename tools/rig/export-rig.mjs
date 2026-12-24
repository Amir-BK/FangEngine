#!/usr/bin/env node
// export-rig.mjs - reads Quaternius' "Universal Animation Library (Standard)" glTF binary (CC0 1.0) and writes the small
// Rust source file world/worldlib/src/rigdata.rs: ~22 body bones (fingers dropped) with their rest pose, and a few clips
// resampled at a fixed rate as local rotations per bone per frame plus the hips translation.
//
// Usage: node tools/rig/export-rig.mjs [path/to/AnimationLibrary_Godot_Standard.glb] [--out file.rs] [--quiet]
//   the GLB defaults to build/rig-candidates/ual/Animation Library[Standard]/Godot/AnimationLibrary_Godot_Standard.glb
//   no dependencies; the output is deterministic (same input -> same bytes).
//
// The generated file is committed (the data is CC0). The GLB itself is not (see world/world/RIG-LICENSE.txt).
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '..', '..');
// build/ is git-ignored: put the pack there (or pass the path). Download: https://quaternius.com (Universal Animation Library, Standard).
const DEFAULT_GLB = path.join(root, 'build', 'rig-candidates', 'ual', 'Animation Library[Standard]', 'Godot', 'AnimationLibrary_Godot_Standard.glb');
const DEFAULT_OUT = path.join(root, 'world', 'worldlib', 'src', 'rigdata.rs');

// ---------------------------------------------------------------------------------------------------- configuration

// The clips to export: [name in the GLB, name in the generated file, 'once' for one that is played through and not looped: it keeps its
// last frame]. New ones go at the end: the first four keep their numbers and their data, and with them every picture made of them.
// 'afloat': it loops, but no foot is planted (in the water, on a seat), so there is no ground speed or stride to measure: both are written as 0.
const CLIPS = [
  ['Idle_Loop', 'IDLE'],
  ['Walk_Loop', 'WALK'],
  ['Jog_Fwd_Loop', 'JOG'],
  ['Sprint_Loop', 'SPRINT'],
  ['Crouch_Idle_Loop', 'CROUCH_IDLE'],
  ['Crouch_Fwd_Loop', 'CROUCH_WALK'],
  ['Punch_Jab', 'JAB', 'once'],
  ['Punch_Cross', 'CROSS', 'once'],
  ['Sword_Attack', 'SWING', 'once'],
  ['Hit_Chest', 'HIT_CHEST', 'once'],
  ['Hit_Head', 'HIT_HEAD', 'once'],
  ['Death01', 'DEATH', 'once'],
  ['PickUp_Table', 'PICK_UP', 'once'],
  ['Interact', 'INTERACT', 'once'],
  ['Swim_Idle_Loop', 'SWIM_IDLE', 'afloat'],
  ['Swim_Fwd_Loop', 'SWIM', 'afloat'],
  ['Sitting_Idle_Loop', 'SIT', 'afloat'], // these two are for the boats
  ['Driving_Loop', 'DRIVE', 'afloat'],
];
const FPS = 30; // resampling rate (the library is authored at 30 fps, so this loses nothing)

// The bones to keep, parent before child: [GLB node name, role name (the names the body generator asks for)].
// Every dropped bone (the fingers) is a leaf, and `root` (parent of the hips) is the identity, so no reparenting is needed.
const BONES = [
  ['DEF-hips', 'Hips'],
  ['DEF-spine.001', 'Spine'],
  ['DEF-spine.002', 'Spine1'],
  ['DEF-spine.003', 'Spine2'],
  ['DEF-neck', 'Neck'],
  ['DEF-head', 'Head'],
  ['DEF-shoulder.L', 'LeftShoulder'],
  ['DEF-upper_arm.L', 'LeftArm'],
  ['DEF-forearm.L', 'LeftForeArm'],
  ['DEF-hand.L', 'LeftHand'],
  ['DEF-shoulder.R', 'RightShoulder'],
  ['DEF-upper_arm.R', 'RightArm'],
  ['DEF-forearm.R', 'RightForeArm'],
  ['DEF-hand.R', 'RightHand'],
  ['DEF-thigh.L', 'LeftUpLeg'],
  ['DEF-shin.L', 'LeftLeg'],
  ['DEF-foot.L', 'LeftFoot'],
  ['DEF-toe.L', 'LeftToeBase'],
  ['DEF-thigh.R', 'RightUpLeg'],
  ['DEF-shin.R', 'RightLeg'],
  ['DEF-foot.R', 'RightFoot'],
  ['DEF-toe.R', 'RightToeBase'],
];
const ROOT_NODE = 'root'; // dropped; must be the identity and unanimated
const FOOT_ROLE = ['LeftFoot', 'RightFoot']; // for the gait measurements below
const DECIMALS = 4;
const TOL_STATIC = 1e-3; // metres: how far a non-hips translation may move from rest before the export refuses

// ---------------------------------------------------------------------------------------------------- args
const argv = process.argv.slice(2);
let glbPath = DEFAULT_GLB;
let outPath = DEFAULT_OUT;
let quiet = false;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--out') outPath = path.resolve(argv[++i]);
  else if (argv[i] === '--quiet') quiet = true;
  else glbPath = argv[i];
}
const say = (...a) => { if (!quiet) console.error(...a); };

// ---------------------------------------------------------------------------------------------------- GLB parsing
const file = readFileSync(glbPath);
if (file.toString('latin1', 0, 4) !== 'glTF') throw new Error('not a GLB file');
const jsonLen = file.readUInt32LE(12);
if (file.toString('latin1', 16, 20) !== 'JSON') throw new Error('first chunk is not JSON');
const gltf = JSON.parse(file.toString('utf8', 20, 20 + jsonLen));
const binStart = 20 + jsonLen;
if (file.toString('latin1', binStart + 4, binStart + 8) !== 'BIN\0') throw new Error('second chunk is not BIN');
const bin = file.subarray(binStart + 8, binStart + 8 + file.readUInt32LE(binStart));

const NCOMP = { SCALAR: 1, VEC3: 3, VEC4: 4 };
function readAccessor(ai) {
  const a = gltf.accessors[ai];
  if (a.sparse) throw new Error('sparse accessors are not supported');
  if (a.componentType !== 5126) throw new Error('only float accessors are supported');
  const bv = gltf.bufferViews[a.bufferView];
  const n = NCOMP[a.type];
  const stride = bv.byteStride || n * 4;
  const base = (bv.byteOffset || 0) + (a.byteOffset || 0);
  const out = new Float64Array(a.count * n);
  for (let i = 0; i < a.count; i++) {
    for (let k = 0; k < n; k++) out[i * n + k] = bin.readFloatLE(base + i * stride + k * 4);
  }
  return out;
}

const nodes = gltf.nodes;
const parentOf = new Array(nodes.length).fill(-1);
nodes.forEach((n, i) => (n.children || []).forEach((c) => { parentOf[c] = i; }));
const nodeByName = new Map(nodes.map((n, i) => [n.name, i]));
const skinJoints = new Set(gltf.skins[0].joints);

// ---------------------------------------------------------------------------------------------------- small quaternion / vector helpers
const qmul = (a, b) => [
  a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
  a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
  a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
  a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
];
const qdot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
const qnorm = (q) => { const l = Math.hypot(q[0], q[1], q[2], q[3]); return [q[0] / l, q[1] / l, q[2] / l, q[3] / l]; };
const qneg = (q) => [-q[0], -q[1], -q[2], -q[3]];
const qrot = (q, v) => {
  const t = [2 * (q[1] * v[2] - q[2] * v[1]), 2 * (q[2] * v[0] - q[0] * v[2]), 2 * (q[0] * v[1] - q[1] * v[0])];
  return [
    v[0] + q[3] * t[0] + (q[1] * t[2] - q[2] * t[1]),
    v[1] + q[3] * t[1] + (q[2] * t[0] - q[0] * t[2]),
    v[2] + q[3] * t[2] + (q[0] * t[1] - q[1] * t[0]),
  ];
};
function nlerp(a, b, t) {
  const s = qdot(a, b) < 0 ? -1 : 1;
  return qnorm([0, 1, 2, 3].map((k) => a[k] * (1 - t) + b[k] * s * t));
}

// ---------------------------------------------------------------------------------------------------- skeleton
// `root` (the parent of the hips) and the nodes above it carry the Blender Z-up -> glTF Y-up rotation (a quarter turn about X).
// They are dropped, so their composite transform (rotation + translation, no scale) is baked into the hips: the hips'
// rest pose and every animated hips rotation / translation are expressed in the Y-up model space.
let ancQ = [0, 0, 0, 1], ancT = [0, 0, 0];
const chainNames = new Set();
{
  const i = nodeByName.get(BONES[0][0]);
  const hipsParent = parentOf[i];
  if (nodes[hipsParent].name !== ROOT_NODE) throw new Error(`the hips' parent is ${nodes[hipsParent].name}, expected ${ROOT_NODE}`);
  const chain = [];
  for (let p = hipsParent; p >= 0; p = parentOf[p]) chain.unshift(nodes[p]); // outermost first
  for (const n of chain) {
    chainNames.add(n.name);
    const t = n.translation || [0, 0, 0], q = qnorm(n.rotation || [0, 0, 0, 1]), s = n.scale || [1, 1, 1];
    if (!s.every((v) => Math.abs(v - 1) < 1e-6)) throw new Error(`ancestor ${n.name} of the hips is scaled`);
    say(`ancestor ${n.name}: t=${t} q=${q}`);
    const r = qrot(ancQ, t);
    ancT = [ancT[0] + r[0], ancT[1] + r[1], ancT[2] + r[2]];
    ancQ = qmul(ancQ, q);
  }
  say(`baked into the hips: q=${ancQ.map((v) => v.toFixed(4))} t=${ancT.map((v) => v.toFixed(4))}`);
}
const bakeQ = (q) => qnorm(qmul(ancQ, q));
const bakeP = (p) => { const r = qrot(ancQ, p); return [r[0] + ancT[0], r[1] + ancT[1], r[2] + ancT[2]]; };
const boneNode = BONES.map(([glb]) => {
  const i = nodeByName.get(glb);
  if (i === undefined) throw new Error(`no node ${glb}`);
  if (!skinJoints.has(i)) throw new Error(`${glb} is not a skin joint`);
  return i;
});
const nodeBone = new Map(boneNode.map((n, b) => [n, b]));
const parents = boneNode.map((n) => (nodeBone.has(parentOf[n]) ? nodeBone.get(parentOf[n]) : -1));
parents.forEach((p, b) => { if (p >= b) throw new Error(`bone ${b} must come after its parent`); });
if (parents.filter((p) => p < 0).length !== 1 || parents[0] !== -1) throw new Error('exactly the hips must be the root bone');
// every skin joint we drop must be a leaf or the root (so nothing is left hanging)
for (const j of skinJoints) {
  if (nodeBone.has(j) || nodes[j].name === ROOT_NODE) continue;
  if ((nodes[j].children || []).some((c) => nodeBone.has(c))) throw new Error(`dropped joint ${nodes[j].name} has a kept child`);
}
for (const n of boneNode) {
  const s = nodes[n].scale || [1, 1, 1];
  if (s.some((v) => Math.abs(v - 1) > 1e-6)) throw new Error(`bone ${nodes[n].name} has a rest scale`);
}
const restPos = boneNode.map((n) => nodes[n].translation || [0, 0, 0]);
const restRot = boneNode.map((n) => qnorm(nodes[n].rotation || [0, 0, 0, 1]));
restPos[0] = bakeP(restPos[0]);
restRot[0] = bakeQ(restRot[0]);
say(`${BONES.length} bones kept of ${skinJoints.size} joints`);

// ---------------------------------------------------------------------------------------------------- clips
function sampleChannel(times, values, n, interp, t) {
  // linear / step sampling of one channel at time t (clamped); values has n components per key
  const last = times.length - 1;
  if (t <= times[0]) return Array.from(values.subarray(0, n));
  if (t >= times[last]) return Array.from(values.subarray(last * n, last * n + n));
  let k = 0;
  while (times[k + 1] < t) k++;
  const a = Array.from(values.subarray(k * n, k * n + n));
  const b = Array.from(values.subarray((k + 1) * n, (k + 1) * n + n));
  if (interp === 'STEP') return a;
  const u = (t - times[k]) / (times[k + 1] - times[k]);
  return n === 4 ? nlerp(a, b, u) : a.map((v, i) => v + (b[i] - v) * u);
}

const clipData = [];
for (const [glbName, outName, kind] of CLIPS) {
  const once = kind === 'once';
  const anim = gltf.animations.find((a) => a.name === glbName);
  if (!anim) throw new Error(`no animation ${glbName}`);
  let duration = 0;
  const chan = new Map(); // `${boneIndex}/${path}` -> { times, values, interp }
  for (const c of anim.channels) {
    const s = anim.samplers[c.sampler];
    if (s.interpolation === 'CUBICSPLINE') throw new Error(`${glbName}: CUBICSPLINE is not supported`);
    const times = readAccessor(s.input);
    duration = Math.max(duration, times[times.length - 1]);
    const b = nodeBone.get(c.target.node);
    const nm = nodes[c.target.node].name;
    const values = readAccessor(s.output);
    if (b === undefined) {
      // a dropped node: it must not animate (root) or must be a finger (ignored)
      if (chainNames.has(nm)) {
        const rn = nodes[c.target.node];
        const rest = c.target.path === 'rotation' ? (rn.rotation || [0, 0, 0, 1]) : c.target.path === 'scale' ? (rn.scale || [1, 1, 1]) : (rn.translation || [0, 0, 0]);
        const n = rest.length;
        for (let i = 0; i < values.length; i += n) {
          const v = Array.from(values.subarray(i, i + n));
          const sgn = n === 4 && qdot(v, rest) < 0 ? -1 : 1;
          for (let k = 0; k < n; k++) if (Math.abs(sgn * v[k] - rest[k]) > 1e-4) throw new Error(`${glbName}: ${nm} ${c.target.path} is animated`);
        }
      }
      continue;
    }
    chan.set(`${b}/${c.target.path}`, { times, values, interp: s.interpolation || 'LINEAR' });
  }
  const frames = Math.round(duration * FPS) + (once ? 1 : 0);
  if (Math.abs(duration * FPS - Math.round(duration * FPS)) > 0.02) say(`${glbName}: duration ${duration} s is not a whole number of ${FPS} fps frames`);
  // key times on the fps grid?
  let offGrid = 0;
  for (const ch of chan.values()) for (const t of ch.times) if (Math.abs(t * FPS - Math.round(t * FPS)) > 0.02) offGrid++;
  // check translation / scale of the non-hips bones against rest
  let maxStaticDev = 0, maxScaleDev = 0;
  for (const [key, ch] of chan) {
    const [bs, p] = key.split('/');
    const b = Number(bs);
    if (p === 'translation' && b !== 0) {
      for (let i = 0; i < ch.values.length; i += 3) for (let k = 0; k < 3; k++) maxStaticDev = Math.max(maxStaticDev, Math.abs(ch.values[i + k] - restPos[b][k]));
    }
    if (p === 'scale') for (let i = 0; i < ch.values.length; i++) maxScaleDev = Math.max(maxScaleDev, Math.abs(ch.values[i] - 1));
  }
  if (maxStaticDev > TOL_STATIC) throw new Error(`${glbName}: a non-hips translation moves ${maxStaticDev} m from rest`);
  if (maxScaleDev > 1e-4) throw new Error(`${glbName}: a bone is scaled by up to ${maxScaleDev}`);
  // does the last key repeat the first (a closed loop stored with a duplicate end frame)?
  let loopGap = 0;
  for (const [key, ch] of chan) {
    if (!key.endsWith('/rotation')) continue;
    const n = ch.times.length;
    const a = Array.from(ch.values.subarray(0, 4)), z = Array.from(ch.values.subarray((n - 1) * 4, n * 4));
    loopGap = Math.max(loopGap, 1 - Math.abs(qdot(a, z)));
  }
  say(`${glbName}: ${duration.toFixed(4)} s -> ${frames} frames; off-grid keys ${offGrid}; static translation dev ${maxStaticDev.toExponential(1)}; last-vs-first rotation gap ${loopGap.toExponential(1)}`);
  if (loopGap > 1e-4 && !once) say(`  warning: the last key does not repeat the first; the loop may hitch`);

  // resample frames 0 .. frames-1 (the repeated end frame of a closed loop is dropped)
  const rot = []; // [frame][bone] -> quat
  const hips = [];
  for (let f = 0; f < frames; f++) {
    const t = f / FPS;
    const row = [];
    for (let b = 0; b < BONES.length; b++) {
      const ch = chan.get(`${b}/rotation`);
      const q = ch ? sampleChannel(ch.times, ch.values, 4, ch.interp, t) : restRot[b].slice();
      row.push(b === 0 && ch ? bakeQ(q) : q);
    }
    rot.push(row);
    const hc = chan.get('0/translation');
    hips.push(hc ? bakeP(sampleChannel(hc.times, hc.values, 3, hc.interp, t)) : restPos[0].slice());
  }
  // keep every bone's quaternion in one hemisphere: continuous from frame to frame and over the loop wrap
  for (let b = 0; b < BONES.length; b++) {
    // pick the sign of frame 0 closest to the rest rotation, then flip each next frame towards the previous one
    if (qdot(rot[0][b], restRot[b]) < 0) rot[0][b] = qneg(rot[0][b]);
    for (let f = 1; f < frames; f++) if (qdot(rot[f][b], rot[f - 1][b]) < 0) rot[f][b] = qneg(rot[f][b]);
    if (frames > 1 && qdot(rot[frames - 1][b], rot[0][b]) < 0) say(`  note: bone ${BONES[b][1]} flips sign over the loop wrap in ${glbName}`);
  }
  clipData.push({ glbName, outName, once, feet: !kind, frames, rot, hips });
}

// ---------------------------------------------------------------------------------------------------- gait measurements (FK in the exporter)
// World position of every bone for one frame: local rotations rot[b], hips translation, rest translations for the rest.
function fk(rotRow, hipsPos) {
  const wq = [], wp = [];
  for (let b = 0; b < BONES.length; b++) {
    const p = parents[b];
    const lp = b === 0 ? hipsPos : restPos[b];
    if (p < 0) { wq.push(rotRow[b]); wp.push(lp.slice()); }
    else {
      wq.push(qmul(wq[p], rotRow[b]));
      const r = qrot(wq[p], lp);
      wp.push([wp[p][0] + r[0], wp[p][1] + r[1], wp[p][2] + r[2]]);
    }
  }
  return wp;
}
const boneIdx = (role) => BONES.findIndex(([, r]) => r === role);
const footIdx = FOOT_ROLE.map(boneIdx);

// For each clip: the natural ground speed (m/s), i.e. how fast the ball of a planted foot slides back under the body in the
// model's frame (+Z is forward; a planted toe sits at the ground, y < BALL_Y), and the cycle phase at which the left foot
// passes back under the body (its ankle crosses z = 0 going backwards): the point to line clips up at when cross-fading
// them. Idle gets speed 0 and phase 0.
const BALL_Y = 0.03;
const toeIdx = ['LeftToeBase', 'RightToeBase'].map(boneIdx);
for (const c of clipData) {
  const pos = c.rot.map((row, f) => fk(row, c.hips[f])); // [frame][bone] -> world position
  const n = c.frames;
  let sum = 0, cnt = 0, planted = 0;
  if (c.once) { c.speed = 0; c.sync = 0; continue; } // no gait
  if (!c.feet) {
    // how high the head, the shoulders and the hips are on average: where the water stands on a swimmer (character.rs)
    const mean = (role) => pos.reduce((s, p) => s + p[boneIdx(role)][1], 0) / n;
    say(`  ${c.outName}: mean heights (m) head ${mean('Head').toFixed(3)}, neck ${mean('Neck').toFixed(3)}, shoulders ${mean('LeftArm').toFixed(3)} ${mean('RightArm').toFixed(3)}, hips ${mean('Hips').toFixed(3)}; forward (m) head ${(pos.reduce((s, p) => s + p[boneIdx('Head')][2], 0) / n).toFixed(3)}, hips ${(pos.reduce((s, p) => s + p[boneIdx('Hips')][2], 0) / n).toFixed(3)}`);
    c.speed = 0;
    c.sync = 0;
    continue;
  }
  for (let s = 0; s < 2; s++) {
    const tb = toeIdx[s];
    const ys = pos.map((p) => p[tb][1]);
    const pl = ys.map((y) => y < BALL_Y);
    const moves = Math.max(...ys) - Math.min(...ys) > 0.05; // idle: the feet stay put
    planted += pl.filter(Boolean).length;
    if (!moves) continue;
    for (let f = 0; f < n; f++) {
      const prev = (f + n - 1) % n, next = (f + 1) % n;
      if (!(pl[f] && pl[prev] && pl[next])) continue;
      sum += -(pos[next][tb][2] - pos[prev][tb][2]) / (2 / FPS);
      cnt++;
    }
  }
  c.speed = cnt ? sum / cnt : 0;
  c.sync = 0;
  if (cnt) {
    const fb = footIdx[0];
    for (let f = 0; f < n; f++) {
      const z0 = pos[f][fb][2], z1 = pos[(f + 1) % n][fb][2];
      if (z0 > 0 && z1 <= 0) { c.sync = (f + z0 / (z0 - z1)) / n; break; }
    }
  }
  say(`  ${c.outName}: natural speed ${c.speed.toFixed(3)} m/s (${cnt} samples), left foot passes under the body at phase ${c.sync.toFixed(3)}, ball planted ${planted} foot-frames of ${2 * n}`);
}

// ---------------------------------------------------------------------------------------------------- emit
const num = (v) => {
  let s = (Math.abs(v) < 0.5 * Math.pow(10, -DECIMALS) ? 0 : v).toFixed(DECIMALS);
  if (s.includes('.')) s = s.replace(/0+$/, '').replace(/\.$/, '.0');
  return s;
};
const wrap = (items, perLine, indent) => {
  const lines = [];
  for (let i = 0; i < items.length; i += perLine) lines.push(indent + items.slice(i, i + perLine).join(', ') + ',');
  return lines.join('\n');
};
const sha = createHash('sha256').update(file).digest('hex');
const totalFrames = clipData.reduce((s, c) => s + c.frames, 0);
const o = [];
o.push(`// rigdata - a humanoid skeleton and its clips, GENERATED by tools/rig/export-rig.mjs. Do not edit by hand.`);
o.push(`//`);
o.push(`// Source:  "Universal Animation Library (Standard)" by Quaternius (https://quaternius.com), file ${path.basename(glbPath)}`);
o.push(`//          sha-256 ${sha}`);
o.push(`// Licence: CC0 1.0 Universal (public domain dedication); see world/world/RIG-LICENSE.txt.`);
o.push(`// Content: ${BONES.length} body bones (fingers and the root dropped), the rest pose, and the clips ${CLIPS.map((c) => c[0]).join(', ')}`);
o.push(`//          resampled at ${FPS} fps. Rotations are local unit quaternions (x, y, z, w) per bone per frame, glTF conventions: right-handed,`);
o.push(`//          +Y up, the figure faces +Z, its left side is +X. Hips translation is per frame. Units are metres.`);
o.push(``);
o.push(`pub const BONES: usize = ${BONES.length};`);
o.push(`// The names are the roles the body generator asks for; the comment after each is the node it was read from.`);
o.push(`pub const BONE_NAMES: [&str; ${BONES.length}] = [`);
BONES.forEach(([glb, role]) => o.push(`    "${role}", // ${glb}`));
o.push(`];`);
o.push(`// Parent bone index (-1 for the hips), always smaller than the bone's own index.`);
o.push(`pub const PARENTS: [i32; ${BONES.length}] = [${parents.join(', ')}];`);
o.push(`// Rest pose, local to the parent: translation (x, y, z) and rotation (x, y, z, w) per bone.`);
o.push(`pub const REST_POS: [f32; ${BONES.length * 3}] = [`);
o.push(wrap(restPos.flat().map(num), 9, '    '));
o.push(`];`);
o.push(`pub const REST_ROT: [f32; ${BONES.length * 4}] = [`);
o.push(wrap(restRot.flat().map(num), 12, '    '));
o.push(`];`);
o.push(``);
o.push(`pub const CLIPS: usize = ${CLIPS.length};`);
o.push(`pub const CLIP_FPS: f32 = ${FPS}.0;`);
CLIPS.forEach(([, name], i) => o.push(`pub const CLIP_${name}: usize = ${i};`));
o.push(`// Does the clip loop (frame n is frame 0 again), or is it played through once (Clip::sample_once; its last frame is the end)?`);
o.push(`pub const CLIP_LOOPS: [bool; ${CLIPS.length}] = [${clipData.map((c) => !c.once).join(', ')}];`);
o.push(`// Frames per clip and where each clip starts among all of them.`);
o.push(`pub const CLIP_FRAMES: [usize; ${CLIPS.length}] = [${clipData.map((c) => c.frames).join(', ')}];`);
let acc = 0;
o.push(`pub const CLIP_START: [usize; ${CLIPS.length}] = [${clipData.map((c) => { const s = acc; acc += c.frames; return s; }).join(', ')}];`);
o.push(`// Measured from the clips: the speed (m/s) the planted feet slide back at (0 for idle) and the cycle phase (0..1) at which the left foot passes back under the body.`);
o.push(`pub const CLIP_SPEED: [f32; ${CLIPS.length}] = [${clipData.map((c) => c.speed.toFixed(3)).join(', ')}];`);
o.push(`pub const CLIP_SYNC: [f32; ${CLIPS.length}] = [${clipData.map((c) => c.sync.toFixed(3)).join(', ')}];`);
o.push(`// ${totalFrames} frames in all; each frame is ${BONES.length} quaternions (clip_rot) and one hips translation (CLIP_HIPS).`);
// Rattle proves nothing about a table of more than 65536 numbers, so the rotations are in parts, each of whole clips.
const LONGEST_TABLE = 65536;
const parts = []; // { first: its first clip, start: that clip's first frame, frames }
clipData.forEach((c, i) => {
  const p = parts[parts.length - 1];
  if (p && (p.frames + c.frames) * BONES.length * 4 <= LONGEST_TABLE) p.frames += c.frames;
  else parts.push({ first: i, start: p ? p.start + p.frames : 0, frames: c.frames });
});
if (totalFrames * 3 > LONGEST_TABLE || parts.some((p) => p.frames * BONES.length * 4 > LONGEST_TABLE)) throw new Error('a table is too long to be proved: split it');
o.push(`// The rotations are in ${parts.length} tables of whole clips, because Rattle proves nothing about one of more than ${LONGEST_TABLE} numbers. These are those of clip c.`);
o.push(`pub fn clip_rot(c: usize) -> &'static [f32] {`);
o.push(`    let n = CLIP_FRAMES[c] * BONES * 4;`);
for (let i = parts.length - 1; i > 0; i--) {
  o.push(`    if c >= ${parts[i].first} {`);
  o.push(`        let s = (CLIP_START[c] - ${parts[i].start}) * BONES * 4;`);
  o.push(`        return &CLIP_ROT_${i}[s..s + n];`);
  o.push(`    }`);
}
o.push(`    let s = CLIP_START[c] * BONES * 4;`);
o.push(`    &CLIP_ROT_0[s..s + n]`);
o.push(`}`);
clipData.forEach((c, i) => {
  const at = parts.findIndex((p) => p.first === i);
  if (at > 0) o.push(`];`);
  if (at >= 0) o.push(`static CLIP_ROT_${at}: [f32; ${parts[at].frames * BONES.length * 4}] = [`);
  o.push(`    // ${c.glbName}`);
  for (let f = 0; f < c.frames; f++) o.push(wrap(c.rot[f].flat().map(num), BONES.length * 4, '    '));
});
o.push(`];`);
o.push(`pub static CLIP_HIPS: [f32; ${totalFrames * 3}] = [`);
for (const c of clipData) {
  o.push(`    // ${c.glbName}`);
  for (let f = 0; f < c.frames; f += 4) o.push(wrap(c.hips.slice(f, f + 4).flat().map(num), 12, '    '));
}
o.push(`];`);
const text = o.join('\n') + '\n';
writeFileSync(outPath, text);
say(`wrote ${outPath}: ${text.length} bytes, ${BONES.length} bones, frames per clip ${clipData.map((c) => `${c.outName}=${c.frames}`).join(' ')}`);
