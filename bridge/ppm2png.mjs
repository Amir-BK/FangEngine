// ppm2png.mjs - a binary PPM (what FANG_VK_CAPTURE writes) as a PNG. Usage: node ppm2png.mjs IN.ppm OUT.png
import { readFileSync, writeFileSync } from 'node:fs';
import { crc32, deflateSync } from 'node:zlib';

const [input, output] = process.argv.slice(2);
if (!output) {
  console.error('usage: node ppm2png.mjs IN.ppm OUT.png');
  process.exit(2);
}
const ppm = readFileSync(input);
const head = /^P6\n(\d+) (\d+)\n255\n/.exec(ppm.subarray(0, 40).toString('latin1'));
if (!head) {
  console.error(`${input}: not a P6 PPM as worldvk writes it`);
  process.exit(1);
}
const width = Number(head[1]);
const height = Number(head[2]);
const rows = Buffer.alloc((width * 3 + 1) * height); // each row after a 0: no filter
for (let y = 0; y < height; y++) {
  ppm.copy(rows, y * (width * 3 + 1) + 1, head[0].length + y * width * 3, head[0].length + (y + 1) * width * 3);
}
const chunk = (type, data) => {
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), body.length + 4);
  return out;
};
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(width, 0);
ihdr.writeUInt32BE(height, 4);
ihdr.set([8, 2, 0, 0, 0], 8); // 8 bits, RGB
writeFileSync(output, Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]));
