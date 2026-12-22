// Starts worldvk.wasm on the page: the settings, the files, the graphics (gpu.mjs), input and sound; then one fang_frame a picture.

import { createWasi, Exit } from './wasi.mjs';
import { createInput } from './input.mjs';
import { createSound } from './sound.mjs';

// as tools/survive.cmd
const DEFAULTS = {
  FANG_VK_WINDOW: '1', FANG_VK_SOUND: '1', FANG_SURVIVAL: '1', FANG_VK_LOOK: '1', FANG_VK_CLOUDS: '1',
  FANG_CARS: '1', FANG_HOUSES: '1', FANG_RELIEF: '1', FANG_VK_FAR: '1', FANG_VK_TREES: '1',
};
const LAST_LINES = 12;

const canvas = document.getElementById('screen');
const loading = document.getElementById('loading');
const hint = document.getElementById('hint');
const message = document.getElementById('message');
const lines = []; // the last of stderr

function environment() {
  const env = { ...DEFAULTS };
  for (const [name, value] of new URLSearchParams(location.search)) {
    if (name.startsWith('FANG_')) env[name] = value;
  }
  return env;
}

function show(title, detail = '') {
  loading.hidden = true;
  hint.hidden = true;
  document.getElementById('title').textContent = title;
  document.getElementById('detail').textContent = detail;
  message.hidden = false;
}

function stopped(error) {
  document.exitPointerLock();
  if (error === null || (error instanceof Exit && error.code === 0)) show('The game has ended.', 'Reload the page to play again.');
  else {
    console.error(error);
    show('The program stopped with an error.', [...lines, String(error.message ?? error)].join('\n'));
  }
}

function fit() {
  const width = Math.max(1, Math.round(canvas.clientWidth * devicePixelRatio));
  const height = Math.max(1, Math.round(canvas.clientHeight * devicePixelRatio));
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
}

async function get(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`cannot load ${url} (${response.status})`);
  return response;
}

// a picture of the page as it is now, before the program holds the thread
const painted = () => new Promise((done) => requestAnimationFrame(() => setTimeout(done)));

async function start() {
  if (!navigator.gpu) {
    show('This browser has no WebGPU.', 'Use a current Chrome or Edge (or another browser with WebGPU turned on), on https or localhost.');
    return;
  }
  const say = (text) => (loading.textContent = text);
  say('loading');
  const { createGpu } = await import('./gpu.mjs').catch((e) => {
    throw new Error(`cannot load the graphics module gpu.mjs: ${e.message}`);
  });
  const names = await (await get('files.json')).json();
  const files = new Map(await Promise.all(names.map(async (n) => [n, new Uint8Array(await (await get(n)).arrayBuffer())])));
  const module = await WebAssembly.compileStreaming(get('worldvk.wasm'));
  fit();
  const gpu = await createGpu(canvas);

  const input = createInput();
  const sound = createSound({ createContext: () => new AudioContext({ sampleRate: 44100 }) });
  const wasi = createWasi({
    env: environment(),
    files,
    out: (line) => console.log(line),
    err: (line) => {
      console.warn(line);
      lines.push(line);
      if (lines.length > LAST_LINES) lines.shift();
    },
  });
  let memory = null;
  const instance = await WebAssembly.instantiate(module, {
    wasi_snapshot_preview1: wasi.importsFor(module),
    fang: {
      input: (ptr) => input.write(memory.buffer, ptr, canvas.width, canvas.height),
      capture: (on) => input.capture(on !== 0),
      sound: (ptr, frames, channels) => sound.push(new Int16Array(memory.buffer, ptr >>> 0, frames * channels).slice(), frames, channels),
      sound_queued: () => sound.queued(),
    },
    gpu: gpu.imports,
  });
  memory = instance.exports.memory;
  wasi.attach(memory);
  gpu.attach(instance);
  window.fang = { gpu, input, sound }; // for the checks and the console
  input.attach(canvas, () => sound.start());
  input.onLock = (locked) => (hint.hidden = locked);

  say('building the world');
  await painted();
  instance.exports._start(); // sets the game up, keeps its frame and returns
  // Ctrl is a key of the game (throttle), and Ctrl+W closes the tab
  addEventListener('beforeunload', (e) => input.captured && e.preventDefault());
  // The browser compiles the shaders side by side, which takes seconds the first time (it keeps them for the next). The first frame is a
  // long one (the far view's maps) and asks for more shaders, so the loading line stays until those are there too.
  const compiled = () => gpu.ready((done, all) => say(`compiling shaders: ${done} of ${all}`));
  await compiled();
  say('building the far view');
  await painted();
  const more = instance.exports.fang_frame() !== 0;
  await compiled();
  loading.hidden = true;
  hint.hidden = input.captured;

  const frame = () => {
    if (gpu.making.size > 0) { // new shaders are on their way: the last picture stays
      requestAnimationFrame(frame);
      return;
    }
    try {
      fit();
      if (instance.exports.fang_frame() === 0) {
        wasi.flush();
        stopped(null);
        return;
      }
    } catch (e) {
      wasi.flush();
      stopped(e);
      return;
    }
    requestAnimationFrame(frame);
  };
  if (more) requestAnimationFrame(frame);
  else stopped(null);
}

start().catch(stopped);
