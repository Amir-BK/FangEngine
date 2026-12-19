// fake-game.mjs - stand-in game speaking FANG v1 at 640x360 (RGBA8).
// Header: "FANG" + width u16 LE + height u16 LE. Then one 921600-byte frame per 4-byte command.
// Command: byte0 = key mask, byte1 = dt ms (1..100), bytes 2-3 unused.

const W = 640;
const H = 360;
const FRAME_BYTES = W * H * 4;
const SQ = 32;           // square size in pixels
const SPEED = 240;       // pixels per second
const BIT_LEFT = 1, BIT_RIGHT = 2, BIT_UP = 4, BIT_DOWN = 8;
const BIT_FIRE = 32, BIT_RESTART = 64;

let t = 0;
let px = 0;
let py = 0;

function reset() {
  t = 0;
  px = (W - SQ) / 2;
  py = (H - SQ) / 2;
}
reset();

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

function render(red) {
  const buf = Buffer.allocUnsafe(FRAME_BYTES);
  const phase = Math.floor(t / 8);
  const sx = Math.round(px), sy = Math.round(py);
  let o = 0;
  for (let y = 0; y < H; y++) {
    const inY = y >= sy && y < sy + SQ;
    for (let x = 0; x < W; x++) {
      if (inY && x >= sx && x < sx + SQ) {
        buf[o++] = 255;
        buf[o++] = red ? 40 : 255;
        buf[o++] = red ? 40 : 255;
      } else {
        buf[o++] = (x + phase) & 255;
        buf[o++] = (y * 255 / (H - 1)) | 0;
        buf[o++] = (phase * 2 + x + y) & 255;
      }
      buf[o++] = 255;
    }
  }
  return buf;
}

function step(keys, dt) {
  if (keys & BIT_RESTART) reset();
  t += dt;
  const s = SPEED * dt / 1000;
  if (keys & BIT_LEFT) px -= s;
  if (keys & BIT_RIGHT) px += s;
  if (keys & BIT_UP) py -= s;
  if (keys & BIT_DOWN) py += s;
  px = clamp(px, 0, W - SQ);
  py = clamp(py, 0, H - SQ);
  return render((keys & BIT_FIRE) !== 0);
}

const out = process.stdout;
let inBuf = Buffer.alloc(0);
let blocked = false;   // true while stdout is full; resumed on 'drain'

const header = Buffer.alloc(8);
header.write('FANG', 0, 'latin1');
header.writeUInt16LE(W, 4);
header.writeUInt16LE(H, 6);
if (!out.write(header)) blocked = true;

// Process only complete 4-byte commands; partial commands wait for more stdin data.
function pump() {
  while (!blocked && inBuf.length >= 4) {
    const keys = inBuf[0];
    const dt = Math.max(1, inBuf[1]);
    inBuf = inBuf.subarray(4);
    if (!out.write(step(keys, dt))) blocked = true;
  }
}

process.stdin.on('data', (chunk) => {
  inBuf = Buffer.concat([inBuf, chunk]);
  pump();
});

out.on('drain', () => {
  blocked = false;
  pump();
});

// stdin EOF: nothing more to do; the process exits once pending stdout is flushed.
out.on('error', () => process.exit(0));
