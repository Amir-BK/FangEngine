// soak.mjs - writes a pseudo-random key script (for bridge/snapshot.mjs --script) of at least N frames: held key combinations
// of 3 to 90 frames each, forward most of the time, with a one-frame restart (next seed) every so often.
//   node tools/bench/soak.mjs [frames=6500] [restarts=8] > build/soak.json
let s = 2463534242;
const next = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s >>>= 0; s ^= s << 5; s >>>= 0; return s; };
const total = Number(process.argv[2] || 6500), restarts = Number(process.argv[3] || 8);
const segs = [];
let n = 0, every = Math.floor(total / (restarts + 1)), nextRestart = every;
while (n < total) {
  if (n >= nextRestart) { segs.push([1, 64], [1, 0]); n += 2; nextRestart += every; continue; }
  let mask = 0;
  const r = next();
  if (r % 10 < 7) mask |= 4;            // up (forward)
  if (r % 13 === 0) mask |= 8;          // down
  if ((r >>> 4) % 3 === 0) mask |= 1;   // left
  else if ((r >>> 4) % 3 === 1) mask |= 2;   // right
  if ((r >>> 8) % 6 === 0) mask |= 16;  // thrust (rise)
  else if ((r >>> 8) % 6 === 1) mask |= 128; // brake (descend)
  if ((r >>> 12) % 4 === 0) mask |= 32; // fire (fast)
  const len = 3 + (next() % 88);
  segs.push([len, mask]);
  n += len;
}
console.log(JSON.stringify(segs));
