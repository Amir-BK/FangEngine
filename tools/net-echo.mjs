// The other side of tools/check-net.sh: a WebSocket server written from RFC 6455 by hand (no npm packages, and nothing of fangnet).
// The url's path says how it behaves. It reports what it sees of the client in lines "SEEN path what"; "BAD" marks a frame that breaks
// the rules of a client.
// Usage: node tools/net-echo.mjs                 listens on 127.0.0.1; prints "PORT n DEAD m" first (m: a port with nobody on it)
//        node tools/net-echo.mjs --tunnel PORT   dials in to tools/net-relay.py instead, and serves what comes over those lines
import net from 'node:net';
import { createHash } from 'node:crypto';

if (process.argv[2] === '--help') {
  console.log('usage: node tools/net-echo.mjs [--tunnel PORT]');
  process.exit(0);
}
const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const TEXT = 1, BINARY = 2, CLOSE = 8, PING = 9, PONG = 10;

// the same bytes as the probe makes for a length
const pattern = (n) => Buffer.from(Uint8Array.from({ length: n }, (_, i) => (n + i * 7) % 256));

function frame(opcode, body, fin = true) {
  const n = body.length;
  let head;
  if (n < 126) head = Buffer.from([(fin ? 128 : 0) | opcode, n]);
  else if (n < 65536) {
    head = Buffer.from([(fin ? 128 : 0) | opcode, 126, 0, 0]);
    head.writeUInt16BE(n, 2);
  } else {
    head = Buffer.alloc(10);
    head[0] = (fin ? 128 : 0) | opcode;
    head[1] = 127;
    head.writeBigUInt64BE(BigInt(n), 2);
  }
  return Buffer.concat([head, body]);
}
const closing = (code) => {
  const b = Buffer.alloc(2);
  b.writeUInt16BE(code);
  return frame(CLOSE, b);
};

function serve(socket, first) {
  let buffer = Buffer.alloc(0), path = null, upgraded = false, closed = false, lastMask = null, parts = [], answered = false;
  const seen = (what) => console.log(`SEEN ${path} ${what}`);
  const send = (bytes) => {
    if (!socket.destroyed && socket.writable) socket.write(bytes);
  };
  socket.on('error', () => {});
  socket.on('close', () => {
    if (path) seen('ended');
  });
  socket.on('end', () => socket.end());

  // what a path does of its own as soon as it is upgraded
  const scripts = {
    '/fragments': () => {
      const p = pattern(7000);
      send(Buffer.concat([frame(BINARY, p.subarray(0, 3000), false), frame(PING, Buffer.from('mid'))]));
      setTimeout(() => send(Buffer.concat([frame(0, p.subarray(3000), false), frame(0, Buffer.alloc(0))])), 30);
      setTimeout(() => answered || send(frame(BINARY, Buffer.from('no pong'))), 3000);
    },
    '/close': () => {
      send(Buffer.concat([frame(BINARY, Buffer.from('first')), frame(BINARY, pattern(65536)), frame(BINARY, Buffer.from('last'))]));
      closed = true;
      send(frame(CLOSE, Buffer.concat([Buffer.from([4001 >> 8, 4001 & 255]), Buffer.from('bye')])));
    },
    '/vanish': () => {
      send(frame(BINARY, Buffer.from('hello')));
      setTimeout(() => socket.destroy(), 200);
    },
    '/badaccept': () => send(frame(BINARY, Buffer.from('should not be read'))),
    '/toolong': () => send(Buffer.concat([frame(BINARY, Buffer.from('first')), frame(BINARY, pattern(65537))])),
    '/toolongparts': () => send(Buffer.concat([frame(BINARY, Buffer.from('first')), frame(BINARY, pattern(40000), false), frame(0, pattern(40000))])),
    '/text': () => send(Buffer.concat([frame(BINARY, Buffer.from('first')), frame(TEXT, Buffer.from('a text'))])),
    '/flood': () => {
      for (let i = 0; i < 70; i++) send(frame(BINARY, pattern(65536)));
    },
    '/deaf': () => socket.pause(),
  };

  function upgrade(head) {
    const [request, ...lines] = head.split('\r\n');
    path = request.split(' ')[1];
    seen('came');
    const headers = Object.fromEntries(lines.map((l) => [l.slice(0, l.indexOf(':')).toLowerCase(), l.slice(l.indexOf(':') + 1).trim()]));
    const key = headers['sec-websocket-key'] ?? '';
    const good = request.startsWith('GET ') && request.endsWith(' HTTP/1.1') && headers.host && headers['sec-websocket-version'] === '13' &&
      headers.upgrade?.toLowerCase() === 'websocket' && /(^|,)\s*upgrade\s*(,|$)/i.test(headers.connection ?? '') && Buffer.from(key, 'base64').length === 16;
    if (!good) {
      seen('BAD request');
      return socket.destroy();
    }
    if (path === '/slow') return;
    if (path === '/404') return socket.end('HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n');
    const accept = createHash('sha1').update(key + (path === '/badaccept' ? 'x' : GUID)).digest('base64');
    const answer = () => {
      send(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
      upgraded = true;
      scripts[path]?.();
      frames();
    };
    if (path === '/late') setTimeout(answer, 300);
    else answer();
  }

  function message(body) {
    if (path === '/echo') send(frame(BINARY, body));
    else if (path === '/drop') seen(`got ${body.toString()}`);
  }

  function frames() {
    while (buffer.length >= 2) {
      const fin = buffer[0] >= 128, opcode = buffer[0] & 15;
      let length = buffer[1] & 127, at = 2;
      if (length === 126) {
        if (buffer.length < 4) return;
        length = buffer.readUInt16BE(2);
        at = 4;
      } else if (length === 127) {
        if (buffer.length < 10) return;
        length = Number(buffer.readBigUInt64BE(2));
        at = 10;
      }
      if (buffer.length < at + 4 + length) return;
      if (buffer[0] & 0x70 || !(buffer[1] & 128) || (opcode >= 8 && (!fin || length > 125))) {
        seen('BAD frame');
        return socket.destroy();
      }
      const mask = buffer.subarray(at, at + 4);
      if (lastMask && mask.equals(lastMask)) seen('BAD the same mask twice');
      lastMask = Buffer.from(mask);
      const body = Buffer.from(buffer.subarray(at + 4, at + 4 + length));
      for (let i = 0; i < body.length; i++) body[i] ^= mask[i & 3];
      buffer = buffer.subarray(at + 4 + length);
      if (opcode === CLOSE) {
        const code = body.length >= 2 ? body.readUInt16BE(0) : 0;
        seen(`close ${code}`);
        if (!closed) send(closing(code || 1000));
        closed = true;
        return socket.end();
      } else if (opcode === PING) send(frame(PONG, body));
      else if (opcode === PONG) {
        if (path === '/fragments' && body.toString() === 'mid' && !answered) {
          answered = true;
          setTimeout(() => send(frame(BINARY, Buffer.from('pong ok'))), 60);
        }
      } else if (opcode === BINARY || opcode === 0) {
        parts.push(body);
        if (fin) {
          message(Buffer.concat(parts));
          parts = [];
        }
      } else seen(`BAD opcode ${opcode}`);
    }
  }

  function take(data) {
    buffer = Buffer.concat([buffer, data]);
    if (upgraded) return frames();
    if (path !== null) return; // no answer yet, or none ever
    const end = buffer.indexOf('\r\n\r\n');
    if (end < 0) return;
    const head = buffer.subarray(0, end).toString('latin1');
    buffer = buffer.subarray(end + 4);
    upgrade(head);
  }
  socket.on('data', take);
  if (first) take(first);
}

const tunnel = process.argv[2] === '--tunnel' ? +process.argv[3] : 0;
if (tunnel) {
  // a few lines wait at the relay; the one that a client is put on is replaced
  const dial = () => {
    const s = net.connect({ port: tunnel, host: '127.0.0.1' });
    let greeted = false, used = false;
    const silent = setTimeout(() => s.destroy(), 2000);
    s.on('error', () => {});
    s.on('close', () => {
      clearTimeout(silent);
      if (!used) setTimeout(dial, 100);
    });
    const take = (data) => {
      if (!greeted) {
        greeted = true;
        clearTimeout(silent);
        data = data.subarray(1); // the relay's "+"
        if (!data.length) return;
      }
      used = true;
      s.off('data', take);
      dial();
      serve(s, data);
    };
    s.on('data', take);
  };
  for (let i = 0; i < 4; i++) dial();
} else {
  const free = net.createServer().listen(0, '127.0.0.1', () => {
    const dead = free.address().port;
    const server = net.createServer({ allowHalfOpen: true }, (s) => serve(s));
    server.listen(0, '127.0.0.1', () => {
      free.close();
      console.log(`PORT ${server.address().port} DEAD ${dead}`);
    });
  });
}
