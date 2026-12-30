// What check.mjs and bags.mjs say to a running server and understand of it: the messages written by hand from world/worldserver/README.md's
// layout, so that a mistake in both ends of `wire` shows, and a client through node's own WebSocket (an implementation that is not ours).
export const wait = ms => new Promise(r => setTimeout(r, ms));
export const text = s => { const b = Buffer.isBuffer(s) ? s : Buffer.from(s, 'utf8'); return Buffer.concat([Buffer.from([b.length]), b]); };

export function helloOf({ protocol, world, key = '', name = 'Ann', word = '', looks = '' }) {
  const head = Buffer.alloc(7);
  head[0] = 1; head.writeUInt16LE(protocol, 1); head.writeUInt32LE(world, 3);
  return Buffer.concat([head, text(key), text(name), text(word), text(looks)]);
}
export const WHO = Buffer.from([4]);
export function step(seq) {
  const b = Buffer.alloc(14); // (the last byte: the turn, 0 before the first)
  b[0] = 2; b.writeUInt32LE(seq >>> 0, 1); b[5] = 128; b[6] = 128;
  return b;
}

// Places of the inventory (gamerules' things.rs), and the cells of the garment that is open where it lies.
export const HANDS = 0, HEAD = 1, TOP = 2, VEST = 3, LEGS = 4, BACK = 5, INSIDE = 16, LYING = 24;
export const TEE = 54, JEANS = 55, TACTICAL_PACK = 44;
/** `count` of what is in cell `from` ([place, x, y]) to cell `to`; `id`: the garment on the ground, for cells of LYING. */
export function move(from, to, count = 1, id = 0, turned = 0) {
  const b = Buffer.alloc(14);
  b[0] = 9; b.writeUInt32LE(id, 1); b.set([...from, ...to, turned], 5); b.writeUInt16LE(count, 12);
  return b;
}
export const drop = (place, x = 0, y = 0) => Buffer.from([10, place, x, y]);
/** Into the cell `to`, or anywhere without one. */
export function pick(id, to = [255, 0, 0], turned = 0) {
  const b = Buffer.alloc(9);
  b[0] = 11; b.writeUInt32LE(id, 1); b.set([...to, turned], 5);
  return b;
}
export function open(id) { const b = Buffer.alloc(5); b[0] = 12; b.writeUInt32LE(id, 1); return b; }
export function dress(id) { const b = Buffer.alloc(5); b[0] = 15; b.writeUInt32LE(id, 1); return b; }

export function read(b) {
  let i = 1;
  const u8 = () => b[i++], u16 = () => (i += 2, b.readUInt16LE(i - 2)), u32 = () => (i += 4, b.readUInt32LE(i - 4));
  const str = () => { const n = u8(); i += n; return b.subarray(i - n, i); };
  const pieces = () => Array.from({ length: u8() }, () => ({ item: u8(), count: u16(), place: u8(), x: u8(), y: u8(), turned: u8() }));
  let m;
  if (b[0] === 1) m = { is: 'welcome', who: u16(), step: u32(), key: Buffer.from(str()), seed: str().toString(), island: u32(), options: u16() };
  else if (b[0] === 2) m = { is: 'no', why: u8() };
  else if (b[0] === 3) m = { is: 'came', who: u16(), name: str().toString(), looks: [...str()] };
  else if (b[0] === 4) m = { is: 'left', who: u16() };
  else if (b[0] === 5) { m = { is: 'now', step: u32(), answered: u32(), waiting: u8() }; m.x = b.readDoubleLE(i); m.y = b.readDoubleLE(i + 8); i += 58; m.others = u8(); i += 20 * m.others; }
  else if (b[0] === 6) m = { is: 'here', protocol: u16(), world: u32(), players: u8(), most: u8(), options: u16(), title: str().toString() };
  else if (b[0] === 7) m = { is: 'notice', text: str().toString() };
  else if (b[0] === 8) m = { is: 'kept', line: str().toString() };
  else if (b[0] === 9) { m = { is: 'door' }; i += 22; }
  else if (b[0] === 10) { m = { is: 'house', x: b.readDoubleLE(1), y: b.readDoubleLE(9) }; i += 16; m.seed = u32(); m.marks = u16(); i += 10 * m.marks; }
  else if (b[0] === 11) { m = { is: 'mark' }; i += 26; }
  else if (b[0] === 12) m = { is: 'bag', pieces: pieces() };
  else if (b[0] === 13) m = { is: 'lies', id: u32(), item: u8(), count: u16(), x: u32(), y: u32(), z: u32() };
  else if (b[0] === 14) m = { is: 'cargo', id: u32(), there: u8(), pieces: pieces() };
  else if (b[0] === 15) {
    m = { is: 'herd', step: u32(), area: [u16(), u16()], list: [] };
    for (let n = u16(); n > 0; n--) m.list.push({ id: u32(), x: u16(), y: u16(), z: u16(), turn: u8(), kind: u8(), state: u8() });
  } else if (b[0] === 16) m = { is: 'moved', why: u8() };
  else if (b[0] === 23) {
    m = { is: 'fauna', step: u32(), area: [u16(), u16()], list: [] };
    for (let n = u16(); n > 0; n--) m.list.push({ id: u32(), x: u16(), y: u16(), z: u16(), turn: u8(), kind: u8(), state: u8(), flags: u8() });
  }
  else throw new Error('unknown message ' + b[0]);
  if (i !== b.length) throw new Error(`message ${b[0]}: ${b.length} bytes, read ${i}`);
  return m;
}

export function clientOn(port, first) {
  const ws = new WebSocket(`ws://127.0.0.1:${port}/`);
  ws.binaryType = 'arraybuffer';
  const c = { ws, got: [], closed: false, error: null };
  ws.onmessage = e => { try { c.got.push({ at: Date.now(), ...read(Buffer.from(e.data)) }); } catch (x) { c.error = x; console.error(x.message); } };
  ws.onclose = () => { c.closed = true; };
  ws.onerror = () => {};
  ws.onopen = () => { if (first) ws.send(first); };
  c.all = is => c.got.filter(m => m.is === is);
  c.until = async (f, ms = 3000) => { const t = Date.now(); while (Date.now() - t < ms) { const r = f(c); if (r) return r; await wait(5); } return null; };
  c.last = is => c.all(is).at(-1);
  return c;
}
