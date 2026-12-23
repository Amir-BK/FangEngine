// clip.mjs - two runs of frames as clip.png (animated, before on the left, after on the right) and sheet.png (six moments, still).
// Usage: node tools/feedback/clip.mjs BEFORE_DIR AFTER_DIR OUT_DIR [--fps 15] [--width 480]
// Frames are NUMBER.png or NUMBER.ppm; the runs are paired by number, and a run that ended earlier holds its last frame under a dark bar. Prints one line; bad input exits 2.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { crc32, deflateSync, inflateSync } from 'node:zlib';

const USAGE = 'usage: node tools/feedback/clip.mjs BEFORE_DIR AFTER_DIR OUT_DIR [--fps 15] [--width 480]';
const SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const BAR = 8; // the coloured bar over each side
const GAP = 4; // black between the sides and between sheet cells
const RED = [200, 60, 60];
const GREEN = [60, 170, 80];
const GREY = [128, 128, 128];
const DARK = [70, 70, 70];

class Refused extends Error {}
const refuse = (msg) => { throw new Refused(msg); };

function parseArgs(argv) {
  const pos = [];
  let fps = 15;
  let width = 480;
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--help') { console.log(USAGE); process.exit(0); }
    if (a === '--fps' || a === '--width') {
      const v = argv[++i];
      if (!/^\d+$/.test(v ?? '') || Number(v) < 1 || Number(v) > 65535) refuse(`${a} takes a whole number from 1 to 65535`);
      if (a === '--fps') fps = Number(v); else width = Number(v);
    } else if (a.startsWith('--')) refuse(`unknown option ${a}; ${USAGE}`);
    else pos.push(a);
  }
  if (pos.length !== 3) refuse(USAGE);
  return { before: pos[0], after: pos[1], out: pos[2], fps, width };
}

function listFrames(dir, label) {
  let names;
  try { names = readdirSync(dir); } catch { refuse(`${label}: cannot read folder ${dir}`); }
  const frames = names
    .map((name) => { const m = /^(\d+)\.(png|ppm)$/.exec(name); return m ? { n: Number(m[1]), file: join(dir, name), kind: m[2] } : null; })
    .filter(Boolean)
    .sort((p, q) => p.n - q.n);
  if (frames.length === 0) refuse(`${label}: no NUMBER.png or NUMBER.ppm frames in ${dir}`);
  for (let i = 1; i < frames.length; i++) {
    if (frames[i].n === frames[i - 1].n) refuse(`${label}: two frames numbered ${frames[i].n}`);
  }
  return frames;
}

function loadFrame(f) {
  let buf;
  try { buf = readFileSync(f.file); } catch (e) { refuse(`cannot read ${f.file} (${e.code})`); }
  return f.kind === 'png' ? decodePng(buf, f.file) : decodePpm(buf, f.file);
}

function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}

function predict(f, a, b, c) {
  switch (f) {
    case 0: return 0;
    case 1: return a;
    case 2: return b;
    case 3: return (a + b) >> 1;
    default: return paeth(a, b, c);
  }
}

// PNG: 8-bit RGB or RGBA (alpha dropped), not interlaced; returns {w, h, rgb}.
function decodePng(buf, file) {
  const bad = (why) => refuse(`${file}: ${why}`);
  if (buf.length < 8 || !buf.subarray(0, 8).equals(SIG)) bad('not a PNG');
  let head = null;
  const idat = [];
  let pos = 8;
  let ended = false;
  while (!ended) {
    if (pos + 12 > buf.length) bad('truncated (no IEND chunk)');
    const len = buf.readUInt32BE(pos);
    const type = buf.toString('latin1', pos + 4, pos + 8);
    const end = pos + 8 + len;
    if (end + 4 > buf.length) bad(`truncated ${type} chunk`);
    if (crc32(buf.subarray(pos + 4, end)) !== buf.readUInt32BE(end)) bad(`CRC error in ${type} chunk`);
    const data = buf.subarray(pos + 8, end);
    if (type === 'IHDR') {
      if (len !== 13 || head) bad('bad IHDR chunk');
      head = data;
    } else if (type === 'IDAT') {
      if (!head) bad('IDAT before IHDR');
      idat.push(data);
    } else if (type === 'IEND') {
      ended = true;
    }
    pos = end + 4;
  }
  if (!head) bad('no IHDR chunk');
  const w = head.readUInt32BE(0);
  const h = head.readUInt32BE(4);
  const depth = head[8];
  const colour = head[9];
  if (depth !== 8) bad(`${depth}-bit samples; only 8-bit is read`);
  if (colour !== 2 && colour !== 6) bad(`colour type ${colour}; only RGB (2) and RGBA (6) are read`);
  if (head[10] !== 0 || head[11] !== 0) bad('unknown compression or filter method');
  if (head[12] !== 0) bad('interlaced PNG is not read');
  if (w < 1 || h < 1) bad('empty image');
  const bpp = colour === 2 ? 3 : 4;
  const stride = w * bpp;
  let raw;
  try { raw = inflateSync(Buffer.concat(idat)); } catch (e) { bad(`bad compressed data (${e.code ?? e.message})`); }
  if (raw.length !== h * (stride + 1)) bad(`image data is ${raw.length} bytes, expected ${h * (stride + 1)}`);
  const rgb = Buffer.alloc(w * h * 3);
  let prev = Buffer.alloc(stride);
  let cur = Buffer.alloc(stride);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)];
    if (f > 4) bad(`row ${y} has filter ${f}`);
    const at = y * (stride + 1) + 1;
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? cur[i - bpp] : 0;
      const c = i >= bpp ? prev[i - bpp] : 0;
      cur[i] = (raw[at + i] + predict(f, a, prev[i], c)) & 255;
    }
    for (let x = 0; x < w; x++) for (let c = 0; c < 3; c++) rgb[(y * w + x) * 3 + c] = cur[x * bpp + c];
    [prev, cur] = [cur, prev];
  }
  return { w, h, rgb };
}

// PPM: P6 with maxval 255; comments allowed in the header.
function decodePpm(buf, file) {
  const bad = (why) => refuse(`${file}: ${why}`);
  const isSpace = (c) => c === 32 || (c >= 9 && c <= 13);
  const fields = [];
  let pos = 0;
  while (fields.length < 4) {
    while (pos < buf.length && isSpace(buf[pos])) pos++;
    if (buf[pos] === 35) { // a comment runs to the end of the line
      while (pos < buf.length && buf[pos] !== 10) pos++;
      continue;
    }
    const start = pos;
    while (pos < buf.length && !isSpace(buf[pos])) pos++;
    if (start === pos) bad('not a P6 PPM (short header)');
    fields.push(buf.toString('latin1', start, pos));
  }
  pos++; // the one white space before the samples
  const [magic, ws, hs, maxval] = fields;
  if (magic !== 'P6') bad('not a P6 PPM');
  if (!/^\d+$/.test(ws) || !/^\d+$/.test(hs)) bad('bad PPM size');
  const w = Number(ws);
  const h = Number(hs);
  if (w < 1 || h < 1) bad('empty image');
  if (maxval !== '255') bad(`PPM maxval ${maxval}; only 255 is read`);
  if (buf.length - pos !== w * h * 3) bad(`samples are ${buf.length - pos} bytes, expected ${w * h * 3}`);
  return { w, h, rgb: buf.subarray(pos) };
}

function blank(w, h) {
  return { w, h, rgb: Buffer.alloc(w * h * 3) };
}

function paste(dst, src, x0, y0) {
  for (let y = 0; y < src.h; y++) {
    const from = y * src.w * 3;
    src.rgb.copy(dst.rgb, ((y0 + y) * dst.w + x0) * 3, from, from + src.w * 3);
  }
}

function fillRow(img, y, x0, n, col) {
  for (let x = x0; x < x0 + n; x++) {
    const p = (y * img.w + x) * 3;
    img.rgb[p] = col[0];
    img.rgb[p + 1] = col[1];
    img.rgb[p + 2] = col[2];
  }
}

// Box average down to dw x dh; each output pixel is the mean of the source box it covers (rounded half up).
function scale(img, dw, dh) {
  const out = blank(dw, dh);
  for (let y = 0; y < dh; y++) {
    const y0 = Math.floor((y * img.h) / dh);
    const y1 = Math.max(y0 + 1, Math.floor(((y + 1) * img.h) / dh));
    for (let x = 0; x < dw; x++) {
      const x0 = Math.floor((x * img.w) / dw);
      const x1 = Math.max(x0 + 1, Math.floor(((x + 1) * img.w) / dw));
      const n = (x1 - x0) * (y1 - y0);
      for (let c = 0; c < 3; c++) {
        let sum = 0;
        for (let yy = y0; yy < y1; yy++) {
          for (let xx = x0; xx < x1; xx++) sum += img.rgb[(yy * img.w + xx) * 3 + c];
        }
        out.rgb[(y * dw + x) * 3 + c] = Math.floor((sum + (n >> 1)) / n);
      }
    }
  }
  return out;
}

// At most maxW wide, never up; the height keeps the aspect ratio.
function fit(img, maxW) {
  const w = Math.min(maxW, img.w);
  if (w === img.w) return img;
  return scale(img, w, Math.max(1, Math.floor((img.h * w) / img.w + 0.5)));
}

function countDiff(a, b) {
  if (Buffer.compare(a, b) === 0) return 0;
  let n = 0;
  for (let i = 0; i < a.length; i += 3) {
    if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2]) n++;
  }
  return n;
}

// Bounding box of the pixels that differ between two composites of the same size; null when none.
function changedRect(a, b) {
  const { w, h } = a;
  const stride = w * 3;
  let x0 = w;
  let y0 = h;
  let x1 = -1;
  let y1 = -1;
  for (let y = 0; y < h; y++) {
    const s = y * stride;
    if (Buffer.compare(a.rgb.subarray(s, s + stride), b.rgb.subarray(s, s + stride)) === 0) continue;
    for (let x = 0; x < w; x++) {
      const p = s + x * 3;
      if (a.rgb[p] !== b.rgb[p] || a.rgb[p + 1] !== b.rgb[p + 1] || a.rgb[p + 2] !== b.rgb[p + 2]) {
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        y1 = y;
      }
    }
  }
  return x1 < 0 ? null : { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 };
}

// The clip frame: the bars, then before at the left and after at the right, black where one side is shorter.
function composite(b, a, bCol, aCol) {
  const c = blank(b.w + GAP + a.w, BAR + Math.max(b.h, a.h));
  for (let y = 0; y < BAR; y++) {
    fillRow(c, y, 0, b.w, bCol);
    fillRow(c, y, b.w + GAP, a.w, aCol);
  }
  paste(c, b, 0, BAR);
  paste(c, a, b.w + GAP, BAR);
  return c;
}

// Filtered scanlines of one rectangle of an RGB image; each row gets the filter with the smallest sum of absolute differences.
function encodeRect(img, x0, y0, w, h) {
  const stride = w * 3;
  const out = Buffer.alloc((stride + 1) * h);
  let prev = Buffer.alloc(stride);
  let cur = Buffer.alloc(stride);
  for (let y = 0; y < h; y++) {
    const src = ((y0 + y) * img.w + x0) * 3;
    img.rgb.copy(cur, 0, src, src + stride);
    let bestF = 0;
    let bestSum = Infinity;
    let bestRow = null;
    for (let f = 0; f < 5; f++) {
      const row = Buffer.alloc(stride);
      let sum = 0;
      for (let i = 0; i < stride; i++) {
        const a = i >= 3 ? cur[i - 3] : 0;
        const c = i >= 3 ? prev[i - 3] : 0;
        const r = (cur[i] - predict(f, a, prev[i], c)) & 255;
        row[i] = r;
        sum += r > 127 ? 256 - r : r;
      }
      if (sum < bestSum) { bestSum = sum; bestF = f; bestRow = row; }
    }
    out[y * (stride + 1)] = bestF;
    bestRow.copy(out, y * (stride + 1) + 1);
    [prev, cur] = [cur, prev];
  }
  return out;
}

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), body.length + 4);
  return out;
}

function ihdr(w, h) {
  const d = Buffer.alloc(13);
  d.writeUInt32BE(w, 0);
  d.writeUInt32BE(h, 4);
  d.set([8, 2, 0, 0, 0], 8); // 8 bits, RGB
  return d;
}

function stillPng(img) {
  const idat = deflateSync(encodeRect(img, 0, 0, img.w, img.h));
  return Buffer.concat([SIG, chunk('IHDR', ihdr(img.w, img.h)), chunk('IDAT', idat), chunk('IEND', Buffer.alloc(0))]);
}

// Animated PNG: frames are {x, y, w, h, ticks, raw}; the first covers the whole canvas and is the IDAT.
function animatedPng(W, H, frames, fps) {
  const parts = [SIG, chunk('IHDR', ihdr(W, H)), chunk('acTL', Buffer.from([0, 0, 0, frames.length, 0, 0, 0, 0]))];
  let seq = 0;
  frames.forEach((f, i) => {
    const ctl = Buffer.alloc(26);
    ctl.writeUInt32BE(seq++, 0);
    ctl.writeUInt32BE(f.w, 4);
    ctl.writeUInt32BE(f.h, 8);
    ctl.writeUInt32BE(f.x, 12);
    ctl.writeUInt32BE(f.y, 16);
    ctl.writeUInt16BE(f.ticks, 20); // delay = ticks / fps seconds
    ctl.writeUInt16BE(fps, 22);
    ctl[24] = 0; // dispose: none
    ctl[25] = 0; // blend: source
    parts.push(chunk('fcTL', ctl));
    const z = deflateSync(f.raw);
    if (i === 0) {
      parts.push(chunk('IDAT', z));
    } else {
      const d = Buffer.alloc(z.length + 4);
      d.writeUInt32BE(seq++, 0);
      z.copy(d, 4);
      parts.push(chunk('fdAT', d));
    }
  });
  parts.push(chunk('IEND', Buffer.alloc(0)));
  return Buffer.concat(parts);
}

// Adds the composite of pair k: an unchanged one is folded into the delay of the frame before; the last pair is one second.
function addFrame(out, prev, cur, ticks, fps) {
  const mk = (x, y, w, h, t) => ({ x, y, w, h, ticks: t, raw: encodeRect(cur, x, y, w, h) });
  if (!prev) { out.push(mk(0, 0, cur.w, cur.h, ticks)); return; }
  const r = changedRect(prev, cur);
  if (r) {
    out.push(mk(r.x, r.y, r.w, r.h, ticks));
    return;
  }
  const last = out[out.length - 1];
  if (last.ticks + ticks <= 65535) last.ticks += ticks;
  else out.push(mk(0, 0, 1, 1, ticks)); // delay_num is 16 bits: a one-pixel frame that changes nothing
}

// Six moments (or fewer), evenly spread and always including the first and the last pair.
function sheetMoments(n) {
  const k = Math.min(6, n);
  if (k === 1) return [0];
  return Array.from({ length: k }, (_, j) => Math.floor((j * (n - 1)) / (k - 1) + 0.5));
}

function bar(img, col) {
  const out = blank(img.w, img.h + BAR);
  for (let y = 0; y < BAR; y++) fillRow(out, y, 0, img.w, col);
  paste(out, img, 0, BAR);
  return out;
}

// Grey per pixel: the largest channel difference over the overlapping part, times 4.
function diffCell(a, b) {
  const out = blank(Math.min(a.w, b.w), Math.min(a.h, b.h));
  for (let y = 0; y < out.h; y++) {
    for (let x = 0; x < out.w; x++) {
      let d = 0;
      for (let c = 0; c < 3; c++) {
        d = Math.max(d, Math.abs(a.rgb[(y * a.w + x) * 3 + c] - b.rgb[(y * b.w + x) * 3 + c]));
      }
      out.rgb.fill(Math.min(255, d * 4), (y * out.w + x) * 3, (y * out.w + x) * 3 + 3);
    }
  }
  return out;
}

// One column of the sheet: before, after and difference, each with its bar.
function sheetColumn(b, a, bCol, aCol) {
  const cb = fit(b, 320);
  const ca = fit(a, 320);
  return [bar(cb, bCol), bar(ca, aCol), bar(diffCell(cb, ca), GREY)];
}

function sheetFile(cols) {
  const K = cols.length;
  const colW = cols.map((c) => Math.max(...c.map((img) => img.w)));
  const rowH = [0, 1, 2].map((r) => Math.max(...cols.map((c) => c[r].h)));
  const canvas = blank(colW.reduce((s, v) => s + v, 0) + GAP * (K - 1), rowH.reduce((s, v) => s + v, 0) + GAP * 2);
  let x = 0;
  cols.forEach((c, j) => {
    let y = 0;
    c.forEach((img, r) => { paste(canvas, img, x, y); y += rowH[r] + GAP; });
    x += colW[j] + GAP;
  });
  return stillPng(canvas);
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  const bf = listFrames(args.before, 'BEFORE_DIR');
  const af = listFrames(args.after, 'AFTER_DIR');
  const numbers = [...new Set([...bf, ...af].map((f) => f.n))].sort((p, q) => p - q);
  const N = numbers.length;
  const at = (list, n) => Math.max(0, list.findLastIndex((f) => f.n <= n)); // a number one run lacks: the picture before it
  const bEnd = bf[bf.length - 1].n;
  const aEnd = af[af.length - 1].n;
  const moments = sheetMoments(N);
  const cells = [];
  const size = { before: null, after: null };
  const cache = { before: { i: -1, img: null }, after: { i: -1, img: null } };
  const frameOf = (side, list, i) => {
    if (cache[side].i !== i) {
      const img = loadFrame(list[i]);
      if (!size[side]) size[side] = { w: img.w, h: img.h };
      else if (size[side].w !== img.w || size[side].h !== img.h) {
        refuse(`${list[i].file} is ${img.w}x${img.h}; the other ${side} frames are ${size[side].w}x${size[side].h}`);
      }
      cache[side] = { i, img };
    }
    return cache[side].img;
  };
  const out = [];
  let prev = null;
  let W = 0;
  let H = 0;
  let first = 0;
  let last = null;
  for (let k = 0; k < N; k++) {
    const b = frameOf('before', bf, at(bf, numbers[k]));
    const a = frameOf('after', af, at(af, numbers[k]));
    const cols = [numbers[k] > bEnd ? DARK : RED, numbers[k] > aEnd ? DARK : GREEN];
    const sizeDiff = b.w !== a.w || b.h !== a.h;
    const count = sizeDiff ? 0 : countDiff(b.rgb, a.rgb);
    if (!first && (sizeDiff || count > 0)) first = k + 1;
    if (k === N - 1) last = { sizeDiff, count, w: b.w, h: b.h };
    const j = moments.indexOf(k);
    if (j >= 0) cells[j] = sheetColumn(b, a, ...cols);
    const cur = composite(fit(b, args.width), fit(a, args.width), ...cols);
    W = cur.w;
    H = cur.h;
    addFrame(out, prev, cur, k === N - 1 ? args.fps : 1, args.fps);
    prev = cur;
  }
  mkdirSync(args.out, { recursive: true });
  writeFileSync(join(args.out, 'clip.png'), animatedPng(W, H, out, args.fps));
  writeFileSync(join(args.out, 'sheet.png'), sheetFile(cells));
  const P = last.sizeDiff ? 'size' : `${((last.count / (last.w * last.h)) * 100).toFixed(1)}%`;
  console.log(`clip frames=${N} before=${size.before.w}x${size.before.h} after=${size.after.w}x${size.after.h} differs=${P} first=${first}${bEnd < aEnd ? ` before-ends=${bEnd}` : aEnd < bEnd ? ` after-ends=${aEnd}` : ''}`);
}

try {
  main();
} catch (e) {
  if (e instanceof Refused) {
    console.error(`clip: ${e.message}`);
    process.exit(2);
  }
  throw e;
}
