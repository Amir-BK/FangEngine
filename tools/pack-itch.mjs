// Packs the browser build into a zip for itch.io, build/fang-itch.zip: only what the page loads, the scripts named .js, and the licences.
// Usage (Git Bash or PowerShell): node tools/pack-itch.mjs        first: bash tools/wsl.sh tools/build-web.sh
//   It uploads nothing. On itch: kind of project HTML, upload the zip, "this file will be played in the browser", click to launch in
//   fullscreen. node tools/check-itch.mjs plays the zip as itch would show it.
// The scripts are .mjs here; a host that does not know that ending sends it as something else, and a browser then refuses the module.
import { existsSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { crc32, deflateRawSync } from 'node:zlib';

process.chdir(fileURLToPath(new URL('..', import.meta.url)));
if (process.argv.length > 2) {
  console.log(readFileSync('tools/pack-itch.mjs', 'utf8').split('\n').slice(0, 5).join('\n'));
  process.exit(process.argv[2] === '--help' ? 0 : 1);
}
const BUILD = 'build/web', OUT = 'build/fang-itch.zip';
const LEFT_OUT = ['probe.wasm']; // for check-web-host.mjs only
const LICENCES = { 'LICENSE.txt': 'LICENSE', 'THIRD-PARTY-NOTICES.txt': 'THIRD-PARTY-NOTICES.md', 'RIG-LICENSE.txt': 'world/world/RIG-LICENSE.txt' };
// https://itch.io/docs/creators/html5, read on 2026-12-23
const MOST_FILES = 1000, MOST_PATH = 240, MOST_FILE = 200e6, MOST_ALL = 500e6;

function fail(why) {
  console.error(`pack-itch: ${why}`);
  process.exit(1);
}
rmSync(OUT, { force: true }); // no old zip stays behind a failure
const BUILD_IT = 'run: bash tools/wsl.sh tools/build-web.sh';
if (!existsSync(`${BUILD}/worldvk.wasm`)) fail(`no browser build here, ${BUILD_IT}`);
for (const name of readdirSync('web')) {
  if (!existsSync(`${BUILD}/${name}`) || !readFileSync(`web/${name}`).equals(readFileSync(`${BUILD}/${name}`))) fail(`web/${name} is newer than the build, ${BUILD_IT}`);
}

const names = readdirSync(BUILD, { recursive: true }).map((n) => n.replaceAll('\\', '/')).filter((n) => statSync(`${BUILD}/${n}`).isFile() && !LEFT_OUT.includes(n)).sort();
const scripts = names.filter((n) => n.endsWith('.mjs'));
const files = new Map();
for (const name of names) {
  let bytes = readFileSync(`${BUILD}/${name}`);
  if (/\.(mjs|js|html)$/.test(name)) {
    let text = bytes.toString('utf8');
    for (const s of scripts) text = text.replaceAll(s, s.replace(/\.mjs$/, '.js'));
    const missed = text.match(/['"`][\w./-]*\.mjs['"`]/); // in quotes: a comment may name one of tools/
    if (missed) fail(`${name} loads ${missed[0]}, which is not in the build`);
    bytes = Buffer.from(text);
  }
  const packed = name.replace(/\.mjs$/, '.js');
  if (files.has(packed)) fail(`two files would be ${packed}`);
  files.set(packed, bytes);
}
for (const [name, from] of Object.entries(LICENCES)) files.set(name, readFileSync(from));

let all = 0;
for (const [name, bytes] of files) {
  all += bytes.length;
  if (bytes.length > MOST_FILE) fail(`${name} is over itch's 200 MB a file`);
  if (name.length > MOST_PATH) fail(`${name} is over itch's ${MOST_PATH} letters a path`);
}
if (files.size > MOST_FILES) fail(`${files.size} files, itch takes ${MOST_FILES}`);
if (all > MOST_ALL) fail(`${all} bytes, itch takes 500 MB`);

// A zip: each file behind a header of its own, then the list of them all. Every date is the format's first, so that the same build gives
// the same zip.
const DATE = 0x21, UTF8 = 0x800, DEFLATE = 8;
const parts = [], list = [];
let at = 0;
for (const [name, bytes] of files) {
  const path = Buffer.from(name), data = deflateRawSync(bytes, { level: 9 });
  const same = Buffer.alloc(26); // what both headers hold, from "version needed" on
  [20, UTF8, DEFLATE, 0, DATE].forEach((v, i) => same.writeUInt16LE(v, 2 * i));
  [crc32(bytes), data.length, bytes.length].forEach((v, i) => same.writeUInt32LE(v, 10 + 4 * i));
  same.writeUInt16LE(path.length, 22);
  const entry = Buffer.alloc(46);
  entry.writeUInt32LE(0x02014b50, 0);
  entry.writeUInt16LE(20, 4);
  same.copy(entry, 6);
  entry.writeUInt32LE(at, 42);
  list.push(entry, path);
  const local = [Buffer.from([0x50, 0x4b, 3, 4]), same, path, data];
  parts.push(...local);
  for (const p of local) at += p.length;
}
const listed = Buffer.concat(list);
const end = Buffer.alloc(22);
end.writeUInt32LE(0x06054b50, 0);
end.writeUInt16LE(files.size, 8);
end.writeUInt16LE(files.size, 10);
end.writeUInt32LE(listed.length, 12);
end.writeUInt32LE(at, 16);
writeFileSync(OUT, Buffer.concat([...parts, listed, end]));
const mb = (n) => `${(n / 1e6).toFixed(1)} MB`;
console.log(`${OUT}: ${mb(statSync(OUT).size)}, ${files.size} files, ${mb(all)} unpacked; the game was built ${statSync(`${BUILD}/worldvk.wasm`).mtime.toLocaleString('sv')}`);
