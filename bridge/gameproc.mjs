// gameproc.mjs - host side of the FANG v2 lockstep protocol (the wire format is documented in fang/src/host.rs and bridge/README.md).
// spawnGame(cmd, args, opts) -> { pid, ready, step(keys, dtMs, mouse), close(), exited }
// keys is the key mask, a non-negative integer below 2**53 (a JS number: bit operations are not used on it; bits 0..15 are the
// original 16-bit mask, see the table in bridge/README.md). mouse is optional: { dx, dy, buttons, wheel } (all default 0).
// parseScript(json) turns a script ([[frames, mask], ...] or [[frames, mask, dx, dy, buttons, wheel], ...]) into segments.
// opts.onStderr(text) receives game stderr (default: forwarded to our stderr).
// opts.onExit(code, signal) is called when the game process exits.
import { spawn } from 'node:child_process';

const MAGIC = 'FANG';
export const PROTOCOL_VERSION = 2;
export const INPUT_BYTES = 20;
const HEADER_BYTES = 10;
const STDERR_TAIL = 2048;

export function spawnGame(cmd, args = [], opts = {}) {
  const child = spawn(cmd, args, { stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
  const onStderr = opts.onStderr ?? ((text) => process.stderr.write(`[game] ${text}`));

  let headerBuf = Buffer.alloc(0);
  let size = null;          // {width, height} once the header is parsed
  let frameBytes = 0;
  let chunks = [];          // stdout chunks of the frame being assembled
  let chunkLen = 0;
  let pending = null;       // {resolve, reject} for the step in flight
  let dead = null;          // error once the game has failed or exited
  let stderrTail = '';

  let resolveReady, rejectReady;
  const ready = new Promise((res, rej) => { resolveReady = res; rejectReady = rej; });
  ready.catch(() => {}); // callers that never await ready must not trigger unhandledRejection

  const fail = (err) => {
    if (!dead) dead = err;
    rejectReady(err); // no-op if the header already arrived
    if (pending) {
      const p = pending;
      pending = null;
      p.reject(err);
    }
  };

  const exited = new Promise((res) => {
    child.once('exit', (code, signal) => {
      const tail = stderrTail.trim();
      fail(new Error(`game exited (code ${code}, signal ${signal})${tail ? `: ${tail}` : ''}`));
      opts.onExit?.(code, signal);
      res({ code, signal });
    });
  });

  child.on('error', (err) => fail(new Error(`failed to start game: ${err.message}`)));
  child.stdin.on('error', () => {}); // EPIPE etc. are reported through 'exit'

  child.stderr.on('data', (chunk) => {
    const text = chunk.toString('utf8');
    stderrTail = (stderrTail + text).slice(-STDERR_TAIL);
    onStderr(text);
  });

  function maybeDeliver() {
    if (!pending || chunkLen < frameBytes) return;
    const all = Buffer.concat(chunks, chunkLen);
    const frame = all.subarray(0, frameBytes);
    const rest = all.subarray(frameBytes);
    chunks = rest.length ? [rest] : [];
    chunkLen = rest.length;
    const p = pending;
    pending = null;
    p.resolve(frame);
  }

  child.stdout.on('data', (chunk) => {
    let data = chunk;
    if (!size) {
      headerBuf = Buffer.concat([headerBuf, chunk]);
      if (headerBuf.length < 4) return;
      const magic = headerBuf.toString('latin1', 0, 4);
      if (magic !== MAGIC) {
        child.kill();
        fail(new Error(`bad protocol header ${JSON.stringify(magic)}`));
        return;
      }
      if (headerBuf.length < 6) return;
      // an older game (FANG v1) sends magic, width, height: its width sits where the version is now, so a mismatch is seen after 6 bytes
      const version = headerBuf.readUInt16LE(4);
      if (version !== PROTOCOL_VERSION) {
        child.kill();
        fail(new Error(`protocol version mismatch: the game announced version ${version}, this bridge speaks ${PROTOCOL_VERSION} (a game built before the mouse revision speaks FANG v1, whose header has no version: rebuild it)`));
        return;
      }
      if (headerBuf.length < HEADER_BYTES) return;
      size = { width: headerBuf.readUInt16LE(6), height: headerBuf.readUInt16LE(8) };
      frameBytes = size.width * size.height * 4;
      data = headerBuf.subarray(HEADER_BYTES);
      headerBuf = null;
      resolveReady(size);
    }
    if (data.length) {
      chunks.push(data);
      chunkLen += data.length;
    }
    maybeDeliver();
  });

  return {
    pid: child.pid,
    ready,
    exited,

    // Send one input record and resolve with one full RGBA frame (Buffer, width*height*4 bytes). `mouse` is optional:
    // { dx, dy, buttons, wheel }: motion since the last frame in frame pixels (clamped to 16 bits), the buttons held, wheel notches.
    async step(keys, dtMs, mouse) {
      await ready;
      if (dead) throw dead;
      if (pending) throw new Error('step already in flight');
      const dt = Math.min(100, Math.max(1, Math.round(dtMs)));
      const cmd = encodeInput(keys, dt, mouse);
      const frame = new Promise((resolve, reject) => { pending = { resolve, reject }; });
      child.stdin.write(cmd, (err) => { if (err) fail(err); });
      return frame;
    },

    // Ends stdin (the game exits on EOF); kills the process if it has not exited within 1 s.
    close() {
      if (!dead) child.stdin.end();
      const timer = setTimeout(() => child.kill(), 1000);
      timer.unref();
      child.once('exit', () => clearTimeout(timer));
      return exited;
    },
  };
}

const clampInt = (v, lo, hi) => Math.min(hi, Math.max(lo, Math.trunc(Number(v) || 0)));

// The 20-byte input record of FANG v2: dt, buttons, wheel, version, dx, dy, key mask (u64), 4 reserved bytes.
export function encodeInput(keys, dt, mouse) {
  const m = mouse || {};
  const k = Number.isFinite(keys) && keys > 0 ? Math.min(Math.floor(keys), Number.MAX_SAFE_INTEGER) : 0;
  const b = Buffer.alloc(INPUT_BYTES);
  b[0] = clampInt(dt, 1, 100);
  b[1] = clampInt(m.buttons, 0, 255);
  b.writeInt8(clampInt(m.wheel, -128, 127), 2);
  b[3] = PROTOCOL_VERSION;
  b.writeInt16LE(clampInt(m.dx, -32768, 32767), 4);
  b.writeInt16LE(clampInt(m.dy, -32768, 32767), 6);
  b.writeUInt32LE(k % 4294967296, 8);
  b.writeUInt32LE(Math.floor(k / 4294967296), 12);
  return b;
}

// A script is a JSON array of segments: [frames, mask] (the original form) or [frames, mask, dx, dy, buttons, wheel] (missing
// trailing fields are 0). dx, dy and wheel apply on every frame of the segment; the mask and the buttons are held for all of it.
// Returns [{ frames, keys, dx, dy, buttons, wheel }, ...]; throws on anything else.
export function parseScript(value) {
  if (!Array.isArray(value)) throw new Error('a script must be a JSON array of segments [frames, mask, dx, dy, buttons, wheel]');
  return value.map((s, i) => {
    if (!Array.isArray(s) || s.length < 2 || s.length > 6 || !s.every((n) => Number.isSafeInteger(n))) {
      throw new Error(`script segment ${i} must be 2 to 6 integers: [frames, mask, dx, dy, buttons, wheel]`);
    }
    const [frames, keys, dx = 0, dy = 0, buttons = 0, wheel = 0] = s;
    if (frames < 0 || keys < 0 || buttons < 0 || buttons > 255) throw new Error(`script segment ${i} has a negative frame count or mask, or buttons outside 0..255`);
    return { frames, keys, dx, dy, buttons, wheel };
  });
}
