// fake-game.mjs - stand-in game speaking FANG v2 at 640x360 (RGBA8).
// Header: "FANG" + version u16 LE (2) + width u16 LE + height u16 LE. Then one 921600-byte frame per 20-byte input record:
// byte 0 dt ms (1..100), 1 mouse buttons, 2 wheel (i8), 3 version (2), 4..6 dx (i16), 6..8 dy (i16), 8..16 key mask (u64), 16..20 reserved.
// Keys: arrows move, Fire turns the square red, F (bit 16) turns it green, mouse motion moves it, the wheel changes its speed.

const W = 640;
const H = 360;
const FRAME_BYTES = W * H * 4;
const SQ = 32;           // square size in pixels
const SPEED = 240;       // pixels per second
const BIT_LEFT = 1, BIT_RIGHT = 2, BIT_UP = 4, BIT_DOWN = 8;
const BIT_FIRE = 32, BIT_RESTART = 64;
const BIT_F = 65536; // 1 << 16
const REC = 20;

let t = 0;
let px = 0;
let py = 0;
let speedMul = 1;

function reset() {
  t = 0;
  px = (W - SQ) / 2;
  py = (H - SQ) / 2;
}
reset();

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

function render(red, green) {
  const buf = Buffer.allocUnsafe(FRAME_BYTES);
  const phase = Math.floor(t / 8);
  const sx = Math.round(px), sy = Math.round(py);
  let o = 0;
  for (let y = 0; y < H; y++) {
    const inY = y >= sy && y < sy + SQ;
    for (let x = 0; x < W; x++) {
      if (inY && x >= sx && x < sx + SQ) {
        buf[o++] = green ? 40 : 255;
        buf[o++] = red ? 40 : 255;
        buf[o++] = (red || green) ? 40 : 255;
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

function step(keys, dt, dx, dy, wheel) {
  if (keys & BIT_RESTART) reset();
  t += dt;
  for (let i = 0; i < Math.abs(wheel); i++) speedMul = clamp(speedMul * (wheel > 0 ? 1.25 : 0.8), 0.2, 8);
  const s = SPEED * speedMul * dt / 1000;
  px += dx;
  py += dy;
  if (keys & BIT_LEFT) px -= s;
  if (keys & BIT_RIGHT) px += s;
  if (keys & BIT_UP) py -= s;
  if (keys & BIT_DOWN) py += s;
  px = clamp(px, 0, W - SQ);
  py = clamp(py, 0, H - SQ);
  return render((keys & BIT_FIRE) !== 0, keys & BIT_F ? true : false);
}

const out = process.stdout;
let inBuf = Buffer.alloc(0);
let blocked = false;   // true while stdout is full; resumed on 'drain'

const header = Buffer.alloc(10);
header.write('FANG', 0, 'latin1');
header.writeUInt16LE(2, 4);
header.writeUInt16LE(W, 6);
header.writeUInt16LE(H, 8);
if (!out.write(header)) blocked = true;

// Process only complete 20-byte records; partial records wait for more stdin data.
function pump() {
  while (!blocked && inBuf.length >= 4) {
    if (inBuf[3] !== 2) {
      console.error(`fake-game: the host sent a record whose version byte is ${inBuf[3]}, not 2`);
      process.exit(1);
    }
    if (inBuf.length < REC) return;
    const dt = Math.max(1, inBuf[0]);
    const dx = inBuf.readInt16LE(4), dy = inBuf.readInt16LE(6), wheel = inBuf.readInt8(2);
    const keys = inBuf.readUInt32LE(8) + inBuf.readUInt32LE(12) * 4294967296;
    inBuf = inBuf.subarray(REC);
    if (!out.write(step(keys, dt, dx, dy, wheel))) blocked = true;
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
