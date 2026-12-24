// Runs net-probe.wasm under node for tools/check-net.sh, with the page's own host side (web/wasi.mjs, web/net.mjs): net_probe_step is
// called from the event loop, as a page calls the program a picture, so that what comes over the network gets in between.
// Usage: node tools/net-wasm.mjs FILE.wasm      (NET_PROBE_URL and NET_PROBE_DEAD are passed on to the program)
import { readFileSync } from 'node:fs';
import { createWasi } from '../web/wasi.mjs';
import { createNet } from '../web/net.mjs';

const [file] = process.argv.slice(2);
if (!file || file === '--help') {
  console.log('usage: node tools/net-wasm.mjs FILE.wasm');
  process.exit(file ? 0 : 2);
}
const module = new WebAssembly.Module(readFileSync(file));
const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => name.startsWith('NET_PROBE_')));
const wasi = createWasi({ env, args: [file], out: (line) => console.log(line), err: (line) => console.error(line) });
const net = createNet();
const instance = new WebAssembly.Instance(module, { wasi_snapshot_preview1: wasi.importsFor(module), fang: net.imports });
wasi.attach(instance.exports.memory);
net.attach(instance.exports.memory);
instance.exports._start();
const step = () => {
  const status = instance.exports.net_probe_step();
  if (status < 0) return setTimeout(step, 1);
  wasi.flush();
  process.exitCode = status;
  // closing frames leave from the event loop: a moment for them, then whatever still waits for a server ends too
  setTimeout(() => process.exit(), 500);
};
step();
