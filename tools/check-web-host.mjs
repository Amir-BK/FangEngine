// Checks the browser host side (web/, fangvk's window_web.rs, fangsound's web.rs) without a browser or a GPU, in a few seconds:
// build/web/probe.wasm (tools/web-probe.rs: the real window, frame loop and sound device) is run under node against web/wasi.mjs,
// web/input.mjs and web/sound.mjs, with the page's events made by hand. What the Rust side read of each input Record and its key
// table say whether the bytes and the key codes agree.
// Usage (Git Bash or cmd, in the checkout): node tools/check-web-host.mjs      first: bash tools/wsl.sh tools/build-web.sh
// Not covered: a real browser (pointer lock, AudioWorklet, the page), and the graphics.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createWasi } from '../web/wasi.mjs';
import { createInput, KEYS, RECORD_BYTES } from '../web/input.mjs';
import { createSound } from '../web/sound.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const probe = join(root, 'build', 'web', 'probe.wasm');
if (!existsSync(probe)) {
  console.error('FAIL: build/web/probe.wasm is not there: bash tools/wsl.sh tools/build-web.sh');
  process.exit(1);
}

let failures = 0, checks = 0;
function check(what, got, want) {
  checks++;
  const a = JSON.stringify(got), b = JSON.stringify(want);
  if (a !== b) {
    failures++;
    console.error(`FAIL ${what}: got ${a}, expected ${b}`);
  }
}

// the page, as far as input.mjs's attach() looks at it
function fakeTarget() {
  const listeners = {};
  return {
    addEventListener: (type, f) => (listeners[type] ??= []).push(f),
    fire(type, event = {}) {
      for (const f of listeners[type] ?? []) f({ preventDefault() {}, ...event });
    },
  };
}
const window_ = fakeTarget(), document_ = fakeTarget(), canvas = fakeTarget();
let lockAsked = 0;
canvas.requestPointerLock = () => void lockAsked++;
document_.pointerLockElement = null;
let focused = true;
document_.hasFocus = () => focused;
document_.exitPointerLock = () => {
  document_.pointerLockElement = null;
  document_.fire('pointerlockchange');
};
globalThis.addEventListener = window_.addEventListener;
globalThis.document = document_;
const locked = (on) => {
  document_.pointerLockElement = on ? canvas : null;
  document_.fire('pointerlockchange');
};

const input = createInput();
let gestures = 0;
input.attach(canvas, () => gestures++);
let clock = 0;
const sound = createSound({ now: () => clock });

const files = new Map(readdirSync(join(root, 'sounds')).map((n) => ['sounds/' + n, new Uint8Array(readFileSync(join(root, 'sounds', n)))]));
const out = [], err = [], saved = [];
const wasi = createWasi({ env: { FANG_PROBE: 'a value = with é' }, files, save: (path, bytes) => saved.push([path, new TextDecoder().decode(bytes)]), out: (l) => out.push(l), err: (l) => err.push(l) });
const module = new WebAssembly.Module(readFileSync(probe));
let memory = null;
let size = [800, 600];
const captures = [], pushed = [];
const instance = new WebAssembly.Instance(module, {
  wasi_snapshot_preview1: wasi.importsFor(module),
  fang: {
    input: (ptr) => input.write(memory.buffer, ptr, size[0], size[1]),
    capture: (on) => {
      captures.push(on);
      input.capture(on !== 0);
    },
    sound: (ptr, frames, channels) => {
      const samples = new Int16Array(memory.buffer, ptr >>> 0, frames * channels).slice();
      pushed.push([frames, channels, samples[0], samples.at(-1)]);
      sound.push(samples, frames, channels);
    },
    sound_queued: () => sound.queued(),
  },
  // the probe draws nothing, but the graphics' imports (web/gpu.mjs) are linked in
  gpu: Object.fromEntries(WebAssembly.Module.imports(module).filter((i) => i.module === 'gpu').map((i) => [i.name, () => 0])),
});
memory = instance.exports.memory;
wasi.attach(memory);
instance.exports._start();

// ---- WASI: environment, files, lines ----
const line = (start) => out.find((l) => l.startsWith(start))?.slice(start.length);
check('environment', line('env '), 'a value = with é');
check('a file read whole', line('file '), String(new TextDecoder().decode(files.get('sounds/wind.patch')).length === 0 ? -1 : files.get('sounds/wind.patch').length));
check('a file that is not there', line('missing '), 'true');
check('a file written twice, and read', [line('wrote '), saved], ['true 2nd', [['kept.txt', 'first'], ['kept.txt', '2nd']]]);
check('a line of stderr', err, ['probe: a line on stderr']);
check('the window takes the canvas size', line('opened '), '800x600 resized true');

// ---- the key table against fang::host, as the probe printed it ----
const host = new Map(out.filter((l) => l.startsWith('key ')).map((l) => l.split(' ').slice(1)).map(([n, v]) => [n, BigInt(v)]));
const CODES = {
  LEFT: 'ArrowLeft', RIGHT: 'ArrowRight', UP: 'ArrowUp', DOWN: 'ArrowDown', THRUST: 'ShiftLeft', FIRE: 'Space', RESTART: 'Enter', BRAKE: 'KeyX',
  C: 'KeyC', Q: 'KeyQ', E: 'KeyE', LESS: 'Minus', MORE: 'Equal', O: 'KeyO', T: 'KeyT', ESCAPE: 'Escape', F: 'KeyF', G: 'KeyG', R: 'KeyR', V: 'KeyV', B: 'KeyB',
  1: 'Digit1', 2: 'Digit2', 3: 'Digit3', 4: 'Digit4', TAB: 'Tab', PAGE_UP: 'PageUp', PAGE_DOWN: 'PageDown', COMMA: 'Comma', PERIOD: 'Period', CTRL: 'ControlLeft',
  I: 'KeyI', 5: 'Digit5', 6: 'Digit6', 7: 'Digit7', 8: 'Digit8', 9: 'Digit9', M: 'KeyM', F2: 'F2', Z: 'KeyZ', Alt: 'AltLeft',
};
for (const [name, code] of Object.entries(CODES)) check(`key ${name} (${code})`, String(KEYS[code]), String(host.get(name)));
check('A is left and A', String(KEYS.KeyA), String(host.get('LEFT') | host.get('A')));
check('D is right and D', String(KEYS.KeyD), String(host.get('RIGHT') | host.get('D')));
check('no key has a bit that host has not', Object.values(KEYS).every((v) => (v & ~[...host].filter(([n]) => n !== 'BUTTON_LEFT').reduce((m, [, b]) => m | b, 0n)) === 0n), true);

// ---- the Record, frame by frame ----
let seen = out.length;
function frame() {
  seen = out.length;
  const more = instance.exports.fang_frame();
  const text = out.slice(seen).find((l) => l.startsWith('frame '));
  if (!text) return { more };
  const m = text.match(/^frame \d+ keys (\d+) buttons (\d+) mouse (-?\d+) (-?\d+) (-?\d+) size (\d+)x(\d+) resized (\w+) captured (\w+) cursor (-?\d+) (-?\d+) typed \[(.*)\] clock true$/);
  return { more, keys: BigInt(m[1]), buttons: +m[2], mouse: [+m[3], +m[4], +m[5]], size: [+m[6], +m[7]], resized: m[8] === 'true', captured: m[9] === 'true', cursor: [+m[10], +m[11]], typed: m[12] ? m[12].split(', ').map(Number) : [] };
}

let f = frame();
check('an idle frame', [f.more, String(f.keys), f.buttons, f.mouse, f.size, f.resized, f.captured, f.typed], [1, '0', 0, [0, 0, 0], [800, 600], false, false, []]);

// keys and typing
for (const code of ['KeyM', 'KeyA', 'ShiftLeft']) window_.fire('keydown', { code, shiftKey: true });
window_.fire('keydown', { code: 'Semicolon', shiftKey: true });
window_.fire('keydown', { code: 'Minus', shiftKey: true });
window_.fire('keydown', { code: 'Tab' });
window_.fire('keydown', { code: 'Backquote' });
window_.fire('keydown', { code: 'Backquote', repeat: true });
for (const code of ['Enter', 'Backspace', 'ArrowUp', 'ArrowDown', 'F1']) window_.fire('keydown', { code });
f = frame();
check('keys down, the high bits too', String(f.keys), String(['KeyM', 'KeyA', 'ShiftLeft', 'Minus', 'Tab', 'Enter', 'ArrowUp', 'ArrowDown'].reduce((m, c) => m | KEYS[c], 0n)));
check('what was typed', f.typed, [...'ma:_\t`\n\b\x11\x12`'].map((c) => c.charCodeAt(0)));
check('typed once only', frame().typed, []);
for (const code of ['KeyM', 'KeyA', 'ShiftRight', 'Semicolon', 'Minus', 'Tab', 'Backquote', 'Enter', 'Backspace', 'ArrowUp', 'ArrowDown', 'F1']) window_.fire('keyup', { code });
check('keys up (either Shift lets go of both)', String(frame().keys), '0');
window_.fire('keydown', { code: 'ControlLeft' });
window_.fire('keydown', { code: 'KeyW' });
f = frame();
check('Ctrl held types nothing', [f.typed, String(f.keys)], [[], String(KEYS.ControlLeft | KEYS.KeyW)]);
let prevented = 0;
const press = (code, extra) => window_.fire('keydown', { code, preventDefault: () => prevented++, ...extra });
press('KeyR', { ctrlKey: true });
press('KeyL', { altKey: true });
check("Ctrl+R and Alt+L stay the browser's", [prevented, String(frame().keys)], [0, String(KEYS.ControlLeft | KEYS.KeyW)]);
press('ArrowUp', { ctrlKey: true });
check('Ctrl+arrow is the game\'s', [prevented, String(frame().keys)], [1, String(KEYS.ControlLeft | KEYS.KeyW | KEYS.ArrowUp)]);
window_.fire('blur');
for (const code of ['AltLeft', 'KeyW']) window_.fire('keydown', { code, altKey: true });
f = frame();
check('Alt held (freelook) still walks, and types nothing', [f.typed, String(f.keys)], [[], String(KEYS.AltLeft | KEYS.KeyW)]);
for (const code of ['AltLeft', 'KeyW']) window_.fire('keyup', { code });
check('and lets go', String(frame().keys), '0');
for (const code of ['ControlLeft', 'KeyW', 'ArrowUp']) window_.fire('keydown', { code });
window_.fire('blur');
check('blur lets go of everything', String(frame().keys), '0');

// mouse: look with the right button, wheel notches, signs
window_.fire('mousemove', { movementX: 9, movementY: 9 });
check('motion without the button is nothing', frame().mouse, [0, 0, 0]);
canvas.fire('mousedown', { button: 2 });
window_.fire('mousemove', { movementX: -7, movementY: 5 });
canvas.fire('wheel', { deltaY: -100, deltaMode: 0 });
f = frame();
check('right button look and a notch away', [f.buttons, f.mouse], [2, [-7, 5, 1]]);
window_.fire('mouseup', { button: 2 });
canvas.fire('wheel', { deltaY: 3, deltaMode: 1 });
check('a notch towards, in lines', frame().mouse, [0, 0, -1]);
for (let i = 0; i < 10; i++) canvas.fire('wheel', { deltaY: -10, deltaMode: 0 });
check("a touchpad's small moves add up", frame().mouse, [0, 0, 1]);
size = [1024, 768];
f = frame();
check('the canvas changes size', [f.size, f.resized], [[1024, 768], true]);

// the capture: a middle click makes the probe ask for it
canvas.fire('mousedown', { button: 1 });
f = frame();
check('set_capture reaches the page', [f.buttons, f.captured, captures, lockAsked], [4, true, [1], 1]);
window_.fire('mouseup', { button: 1 });
check('captured while the lock is asked for', frame().captured, true);
locked(true);
window_.fire('mousemove', { movementX: 3, movementY: -4 });
f = frame();
check('locked: motion is look without a button', [f.captured, f.mouse], [true, [3, -4, 0]]);
focused = false;
locked(false); // another window came in front
focused = true;
f = frame();
check('the lock is lost without a key, and the run goes on', [f.more, f.captured, String(f.keys)], [1, false, '0']);
canvas.width = 1600;
canvas.clientWidth = 800;
canvas.fire('mousedown', { button: 0, clientX: 100, clientY: 50 });
f = frame();
check('a click by itself does not lock; the cursor is in canvas pixels', [lockAsked, f.captured, f.buttons, f.cursor], [1, false, 1, [200, 100]]);
window_.fire('mouseup', { button: 0 });
// Escape while locked: the browser takes the lock and gives no key, so the page reports one, once
const keysOf = (i) => {
  const record = new ArrayBuffer(RECORD_BYTES);
  i.write(record, 0, 1, 1);
  return new DataView(record).getBigUint64(0, true);
};
const other = createInput();
other.lockChanged(true, true);
other.lockChanged(false, true);
check('Escape that only the browser saw', [String(keysOf(other)), String(keysOf(other))], [String(KEYS.Escape), '0']);
check('gestures reach the sound', gestures > 10, true);

// a key and a click that are over before the next frame
window_.fire('keydown', { code: 'KeyW' });
window_.fire('keyup', { code: 'KeyW' });
canvas.fire('mousedown', { button: 0, clientX: 0, clientY: 0 });
window_.fire('mouseup', { button: 0 });
f = frame();
check('a tap within a frame', [f.keys === KEYS.KeyW, f.buttons], [true, 1]);
f = frame();
check('and it is over in the next', [String(f.keys), f.buttons], ['0', 0]);

// more than a Record holds
for (let i = 0; i < 40; i++) window_.fire('keydown', { code: 'KeyQ' });
window_.fire('keyup', { code: 'KeyQ' });
check('32 characters in one Record', frame().typed.length, 32);
check('the rest in the next', frame().typed.length, 8);

// ---- sound: the queue before the browser lets it start ----
pushed.length = 0;
clock = 10;
frame();
check('a whole target is wanted', pushed, [[3528, 2, 1000, 1000]]);
pushed.length = 0;
frame();
check('nothing while it is queued', pushed, []);
clock += 0.05;
frame();
check('what 50 ms played', pushed.map((p) => p[0]), [2205]);

// ---- the end ----
window_.fire('keydown', { code: 'Escape' });
check('Escape ends the run', frame().more, 0);
check('and it stays ended', instance.exports.fang_frame(), 0);
check('the record size', RECORD_BYTES, 8 + 8 * 4 + 32 * 4 + 4 * 4);

wasi.flush();
console.log(failures ? `check-web-host: FAIL (${failures} of ${checks})` : `check-web-host: PASS (${checks} checks)`);
process.exit(failures ? 1 : 0);
