// gameproc.mjs - host side of the FANG v1 lockstep protocol.
// spawnGame(cmd, args, opts) -> { pid, ready, step(keys, dtMs), close(), exited }
// keys is a 16-bit mask: bits 0..7 go in packet byte 0, bits 8..15 in byte 2 (see fang/src/host.rs).
// opts.onStderr(text) receives game stderr (default: forwarded to our stderr).
// opts.onExit(code, signal) is called when the game process exits.
import { spawn } from 'node:child_process';

const MAGIC = 'FANG';
const HEADER_BYTES = 8;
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
      if (headerBuf.length < HEADER_BYTES) return;
      const magic = headerBuf.toString('latin1', 0, 4);
      if (magic !== MAGIC) {
        child.kill();
        fail(new Error(`bad protocol header ${JSON.stringify(magic)}`));
        return;
      }
      size = { width: headerBuf.readUInt16LE(4), height: headerBuf.readUInt16LE(6) };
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

    // Send one command and resolve with one full RGBA frame (Buffer, width*height*4 bytes).
    async step(keys, dtMs) {
      await ready;
      if (dead) throw dead;
      if (pending) throw new Error('step already in flight');
      const dt = Math.min(100, Math.max(1, Math.round(dtMs)));
      const cmd = Buffer.from([keys & 0xff, dt, (keys >> 8) & 0xff, 0]); // keys: 16-bit mask, low byte first; byte 3 is spare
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
