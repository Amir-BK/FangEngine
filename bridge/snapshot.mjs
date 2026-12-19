// snapshot.mjs - headless check: run the game for N frames, write PNG(s), print fps and mean RGB.
// Usage: node snapshot.mjs (--frames N | --script file.json) --keys 0x10 --out shot.png [--every N] -- <game cmd...>
// --script file.json: array of [frameCount, mask] pairs played in order.
import { readFileSync, writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';
import { spawnGame } from './gameproc.mjs';

const DT_MS = 16;
const usage = () => {
  console.error('usage: node snapshot.mjs (--frames N | --script file.json) [--keys 0xNN] --out file.png [--every N] -- <game cmd...>');
  process.exit(2);
};

// ---- args ----
const argv = process.argv.slice(2);
const opt = { frames: null, keys: 0, out: null, every: 0, script: null };
let gameCmd = null;
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  if (a === '--') { gameCmd = argv.slice(i + 1); break; }
  const val = argv[++i];
  if (val === undefined) usage();
  switch (a) {
    case '--frames': opt.frames = Number(val); break;
    case '--keys': opt.keys = Number(val); break;
    case '--out': opt.out = val; break;
    case '--every': opt.every = Number(val); break;
    case '--script': opt.script = val; break;
    default: usage();
  }
}
if (!gameCmd || gameCmd.length === 0) usage();
if (!opt.out && !opt.every) usage();
if (!Number.isInteger(opt.keys) || opt.keys < 0 || opt.keys > 255) usage();

let segments;
if (opt.script) {
  segments = JSON.parse(readFileSync(opt.script, 'utf8'));
  if (!Array.isArray(segments) || !segments.every((s) => Array.isArray(s) && s.length === 2)) {
    throw new Error('--script must be a JSON array of [frameCount, mask] pairs');
  }
} else {
  if (!Number.isInteger(opt.frames) || opt.frames < 1) usage();
  segments = [[opt.frames, opt.keys]];
}
const total = segments.reduce((n, [count]) => n + count, 0);

// ---- PNG encoder (RGBA8, built-ins only) ----
const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}

function encodePng(width, height, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;  // bit depth
  ihdr[9] = 6;  // colour type: RGBA
  // compression, filter, interlace = 0
  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 0; // filter type None
    rgba.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([
    signature,
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', deflateSync(raw)),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

function meanRgb(rgba) {
  let r = 0, g = 0, b = 0;
  const n = rgba.length / 4;
  for (let i = 0; i < rgba.length; i += 4) {
    r += rgba[i];
    g += rgba[i + 1];
    b += rgba[i + 2];
  }
  return [r / n, g / n, b / n];
}

// ---- run ----
const game = spawnGame(gameCmd[0], gameCmd.slice(1));
const { width, height } = await game.ready;

const baseName = opt.out ? opt.out.replace(/\.png$/i, '') : null;
let frame = null;
let n = 0;
const t0 = performance.now();
for (const [count, mask] of segments) {
  for (let i = 0; i < count; i++) {
    frame = await game.step(mask, DT_MS);
    n++;
    if (opt.every && n % opt.every === 0) {
      const name = `${baseName ?? 'shot'}-${String(n).padStart(4, '0')}.png`;
      writeFileSync(name, encodePng(width, height, frame));
      console.log(`wrote ${name}`);
    }
  }
}
const seconds = (performance.now() - t0) / 1000;
await game.close();

if (!frame) throw new Error('no frames produced');
if (opt.out) {
  writeFileSync(opt.out, encodePng(width, height, frame));
  console.log(`wrote ${opt.out} (${width}x${height})`);
}
const [r, g, b] = meanRgb(frame);
console.log(`frames: ${n} in ${seconds.toFixed(3)} s`);
console.log(`frames/second: ${(n / seconds).toFixed(1)}`);
console.log(`mean RGB of last frame: ${r.toFixed(2)} ${g.toFixed(2)} ${b.toFixed(2)}`);
