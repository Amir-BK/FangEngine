// Runs a wasm32-wasip1 program under node with the page's own host side (web/wasi.mjs): its output goes to this one's, and its exit status too.
// Usage: node tools/run-wasm.mjs FILE.wasm [arguments]
import { readFileSync } from 'node:fs';
import { createWasi, Exit } from '../web/wasi.mjs';

const [file, ...args] = process.argv.slice(2);
if (!file || file === '--help') {
  console.log('usage: node tools/run-wasm.mjs FILE.wasm [arguments]');
  process.exit(file ? 0 : 2);
}
const module = new WebAssembly.Module(readFileSync(file));
const out = [];
const wasi = createWasi({ args: [file, ...args], out: (line) => out.push(line), err: (line) => console.error(line) });
const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: wasi.importsFor(module) });
wasi.attach(instance.exports.memory);
let code = 0;
try {
  instance.exports._start();
} catch (e) {
  if (!(e instanceof Exit)) throw e;
  code = e.code;
}
wasi.flush();
process.stdout.write(out.map((l) => l + '\n').join(''), () => process.exit(code));
