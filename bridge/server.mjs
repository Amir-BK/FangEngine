// server.mjs - HTTP + WebSocket bridge (FANG protocol v2): one game process per WebSocket connection.
// Page -> server messages (JSON text): {type:'hello', protocol:2}, {type:'keys', mask}, {type:'mouse', dx, dy, buttons, wheel}.
// dx, dy and wheel are amounts since the page last sent: they are added up here and handed to the game one frame at a time
// (clamped to what the record holds, the rest carried to the next frame); buttons and mask are states.
// Every connection starts a process, so only this machine is listened to (HOST=address says otherwise), a request must name a
// host we serve and come from our own page or from no page at all, and at most MAX_GAMES games run at once.
// Usage: PORT=8787 node server.mjs -- node fake-game.mjs
import http from 'node:http';
import net from 'node:net';
import path from 'node:path';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { WebSocketServer } from 'ws';
import { spawnGame, PROTOCOL_VERSION } from './gameproc.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.PORT) || 8787;
const HOST = process.env.HOST || '127.0.0.1';
const maxGames = Number(process.env.MAX_GAMES);
const MAX_GAMES = Number.isSafeInteger(maxGames) && maxGames > 0 ? maxGames : 4;
const MAX_MESSAGE = 1024; // bytes; the page's longest message (mouse) is under 200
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

// A URL that is a scheme, a host and a port and nothing else (no user, path or query), or null.
const parseBare = (text) => {
  try {
    const url = new URL(text);
    return url.href === `${url.protocol}//${url.host}/` ? url : null;
  } catch {
    return null;
  }
};
// HOST as a URL spells it (lower case, IPv6 in brackets)
const hostName = parseBare(`http://${net.isIPv6(HOST) ? `[${HOST}]` : HOST}`)?.hostname ?? '';
const isWildcard = hostName === '0.0.0.0' || hostName === '[::]';
const isLoopback = hostName === 'localhost' || hostName === '[::1]' || (net.isIPv4(hostName) && hostName.startsWith('127.'));
const LOOPBACK_NAMES = ['localhost', '127.0.0.1', '[::1]'];

// The Host header as a URL if it names this server, else null. Another name that merely resolves here (DNS rebinding) does not.
// Listening on every address, any IP literal is accepted: there is no name in it to rebind.
const ownHost = (req) => {
  const url = req.headers.host ? parseBare(`http://${req.headers.host}`) : null;
  if (!url || Number(url.port || 80) !== PORT) return null;
  const name = url.hostname;
  const known = isWildcard
    ? name === 'localhost' || name.startsWith('[') || net.isIPv4(name)
    : LOOPBACK_NAMES.includes(name) || name === hostName;
  return known ? url : null;
};
// A browser lets any page open a WebSocket but says which page it is; a client without Origin is not a browser.
const ownOrigin = (req, host) => {
  if (req.headers.origin === undefined) return true;
  const url = parseBare(req.headers.origin);
  if (!url || (url.protocol !== 'http:' && url.protocol !== 'https:')) return false;
  const port = url.port || (url.protocol === 'https:' ? '443' : '80');
  return url.hostname === host.hostname && port === (host.port || '80');
};

const server = http.createServer(async (req, res) => {
  if (!ownHost(req)) {
    res.writeHead(403);
    res.end('forbidden');
    return;
  }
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

const wss = new WebSocketServer({ noServer: true, maxPayload: MAX_MESSAGE });
let connCount = 0;
let gameCount = 0; // places taken, of MAX_GAMES

// Refused here, before the handshake, no game process is ever started.
server.on('upgrade', (req, socket, head) => {
  const refuse = (status) => {
    socket.on('error', () => {});
    socket.once('finish', () => socket.destroy());
    socket.end(`HTTP/1.1 ${status} ${http.STATUS_CODES[status]}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`);
  };
  const host = ownHost(req);
  if (!host || !ownOrigin(req, host)) return refuse(403);
  if (gameCount >= MAX_GAMES) return refuse(503);
  // the callback runs before handleUpgrade returns (and not at all for a bad handshake), so the limit cannot be overrun
  wss.handleUpgrade(req, socket, head, (ws) => wss.emit('connection', ws, req));
});

wss.on('connection', (ws) => {
  const id = ++connCount;
  let keys = 0;
  let mdx = 0, mdy = 0, mwheel = 0, mbuttons = 0; // mouse motion and wheel not yet given to the game; the buttons held
  let running = true;
  let holdsPlace = true;
  gameCount += 1;
  const release = () => { // several events end a game; the place is given back once
    if (holdsPlace) gameCount -= 1;
    holdsPlace = false;
  };

  const sendJson = (obj) => {
    if (ws.readyState === ws.OPEN) ws.send(JSON.stringify(obj));
  };
  const finish = (message) => {
    running = false;
    sendJson({ type: 'exit', message });
    ws.close();
  };

  let game;
  try {
    game = spawnGame(gameCmd, gameArgs, {
      onExit: (code, signal) => {
        release();
        console.log(`[${id}] game exited (code ${code}, signal ${signal})`);
      },
    });
  } catch (err) { // spawn reports some failures at once instead of through an event
    release();
    ws.on('error', () => {});
    finish(`failed to start game: ${err.message}`);
    return;
  }
  console.log(`[${id}] game started (pid ${game.pid})`);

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

  const stop = () => {
    running = false;
    release();
    game.close();
  };
  // A 'close' follows an error only once the client answers (or after 30 s): after an oversized message the game ends now.
  ws.on('error', stop);
  ws.on('close', () => {
    stop();
    console.log(`[${id}] client disconnected, game closed`);
  });

  (async () => {
    let size;
    try {
      size = await game.ready;
    } catch (err) {
      release();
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

server.listen(PORT, HOST, () => {
  if (!isLoopback) console.warn(`warning: listening on ${HOST}, not only this machine: others on the network can start games`);
  const name = HOST === '127.0.0.1' || isWildcard || !hostName ? 'localhost' : hostName;
  console.log(`bridge on http://${name}:${PORT}  game: ${[gameCmd, ...gameArgs].join(' ')}`);
});
