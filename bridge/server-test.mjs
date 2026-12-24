// server-test.mjs - what server.mjs accepts, what it refuses, and that places for games are taken and given back.
// Starts server.mjs on a free port with fake-game.mjs as the game; talks only to this machine. Run: npm test
import { spawn } from 'node:child_process';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import WebSocket from 'ws';

const here = path.dirname(fileURLToPath(import.meta.url));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const servers = [];
const clients = new Set();

const assert = (ok, what) => {
  if (!ok) throw new Error(what);
};
const until = async (cond, what, ms = 2000) => {
  const end = Date.now() + ms;
  while (!cond()) {
    assert(Date.now() < end, `timed out waiting for ${what}`);
    await sleep(10);
  }
};

const freePort = () => new Promise((resolve) => {
  const s = net.createServer();
  s.listen(0, '127.0.0.1', () => {
    const { port } = s.address();
    s.close(() => resolve(port));
  });
});

async function startServer(game, extraEnv = {}) {
  const port = await freePort();
  const env = { ...process.env, PORT: String(port), ...extraEnv };
  if (!('HOST' in extraEnv)) delete env.HOST;
  if (!('MAX_GAMES' in extraEnv)) delete env.MAX_GAMES;
  const child = spawn(process.execPath, [path.join(here, 'server.mjs'), '--', ...game], { cwd: here, env, stdio: ['ignore', 'pipe', 'pipe'] });
  const server = { port, child, log: '' };
  child.stdout.on('data', (d) => { server.log += d; });
  child.stderr.on('data', (d) => { server.log += d; });
  servers.push(server);
  await until(() => server.log.includes('bridge on'), `the server to start: ${server.log}`, 5000);
  return server;
}

const startedPids = (server) => [...server.log.matchAll(/game started \(pid (\d+)\)/g)].map((m) => Number(m[1]));
const exitedCount = (server) => [...server.log.matchAll(/\] game exited/g)].length;

// Resolves with { status } for a refused upgrade, else with the open client and what it has received.
function connect(server, { host, origin } = {}) {
  return new Promise((resolve, reject) => {
    const options = { handshakeTimeout: 3000 };
    if (host !== undefined) options.headers = { host };
    if (origin !== undefined) options.origin = origin;
    const ws = new WebSocket(`ws://127.0.0.1:${server.port}/ws`, options);
    const c = { ws, status: 101, hello: null, frames: 0, exit: null, code: null };
    clients.add(c);
    ws.on('message', (data, isBinary) => {
      if (isBinary) {
        c.frames += 1;
        return;
      }
      const m = JSON.parse(data.toString());
      if (m.type === 'hello') c.hello = m;
      if (m.type === 'exit') c.exit = m.message;
    });
    ws.on('close', (code) => { c.code = code; });
    ws.on('open', () => {
      ws.send(JSON.stringify({ type: 'hello', protocol: 2 }));
      resolve(c);
    });
    ws.on('unexpected-response', (req, res) => {
      c.status = res.statusCode;
      req.destroy();
      clients.delete(c);
      resolve(c);
    });
    ws.on('error', reject);
  });
}

async function closeClients() {
  for (const c of clients) c.ws.terminate();
  clients.clear();
  for (const s of servers) await until(() => exitedCount(s) >= startedPids(s).filter((p) => p).length, 'the games to exit', 3000);
}

const playing = async (server, headers) => {
  const c = await connect(server, headers);
  assert(c.status === 101, `status ${c.status}, expected a connection`);
  await until(() => c.hello && c.frames >= 2, 'hello and frames', 3000);
  assert(c.hello.width === 640 && c.hello.height === 360, 'wrong size in hello');
  return c;
};

const refused = async (server, headers) => {
  await sleep(50);
  const before = startedPids(server).length;
  const c = await connect(server, headers);
  await sleep(100); // a game started for it would be in the log by now
  assert(c.status === 403, `status ${c.status}, expected 403`);
  assert(startedPids(server).length === before, 'a game was started');
};

// A place given back may take a moment to show; returns the client that got it.
const gets = async (server, what) => {
  const end = Date.now() + 1500;
  for (;;) {
    const c = await connect(server);
    if (c.status === 101) return c;
    assert(c.status === 503 && Date.now() < end, `${what}: status ${c.status}`);
    await sleep(50);
  }
};
const full = async (server, what) => {
  await sleep(100); // let the log catch up with the games already started
  const before = startedPids(server).length;
  const c = await connect(server);
  await sleep(100);
  assert(c.status === 503, `${what}: status ${c.status}, expected 503`);
  assert(startedPids(server).length === before, `${what}: a game was started`);
};

const getPage = (server, host) => new Promise((resolve, reject) => {
  http.get({ host: '127.0.0.1', port: server.port, path: '/', headers: { host }, agent: false }, (res) => {
    res.resume();
    res.on('end', () => resolve(res.statusCode));
  }).on('error', reject);
});

const reaches = (address, port) => new Promise((resolve) => {
  const s = net.connect({ host: address, port });
  const done = (ok) => {
    s.destroy();
    resolve(ok);
  };
  s.setTimeout(2500, () => done(false));
  s.on('connect', () => done(true));
  s.on('error', () => done(false));
});

let failures = 0;
async function check(name, fn) {
  try {
    const note = await fn();
    console.log(`ok   ${name}${note ? ` (${note})` : ''}`);
  } catch (err) {
    failures += 1;
    console.log(`FAIL ${name}: ${err.message}`);
  }
  try {
    await closeClients();
  } catch (err) {
    failures += 1;
    console.log(`FAIL cleanup after ${name}: ${err.message}`);
  }
}

function killAll() {
  for (const s of servers) {
    // games whose exit the server has not reported; with the server gone they would end on their closed pipes anyway
    if (exitedCount(s) < startedPids(s).length) {
      for (const pid of startedPids(s)) {
        if (!pid) continue;
        try { process.kill(pid); } catch { /* already gone */ }
      }
    }
    s.child.kill();
  }
}
process.on('exit', killAll);
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => process.exit(1));
setTimeout(() => {
  console.log('FAIL the test did not end in 20 s');
  process.exit(1);
}, 20000).unref();

const server = await startServer([process.execPath, 'fake-game.mjs']);
const P = server.port;

const lan = Object.values(os.networkInterfaces()).flat()
  .filter((a) => a.family === 'IPv4' && !a.internal && !a.address.startsWith('169.254.'))
  .map((a) => a.address);
await check('not reachable on the LAN address', async () => {
  if (!lan.length) return 'skipped: this machine has none';
  const open = [];
  await Promise.all(lan.map(async (a) => { if (await reaches(a, P)) open.push(a); }));
  assert(!open.length, `reachable on ${open.join(', ')}`);
});

await check('a page-like client gets hello and frames', async () => {
  await playing(server, { origin: `http://127.0.0.1:${P}` });
  await playing(server, { host: `LocalHost:${P}`, origin: `http://localhost:${P}` });
  await playing(server, { host: `[::1]:${P}`, origin: `http://[::1]:${P}` });
});
await check('a client without Origin works', async () => { await playing(server); });

await check('page: own Host served, others refused', async () => {
  assert(await getPage(server, `localhost:${P}`) === 200, 'localhost not served');
  for (const host of [`evil.example:${P}`, `localhost:${P + 1}`, 'localhost', `user@localhost:${P}`]) {
    const status = await getPage(server, host);
    assert(status === 403, `Host ${host}: status ${status}`);
  }
});
await check('foreign Origin refused', () => refused(server, { origin: 'http://evil.example' }));
await check('foreign Origin with our port refused', () => refused(server, { origin: `http://evil.example:${P}` }));
await check('Origin null refused', () => refused(server, { origin: 'null' }));
await check('wrong Host refused', () => refused(server, { host: `evil.example:${P}`, origin: `http://evil.example:${P}` }));
await check('wrong Host without Origin refused', () => refused(server, { host: `evil.example:${P}` }));
await check('Origin with another port refused', () => refused(server, { origin: `http://127.0.0.1:${P + 1}` }));

await check('the fifth game gets 503; a client leaving frees one place', async () => {
  const four = [];
  for (let i = 0; i < 4; i++) four.push(await playing(server));
  await full(server, 'fifth');
  four[0].ws.close();
  await gets(server, 'after a client left');
  await full(server, 'after the place was taken again');
});

await check('a game exiting by itself frees one place', async () => {
  await sleep(100);
  const before = startedPids(server).length;
  const four = [];
  for (let i = 0; i < 4; i++) four.push(await playing(server));
  const pid = startedPids(server)[before];
  four[0].ws.pause(); // never answers the server's close: only the game's exit can give the place back
  process.kill(pid);
  await gets(server, 'after a game exited');
  await full(server, 'after the place was taken again');
  four[0].ws.resume(); // now the close arrives too: the same place must not be given back twice
  await until(() => four[0].code !== null, 'the close');
  await sleep(100);
  await full(server, 'after the late close');
});

await check('an oversized message closes the connection and frees its place', async () => {
  const four = [];
  for (let i = 0; i < 4; i++) four.push(await playing(server));
  four[0].ws.send('x'.repeat(2000));
  await until(() => four[0].code !== null, 'the close', 2000);
  assert(four[0].code === 1009, `close code ${four[0].code}, expected 1009`);
  await gets(server, 'after an oversized message');
  // and from a client that does not answer the close
  four[1].ws.send('x'.repeat(2000));
  four[1].ws.pause();
  await gets(server, 'after an oversized message from a silent client');
  await full(server, 'after both places were taken again');
});

await check('a game that fails to start frees its place', async () => {
  const broken = await startServer(['no-such-game-command'], { MAX_GAMES: '1' });
  const a = await connect(broken);
  a.ws.pause(); // holds the connection open
  await sleep(300);
  const b = await connect(broken);
  assert(b.status === 101, `second client: status ${b.status}`);
  await until(() => b.exit !== null, 'the exit message');
  assert(b.exit.startsWith('failed to start game'), `message: ${b.exit}`);
});

console.log(failures ? `${failures} failed` : 'all passed');
process.exit(failures ? 1 : 0);
