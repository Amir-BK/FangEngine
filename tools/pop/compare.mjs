// compare.mjs - the image half of tools/check-pop.sh (the still modes; motion.mjs borrows its helpers): which pixels are in the ring, how much they differ, what kind of thing differs,
// and the pictures. Pure functions of RGBA frames (Buffers of width * height * 4 bytes); no files are read, only PNGs encoded.
import { deflateSync, crc32 } from 'node:zlib';

export const RANGE_END = 800; // renderer units, as in examples/worldvk/src/main.rs: the distance at which the FANG_VK_RANGE fog is complete
export const UNIT_M = 3;      // metres in a renderer unit (100 game units of 3 cm)
// Which chunks are compared (from..to, in chunks from the camera's chunk) and within which both pictures draw the same thing (near), so
// that any difference there is a fault of the tool. The view is a square (Chebyshev distance); the detail radius is a disc (Euclidean).
export const STANDIN_RING = { from: 25, to: 42, near: 22, disc: false }; // stand-ins at view 24, real chunks at view 44
export const DETAIL_RING = { from: 18, to: 24, near: 14, disc: true };   // the far variant at detail 16 (+ 2 hysteresis), full detail at 24
export const THRESHOLD = 24;  // a pixel differs when a channel differs by more than this (of 255) from every pixel next to its twin

export const CLASSES = ['water', 'road', 'house', 'tree', 'terrain'];
const WATER = 0, ROAD = 1, HOUSE = 2, TREE = 3, TERRAIN = 4;
const TINT = [[40, 120, 255], [255, 40, 220], [255, 140, 0], [0, 235, 60], [255, 30, 30]]; // the difference picture's colour of each

// ---- where each pixel is ----

// The distance of every pixel (renderer units) from the two range frames: black fog gives colour * (1 - f), white gives that + f.
export function distances(black, white) {
  const n = black.length / 4;
  const t = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const j = i * 4;
    const f = (white[j] - black[j] + white[j + 1] - black[j + 1] + white[j + 2] - black[j + 2]) / 765;
    t[i] = f * RANGE_END;
  }
  return t;
}

// The chunk of every pixel's surface, as the distance from the camera's chunk (Chebyshev, or Euclidean with `disc`): the view ray (as far.frag builds it; 60 degrees
// of vertical field of view, fang's camera) times the distance. view = { x, y (game units), heading, pitch (degrees) }.
export function chunkRings(t, width, height, view, disc = false) {
  const h = view.heading * Math.PI / 180, p = view.pitch * Math.PI / 180;
  const fwd = [Math.sin(h) * Math.cos(p), Math.sin(p), -Math.cos(h) * Math.cos(p)];
  const right = [Math.cos(h), 0, Math.sin(h)];
  const up = [-Math.sin(h) * Math.sin(p), Math.cos(p), Math.cos(h) * Math.sin(p)];
  const tanY = Math.tan(Math.PI / 6), tanX = tanY * width / height;
  const ex = (view.x - Math.floor(view.x / 1000) * 1000) * 0.01;
  const ez = (view.y - Math.floor(view.y / 1000) * 1000) * 0.01;
  const out = new Float32Array(width * height);
  for (let j = 0; j < height; j++) {
    const ny = ((j + 0.5) / height * 2 - 1) * tanY;
    for (let i = 0; i < width; i++) {
      const nx = ((i + 0.5) / width * 2 - 1) * tanX;
      const rx = fwd[0] + nx * right[0] - ny * up[0];
      const ry = fwd[1] - ny * up[1];
      const rz = fwd[2] + nx * right[2] - ny * up[2];
      const k = t[j * width + i] / Math.sqrt(rx * rx + ry * ry + rz * rz);
      const cx = Math.floor((ex + rx * k) / 10), cz = Math.floor((ez + rz * k) / 10);
      out[j * width + i] = disc ? Math.sqrt(cx * cx + cz * cz) : Math.max(Math.abs(cx), Math.abs(cz));
    }
  }
  return out;
}

// ---- what each pixel shows ----

// A rough class from hue, saturation and value against worldgen's palette (colour.rs). Lighting scales the three channels alike, so hue
// and saturation survive it, and there is no fog to speak of within 1.3 km.
export function classify(r, g, b) {
  const hi = Math.max(r, g, b), lo = Math.min(r, g, b), d = hi - lo;
  const v = hi / 255, s = hi ? d / hi : 0;
  let h = 0;
  if (d) {
    h = hi === r ? (g - b) / d : hi === g ? (b - r) / d + 2 : (r - g) / d + 4;
    h = (h * 60 + 360) % 360;
  }
  if (v >= 0.3 && ((h >= 178 && h < 197 && s >= 0.2) || (h >= 197 && h <= 215 && s >= 0.42))) return WATER;
  if (s < 0.2 && v >= 0.15 && v < 0.54 && b > r + 3) return ROAD;                                  // asphalt: a cool grey
  if ((s < 0.13 && v >= 0.54) || ((h < 18 || h > 345) && s >= 0.3 && v > 0.25) || (h >= 190 && h <= 222 && s >= 0.2 && s < 0.42)) return HOUSE; // walls, red and blue roofs
  // canopy is bluer than any grass, and a cone's faces are darker than ground: the far ground's forest tint is as blue but lighter
  if (h >= 114 && h < 175 && s >= 0.2 && (v < 0.43 || (h >= 132 && v < 0.52))) return TREE;
  return TERRAIN;
}

function classes(img, n) {
  const out = new Uint8Array(n);
  for (let i = 0; i < n; i++) out[i] = classify(img[i * 4], img[i * 4 + 1], img[i * 4 + 2]);
  return out;
}

// ---- the comparison ----

// The difference that 99 of 100 counted pixels are at or under (hist: pixels by difference, 0 to 255).
export function percentile99(hist) {
  const all = hist.reduce((a, n) => a + n, 0);
  for (let d = 0, seen = 0; d < hist.length; d++) {
    seen += hist[d];
    if (all && seen >= 0.99 * all) return d;
  }
  return 0;
}

// The least difference (largest channel) between pixel i of `a` and the 3 x 3 pixels round its place in `b`: an edge that moved by one
// pixel, or was smoothed differently, is no difference.
function nearest(a, b, x, y, width, height) {
  const i = (y * width + x) * 4;
  let best = 255;
  for (let dy = -1; dy <= 1; dy++) {
    const yy = y + dy;
    if (yy < 0 || yy >= height) continue;
    for (let dx = -1; dx <= 1; dx++) {
      const xx = x + dx;
      if (xx < 0 || xx >= width) continue;
      const j = (yy * width + xx) * 4;
      const d = Math.max(Math.abs(a[i] - b[j]), Math.abs(a[i + 1] - b[j + 1]), Math.abs(a[i + 2] - b[j + 2]));
      if (d < best) best = d;
    }
  }
  return best;
}

// standin and truth are { img, black, white }; ring is STANDIN_RING or DETAIL_RING.
export function compare(standin, truth, width, height, view, rings = STANDIN_RING) {
  const n = width * height;
  const ta = distances(standin.black, standin.white), tb = distances(truth.black, truth.white);
  if (!tb.some((v) => v > 1)) throw new Error('every distance is zero: build/worldvk-rustc has no FANG_VK_RANGE (rebuild: bash tools/wsl.sh tools/build-vk-rustc.sh)');
  const ca = chunkRings(ta, width, height, view, rings.disc), cb = chunkRings(tb, width, height, view, rings.disc);
  const clsA = classes(standin.img, n), clsB = classes(truth.img, n);
  const sky = RANGE_END * 0.995;
  const inRing = (c) => c >= rings.from && c <= rings.to;
  const mask = new Uint8Array(n), diff = new Uint8Array(n), cause = new Uint8Array(n);
  const hist = new Array(256).fill(0);
  const byClass = [0, 0, 0, 0, 0];
  const matrix = CLASSES.map(() => [0, 0, 0, 0, 0]); // differing pixels: [class in truth][class in stand-in]
  const tone = [0, 0, 0];
  let ring = 0, over = 0, sum = 0, near = 0, nearDiff = 0, ground = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = y * width + x, j = i * 4;
      const a = standin.img, b = truth.img;
      if (ta[i] < sky && tb[i] < sky && ca[i] <= rings.near && cb[i] <= rings.near) {
        near++;
        if (a[j] !== b[j] || a[j + 1] !== b[j + 1] || a[j + 2] !== b[j + 2]) nearDiff++;
      }
      // the truth's surface is in the ring, or only the stand-in's is (something drawn there that reality does not have)
      const hit = (tb[i] < sky && inRing(cb[i])) || (ta[i] < sky && inRing(ca[i]) && (tb[i] >= sky || cb[i] > rings.to));
      if (!hit) continue;
      mask[i] = 1;
      ring++;
      const d = Math.max(nearest(a, b, x, y, width, height), nearest(b, a, x, y, width, height));
      diff[i] = d;
      hist[d]++;
      sum += d;
      const p = clsA[i], q = clsB[i];
      // the more particular thing of the two names the cause
      cause[i] = p === WATER || q === WATER ? WATER : p === HOUSE || q === HOUSE ? HOUSE : p === ROAD || q === ROAD ? ROAD : p === TREE || q === TREE ? TREE : TERRAIN;
      if (p === TERRAIN && q === TERRAIN) {
        ground++;
        for (let c = 0; c < 3; c++) tone[c] += a[j + c] - b[j + c];
      }
      if (d > THRESHOLD) {
        over++;
        byClass[cause[i]]++;
        matrix[q][p]++;
      }
    }
  }
  return {
    width, height, mask, diff, cause,
    stats: {
      ring, ringShare: ring / n, over, sum,
      differ: ring ? over / ring : 0, mean: ring ? sum / ring : 0, p99: percentile99(hist), hist,
      byClass: Object.fromEntries(CLASSES.map((c, k) => [c, ring ? byClass[k] / ring : 0])),
      truthToStandin: matrix,
      groundTone: ground ? tone.map((v) => Math.round(v / ground * 10) / 10) : [0, 0, 0], // stand-in minus truth, ground in both
      near, nearDiff: near ? nearDiff / near : 0,
    },
  };
}

// ---- pictures (RGB) ----

export function toRgb(rgba) {
  const n = rgba.length / 4, out = Buffer.alloc(n * 3);
  for (let i = 0; i < n; i++) rgba.copy(out, i * 3, i * 4, i * 4 + 3);
  return out;
}

// One pixel of the difference picture: the truth in grey (darker outside the ring), and over it, in the ring, the cause's colour as strong
// as the difference (three times amplified).
function diffPixel(r, truth, i, out, at) {
  const j = i * 4;
  const grey = (truth[j] * 3 + truth[j + 1] * 6 + truth[j + 2]) / 10;
  const base = r.mask[i] ? grey * 0.65 : grey * 0.25;
  const k = r.mask[i] && r.diff[i] > THRESHOLD / 2 ? Math.min(1, r.diff[i] * 3 / 255) : 0;
  const tint = TINT[r.cause[i]];
  for (let c = 0; c < 3; c++) out[at + c] = Math.round(base * (1 - k) + tint[c] * k);
}

export function diffPicture(r, truth) {
  const out = Buffer.alloc(r.width * r.height * 3);
  for (let i = 0; i < r.width * r.height; i++) diffPixel(r, truth, i, out, i * 3);
  return png(r.width, r.height, out);
}

// The worst places: up to `rows` windows of 200 x 112 pixels that do not overlap, by the sum of the differences over the threshold.
export function worstWindows(r, rows = 3, w = 200, h = 112) {
  const { width, height } = r;
  const acc = new Float64Array((width + 1) * (height + 1));
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = y * width + x;
      const v = r.mask[i] && r.diff[i] > THRESHOLD ? r.diff[i] : 0;
      acc[(y + 1) * (width + 1) + x + 1] = v + acc[y * (width + 1) + x + 1] + acc[(y + 1) * (width + 1) + x] - acc[y * (width + 1) + x];
    }
  }
  const found = [];
  while (found.length < rows) {
    let best = null;
    for (let y = 0; y + h <= height; y += 8) {
      for (let x = 0; x + w <= width; x += 8) {
        if (found.some((f) => Math.abs(f.x - x) < w && Math.abs(f.y - y) < h)) continue;
        const s = acc[(y + h) * (width + 1) + x + w] - acc[y * (width + 1) + x + w] - acc[(y + h) * (width + 1) + x] + acc[y * (width + 1) + x];
        if (s > 0 && (!best || s > best.score)) best = { x, y, w, h, score: s };
      }
    }
    if (!best) break;
    found.push(best);
  }
  return found;
}

// Rows of three, three times enlarged: the stand-in, the truth, the difference.
export function cropPicture(r, standin, truth, windows, k = 3) {
  if (!windows.length) return null;
  const { w, h } = windows[0];
  const gap = 6;
  const width = 3 * w * k + 2 * gap, height = windows.length * h * k + (windows.length - 1) * gap;
  const out = Buffer.alloc(width * height * 3, 255);
  windows.forEach((win, row) => {
    for (let y = 0; y < h * k; y++) {
      for (let x = 0; x < w * k; x++) {
        const i = (win.y + Math.floor(y / k)) * r.width + win.x + Math.floor(x / k);
        const at = (row * (h * k + gap) + y) * width;
        standin.copy(out, (at + x) * 3, i * 4, i * 4 + 3);
        truth.copy(out, (at + w * k + gap + x) * 3, i * 4, i * 4 + 3);
        diffPixel(r, truth, i, out, (at + 2 * (w * k + gap) + x) * 3);
      }
    }
  });
  return png(width, height, out);
}

export function png(width, height, rgb) {
  const chunk = (type, data) => {
    const td = Buffer.concat([Buffer.from(type, 'latin1'), data]);
    const out = Buffer.alloc(td.length + 8);
    out.writeUInt32BE(data.length, 0);
    td.copy(out, 4);
    out.writeUInt32BE(crc32(td), td.length + 4);
    return out;
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 2; // RGB
  const stride = width * 3;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) rgb.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
