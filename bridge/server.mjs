// server.mjs - HTTP + WebSocket bridge (FANG protocol v2): one game process per WebSocket connection.
// Page -> server messages (JSON text): {type:'hello', protocol:2}, {type:'keys', mask}, {type:'mouse', dx, dy, buttons, wheel}.
// dx, dy and wheel are amounts since the page last sent: they are added up here and handed to the game one frame at a time
// (clamped to what the record holds, the rest carried to the next frame); buttons and mask are states.
// Usage: PORT=8787 node server.mjs -- node fake-game.mjs
import http from 'node:http';
import path from 'node:path';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { WebSocketServer } from 'ws';
import { spawnGame, PROTOCOL_VERSION } from './gameproc.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.PORT) || 8787;
const MIN_STEP_MS = 1000 / 60;

const sep = process.argv.indexOf('--');
const userCmd = sep >= 0 ? process.argv.slice(sep + 1) : [];
const [gameCmd, ...gameArgs] = userCmd.length
  ? userCmd
  : ['wsl', '-d', 'rattle', '-u', 'root', '--', '/mnt/d/Rattlesnake/build/asteroids'];

// Windows timers are only good to ~16 ms, so a plain setTimeout would halve the frame rate.
// Yield to the event loop until the deadline instead; that costs some CPU while a client is connected.
const waitUntil = async (deadline) => {
  while (performance.now() < deadline) await new Promise((r) => setImmediate(r));
};
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

const server = http.createServer(async (req, res) => {
  if (req.method === 'GET' && (req.url === '/' || req.url.startsWith('/?'))) {
    try {
      const html = await readFile(path.join(here, 'index.html'));
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
      res.end(html);
    } catch (err) {
      res.writeHead(500);
      res.end('cannot read index.html');
    }
    return;
  }
  res.writeHead(404);
  res.end('not found');
});

const wss = new WebSocketServer({ server });
let connCount = 0;

wss.on('connection', (ws) => {
  const id = ++connCount;
  let keys = 0;
  let mdx = 0, mdy = 0, mwheel = 0, mbuttons = 0; // mouse motion and wheel not yet given to the game; the buttons held
  let running = true;
  const game = spawnGame(gameCmd, gameArgs, {
    onExit: (code, signal) => console.log(`[${id}] game exited (code ${code}, signal ${signal})`),
  });
  console.log(`[${id}] game started (pid ${game.pid})`);

  const sendJson = (obj) => {
    if (ws.readyState === ws.OPEN) ws.send(JSON.stringify(obj));
  };
  const finish = (message) => {
    running = false;
    sendJson({ type: 'exit', message });
    ws.close();
  };

  ws.on('message', (data, isBinary) => {
    if (isBinary) return;
    let msg;
    try {
      msg = JSON.parse(data.toString());
    } catch {
      return;
    }
    if (!msg || typeof msg !== 'object') return;
    if (msg.type === 'keys' && Number.isSafeInteger(msg.mask) && msg.mask >= 0) keys = msg.mask;
    else if (msg.type === 'mouse') {
      const n = (v) => (Number.isFinite(v) ? Math.max(-1e6, Math.min(1e6, v)) : 0);
      mdx += n(msg.dx);
      mdy += n(msg.dy);
      mwheel += n(msg.wheel);
      if (Number.isInteger(msg.buttons)) mbuttons = msg.buttons & 7;
    } else if (msg.type === 'hello' && msg.protocol !== PROTOCOL_VERSION) {
      finish(`protocol version mismatch: the page speaks ${msg.protocol}, the bridge speaks ${PROTOCOL_VERSION}`);
    }
  });

  ws.on('error', () => {}); // a 'close' always follows
  ws.on('close', () => {
    running = false;
    game.close();
    console.log(`[${id}] client disconnected, game closed`);
  });

  (async () => {
    let size;
    try {
      size = await game.ready;
    } catch (err) {
      finish(err.message);
      return;
    }
    sendJson({ type: 'hello', width: size.width, height: size.height, protocol: PROTOCOL_VERSION });
    const frameBytes = size.width * size.height * 4;
    let last = performance.now();

    let statSum = 0, statMax = 0, statCount = 0, statAt = performance.now();
    while (running) {
      const t0 = performance.now();
      const dt = clamp(Math.round(t0 - last), 1, 100);
      last = t0;

      let frame;
      try {
        // the part of the accumulated mouse motion that fits the record goes now (rounded to whole pixels), the rest waits
        const take = (v, lim) => Math.max(-lim, Math.min(lim, Math.trunc(v)));
        const sx = take(mdx, 32767), sy = take(mdy, 32767), sw = take(mwheel, 127);
        mdx -= sx;
        mdy -= sy;
        mwheel -= sw;
        frame = await game.step(keys, dt, { dx: sx, dy: sy, wheel: sw, buttons: mbuttons });
        // How long the game took for this frame (simulate, render, and the pipe both ways); reported twice a second.
        const took = performance.now() - t0;
        statSum += took;
        statMax = Math.max(statMax, took);
        statCount += 1;
        if (t0 - statAt >= 500) {
          sendJson({ type: 'stats', stepMs: statSum / statCount, stepMax: statMax });
          statSum = 0; statMax = 0; statCount = 0; statAt = t0;
        }
      } catch (err) {
        if (running) finish(err.message);
        break;
      }
      if (!running) break;

      // Drop frames for slow clients (never more than ~2 frames queued), but keep stepping.
      if (ws.readyState === ws.OPEN && ws.bufferedAmount <= 2 * frameBytes) {
        ws.send(frame, { binary: true });
      }

      await waitUntil(t0 + MIN_STEP_MS);
    }
  })();
});

server.listen(PORT, () => {
  console.log(`bridge on http://localhost:${PORT}  game: ${[gameCmd, ...gameArgs].join(' ')}`);
});
