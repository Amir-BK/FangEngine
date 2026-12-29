// Clears away what finished work leaves on the disk: compiled files and raw frames of idle worktrees, worktrees that are merged and done, old proof output in WSL.
// Usage: node tools/tidy.mjs [--do] [--days N]     1 min; without --do it only says what would go. tools/check-daily.sh runs it with --do every night
//        node tools/tidy.mjs --here [--do]         only this worktree, at once: its compiled files and raw frames. For the end of your own work
// A worktree goes whole when its commit is in master, git sees no uncommitted file, and nothing was written there for N days (default 3). Its branch stays; its films
// and tester reports move to build/kept/NAME of the main checkout first. After one idle day what a build makes again goes from merged, clean ones, but never a before-, base-, golden or kept build.
// Never touched: the main checkout, "after" and "daily", locked worktrees, one a program runs in. The app's own (.claude/worktrees) are the app's to remove: there only compiled files go.
import { execFile, execFileSync } from 'node:child_process';
import { chmodSync, closeSync, existsSync, lstatSync, mkdirSync, openSync, readFileSync, readdirSync, readSync, renameSync, rmSync, rmdirSync, statSync, unlinkSync } from 'node:fs';
import { basename, dirname, extname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

const self = fileURLToPath(import.meta.url);
const args = process.argv.slice(2);
if (args.includes('--help')) {
  console.log(readFileSync(self, 'utf8').split('\n').slice(0, 6).map((l) => l.slice(3)).join('\n'));
  process.exit(0);
}
const real = args.includes('--do');
const here = args.includes('--here');
const at = args.indexOf('--days');
const days = at < 0 ? 3 : Number(args[at + 1]);
const known = args.every((a, i) => ['--do', '--here', '--days'].includes(a) || (at >= 0 && i === at + 1));
if (!known || !(days >= 1)) { console.error('usage: tidy.mjs [--here] [--do] [--days N], N at least 1 (--help)'); process.exit(2); }

const DAY = 86400e3;
const now = Date.now();
const gb = (n) => `${(n / 2 ** 30).toFixed(2)} GB`;
const run = promisify(execFile);
const git = async (dir, ...a) => {
  try { return { ok: true, out: (await run('git', ['--no-optional-locks', '-C', dir, ...a], { maxBuffer: 1 << 26 })).stdout }; }
  catch { return { ok: false, out: '' }; }
};
const mine = resolve(dirname(self), '..');
const main = resolve(mine, (await git(mine, 'rev-parse', '--git-common-dir')).out.trim(), '..');
const same = (a, b) => resolve(a).toLowerCase() === resolve(b).toLowerCase();

// Every file below a folder. Links are not followed.
function* files(dir) {
  let list;
  try { list = readdirSync(dir, { withFileTypes: true }); } catch { return; }
  for (const e of list) {
    const path = join(dir, e.name);
    if (e.isDirectory()) yield* files(path);
    else if (e.isFile()) { try { const s = lstatSync(path); yield { path, size: s.size, time: s.mtimeMs }; } catch { /* gone meanwhile */ } }
  }
}

// What a build or a replay makes again: programs, libraries, raw frames.
const MADE = new Set(['.rlib', '.rmeta', '.exe', '.wasm', '.ppm', '.rgba']);
const NOT = new Set(['.png', '.jpg', '.mp4', '.wav', '.txt', '.log', '.json', '.mjs', '.html', '.tflite', '.rs']);
const COMPARE = /(^|[\\/])[^\\/]*(before|base|golden|feedback|kept)/i;
function made(f, build) {
  if (COMPARE.test(relative(build, f.path))) return false;
  const e = extname(f.path).toLowerCase();
  if (MADE.has(e)) return true;
  if (NOT.has(e) || f.size < 65536) return false;
  try {
    const fd = openSync(f.path, 'r'); const b = Buffer.alloc(4);
    try { readSync(fd, b, 0, 4, 0); } finally { closeSync(fd); }
    return b.equals(Buffer.from('\x7fELF', 'latin1'));
  } catch { return false; }
}
function remove(path) {
  try { unlinkSync(path); } catch { chmodSync(path, 0o666); unlinkSync(path); } // the proved programs are read-only
}

let freed = 0;
const failed = [];
function clearMade(list) {
  let n = 0;
  for (const f of list) {
    if (real) { try { remove(f.path); } catch (e) { failed.push(`${f.path}: ${e.code}`); continue; } }
    n += f.size;
  }
  freed += n;
  return n;
}

if (here) {
  if (same(mine, main)) { console.error('this is the main checkout: --here is for a worktree of your own'); process.exit(2); }
  const build = join(mine, 'build');
  const n = clearMade([...files(build)].filter((f) => made(f, build)));
  console.log(`${real ? 'deleted' : 'would delete'} ${gb(n)} of compiled files and raw frames in ${mine}`);
  if (failed.length) console.log(`could not delete ${failed.length}, the first: ${failed[0]}`);
  process.exit(failed.length ? 1 : 0);
}

// The folders in which programs of the WSL distro run now; null when that cannot be asked.
let busy = null;
const wsl = (script) => execFileSync('wsl', ['-d', 'rattle', '-u', 'root', '-e', 'bash', '-s'], { input: script, encoding: 'utf8', stdio: ['pipe', 'pipe', 'ignore'], timeout: 300e3 });
if (process.platform === 'win32') {
  try {
    busy = wsl('for p in /proc/[0-9]*; do readlink "$p/cwd"; readlink "$p/exe"; done 2>/dev/null | sort -u\n').split('\n').filter(Boolean)
      .map((p) => p.replace(/^\/mnt\/([a-z])\//, (_, d) => `${d}:/`).toLowerCase());
  } catch { /* stays null */ }
}
const inUse = (dir) => busy.some((p) => `${p}/`.startsWith(`${resolve(dir).replaceAll('\\', '/').toLowerCase()}/`));

const trees = (await git(main, 'worktree', 'list', '--porcelain')).out.split(/\r?\n\r?\n/).map((t) => ({
  dir: t.match(/^worktree (.*)$/m)?.[1], locked: /^locked/m.test(t),
})).filter((t) => t.dir && !same(t.dir, main) && !same(t.dir, mine) && !['after', 'daily'].includes(basename(t.dir)) && existsSync(join(t.dir, '.git')));

async function look(t) {
  const build = join(t.dir, 'build');
  const [merged, status, dir] = await Promise.all([
    git(t.dir, 'rev-parse', 'HEAD').then((h) => git(main, 'merge-base', '--is-ancestor', h.out.trim() || 'none', 'master')),
    git(t.dir, 'status', '--porcelain', '--ignored'),
    git(t.dir, 'rev-parse', '--absolute-git-dir'),
  ]);
  const lines = status.out.split('\n').filter(Boolean);
  const all = [...files(build)];
  let last = 0;
  for (const f of all) last = Math.max(last, f.time);
  for (const f of [join(dir.out.trim(), 'logs', 'HEAD'), join(t.dir, '.git')]) { try { last = Math.max(last, statSync(f).mtimeMs); } catch { /* no such log */ } }
  return {
    ...t, build, all, idle: (now - last) / DAY, merged: merged.ok,
    clean: status.ok && lines.every((l) => l.startsWith('!!')),
    other: lines.filter((l) => l.startsWith('!!')).map((l) => l.slice(3)).filter((p) => !['build/', 'node_modules/'].includes(p)),
    app: /[\\/]\.claude[\\/]worktrees[\\/]/.test(t.dir),
  };
}

async function removeWhole(t) {
  const name = basename(t.dir);
  const keep = t.all.filter((f) => /\.mp4$/i.test(f.path) || /[\\/]feedback[\\/]/.test(f.path));
  const size = t.all.reduce((s, f) => s + f.size, 0) - keep.reduce((s, f) => s + f.size, 0);
  if (real) {
    try {
      if (existsSync(t.build)) { renameSync(t.build, `${t.build}.tidy`); renameSync(`${t.build}.tidy`, t.build); } // fails while a Windows program uses it
      for (const f of keep) {
        const to = join(main, 'build', 'kept', name, relative(t.build, f.path));
        if (existsSync(to)) throw new Error(`${to} is there already`);
        mkdirSync(dirname(to), { recursive: true });
        renameSync(f.path, to);
      }
      for (const f of files(t.build)) remove(f.path);
      rmSync(t.build, { recursive: true, force: true });
    } catch (e) { failed.push(`${t.dir}: ${e.message}`); return; }
    if (!(await git(main, 'worktree', 'remove', t.dir)).ok) { failed.push(`${t.dir}: git would not remove it`); return; } // without --force: git looks once more
    try { rmdirSync(t.dir); } catch { /* git took it */ }
  }
  freed += size;
  const films = keep.length ? `, ${keep.length} films and reports ${real ? 'moved' : 'would move'} to build/kept/${name}` : '';
  console.log(`  ${name}: whole, ${gb(size)}${films}`);
}

console.log(real ? 'cleared away:' : 'would clear away (nothing is deleted without --do):');
if (!busy) console.log('  no word from WSL about what runs there: no worktree is removed whole this time');
const stay = [];
const queue = [...trees];
await Promise.all(Array.from({ length: 6 }, async () => {
  for (let t; (t = queue.shift());) {
    if (t.locked) { stay.push(`${basename(t.dir)} (locked)`); continue; }
    if (busy && inUse(t.dir)) { stay.push(`${basename(t.dir)} (a program runs there)`); continue; }
    const s = await look(t);
    if (s.idle < 1) continue;
    if (s.merged && s.clean && !s.app && busy && s.idle >= days) {
      if (!s.other.length) { await removeWhole(s); continue; }
      stay.push(`${basename(s.dir)} (holds ${s.other.join(' ')})`);
    } else if (s.idle >= days && !s.app) stay.push(`${basename(s.dir)} (${s.merged ? 'uncommitted files' : 'not merged'})`);
    if (!s.merged || !s.clean) continue; // unfinished work keeps its builds
    const n = clearMade(s.all.filter((f) => made(f, s.build)));
    if (n > 5e6) console.log(`  ${basename(s.dir)}: compiled files, ${gb(n)}`);
  }
}));

// Proof output in WSL whose workspace is not one of the three that the tools share (prove.sh, prove-rules.sh, build-server.sh). The workspace itself stays.
if (busy) {
  try {
    const out = wsl(`cd /root/.cache/bazel/_bazel_root || exit 0
for d in [0-9a-f]*; do
  [ \${#d} = 32 ] && [ -f "$d/DO_NOT_BUILD_HERE" ] || continue
  w=$(cat "$d/DO_NOT_BUILD_HERE")
  case "$w" in ""|/root/fangproof-shared|/root/rulesproof-shared|/root/serverproof-shared) continue ;; esac
  [ -n "$(find "$d" -maxdepth 1 -newermt '-${days} days' -print -quit)" ] && continue
  for p in /proc/[0-9]*; do [ "$(readlink "$p/cwd" 2>/dev/null)" = "$w" ] && continue 2; done
  s=$(du -xsm "$d" | cut -f1)
  ${real ? 'chmod -R u+w "$d" 2>/dev/null; rm -rf --one-file-system "./$d" || continue' : ':'}
  echo "$s $w"
done
`);
    for (const l of out.split('\n').filter(Boolean)) console.log(`  proof output of ${l.split(' ')[1]}: ${gb(l.split(' ')[0] * 2 ** 20)} inside WSL (drive D gets it when WSL's disk file is compacted)`);
  } catch (e) { failed.push(`the proof output in WSL: ${e.message.split('\n')[0]}`); }
}

console.log(`${real ? 'freed' : 'would free'} ${gb(freed)} on this drive`);
if (stay.length) console.log(`idle, but not removed: ${stay.sort().join(', ')}`);
if (failed.length) console.log(`could not clear ${failed.length}:\n  ${failed.slice(0, 10).join('\n  ')}`);
process.exit(failed.length ? 1 : 0);
