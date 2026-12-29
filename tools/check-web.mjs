// Compares pictures of the browser build with the native Vulkan build's: the same views, rendered offscreen by both on the real GPU, the
// browser's in a hidden Chrome or Edge. Prints PASS or FAIL per view with how far apart they are, and what WebGPU complained about.
// Usage (Git Bash or PowerShell): node tools/check-web.mjs [VIEW ...]        writes build/shots/web-VIEW.png and native-VIEW.png
//   first: bash tools/wsl.sh tools/build-web.sh, and bash tools/wsl.sh tools/build-vk-rustc.sh
//   The two are not equal to the bit (another shader compiler), so a view passes within the limits below.
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';
import { serve, openBrowser } from './web-browser.mjs';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.includes('--help')) {
  console.log(readFileSync('tools/check-web.mjs', 'utf8').split('\n').slice(0, 6).join('\n'));
  process.exit(0);
}
const FAR = 'FANG_VK_LOOK=1 FANG_VK_CLOUDS=1 FANG_CARS=1 FANG_HOUSES=1 FANG_RELIEF=1 FANG_VK_FAR=1';
const VIEWS = {
  plain: 'FANG_VK_HUD=0',
  look: 'FANG_VK_LOOK=1',
  survival: `${FAR} FANG_SURVIVAL=1`,
  far: `${FAR} FANG_VK_START=1627130,-262805,12000,297,-8`,
  coast: `${FAR} FANG_ISLAND=1 FANG_VK_START=0,-420000,100000,180,-24`, // the shore of far.frag: bays, lagoons, the islets
  mountain: `${FAR} FANG_ISLAND=1 FANG_VK_START=45500,196000,2900,56,2`, // chunks and far ground meet on it: the fine map of fardetail.rs
  rivers: `${FAR} FANG_ISLAND=1 FANG_RIVERS=1 FANG_VK_START=-60000,-20000,16000,90,-20`, // lakes and rivers near and far: the field of far.frag
  falls: `${FAR} FANG_ISLAND=1 FANG_RIVERS=1 FANG_FLOW=1 FANG_SEA=1 FANG_VK_START=-105750,-43250,1190,279,-14`, // a river that runs, and falls
  sea: `${FAR} FANG_ISLAND=1 FANG_SEA=1 FANG_VK_CLOUDS=1 FANG_VK_START=311000,0,90,20,-12`, // the see-through water, the surf and the sheet on the sand (FANG_SEA=1)
  boat: `${FAR} FANG_SURVIVAL=1 FANG_RIVERS=1 FANG_SEA=1 FANG_VK_START=28671,-213459,600,337.7,-10`, // a boat at the shore, and the lid that keeps the water out of it
  roads: `${FAR} FANG_ISLAND=1 FANG_ROADS=1 FANG_VK_START=0,9000,3500,0,-20`, // the island's own roads, near and far, and a town on them
  // on a device that cannot filter float textures: the heights are packed in RGBA8 (the native build is told to do the same)
  packed: `${FAR} FANG_VK_START=1627130,-262805,12000,297,-8 FANG_VK_HEIGHTFMT=rgba8`,
  birds: 'FANG_VK_LOOK=1 FANG_VK_BIRDS=4096', // the one user of compute shaders
  forest: `${FAR} FANG_VK_START=1862500,28500,1500,40,-12`, // the branching trees, from above and from among them
  wood: `${FAR} FANG_VK_START=1862500,28500,60,40,4`,
  leaves: `${FAR} FANG_TIME=17:00 FANG_VK_START=1862500,28500,60,40,4`, // the same with a time of day, for which their leaves have a shader of their own
  scope: `${FAR} FANG_SURVIVAL=1 FANG_HARDCORE=1 FANG_SIGHTS=1 FANG_BALLISTICS=1 FANG_CMD=give~rifle;~time~12:00`, // (~ is a space) through the hunting rifle's scope
  meadow: `${FAR} FANG_SURVIVAL=1 FANG_SIGHTS=1 FANG_VK_START=45200,188300,60,90,-1 FANG_CMD=give~rifle;~time~12:00`, // grass and small plants through it, which have shaders of their own
  irons: `${FAR} FANG_SURVIVAL=1 FANG_HARDCORE=1 FANG_SIGHTS=1 FANG_BALLISTICS=1 FANG_CMD=give~mosin;~time~12:00`, // and down the Mosin's sights: the gun, the hands
  // a room of a home by day with the power out, its light from the windows alone (roomlight.glsl), and the barracks from their yard
  rooms: `${FAR} FANG_ISLAND=1 FANG_CIVIC=1 FANG_ROADS=1 FANG_TIME=11:30 FANG_DARK=1 FANG_VK_START=-4912,-2201,799,187,-8`,
  barracks: `${FAR} FANG_ISLAND=1 FANG_CIVIC=1 FANG_ROADS=1 FANG_TIME=11:30 FANG_DARK=1 FANG_VK_START=-221117,83539,668,132,-1`,
  dust: `${FAR} FANG_VK_HUD=0 FANG_VK_START=1614350,-274900,1100,340,-22 FANG_CMD=time~11:00;~raze~1614050~-275950`, // the cloud of a house that comes down (puff.frag)
};
// what is pressed in them: [frames, buttons], here a tap of the right button. The others are 3 frames with nothing pressed
const TAP = [[20, 0], [4, 2], [30, 0]];
const PRESSED = { scope: TAP, meadow: TAP, irons: TAP, rooms: [[60, 0]], barracks: [[60, 0]], dust: [[110, 0]] }; // (in 60 frames the eyes are used to the room)
const pressed = (view) => PRESSED[view] ?? [[FRAMES, 0]];
const [WIDTH, HEIGHT, FRAMES] = [1280, 720, 3];
const COMMON = `FANG_PLAIN=1 FANG_VK_SIZE=${WIDTH}x${HEIGHT} FANG_VK_PREFILL=${FRAMES}`; // the whole view is built in the first frame
const MAX_MEAN = 0.3; // of 255, the largest of the three channels, over the picture
const MAX_FAR_OFF = 0.1; // percent of the pixels that are more than 40 off

const windows = process.platform === 'win32';
const root = process.cwd().replace(/\\/g, '/').replace(/^([A-Za-z]):/, (_, d) => (windows ? `/mnt/${d.toLowerCase()}` : _));

function native(view, env) {
  const [json, png] = [`build/shots/web-${view}.json`, `build/shots/native-${view}.png`];
  writeFileSync(json, JSON.stringify(pressed(view).map(([n, buttons]) => [n, 0, 0, 0, buttons])));
  const program = ['env', 'VK_ICD_FILENAMES=/opt/mesa-dzn/share/vulkan/icd.d/dzn_icd.x86_64.json', 'LD_LIBRARY_PATH=/usr/lib/wsl/lib', ...env, `${root}/build/worldvk-rustc`];
  const command = windows ? ['wsl', '-d', 'rattle', '-u', 'root', '--', ...program] : program;
  return new Promise((done, fail) => {
    const child = spawn(process.execPath, ['bridge/snapshot.mjs', '--script', json, '--out', png, '--', ...command], { stdio: ['ignore', 'ignore', 'pipe'], timeout: 120000 });
    let text = '';
    child.stderr.on('data', (d) => (text += d));
    child.on('exit', (code, signal) => (code === 0 ? done(png) : fail(new Error(`the native build ${signal ? 'was not done in 120 s' : 'failed'}: ${text.slice(-400)}`))));
  });
}

// Runs in the page: the program in its offscreen mode, for as many frames as there are in `buttons`, with those pressed.
async function inPage(env, buttons) {
  const [{ createGpu }, { createWasi, Exit }] = await Promise.all([import('/gpu.mjs'), import('/wasi.mjs')]);
  const gpu = await createGpu(document.createElement('canvas'), { wait: true, plain: env.FANG_VK_HEIGHTFMT === 'rgba8' });
  const wasi = createWasi({ env, out() {}, err: (line) => console.log(line) });
  const module = await WebAssembly.compileStreaming(fetch('/worldvk.wasm'));
  const imports = { wasi_snapshot_preview1: wasi.importsFor(module), gpu: gpu.imports };
  let memory = null;
  // stdin: a record of 20 bytes a frame (bridge/gameproc.mjs): 16 ms, the buttons, version 2, nothing else
  let at = 0;
  const input = Uint8Array.from({ length: buttons.length * 20 }, (_, i) => [16, buttons[Math.floor(i / 20)], 0, 2][i % 20] ?? 0);
  imports.wasi_snapshot_preview1.fd_read = (fd, iovs, count, got) => {
    if (fd !== 0) return wasi.functions.fd_read(fd, iovs, count, got);
    const view = new DataView(memory.buffer);
    const part = input.subarray(at, at + view.getUint32(iovs + 4, true));
    new Uint8Array(memory.buffer).set(part, view.getUint32(iovs, true));
    at += part.length;
    view.setUint32(got, part.length, true);
    return 0;
  };
  for (const i of WebAssembly.Module.imports(module)) {
    imports[i.module] ??= {};
    imports[i.module][i.name] ??= () => 0; // the page's input and sound, which this mode does not use
  }
  const instance = await WebAssembly.instantiate(module, imports);
  memory = instance.exports.memory;
  wasi.attach(memory);
  gpu.attach(instance);
  try {
    instance.exports._start();
  } catch (e) {
    if (!(e instanceof Exit && e.code === 0)) throw e;
  }
  const { width, height, rgba } = await gpu.picture();
  const base64 = async (blob) => {
    const url = await new Promise((done) => {
      const r = new FileReader();
      r.onload = () => done(r.result);
      r.readAsDataURL(blob);
    });
    return url.slice(url.indexOf(',') + 1);
  };
  const canvas = new OffscreenCanvas(width, height);
  canvas.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(rgba.buffer), width, height), 0, 0);
  return { errors: gpu.errors, rgba: await base64(new Blob([rgba])), png: await base64(await canvas.convertToBlob()) };
}

async function browser(url, view, env) {
  const page = await openBrowser(WIDTH, HEIGHT);
  try {
    await page.goto(`${url}/files.json`); // any page of the server's
    const pairs = Object.fromEntries(env.map((e) => [e.slice(0, e.indexOf('=')), e.slice(e.indexOf('=') + 1)]));
    const r = await page.evaluate(`(${inPage})(${JSON.stringify(pairs)}, ${JSON.stringify(pressed(view).flatMap(([n, buttons]) => Array(n).fill(buttons)))})`);
    writeFileSync(`build/shots/web-${view}.png`, Buffer.from(r.png, 'base64'));
    return { errors: r.errors, rgba: Buffer.from(r.rgba, 'base64') };
  } catch (e) {
    throw new Error(`${e.message}\n${page.log.slice(-5).join('\n')}`);
  } finally {
    await page.close();
  }
}

// A picture as bridge/snapshot.mjs writes it: RGBA, no filters.
function readPng(path) {
  const png = readFileSync(path);
  const data = [];
  for (let i = 8; i < png.length; ) {
    const length = png.readUInt32BE(i);
    if (png.toString('latin1', i + 4, i + 8) === 'IDAT') data.push(png.subarray(i + 8, i + 8 + length));
    i += length + 12;
  }
  const raw = inflateSync(Buffer.concat(data));
  const out = Buffer.alloc(WIDTH * HEIGHT * 4);
  for (let y = 0; y < HEIGHT; y++) raw.copy(out, y * WIDTH * 4, y * (WIDTH * 4 + 1) + 1, (y + 1) * (WIDTH * 4 + 1));
  return out;
}

const names = process.argv.slice(2);
for (const n of names) if (!VIEWS[n]) throw new Error(`no view ${n}: ${Object.keys(VIEWS).join(', ')}`);
for (const f of ['build/web/worldvk.wasm', 'build/worldvk-rustc']) if (!existsSync(f)) throw new Error(`${f} is not built (see --help)`);
mkdirSync('build/shots', { recursive: true });
const server = await serve('build/web');
const todo = names.length ? names : Object.keys(VIEWS);
const results = [];
// three at a time: each is two programs that fill a view
const worker = async () => {
  while (todo.length > 0) results.push(await compare(todo.shift()));
};
await Promise.all([worker(), worker(), worker()]);
async function compare(view) {
  const env = `${COMMON} ${VIEWS[view]}`.split(' ').map((e) => e.replaceAll('~', ' '));
  try {
    const [ours, png] = await Promise.all([browser(server.url, view, env), native(view, env)]);
    const theirs = readPng(png);
    let [sum, off] = [0, 0];
    for (let i = 0; i < theirs.length; i += 4) {
      const d = Math.max(Math.abs(ours.rgba[i] - theirs[i]), Math.abs(ours.rgba[i + 1] - theirs[i + 1]), Math.abs(ours.rgba[i + 2] - theirs[i + 2]));
      sum += d;
      if (d > 40) off++;
    }
    const mean = sum / (WIDTH * HEIGHT);
    const percent = (100 * off) / (WIDTH * HEIGHT);
    const good = mean <= MAX_MEAN && percent <= MAX_FAR_OFF && ours.errors.length === 0;
    console.log(`${good ? 'PASS' : 'FAIL'} ${view}: ${mean.toFixed(3)} of 255 apart on average, ${percent.toFixed(3)}% of the pixels more than 40${ours.errors.map((e) => `\n  WebGPU: ${e}`).join('')}`);
    return good;
  } catch (e) {
    console.log(`FAIL ${view}: ${e.message}`);
    return false;
  }
}
server.close();
process.exit(results.every(Boolean) ? 0 : 1);
