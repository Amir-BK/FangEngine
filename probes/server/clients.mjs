import net from 'node:net';
import { randomBytes } from 'node:crypto';
const PORT = +process.argv[2] || 3020, wait = ms => new Promise(r => setTimeout(r, ms));
function player(name, dx, dy) {
  const ws = new WebSocket(`ws://127.0.0.1:${PORT}/`); ws.binaryType = 'arraybuffer';
  const p = { ws, frames: 0, bytes: 0, last: [] };
  ws.onmessage = e => { p.frames++; p.bytes += e.data.byteLength; const v = new DataView(e.data); p.last = []; for (let i = 0; i < v.byteLength; i += 16) p.last.push({ id: v.getUint32(i, true), x: v.getInt32(i + 4, true), y: v.getInt32(i + 8, true), seq: v.getUint32(i + 12, true) }); };
  p.push = (seq, x, y) => { const b = new DataView(new ArrayBuffer(9)); b.setUint8(0, 1); b.setUint32(1, seq, true); b.setInt16(5, x, true); b.setInt16(7, y, true); ws.send(b.buffer); };
  p.open = new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  return p;
}
const a = player('a'), b = player('b');
await Promise.all([a.open, b.open]);
a.push(1, 256, 0); b.push(1, 0, 32767);        // b asks for 128 times the speed it may have
const t0 = Date.now(), f0 = a.frames; await wait(2000);
console.log('ticks a second seen by a:', ((a.frames - f0) / ((Date.now() - t0) / 1000)).toFixed(1));
console.log('a sees', JSON.stringify(a.last)); console.log('b sees', JSON.stringify(b.last));
const [pa, pb] = a.last; console.log('cheat held to the same speed:', Math.abs(pa.x - pb.y) <= 2 * 2048);
let sent = 0;
for (let i = 0; i < 300; i++) {                 // garbage: before the greeting and after it
  await new Promise(res => { const s = net.connect(PORT, '127.0.0.1', () => {
    if (i % 2) { s.write('GET / HTTP/1.1\r\nSec-WebSocket-Key: ' + randomBytes(16).toString('base64') + '\r\n\r\n'); setTimeout(() => { s.write(randomBytes(1 + (i * 37) % 3000)); sent++; setTimeout(() => { s.destroy(); res(); }, 15); }, 60); }
    else { s.write(randomBytes(1 + (i * 91) % 5000)); sent++; setTimeout(() => { s.destroy(); res(); }, 5); } }); s.on('error', () => res()); s.on('data', () => {}); });
}
const f1 = a.frames; await wait(500);
console.log('garbage connections:', sent, ' server still ticking:', a.frames > f1);
process.exit(0);
