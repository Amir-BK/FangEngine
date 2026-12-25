// pop.mjs - the driver of tools/check-pop.sh (usage there): renders every view twice with build/worldvk-rustc (chunk view 24 and 44, or with
// --detail the detail radius 16 and 24, offscreen), compares the ring between them (compare.mjs) and writes numbers and pictures to
// build/pop/. --motion is motion.mjs.
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnGame } from '../../bridge/gameproc.mjs';
import { CLASSES, DETAIL_RING, STANDIN_RING, THRESHOLD, compare, cropPicture, diffPicture, percentile99, png, toRgb, worstWindows } from './compare.mjs';
import { motion } from './motion.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const OUT = resolve(ROOT, 'build/pop');
const FRAMES = 24;  // frames of 100 ms before the picture: the camera's automatic pitch has settled, every stand-in tile is built
const SIZE = '1280x720';
const STANDIN_VIEW = 24;
const TRUTH_VIEW = 44;

// What the views of an island's mountains need besides (docs/design/mountains.md).
const ISLE = { FANG_ISLAND: '1', FANG_RIVERS: '1', FANG_FLOW: '1', FANG_ROADS: '1', FANG_CIVIC: '1', FANG_HOUSES: '1' };

// name: [x, y, alt (game units, 3 cm), heading, pitch, settings of its own]. Default seed, FANG_RELIEF=1. Each place is framed so that it lies in the ring.
export const VIEWS = {
  'roads-low': [1627130, -262805, 3000, 297, -8],        // open country with roads
  'roads-mid': [1627130, -262805, 9000, 297, -10],
  'roads-high': [1627130, -262805, 12000, 297, -12],
  'lakes-low': [1625113, -263705, 3000, 60, -8],         // lakes (and a village on one)
  'lakes-mid': [1625113, -263705, 9000, 60, -10],
  'lakes-high': [1625113, -263705, 12000, 60, -12],
  'airfield-low': [1632000, -212432, 3000, 270, -8],     // the airfield at 1595953,-212432, a kilometre west
  'airfield-mid': [1632000, -212432, 9000, 270, -10],
  'airfield-high': [1632000, -212432, 12000, 270, -12],
  'town-low': [1642010, -255223, 3000, 297, -8],         // a village's edge
  'town-mid': [1642010, -255223, 9000, 297, -10],
  'town-high': [1642010, -255223, 12000, 297, -12],
  'foot-mid': [1567000, -249000, 9000, 257, -8],         // a mountain's foot: the trees end and the slope begins in the ring
  'foot-high': [1567000, -249000, 12000, 257, -8],
  'snow-lodge': [101000, 204000, 11500, 315, -3, ISLE],  // the ski lodge and the cable car over it
  'snow-ridge': [91000, 150000, 13500, 310, -4, ISLE],   // the snow line across a ridge, bare and steep on one side
  'snow-line': [48000, 176000, 13500, 90, -4, ISLE],     // ragged patches of it on easy ground
};
const QUICK = ['roads-mid', 'lakes-mid', 'town-mid'];

// --detail: the same places, seen from about 370 m nearer (so that they lie 540 to 720 m ahead) and from lower down.
export const DETAIL_VIEWS = {
  'roads-low': [1616171, -268389, 1500, 297, -5],
  'roads-mid': [1616171, -268389, 3500, 297, -10],
  'roads-high': [1616171, -268389, 6000, 297, -15],
  'lakes-low': [1635765, -269855, 1500, 60, -5],
  'lakes-mid': [1635765, -269855, 3500, 60, -10],
  'lakes-high': [1635765, -269855, 6000, 60, -15],
  'airfield-low': [1616953, -212432, 1500, 270, -5],
  'airfield-mid': [1616953, -212432, 3500, 270, -10],
  'airfield-high': [1616953, -212432, 6000, 270, -15],
  'town-low': [1631051, -260807, 1500, 297, -5],
  'town-mid': [1631051, -260807, 3500, 297, -10],
  'town-high': [1631051, -260807, 6000, 297, -15],
  'foot-mid': [1555020, -246233, 3500, 257, -7],
  'foot-high': [1555020, -246233, 6000, 257, -10],
};

// The two renders of each mode: [what is measured, what it should look like], the ring, and the tool's own --null pair.
const MODES = {
  standin: {
    views: VIEWS, prefix: '', ring: STANDIN_RING,
    a: { FANG_VK_VIEW: String(STANDIN_VIEW) }, b: { FANG_VK_VIEW: String(TRUTH_VIEW) }, nil: { FANG_VK_VIEW: '48' },
    title: `chunk view ${STANDIN_VIEW} (stand-ins beyond 720 m) against ${TRUTH_VIEW}`,
  },
  detail: {
    views: DETAIL_VIEWS, prefix: 'detail-', ring: DETAIL_RING,
    a: { FANG_VK_VIEW: '24', FANG_VK_DETAIL: '16' }, b: { FANG_VK_VIEW: '24', FANG_VK_DETAIL: '24' }, nil: { FANG_VK_VIEW: '24', FANG_VK_DETAIL: '32' },
    title: 'detail radius 16 (far variant beyond 480 m) against 24, ring 18 to 24 chunks',
  },
};

// Git Bash path -> the WSL distro's
function wslPath(p) {
  const m = /^([A-Za-z]):(.*)$/.exec(p.replace(/\\/g, '/'));
  return m ? `/mnt/${m[1].toLowerCase()}${m[2]}` : p;
}

// The three frames of one run: the picture, then the black and white range frames (FANG_VK_RANGE, main.rs).
async function render(view, settings, extra) {
  const env = {
    VK_ICD_FILENAMES: '/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json', LD_LIBRARY_PATH: '/usr/lib/wsl/lib',
    FANG_PLAIN: '1', FANG_RELIEF: '1', FANG_VK_FAR: '1', ...view[5], ...extra,
    // the measurement's own settings, which FANG_X=value cannot change
    FANG_VK_SIZE: SIZE, FANG_VK_HUD: '0', FANG_VK_FILL: '1', FANG_VK_TREES_RATE: '4000', ...settings, FANG_VK_START: view.slice(0, 5).join(','), FANG_VK_RANGE: String(FRAMES + 1),
  };
  const bin = `${wslPath(ROOT)}/build/worldvk-rustc`;
  const args = ['-d', 'rattle', '-u', 'root', '--', 'env', ...Object.entries(env).map(([k, v]) => `${k}=${v}`), bin];
  let log = '';
  const game = spawnGame('wsl', args, { onStderr: (s) => { log = (log + s).slice(-4000); } });
  try {
    const size = await game.ready;
    const frames = [];
    for (let i = 1; i <= FRAMES + 2; i++) {
      const f = await game.step(0, 100);
      if (i >= FRAMES) frames.push(Buffer.from(f));
    }
    return { ...size, img: frames[0], black: frames[1], white: frames[2] };
  } catch (e) {
    throw new Error(`${e.message}\n${log}`);
  } finally {
    await game.close();
  }
}

async function runView(name, v, opt) {
  const view = { x: v[0], y: v[1], alt: v[2], heading: v[3], pitch: v[4] };
  const file = opt.prefix + name;
  const [a, b] = await Promise.all([render(v, opt.nul ? opt.mode.nil : opt.mode.a, opt.env), render(v, opt.mode.b, opt.env)]);
  const r = compare(a, b, a.width, a.height, view, opt.mode.ring);
  const files = {
    standin: resolve(OUT, `${file}-standin.png`), truth: resolve(OUT, `${file}-truth.png`),
    diff: resolve(OUT, `${file}-diff.png`), crop: resolve(OUT, `${file}-crop.png`),
  };
  for (const f of Object.values(files)) rmSync(f, { force: true });
  writeFileSync(files.standin, png(a.width, a.height, toRgb(a.img)));
  writeFileSync(files.truth, png(b.width, b.height, toRgb(b.img)));
  writeFileSync(files.diff, diffPicture(r, b.img));
  const windows = worstWindows(r);
  const crop = cropPicture(r, a.img, b.img, windows);
  if (crop) writeFileSync(files.crop, crop);
  else delete files.crop;
  return { name: opt.mode.prefix + name, view, ...r.stats, windows, files };
}

const pct = (v) => (v * 100).toFixed(1).padStart(5);

function line(label, s) {
  const causes = CLASSES.map((c) => `${c} ${pct(s.byClass[c])}`).join('  ');
  return `${label.padEnd(20)} ring ${pct(s.ringShare)}%  differ ${pct(s.differ)}%  mean ${s.mean.toFixed(1).padStart(5)}  p99 ${String(s.p99).padStart(3)} | ${causes} | ground tone ${s.groundTone.join(',')} | near ${pct(s.nearDiff)}%`;
}

// The views pooled by their ring pixels.
function total(results) {
  const ring = results.reduce((a, r) => a + r.ring, 0) || 1;
  const near = results.reduce((a, r) => a + r.near, 0) || 1;
  const wsum = (f) => results.reduce((a, r) => a + f(r) * r.ring, 0) / ring;
  const hist = new Array(256).fill(0);
  for (const r of results) r.hist.forEach((n, d) => { hist[d] += n; });
  return {
    ringShare: results.reduce((a, r) => a + r.ringShare, 0) / results.length,
    differ: wsum((r) => r.differ), mean: wsum((r) => r.mean), p99: percentile99(hist),
    byClass: Object.fromEntries(CLASSES.map((c) => [c, wsum((r) => r.byClass[c])])),
    groundTone: [0, 1, 2].map((k) => Math.round(wsum((r) => r.groundTone[k]) * 10) / 10),
    nearDiff: results.reduce((a, r) => a + r.nearDiff * r.near, 0) / near,
  };
}

async function main(argv) {
  if (argv.includes('--motion')) return motion(argv.filter((a) => a !== '--motion'));
  const mode = argv.includes('--detail') ? MODES.detail : MODES.standin;
  argv = argv.filter((a) => a !== '--detail');
  const opt = { quick: false, json: false, nul: false, mode, env: {}, names: [], custom: [] };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--quick') opt.quick = true;
    else if (a === '--json') opt.json = true;
    else if (a === '--null') opt.nul = true;
    else if (a === '--view') {
      const v = String(argv[++i]).split(',').map(Number);
      if (v.length !== 5 || v.some((n) => !Number.isFinite(n))) throw new Error('--view wants X,Y,ALT,HEADING,PITCH');
      opt.custom.push(v);
    } else if (/^FANG_[A-Z_]+=\S*$/.test(a)) opt.env[a.slice(0, a.indexOf('='))] = a.slice(a.indexOf('=') + 1);
    else if (Object.hasOwn(mode.views, a)) opt.names.push(a);
    else throw new Error(`unknown argument ${a} (views: ${Object.keys(mode.views).join(' ')})`);
  }
  opt.prefix = (opt.nul ? 'null-' : '') + mode.prefix;
  if (!existsSync(resolve(ROOT, 'build/worldvk-rustc'))) throw new Error('build/worldvk-rustc is missing: bash tools/wsl.sh tools/build-vk-rustc.sh');
  mkdirSync(OUT, { recursive: true });
  let todo = opt.names.length ? opt.names : opt.custom.length ? [] : opt.quick ? QUICK : Object.keys(mode.views);
  todo = [...todo.map((n) => [n, mode.views[n]]), ...opt.custom.map((v, k) => [`view${k + 1}`, v])];
  console.log(`check-pop: ${todo.length} views, ${opt.nul ? `--null (${JSON.stringify(mode.nil)} against ${JSON.stringify(mode.b)}: everything must be 0)` : mode.title}; ring and causes in % of ring pixels, differ: over ${THRESHOLD}/255; near: must be 0`);
  const t0 = Date.now();
  const results = [];
  // two views at a time (four renderers): more only queue for the GPU
  let next = 0;
  const lines = new Array(todo.length);
  let shown = 0;
  const worker = async () => {
    while (next < todo.length) {
      const k = next++;
      const r = await runView(todo[k][0], todo[k][1], opt);
      results[k] = r;
      lines[k] = line(r.name, r);
      while (lines[shown]) console.log(lines[shown++]);
    }
  };
  await Promise.all([worker(), worker()]);
  const sum = total(results);
  for (const r of results) delete r.hist;
  console.log(line('TOTAL', sum));
  console.log(`pictures: ${OUT}/${opt.prefix}NAME-{crop,diff,standin,truth}.png (crop: the worst places; stand-in | truth | difference)`);
  if (opt.json) {
    const file = resolve(OUT, `${opt.prefix}pop.json`);
    writeFileSync(file, JSON.stringify({ standin: opt.nul ? mode.nil : mode.a, truth: mode.b, ring: mode.ring, threshold: THRESHOLD, classes: CLASSES, total: sum, views: results }, null, 1));
    console.log(`json: ${file}`);
  }
  console.log(`done in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
}

main(process.argv.slice(2)).catch((e) => {
  console.error(`check-pop: ${e.message}`);
  process.exit(1);
});
