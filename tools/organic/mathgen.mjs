// Writes random inputs and node's results for sin, cos, atan2, hypot as hex bit patterns (see mathcheck.rs).
import fs from 'node:fs';
const out = process.argv[2];
let st = 12345n;
const next = () => { st = (st * 6364136223846793005n + 1442695040888963407n) & 0xffffffffffffffffn; return Number(st >> 11n) / 2 ** 53; };
const buf = new DataView(new ArrayBuffer(8));
const hex = v => { buf.setFloat64(0, v); return buf.getBigUint64(0).toString(16).padStart(16, '0'); };
const lines = [];
const N = 400000;
for (let i = 0; i < N; i++) {
  const a = (next() - 0.5) * 14, b = (next() - 0.5) * 14;
  lines.push(`s ${hex(a)} 0 ${hex(Math.sin(a))}`);
  lines.push(`c ${hex(a)} 0 ${hex(Math.cos(a))}`);
  const x = (next() - 0.5) * 10000, y = (next() - 0.5) * 10000;
  lines.push(`a ${hex(y)} ${hex(x)} ${hex(Math.atan2(y, x))}`);
  lines.push(`h ${hex(x)} ${hex(y)} ${hex(Math.hypot(x, y))}`);
  const rx = Math.round(x), ry = Math.round(y);
  lines.push(`a ${hex(ry)} ${hex(rx)} ${hex(Math.atan2(ry, rx))}`);
  lines.push(`h ${hex(rx)} ${hex(ry)} ${hex(Math.hypot(rx, ry))}`);
  const sm = Math.sin(a), cm = Math.cos(a);
  lines.push(`a ${hex(sm)} ${hex(cm)} ${hex(Math.atan2(sm, cm))}`);
  lines.push(`s ${hex(a - b)} 0 ${hex(Math.sin(a - b))}`);
}
fs.writeFileSync(out, lines.join('\n') + '\n');
