// The keyboard and mouse as fangvk's window_web.rs reads them: the state is gathered from the page's events, and write() puts it into
// the program's Record (the layout is in that file's header). Capture is pointer lock. The key mask is fang::host's (as in
// bridge/index.html), by event.code, so it does not move with the layout of the system.
// Nothing here touches the DOM until attach(): tools/check-web-host.mjs runs it under node.

const bit = (n) => 1n << BigInt(n);
export const KEYS = {
  ArrowLeft: bit(0), KeyA: bit(0) | bit(31), ArrowRight: bit(1), KeyD: bit(1) | bit(32), ArrowUp: bit(2), KeyW: bit(2), ArrowDown: bit(3), KeyS: bit(3),
  ShiftLeft: bit(4), ShiftRight: bit(4), Space: bit(5), Enter: bit(6), NumpadEnter: bit(6), KeyX: bit(7),
  KeyC: bit(8), KeyQ: bit(9), KeyE: bit(10), BracketLeft: bit(11), Minus: bit(11), BracketRight: bit(12), Equal: bit(12), KeyO: bit(13), KeyT: bit(14),
  Escape: bit(15), KeyF: bit(16), KeyG: bit(17), KeyR: bit(18), KeyV: bit(19), KeyB: bit(20),
  Digit1: bit(21), Digit2: bit(22), Digit3: bit(23), Digit4: bit(24), Tab: bit(25), PageUp: bit(26), PageDown: bit(27), Comma: bit(28), Period: bit(29),
  ControlLeft: bit(30), ControlRight: bit(30),
  KeyI: bit(33), Digit5: bit(34), Digit6: bit(35), Digit7: bit(36), Digit8: bit(37), Digit9: bit(38), KeyM: bit(39), F2: bit(40), KeyZ: bit(41),
  AltLeft: bit(42), AltRight: bit(42),
};

// What a key types (fangvk's typing.rs): what a US keyboard has there.
export const CONSOLE = 0x60, ENTER = 0x0a, BACKSPACE = 0x08, UP = 0x11, DOWN = 0x12, TAB = 0x09;
const TYPED = { Space: 0x20, Backspace: BACKSPACE, Enter: ENTER, NumpadEnter: ENTER, ArrowUp: UP, ArrowDown: DOWN, Tab: TAB, Backquote: CONSOLE, F1: CONSOLE };
function row(codes, characters) {
  codes.forEach((code, i) => (TYPED[code] = characters.charCodeAt(i)));
}
const letters = (s) => [...s].map((c) => 'Key' + c);
row([...[...'1234567890'].map((d) => 'Digit' + d), 'Minus', 'Equal'], '1234567890-=');
row([...letters('QWERTYUIOP'), 'BracketLeft', 'BracketRight'], 'qwertyuiop[]');
row([...letters('ASDFGHJKL'), 'Semicolon', 'Quote'], "asdfghjkl;'");
row([...letters('ZXCVBNM'), 'Comma', 'Period', 'Slash'], 'zxcvbnm,./');

// What Shift makes of a key (typing.rs, shifted): the signs that fang's font has.
const SHIFTED = { Semicolon: ':', Minus: '_', Equal: '+', Slash: '?', Comma: '<', Period: '>', Digit1: '!', Digit3: '#', Digit5: '%', Digit9: '(', Digit0: ')' };

export const RECORD_BYTES = 184;
// With Ctrl held (throttle down) only these go on to the game, as in bridge/index.html: every other Ctrl+key (reload, close, ...)
// stays the browser's.
const CTRL_KEYS = new Set(['ControlLeft', 'ControlRight', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Space', 'ShiftLeft', 'ShiftRight']);
const MOST_TYPED = 64; // kept between two writes, as typing::MAX_TYPED
const PER_RECORD = 32;
const WHEEL_NOTCH = 100; // pixels of deltaY to a notch

export function createInput() {
  const held = new Set(); // event.code of the keys that are down
  const tapped = new Set(); // those that went down since the last write: a tap within one slow frame still counts
  let clicked = 0; // the same for the buttons
  let buttons = 0, dx = 0, dy = 0, wheel = 0, wheelPart = 0;
  let typed = [];
  let locked = false, pending = false; // pointer lock: had, or asked for
  let letting = false; // the program itself lets the lock go
  let escaped = false; // an Escape that only the browser saw
  let cursor = [0, 0]; // on the canvas, in its pixels
  let canvas = null;

  const input = {
    onLock: () => {}, // told (locked) when the lock comes or goes

    get captured() {
      return locked || pending;
    },

    keyDown(code, { shift = false, repeat = false } = {}) {
      held.add(code);
      if (!repeat) tapped.add(code);
      let c = TYPED[code];
      if (c === undefined || typed.length >= MOST_TYPED || held.has('ControlLeft') || held.has('ControlRight') || held.has('AltLeft') || held.has('AltRight')) return;
      if (shift && code in SHIFTED) c = SHIFTED[code].charCodeAt(0);
      if (!(repeat && c === CONSOLE)) typed.push(c);
    },
    keyUp(code) {
      // a browser may give only one release for the two Shift keys
      if (code === 'ShiftLeft' || code === 'ShiftRight') {
        held.delete('ShiftLeft');
        held.delete('ShiftRight');
      } else held.delete(code);
    },
    // button as in a mouse event: 0 left, 1 middle, 2 right
    button(button, down) {
      const mask = [1, 4, 2][button] ?? 0;
      buttons = down ? buttons | mask : buttons & ~mask;
      if (down) clicked |= mask;
    },
    // motion is look while the lock is had, or the right button is down
    move(x, y) {
      if (locked || buttons & 2) {
        dx += x;
        dy += y;
      }
    },
    // deltaY in pixels, + towards the user; a notch of a wheel is one step, a touchpad's small moves add up
    wheel(deltaY) {
      if (Math.abs(deltaY) >= WHEEL_NOTCH / 2) {
        wheel -= Math.sign(deltaY) * Math.max(1, Math.round(Math.abs(deltaY) / WHEEL_NOTCH));
        return;
      }
      wheelPart -= deltaY;
      const notches = Math.trunc(wheelPart / WHEEL_NOTCH);
      wheel += notches;
      wheelPart -= notches * WHEEL_NOTCH;
    },
    releaseAll() {
      held.clear();
      tapped.clear();
      buttons = clicked = 0;
    },

    // Fills the Record at `ptr`; what has accumulated (motion, wheel, typed) starts again.
    write(buffer, ptr, width, height) {
      const view = new DataView(buffer, ptr >>> 0, RECORD_BYTES);
      let keys = 0n;
      for (const code of [...held, ...tapped]) keys |= KEYS[code] ?? 0n;
      tapped.clear();
      if (escaped) keys |= KEYS.Escape;
      escaped = false;
      const characters = typed.splice(0, PER_RECORD);
      const x = Math.trunc(dx), y = Math.trunc(dy);
      view.setBigUint64(0, keys, true);
      view.setUint32(8, buttons | clicked, true);
      clicked = 0;
      view.setInt32(12, x, true);
      view.setInt32(16, y, true);
      view.setInt32(20, wheel, true);
      view.setInt32(24, width, true);
      view.setInt32(28, height, true);
      view.setUint32(32, input.captured ? 1 : 0, true);
      view.setUint32(36, characters.length, true);
      for (let i = 0; i < PER_RECORD; i++) view.setUint32(40 + 4 * i, characters[i] ?? 0, true);
      view.setInt32(168, cursor[0], true);
      view.setInt32(172, cursor[1], true);
      view.setUint32(176, globalThis.document?.fullscreenElement ? 1 : 0, true);
      view.setUint32(180, 0, true);
      dx -= x;
      dy -= y;
      wheel = 0;
    },

    // the program's wish (import "fang" "capture")
    capture(on) {
      if (on) lock();
      else {
        pending = false;
        letting = locked;
        if (locked) document.exitPointerLock();
      }
    },
    // the same for full screen (import "fang" "fullscreen"); refused without a gesture, as at the start of a visit
    fullscreen(on) {
      if (on) document.documentElement.requestFullscreen().catch(() => {});
      else if (document.fullscreenElement) document.exitFullscreen();
    },
    // the lock came or went; when neither the program nor another window took it, the user pressed Escape, and only the browser saw that
    lockChanged(now, focused) {
      if (locked && !now && !letting && focused) escaped = true;
      locked = now;
      pending = false;
      letting = false;
      input.onLock(locked);
    },
    // clientX and clientY of a mouse event on a canvas that fills the page
    point(x, y) {
      const scale = canvas ? canvas.width / Math.max(1, canvas.clientWidth) : 1;
      cursor = [Math.round(x * scale), Math.round(y * scale)];
    },

    // Listens to the page. `gesture` is called on every click and key press (the sound may start then).
    attach(target, gesture = () => {}) {
      canvas = target;
      addEventListener('keydown', (e) => {
        gesture();
        // the browser keeps its own: shortcuts, reload, the developer tools, full screen
        // with Alt held (freelook) the game's own keys go on to it; every other Alt+key stays the browser's
        if (e.metaKey || (e.altKey && !(e.code in KEYS)) || ['F5', 'F11', 'F12'].includes(e.code)) return;
        if (e.ctrlKey && !CTRL_KEYS.has(e.code)) return;
        if (e.code in KEYS || e.code in TYPED) e.preventDefault();
        input.keyDown(e.code, { shift: e.shiftKey, repeat: e.repeat });
      });
      addEventListener('keyup', (e) => {
        if (e.code === 'AltLeft' || e.code === 'AltRight') e.preventDefault(); // or the browser's menu takes the keys
        input.keyUp(e.code);
      });
      canvas.addEventListener('mousedown', (e) => {
        e.preventDefault();
        gesture();
        input.point(e.clientX, e.clientY);
        input.button(e.button, true);
      });
      addEventListener('mouseup', (e) => input.button(e.button, false));
      addEventListener('mousemove', (e) => {
        if (!locked) input.point(e.clientX, e.clientY);
        input.move(e.movementX, e.movementY);
      });
      canvas.addEventListener('wheel', (e) => {
        e.preventDefault();
        input.wheel(e.deltaY * (e.deltaMode === 1 ? WHEEL_NOTCH / 3 : e.deltaMode === 2 ? WHEEL_NOTCH : 1));
      }, { passive: false });
      canvas.addEventListener('contextmenu', (e) => e.preventDefault());
      addEventListener('blur', () => input.releaseAll());
      document.addEventListener('pointerlockchange', () => {
        input.lockChanged(document.pointerLockElement === canvas, document.hasFocus());
      });
      document.addEventListener('pointerlockerror', () => (pending = false));
    },
  };

  function lock() {
    if (!canvas || locked || pending) return;
    pending = true;
    const refused = () => (pending = false);
    // raw motion, as the native window has it, where the browser can
    const asked = canvas.requestPointerLock({ unadjustedMovement: true });
    asked?.catch((e) => {
      if (e.name === 'NotSupportedError') canvas.requestPointerLock()?.catch(refused);
      else refused();
    });
  }

  return input;
}
