// Starts worldvk.wasm on the page: the settings, the files, the graphics (gpu.mjs), input and sound; then one fang_frame a picture.

import { createWasi, Exit } from './wasi.mjs';
import { createInput } from './input.mjs';
import { createSound } from './sound.mjs';
import { createNet } from './net.mjs';

// as tools/play.cmd: the launcher, where a game is chosen. ?FANG_VK_LAUNCHER=0 goes straight into survival, as tools/survive.cmd
const ALWAYS = { FANG_VK_WINDOW: '1', FANG_VK_SOUND: '1', FANG_RIVERS: '1', FANG_ROADS: '1', FANG_SEA: '1' }; // (rivers, roads and the sea: Survival's island only)
const LAUNCHER = { FANG_VK_LAUNCHER: '1' };
const SURVIVAL = {
  FANG_SURVIVAL: '1', FANG_VK_LOOK: '1', FANG_VK_CLOUDS: '1',
  FANG_CARS: '1', FANG_HOUSES: '1', FANG_RELIEF: '1', FANG_VK_FAR: '1', FANG_VK_TREES: '1',
};
const KEPT = 'fang/'; // in the browser's storage: the files that the program writes (its settings, edits), by name
const LAST_LINES = 12;

const canvas = document.getElementById('screen');
const loading = document.getElementById('loading');
const message = document.getElementById('message');
const lines = []; // the last of stderr

// The multiplayer server is beside the page (Caddy leads .../ws to it), and for a page of this machine on its own port.
function server() {
  if (['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) return 'ws://127.0.0.1:3020/';
  const url = new URL('ws', location.href);
  url.protocol = url.protocol === 'http:' ? 'ws:' : 'wss:';
  url.search = url.hash = '';
  return url.href;
}

function environment() {
  const asked = Object.fromEntries([...new URLSearchParams(location.search)].filter(([name]) => name.startsWith('FANG_')));
  return { ...ALWAYS, FANG_SERVER: server(), ...(asked.FANG_VK_LAUNCHER === '0' ? SURVIVAL : LAUNCHER), ...asked };
}

// The storage may be full, or shut off: then a file lasts as long as the page.
function keep(path, bytes) {
  try {
    localStorage.setItem(KEPT + path, btoa(Array.from(bytes, (c) => String.fromCharCode(c)).join('')));
  } catch (e) {
    console.warn(`cannot keep ${path}: ${e.message}`);
  }
}
function kept() {
  const list = [];
  try {
    for (const key of Object.keys(localStorage)) {
      if (key.startsWith(KEPT)) list.push([key.slice(KEPT.length), Uint8Array.from(atob(localStorage.getItem(key)), (c) => c.charCodeAt(0))]);
    }
  } catch (e) {
    console.warn(`nothing kept: ${e.message}`);
  }
  return list;
}

function show(title, detail = '') {
  loading.hidden = true;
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
  const asked = Number(new URLSearchParams(location.search).get('FANG_DPR'));
  const raw = Number.isFinite(asked) && asked > 0 ? asked : Math.min(devicePixelRatio || 1, 1.5);
  const width = Math.max(1, Math.round(canvas.clientWidth * raw));
  const height = Math.max(1, Math.round(canvas.clientHeight * raw));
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
  for (const [path, bytes] of kept()) files.set(path, bytes);
  const module = await WebAssembly.compileStreaming(get('worldvk.wasm'));
  fit();
  const gpu = await createGpu(canvas);

  const input = createInput();
  const sound = createSound({ createContext: () => new AudioContext({ sampleRate: 44100 }) });
  const net = createNet();
  const wasi = createWasi({
    env: environment(),
    files,
    save: keep,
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
      fullscreen: (on) => input.fullscreen(on !== 0),
      sound: (ptr, frames, channels) => sound.push(new Int16Array(memory.buffer, ptr >>> 0, frames * channels).slice(), frames, channels),
      sound_queued: () => sound.queued(),
      ...net.imports,
    },
    gpu: gpu.imports,
  });
  memory = instance.exports.memory;
  wasi.attach(memory);
  net.attach(memory);
  gpu.attach(instance);
  window.fang = { gpu, input, sound }; // for the checks and the console
  input.attach(canvas, () => sound.start());

  say('building the world');
  await painted();
  instance.exports._start(); // sets the game up, keeps its frame and returns
  // Ctrl is a key of the game (throttle), and Ctrl+W closes the tab
  addEventListener('beforeunload', (e) => input.captured && e.preventDefault());
  // One step of the program a picture. A step that opens a screen asks for shaders, which the browser compiles side by side: seconds the
  // first time (it keeps them for the next). Until they are there the last picture stays, with a line that says so.
  let over = null;
  const frame = () => {
    requestAnimationFrame(frame);
    if (gpu.making.size > 0) {
      say(`compiling shaders: ${gpu.madeCount} of ${gpu.madeCount + gpu.making.size}\nClick in the picture to play, Esc opens the menu`);
      loading.hidden = false;
      return;
    }
    if (over) return;
    try {
      fit();
      if (instance.exports.fang_frame() === 0) over = new Exit(0);
    } catch (e) {
      over = e;
    }
    loading.hidden = gpu.making.size === 0;
    if (over) {
      wasi.flush();
      stopped(over);
    }
  };
  requestAnimationFrame(frame);
}

start().catch(stopped);
