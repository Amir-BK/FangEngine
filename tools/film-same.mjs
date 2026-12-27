// film-same.mjs - the part of tools/check-offline.sh that talks to the game: plays a scene N frames of 20 ms and writes the last picture.
// Usage: node tools/film-same.mjs OUT.rgba N COMMAND [ARG ...]     prints the picture's size and the milliseconds a frame took
import { writeFileSync } from 'node:fs';
import { spawnGame } from '../bridge/gameproc.mjs';

const [out, n, cmd, ...args] = process.argv.slice(2);
let said = '';
const game = spawnGame(cmd, args, { onStderr: (t) => { said += t; } });
const fail = (e) => { console.error(said + e.message); process.exit(1); };
const size = await game.ready.catch(fail);
let frame = await game.step(0, 20).catch(fail);
const t = Date.now();
for (let i = 1; i < Number(n); i++) frame = await game.step(0, 20).catch(fail);
const ms = (Date.now() - t) / (Number(n) - 1);
writeFileSync(out, Buffer.from(frame));
writeFileSync(`${out}.log`, said);
game.close();
await game.exited;
console.log(`${size.width} ${size.height} ${ms.toFixed(0)}`);
