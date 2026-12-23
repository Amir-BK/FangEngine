#!/bin/bash
# Checks tools/feedback/clip.mjs (docs/design/feedback.md, step 4) on made-up frames: clip.png and sheet.png are read back by Pillow (an independent
# decoder) and compared with what the frames should give; bad input is refused with exit 2; a 45-pair speed case must finish in 25 s.
# Usage: bash tools/check-clip.sh     prints PASS or FAIL per check; exit 1 on any FAIL. Needs node (SKIP without it) and Python with Pillow (SKIP without it).
# Its folder is build/clip-check/, made anew each time.
[ "$1" = "--help" ] && { sed -n '2,4p' "$0"; exit 0; }
cd "$(dirname "$0")/.."
command -v node >/dev/null 2>&1 || { echo "SKIP clip: node not found"; exit 0; }
PY=""
for p in python python3; do
  if "$p" -c "import PIL" >/dev/null 2>&1; then PY=$p; break; fi
done
[ -n "$PY" ] || { echo "SKIP clip: Python with Pillow not found (it decodes the outputs)"; exit 0; }
START=$(date +%s%3N)
D=build/clip-check
rm -rf "$D"; mkdir -p "$D"
fails=0; checks=0
ok() { checks=$((checks + 1)); if [ "$2" = 0 ]; then echo "PASS clip: $1"; else echo "FAIL clip: $1"; fails=$((fails + 1)); fi; }

cat > "$D/gen.mjs" <<'EOF'
// gen.mjs - writes the made-up frames of check-clip.sh under DIR (deterministic): NUMBER.png and NUMBER.ppm, and cases.txt for the verified cases.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';

const DIR = process.argv[2];
const SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const WHITE = [255, 255, 255];
const RED = [255, 0, 0];
const GREEN = [0, 255, 0];
let seed = 7;
const rnd = () => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return (seed >>> 16) & 255; };

function frame(w, h, spots = []) { // black, with [x, y, w, h, colour] boxes
  const img = { w, h, rgb: Buffer.alloc(w * h * 3) };
  for (const [x0, y0, sw, sh, col] of spots) {
    for (let y = y0; y < y0 + sh; y++) {
      for (let x = x0; x < x0 + sw; x++) if (x >= 0 && y >= 0 && x < w && y < h) img.rgb.set(col, (y * w + x) * 3);
    }
  }
  return img;
}
function noise(w, h) {
  const img = { w, h, rgb: Buffer.alloc(w * h * 3) };
  for (let i = 0; i < img.rgb.length; i++) img.rgb[i] = rnd();
  return img;
}
function blocks(w, h, fn) { // constant 2x2 blocks; fn(bx, by) gives the colour
  const img = { w, h, rgb: Buffer.alloc(w * h * 3) };
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) img.rgb.set(fn(x >> 1, y >> 1), (y * w + x) * 3);
  return img;
}
function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}
function forward(f, cur, prev, bpp) {
  const out = Buffer.alloc(cur.length);
  for (let i = 0; i < cur.length; i++) {
    const a = i >= bpp ? cur[i - bpp] : 0;
    const b = prev[i];
    const c = i >= bpp ? prev[i - bpp] : 0;
    const p = [0, a, b, (a + b) >> 1, paeth(a, b, c)][f];
    out[i] = (cur[i] - p) & 255;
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
function png(img, { colour = 2, depth = 8, filterOf = (y) => y % 5 } = {}) { // every row gets filterOf(y); 16-bit rows get filter 0
  const n = colour === 6 ? 4 : 3;
  const bpp = (n * depth) / 8;
  const stride = img.w * bpp;
  const rows = [];
  let prev = Buffer.alloc(stride);
  for (let y = 0; y < img.h; y++) {
    const cur = Buffer.alloc(stride);
    for (let x = 0; x < img.w; x++) {
      const p = (y * img.w + x) * 3;
      const s = [img.rgb[p], img.rgb[p + 1], img.rgb[p + 2]];
      if (n === 4) s.push((x * 5 + y * 3) & 255); // alpha, which the reader drops
      s.forEach((v, c) => {
        if (depth === 16) { cur[(x * n + c) * 2] = v; cur[(x * n + c) * 2 + 1] = v; } else cur[x * n + c] = v;
      });
    }
    const f = depth === 16 ? 0 : filterOf(y);
    rows.push(Buffer.from([f]), forward(f, cur, prev, bpp));
    prev = cur;
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(img.w, 0);
  ihdr.writeUInt32BE(img.h, 4);
  ihdr.set([depth, colour, 0, 0, 0], 8);
  return { ext: 'png', data: Buffer.concat([SIG, chunk('IHDR', ihdr), chunk('IDAT', deflateSync(Buffer.concat(rows))), chunk('IEND', Buffer.alloc(0))]) };
}
const ppm = (img) => ({ ext: 'ppm', data: Buffer.concat([Buffer.from(`P6\n${img.w} ${img.h}\n255\n`, 'latin1'), img.rgb]) });

function emit(dir, items) {
  mkdirSync(dir, { recursive: true });
  items.forEach((item, i) => writeFileSync(join(dir, `${String(item.n ?? i + 1).padStart(6, '0')}.${item.ext}`), item.data));
}

const A = () => frame(16, 8, [[1, 1, 2, 2, WHITE]]);
const B = () => frame(16, 8, [[6, 3, 3, 2, RED]]);
const C = () => frame(16, 8, [[6, 3, 3, 2, RED], [12, 6, 2, 2, GREEN]]);
// name, width, fps, before frames, after frames
const cases = [
  ['filters', 480, 15,
    [0, 1, 2].map((f) => png(noise(16, 8), { filterOf: (y) => (y + f) % 5 })),
    [0, 1, 2].map((f) => png(noise(16, 8), { colour: 6, filterOf: (y) => (2 * y + f) % 5 }))],
  ['ppm', 480, 15, [0, 1, 2].map(() => ppm(noise(16, 8))), [0, 1, 2].map(() => ppm(noise(16, 8)))],
  ['scaled', 4, 15,
    [0, 1].map((f) => png(blocks(8, 4, (bx, by) => [bx * 60, by * 100, 7 + f]))),
    [0, 1].map((f) => png(blocks(8, 4, (bx, by) => [200 - bx * 40, 30 + by * 90, 99 + f])))],
  ['folding', 480, 15, [A(), A(), B(), B(), C()].map((i) => png(i)), [A(), A(), B(), C(), C()].map((i) => png(i))],
  ['unequal', 480, 15, [A(), B()].map((i) => png(i)), [A(), A(), B(), C()].map((i) => png(i))],
  // numbers: one run starts later, lacks one in the middle and goes on longer
  ['numbers', 480, 15, [A(), B(), C()].map((i, k) => ({ ...png(i), n: [4, 8, 12][k] })), [B(), A(), C(), B()].map((i, k) => ({ ...png(i), n: [8, 12, 20, 24][k] }))],
  ['identical', 480, 15, [A(), B(), C()].map((i) => png(i)), [A(), B(), C()].map((i) => png(i))],
  ['sizes', 480, 15, [A(), B()].map((i) => png(i)),
    [frame(12, 6, [[1, 1, 2, 2, WHITE]]), frame(12, 6, [[6, 3, 3, 2, RED]])].map((i) => png(i))],
  ['single', 480, 15, [png(A())], [png(B())]],
  ['sheetdiff', 480, 15, [frame(16, 8), frame(16, 8)].map((i) => png(i)),
    [0, 1].map(() => png(frame(16, 8, [[3, 2, 1, 1, [10, 0, 0]]])))],
];
const manifest = [];
for (const [name, width, fps, before, after] of cases) {
  emit(join(DIR, name, 'before'), before);
  emit(join(DIR, name, 'after'), after);
  manifest.push(`${name} ${width} ${fps}`);
}
writeFileSync(join(DIR, 'cases.txt'), manifest.join('\n') + '\n');

// refusals: a broken PNG, a flipped byte (CRC), a 16-bit PNG, an empty folder, a PPM with maxval 65535
const good = png(A());
const broken = { ext: 'png', data: good.data.subarray(0, good.data.length - 30) };
const flipped = { ext: 'png', data: Buffer.from(good.data) };
flipped.data[flipped.data.length - 20] ^= 0xff;
const sixteen = png(noise(16, 8), { depth: 16 });
const maxval = { ext: 'ppm', data: Buffer.concat([Buffer.from('P6\n16 8\n65535\n', 'latin1'), Buffer.alloc(16 * 8 * 6, 7)]) };
const refusals = { broken: [broken], corrupt: [flipped], sixteen: [sixteen], empty: [], maxval: [maxval] };
for (const [name, before] of Object.entries(refusals)) {
  emit(join(DIR, `refuse-${name}`, 'before'), before);
  emit(join(DIR, `refuse-${name}`, 'after'), [good]);
}

// the speed case: 45 pairs of 1280x720 frames; after equals before except the last pair, whose top 72 rows change
const W = 1280;
const H = 720;
const before = [];
for (let f = 0; f < 45; f++) {
  const rgb = Buffer.alloc(W * H * 3);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const p = (y * W + x) * 3;
      rgb[p] = (x + y + f * 3) & 255;
      rgb[p + 1] = (x + f * 3 + 40) & 255;
      rgb[p + 2] = (y + f * 3 + 80) & 255;
    }
  }
  before.push({ w: W, h: H, rgb });
}
const after = before.map((img, f) => {
  if (f !== 44) return img;
  const rgb = Buffer.from(img.rgb);
  for (let i = 0; i < 72 * W * 3; i++) rgb[i] ^= 1;
  return { w: W, h: H, rgb };
});
emit(join(DIR, 'speed', 'before'), before.map(ppm));
emit(join(DIR, 'speed', 'after'), after.map(ppm));
EOF
cat > "$D/verify.py" <<'EOF'
# verify.py - reads what tools/feedback/clip.mjs wrote (Pillow decodes it) and compares it with what the frames should give.
import math, os, re, struct, sys
import PIL
from PIL import Image

D, MANIFEST = sys.argv[1], sys.argv[2]
RED, GREEN, GREY, DARK = (200, 60, 60), (60, 170, 80), (128, 128, 128), (70, 70, 70)
BAR, GAP = 8, 4
fails = 0
print(f'decoder: Pillow {PIL.__version__} (Python {sys.version.split()[0]})')

def check(case, name, ok, detail=''):
    global fails
    if ok:
        print(f'PASS clip: {case}: {name}')
    else:
        fails += 1
        print(f'FAIL clip: {case}: {name}' + (f' ({detail})' if detail else ''))

def listing(d):
    fr = []
    for n in os.listdir(d):
        m = re.fullmatch(r'(\d+)\.(png|ppm)', n)
        if m:
            fr.append((int(m.group(1)), os.path.join(d, n)))
    return sorted(fr)

def load(p):  # (w, h, RGB bytes); alpha dropped
    im = Image.open(p)
    im.load()
    im = im.convert('RGB')
    return (im.size[0], im.size[1], im.tobytes())

def box(img, dw, dh):  # the box average, rounded half up
    w, h, px = img
    out = bytearray(dw * dh * 3)
    for y in range(dh):
        y0 = (y * h) // dh
        y1 = max(y0 + 1, ((y + 1) * h) // dh)
        for x in range(dw):
            x0 = (x * w) // dw
            x1 = max(x0 + 1, ((x + 1) * w) // dw)
            n = (x1 - x0) * (y1 - y0)
            for c in range(3):
                s = 0
                for yy in range(y0, y1):
                    for xx in range(x0, x1):
                        s += px[(yy * w + xx) * 3 + c]
                out[(y * dw + x) * 3 + c] = (s + n // 2) // n
    return (dw, dh, bytes(out))

def fit(img, maxw):
    w, h, _ = img
    dw = min(maxw, w)
    if dw == w:
        return img
    return box(img, dw, max(1, math.floor(h * dw / w + 0.5)))

def setrow(buf, W, y, x0, n, col):
    for x in range(x0, x0 + n):
        buf[(y * W + x) * 3:(y * W + x) * 3 + 3] = bytes(col)

def paste(buf, W, img, x0, y0):
    w, h, px = img
    for y in range(h):
        buf[((y0 + y) * W + x0) * 3:((y0 + y) * W + x0 + w) * 3] = px[y * w * 3:(y + 1) * w * 3]

def compose(b, a, bc, ac):
    W = b[0] + GAP + a[0]
    H = BAR + max(b[1], a[1])
    buf = bytearray(W * H * 3)
    for y in range(BAR):
        setrow(buf, W, y, 0, b[0], bc)
        setrow(buf, W, y, b[0] + GAP, a[0], ac)
    paste(buf, W, b, 0, BAR)
    paste(buf, W, a, b[0] + GAP, BAR)
    return (W, H, bytes(buf))

def changed(a, b):  # the smallest rectangle (x, y, w, h) that differs, or None
    W, H, pa = a
    pb = b[2]
    x0, y0, x1, y1 = W, H, -1, -1
    for y in range(H):
        for x in range(W):
            i = (y * W + x) * 3
            if pa[i:i + 3] != pb[i:i + 3]:
                x0, x1, y0, y1 = min(x0, x), max(x1, x), min(y0, y), max(y1, y)
    return None if x1 < 0 else (x0, y0, x1 - x0 + 1, y1 - y0 + 1)

def bar(img, col):
    w, h, px = img
    buf = bytearray(w * (h + BAR) * 3)
    for y in range(BAR):
        setrow(buf, w, y, 0, w, col)
    paste(buf, w, img, 0, BAR)
    return (w, h + BAR, bytes(buf))

def diffc(a, b):
    w, h = min(a[0], b[0]), min(a[1], b[1])
    buf = bytearray(w * h * 3)
    for y in range(h):
        for x in range(w):
            d = max(abs(a[2][(y * a[0] + x) * 3 + c] - b[2][(y * b[0] + x) * 3 + c]) for c in range(3))
            buf[(y * w + x) * 3:(y * w + x) * 3 + 3] = bytes([min(255, d * 4)] * 3)
    return (w, h, bytes(buf))

def expected_sheet(pairs):
    N = len(pairs)
    K = min(6, N)
    idx = [0] if K == 1 else [math.floor(j * (N - 1) / (K - 1) + 0.5) for j in range(K)]
    cols = []
    for k in idx:
        b, a, bc, ac = pairs[k]
        cb, ca = fit(b, 320), fit(a, 320)
        cols.append([bar(cb, bc), bar(ca, ac), bar(diffc(cb, ca), GREY)])
    colW = [max(c[r][0] for r in range(3)) for c in cols]
    rowH = [max(cols[j][r][1] for j in range(K)) for r in range(3)]
    W = sum(colW) + GAP * (K - 1)
    H = sum(rowH) + GAP * 2
    buf = bytearray(W * H * 3)
    x = 0
    for j in range(K):
        y = 0
        for r in range(3):
            paste(buf, W, cols[j][r], x, y)
            y += rowH[r] + GAP
        x += colW[j] + GAP
    return (W, H, bytes(buf))

def chunks(path):
    data = open(path, 'rb').read()
    if data[:8] != b'\x89PNG\r\n\x1a\n':
        return None
    i, out = 8, []
    while i < len(data):
        n = struct.unpack('>I', data[i:i + 4])[0]
        out.append((data[i + 4:i + 8].decode('latin1'), data[i + 8:i + 8 + n]))
        i += 12 + n
    return out

def u32(b, i):
    return struct.unpack('>I', b[i:i + 4])[0]

def pixel(img, x, y):
    i = (y * img[0] + x) * 3
    return tuple(img[2][i:i + 3])

PINS_CLIP = {'scaled': [((0, 0), RED), ((3, 0), RED), ((4, 0), (0, 0, 0)), ((8, 0), GREEN), ((11, 7), GREEN),
                        ((3, 9), (180, 100, 7)), ((11, 9), (80, 120, 99))]}
PINS_SHEET = {'sheetdiff': [((0, 0), RED), ((0, 20), GREEN), ((0, 40), GREY), ((3, 50), (40, 40, 40)), ((5, 50), (0, 0, 0))]}

def run_case(name, width, fps):
    d = os.path.join(D, name)
    bp, ap = listing(os.path.join(d, 'before')), listing(os.path.join(d, 'after'))
    bi = {n: load(p) for n, p in bp}
    ai = {n: load(p) for n, p in ap}
    numbers = sorted(set(bi) | set(ai))
    N = len(numbers)
    def held(side, n):  # the picture of that number, else the one before it, else the first
        return side[max([m for m in side if m <= n], default=min(side))]
    pairs = [(held(bi, n), held(ai, n), DARK if n > max(bi) else RED, DARK if n > max(ai) else GREEN) for n in numbers]
    # the composites, then the animation: an unchanged one folds into the delay before it
    canv = [compose(fit(b, width), fit(a, width), bc, ac) for b, a, bc, ac in pairs]
    groups, prev = [], None
    for k, c in enumerate(canv):
        ticks = fps if k == N - 1 else 1
        if prev is None:
            groups.append({'rect': (0, 0, c[0], c[1]), 'ticks': ticks, 'canvas': c})
        else:
            r = changed(prev, c)
            if r is None:
                groups[-1]['ticks'] += ticks
            else:
                groups.append({'rect': r, 'ticks': ticks, 'canvas': c})
        prev = c
    # the full-size pairs: the first that differs, and the share of pixels that differ in the last
    first, last = 0, None
    for k in range(N):
        b, a = pairs[k][:2]
        sd = (b[0], b[1]) != (a[0], a[1])
        cnt = 0 if sd else sum(1 for i in range(0, len(b[2]), 3) if b[2][i:i + 3] != a[2][i:i + 3])
        if not first and (sd or cnt > 0):
            first = k + 1
        if k == N - 1:
            last = (sd, cnt, b[0], b[1], a[0], a[1])
    sd, cnt, bw, bh, aw, ah = last
    P = 'size' if sd else f'{cnt / (bw * bh) * 100:.1f}%'
    line = f'clip frames={N} before={bw}x{bh} after={aw}x{ah} differs={P} first={first}'
    if max(bi) != max(ai):
        line += f' before-ends={max(bi)}' if max(bi) < max(ai) else f' after-ends={max(ai)}'
    got = open(os.path.join(d, 'stdout')).read()
    check(name, 'stdout line is the expected one', got == line + '\n', f'got {got.strip()!r}, expected {line!r}')

    clip = os.path.join(d, 'out', 'clip.png')
    ch = chunks(clip)
    check(name, 'clip.png is a PNG', ch is not None)
    if ch is not None:
        actl = [b for t, b in ch if t == 'acTL']
        check(name, 'acTL: frame count and num_plays 0',
              len(actl) == 1 and u32(actl[0], 0) == len(groups) and u32(actl[0], 4) == 0,
              f'{[u32(b, 0) for t, b in ch if t == "acTL"]} vs {len(groups)}')
        seqs = [u32(b, 0) for t, b in ch if t in ('fcTL', 'fdAT')]
        check(name, 'sequence numbers count up from 0 over fcTL and fdAT', seqs == list(range(len(seqs))), str(seqs[:12]))
        fctl = [b for t, b in ch if t == 'fcTL']
        bad = []
        for i, g in enumerate(groups):
            b = fctl[i]
            rect = (u32(b, 12), u32(b, 16), u32(b, 4), u32(b, 8))
            dl = (struct.unpack('>H', b[20:22])[0], struct.unpack('>H', b[22:24])[0])
            if rect != g['rect'] or dl != (g['ticks'], fps) or b[24] != 0 or b[25] != 0:
                bad.append(f'frame {i}: rect {rect} want {g["rect"]}, delay {dl} want {(g["ticks"], fps)}, dispose {b[24]} blend {b[25]}')
        check(name, 'frame rectangles are the smallest changed ones; delays and dispose/blend right', not bad, '; '.join(bad[:3]))
    im = Image.open(clip)
    n = getattr(im, 'n_frames', 1)
    mism, dur = [], []
    decoded = []
    for i, g in enumerate(groups):
        if i >= n:
            mism.append(f'frame {i} missing'); break
        im.seek(i)
        f = (im.size[0], im.size[1], im.convert('RGB').tobytes())
        decoded.append(f)
        if f != g['canvas']:
            mism.append(f'frame {i} differs')
        dur.append(abs(float(im.info.get('duration', -1e9)) - g['ticks'] * 1000 / fps) < 1.0)
    check(name, 'Pillow reads the same number of frames', n == len(groups), f'{n} vs {len(groups)}')
    check(name, 'every composed frame equals the expected composite', not mism, '; '.join(mism[:3]))
    check(name, 'Pillow durations match the delays', all(dur) and len(dur) == len(groups))
    for (x, y), col in PINS_CLIP.get(name, []):
        check(name, f'pixel ({x},{y}) of frame 0 is {col}', pixel(decoded[0], x, y) == col, f'got {pixel(decoded[0], x, y)}')

    sheet = os.path.join(d, 'out', 'sheet.png')
    sch = chunks(sheet)
    check(name, 'sheet.png is a still PNG', sch is not None and not any(t == 'acTL' for t, _ in sch))
    sh = Image.open(sheet).convert('RGB')
    got_sheet = (sh.size[0], sh.size[1], sh.tobytes())
    exp = expected_sheet(pairs)
    check(name, f'sheet.png is the expected sheet ({exp[0]}x{exp[1]})', got_sheet[:2] == exp[:2] and got_sheet[2] == exp[2],
          f'size {got_sheet[0]}x{got_sheet[1]}')
    for (x, y), col in PINS_SHEET.get(name, []):
        check(name, f'sheet pixel ({x},{y}) is {col}', pixel(got_sheet, x, y) == col, f'got {pixel(got_sheet, x, y)}')

for line in open(MANIFEST):
    if line.strip():
        name, width, fps = line.split()
        run_case(name, int(width), int(fps))
print(f'verify: {fails} FAIL')
sys.exit(1 if fails else 0)
EOF
node "$D/gen.mjs" "$D" || { echo "FAIL clip: the made-up frames could not be written"; exit 1; }
ok "made-up frames written ($D)" 0

# node: --help exits 0, an unknown option and a missing folder exit 2
node tools/feedback/clip.mjs --help > "$D/help.txt" 2>&1; ok "--help prints the usage and exits 0" $([ $? = 0 ] && grep -q '^usage:' "$D/help.txt"; echo $?)
node tools/feedback/clip.mjs "$D/filters/before" "$D/filters/after" "$D/x" --frob > /dev/null 2> "$D/err.txt"; rc=$?
ok "an unknown option exits 2 with a message" $([ $rc = 2 ] && [ -s "$D/err.txt" ]; echo $?)
node tools/feedback/clip.mjs "$D/none" "$D/filters/after" "$D/x" > /dev/null 2> "$D/err.txt"; rc=$?
ok "a missing folder exits 2 with a message" $([ $rc = 2 ] && [ -s "$D/err.txt" ]; echo $?)

# the verified cases: exit 0, then Pillow reads the outputs back
while read -r name width fps; do
  node tools/feedback/clip.mjs "$D/$name/before" "$D/$name/after" "$D/$name/out" --width "$width" --fps "$fps" > "$D/$name/stdout" 2> "$D/$name/stderr"
  rc=$?
  ok "$name: runs and exits 0" $([ $rc = 0 ] && [ ! -s "$D/$name/stderr" ]; echo $?)
done < "$D/cases.txt"
"$PY" "$D/verify.py" "$D" "$D/cases.txt" > "$D/verify.out" 2>&1; vrc=$?
cat "$D/verify.out"
[ $vrc = 0 ] || { fails=$((fails + 1)); }
checks=$((checks + 1))

# refusals: exit 2, nothing on stdout, a message on stderr
for name in broken corrupt sixteen empty maxval; do
  node tools/feedback/clip.mjs "$D/refuse-$name/before" "$D/refuse-$name/after" "$D/refuse-$name/out" > "$D/refuse-$name.stdout" 2> "$D/refuse-$name.stderr"
  rc=$?
  ok "refused: $name exits 2 with a message" $([ $rc = 2 ] && [ ! -s "$D/refuse-$name.stdout" ] && grep -q '^clip: ' "$D/refuse-$name.stderr"; echo $?)
done
[ -e "$D/refuse-broken/out/clip.png" ] && ok "refused: no output is written" 1 || ok "refused: no output is written" 0

# the speed case
S0=$(date +%s%3N)
node tools/feedback/clip.mjs "$D/speed/before" "$D/speed/after" "$D/speed/out" > "$D/speed.stdout" 2> "$D/speed.stderr"
rc=$?
S1=$(date +%s%3N)
ms=$((S1 - S0))
line=$(cat "$D/speed.stdout")
ok "speed: 45 pairs of 1280x720 finish in under 25 s ($ms ms)" $([ $rc = 0 ] && [ $ms -lt 25000 ]; echo $?)
want="clip frames=45 before=1280x720 after=1280x720 differs=10.0% first=45"
ok "speed: the line is the one expected (10.0% of the last pair, first pair 45)" $([ "$line" = "$want" ]; echo $?)

# the whole of `report.sh clip`: rattlib's roller as it was at first and as it is
if command -v wsl > /dev/null && git cat-file -e d29cc5f 2> /dev/null; then
  { echo "# session 1 program=roller size=640x360 commit=d29cc5f changed=no"; cat examples/roller/play.txt; } > "$D/roller run.txt"
  bash tools/report.sh clip "$D/roller run.txt" --frame 150 > "$D/whole.out" 2>&1; rc=$?
  O=build/feedback/roller_run.txt.clip
  ok "report.sh clip: 30 frames of two builds of a rattlib program, joined" $([ $rc = 0 ] && grep -q '^clip frames=30 before=640x360 after=640x360 ' "$D/whole.out" && [ -s $O/sheet.png ] && [ -s $O/clip.png ]; echo $?)
  # a report: its own frame, not the session's last; after is the commit its log says fixed it; the pictures go beside it
  P=$D/reports; mkdir -p "$P/R3" "$P/sessions/S7"; cp "$D/roller run.txt" "$P/sessions/S7/tape"
  printf 'report 1\ntext the ball is late\nprogram roller\nsession S7\nframe 90\nbuild commit=d29cc5f changed=no\n' > "$P/R3/report.txt"
  echo "fixed agent commit=$(git rev-parse --short=12 HEAD) as it is" > "$P/R3/log.txt"; was=$(git log -1 --format=%h)
  FANG_REPORTS=$P bash tools/report.sh clip R3 > "$D/r3.out" 2>&1; rc=$?
  ok "report.sh clip R3: up to the report's frame, on its build and on the one that fixed it" $([ $rc = 0 ] && grep -q '^before d29cc5f .*: 22 pictures$\|^before d29cc5f .*: 23 pictures$' "$D/r3.out" && grep -q "^after  $was .*pictures$" "$D/r3.out" && ! grep -q 'ended before' "$D/r3.out"; echo $?)
  FANG_REPORTS=$P bash tools/report.sh show R3 > "$D/r3.show" 2>&1
  ok "report.sh show R3 lists its sheet and its clip" $(grep -q '^sheet: .*R3/sheet.png$' "$D/r3.show" && grep -q '^clip: .*R3/clip.png$' "$D/r3.show" && [ -s "$P/R3/sheet.png" ] && [ -s "$P/R3/clip.png" ]; echo $?)
  bash tools/report.sh clip "$D/roller run.txt" --after d29cc5f > "$D/twice.out" 2>&1; rc=$?
  ok "report.sh clip: the same program twice is refused" $([ $rc = 2 ] && grep -q 'the same program' "$D/twice.out"; echo $?)
fi

echo "clip check: $checks checks, $fails failed, $(( $(date +%s%3N) - START )) ms; outputs read back with Pillow"
[ $fails = 0 ]
