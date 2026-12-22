#!/usr/bin/env node
// Unified FangEngine launcher: FangWorld & Survival variants + live cross-worktree scanner for rattlib examples.
// Zero dependencies (Node built-ins only). Run via tools\rattlib.cmd (Windows) or bash tools/rattlib.sh (Linux/WSL).

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(__dirname, '..');
const IS_WIN = process.platform === 'win32';
const DISTRO = process.env.RATTLE_DISTRO || 'rattle';
const TOOLCHAIN = process.env.RUSTUP_TOOLCHAIN || 'nightly-2026-08-15';

function toWslPath(winPath) {
  const norm = winPath.replace(/\\/g, '/');
  const m = norm.match(/^([A-Za-z]):\/(.*)$/);
  return m ? `/mnt/${m[1].toLowerCase()}/${m[2]}` : norm;
}

function normKey(p) {
  return resolve(p).replace(/\\/g, '/').toLowerCase();
}

// The entries with `master: true` run the master checkout's program, so that they show what was merged last; the others run this
// checkout's. An entry with `needs` is listed only when the checkout it runs from has that file.
const WORLD_VARIANTS = [
  {
    name: 'survival',
    kind: 'world',
    mode: 'vulkan',
    summary: 'Fang Survival (Standard) — 08:00 start, 30-min day, loot houses, cars, far view',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_SURVIVAL: '1',
      FANG_VK_LOOK: '1',
      FANG_VK_CLOUDS: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
    },
  },
  {
    name: 'survival-organic',
    kind: 'world',
    mode: 'vulkan',
    summary: 'Fang Survival (Organic Towns) — curved organic town streets & lots',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_SURVIVAL: '1',
      FANG_ORGANIC: '1',
      FANG_VK_LOOK: '1',
      FANG_VK_CLOUDS: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
    },
  },
  {
    name: 'survival-night',
    kind: 'world',
    mode: 'vulkan',
    summary: 'Fang Survival (Dusk / Night Raid) — starts at 19:30, pack arrives soon',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_SURVIVAL: '1',
      FANG_TIME: '19:30',
      FANG_VK_LOOK: '1',
      FANG_VK_CLOUDS: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
    },
  },
  {
    name: 'survival-fast',
    kind: 'world',
    mode: 'vulkan',
    summary: 'Fang Survival (Fast Day Cycle) — full day/night cycle in 10 minutes',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_SURVIVAL: '1',
      FANG_DAY: '10',
      FANG_VK_LOOK: '1',
      FANG_VK_CLOUDS: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
    },
  },
  {
    name: 'survival-browser',
    kind: 'world',
    mode: 'browser',
    summary: 'Fang Survival (Browser / Software) — software world via http://localhost:8787',
    env: {
      FANG_SURVIVAL: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
    },
  },
  {
    name: 'world-sandbox',
    kind: 'world',
    mode: 'vulkan',
    summary: 'FangWorld Sandbox — full look, clouds, cars, houses, relief, far view, birds',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_VK_LOOK: '1',
      FANG_VK_CLOUDS: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
      FANG_VK_BIRDS: '2048',
    },
  },
  {
    name: 'world-drive',
    kind: 'world',
    mode: 'vulkan',
    summary: 'FangWorld Drive (Organic & Vehicles) — all 7 styles (F1 -> car <type>)',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_ORGANIC: '1',
      FANG_VK_LOOK: '1',
      FANG_VK_CLOUDS: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
      FANG_VK_BIRDS: '2048',
    },
  },
  {
    name: 'world-flight',
    kind: 'world',
    mode: 'vulkan',
    master: true,
    summary: 'FangWorld Flight (An-2 & Air Traffic) — starts at airfield with FANG_TRAFFIC=4',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
      FANG_VK_CLOUDS: '1',
      FANG_VK_START: '1595953,-212432,280,272,3',
      FANG_VK_AT_PLANE: '1',
      FANG_TRAFFIC: '4',
    },
  },
  {
    name: 'world-helicopter',
    kind: 'world',
    mode: 'vulkan',
    master: true,
    needs: 'examples/flightlib/src/helicopter.rs',
    summary: 'FangWorld Helicopter — starts beside the utility helicopter (F boards, Shift climbs, Ctrl descends)',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
      FANG_VK_CLOUDS: '1',
      FANG_VK_START: '1595953,-212432,280,272,3',
      FANG_VK_AT_PLANE: '1',
      FANG_TRAFFIC: '4',
      FANG_CMD: 'heli',
    },
  },
  {
    name: 'world-onslaught',
    kind: 'world',
    mode: 'vulkan',
    summary: 'FangWorld Onslaught (Horde) — starts directly in zombie horde mode',
    env: {
      FANG_VK_WINDOW: '1',
      FANG_VK_LOOK: '1',
      FANG_VK_CLOUDS: '1',
      FANG_CARS: '1',
      FANG_HOUSES: '1',
      FANG_RELIEF: '1',
      FANG_VK_FAR: '1',
      FANG_VK_TREES: '1',
      FANG_CMD: 'onslaught',
    },
  },
  {
    name: 'world-browser',
    kind: 'world',
    mode: 'browser',
    summary: 'FangWorld Sandbox (Browser / Software) — software world via http://localhost:8787',
    env: {
      FANG_CARS: '1',
      FANG_HOUSES: '1',
    },
  },
];

function firstComment(text) {
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    if (!trimmed.startsWith('//')) break;
    const clean = trimmed.replace(/^\/\/\s*/, '').trim();
    if (clean) return clean.length > 68 ? `${clean.slice(0, 65)}...` : clean;
  }
  return '';
}

function listWorktrees(localOnly) {
  const self = { path: ROOT, branch: '', label: '' };
  if (localOnly) return [self];
  const r = spawnSync('git', ['worktree', 'list', '--porcelain'], { cwd: ROOT, encoding: 'utf8' });
  if (r.status !== 0 || !r.stdout) return [self];

  const all = [];
  let cur = null;
  for (const line of r.stdout.split(/\r?\n/)) {
    if (line.startsWith('worktree ')) {
      cur = { path: resolve(line.slice(9).trim()), branch: '' };
      all.push(cur);
    } else if (line.startsWith('branch ') && cur) {
      cur.branch = line.slice(7).trim().replace(/^refs\/heads\//, '');
    }
  }
  if (all.length === 0) return [self];

  const rootKey = normKey(ROOT);
  const current = all.filter((w) => normKey(w.path) === rootKey);
  const masters = all.filter((w) => normKey(w.path) !== rootKey && w.branch === 'master');
  const others = all
    .filter((w) => normKey(w.path) !== rootKey && w.branch !== 'master')
    .sort((a, b) => (a.branch || basename(a.path)).localeCompare(b.branch || basename(b.path)));

  return [...current, ...masters, ...others].map((w) => ({
    path: w.path,
    branch: w.branch,
    label: normKey(w.path) === rootKey ? '' : `@${w.branch || basename(w.path)}`,
  }));
}

function scanRattlibExamples({ includeAll, localOnly }) {
  const worktrees = listWorktrees(localOnly);
  const byName = new Map();

  for (const wt of worktrees) {
    const exDir = join(wt.path, 'examples');
    if (!existsSync(exDir)) continue;
    let dirs = [];
    try {
      dirs = readdirSync(exDir, { withFileTypes: true });
    } catch {
      continue;
    }

    const local = new Map();
    for (const dir of dirs) {
      if (!dir.isDirectory()) continue;
      const crate = dir.name;
      if (!includeAll && crate === 'rattlibcheck') continue;
      const mainPath = join(exDir, crate, 'src', 'main.rs');
      if (!existsSync(mainPath)) continue;
      let text = '';
      try {
        text = readFileSync(mainPath, 'utf8');
      } catch {
        continue;
      }
      const usesVk = /\brattlib_vk\b/.test(text);
      const usesSw = /\brattlib\b/.test(text);
      if (!usesVk && !usesSw) continue;

      const base = usesVk && crate.endsWith('vk') ? crate.slice(0, -2) : crate;
      const entry = local.get(base) || {
        name: base,
        kind: 'rattlib',
        root: wt.path,
        source: wt.label,
        sw: null,
        vk: null,
        playTxt: null,
        summary: '',
      };
      if (usesVk) {
        entry.vk = crate;
        if (!entry.summary) entry.summary = firstComment(text);
      } else {
        entry.sw = crate;
        entry.summary = firstComment(text);
      }
      const play = join(exDir, base, 'play.txt');
      if (existsSync(play)) entry.playTxt = play;
      local.set(base, entry);
    }

    for (const [name, entry] of local.entries()) {
      if (!byName.has(name)) byName.set(name, entry);
    }
  }

  return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name));
}

// What build/worldvk.exe is made of (tools/build-vk-win.sh).
const WORLD_SOURCES = ['fang', 'fangvk', 'fangsound', 'fangsynth', 'examples/worldgen', 'examples/flightlib', 'examples/survival', 'examples/worldlib', 'examples/worldvk'];

function newestSource(root) {
  let newest = 0;
  for (const dir of WORLD_SOURCES) {
    const src = join(root, dir, 'src');
    if (!existsSync(src)) continue;
    for (const f of readdirSync(src, { recursive: true })) {
      if (f.endsWith('.rs')) newest = Math.max(newest, statSync(join(src, f)).mtimeMs);
    }
  }
  return newest;
}

function worldBinInfo(entry) {
  const buildDir = join(entry.root, 'build');
  const vkPath = join(buildDir, IS_WIN ? 'worldvk.exe' : 'worldvk-rustc');
  const swPath = join(buildDir, 'world-rustc');
  const vkExists = existsSync(vkPath);
  return {
    vkPath,
    vkExists,
    vkReady: vkExists && statSync(vkPath).mtimeMs >= newestSource(entry.root), // older than its sources: build it again
    swPath,
    swReady: existsSync(swPath),
  };
}

function rattlibBinInfo(entry) {
  const buildDir = join(entry.root, 'build');
  const vkPath = entry.vk
    ? join(buildDir, IS_WIN ? `${entry.vk}.exe` : `${entry.vk}-rustc`)
    : null;
  const swPath = entry.sw ? join(buildDir, `${entry.sw}-rustc`) : null;
  return {
    vkPath,
    vkReady: vkPath ? existsSync(vkPath) : false,
    swPath,
    swReady: swPath ? existsSync(swPath) : false,
  };
}

function worldModeLabel(entry) {
  const info = worldBinInfo(entry);
  if (entry.mode === 'browser') return info.swReady ? '[browser*]' : '[browser]';
  return info.vkReady ? '[vulkan*]' : '[vulkan]';
}

function rattlibModeLabel(entry) {
  const info = rattlibBinInfo(entry);
  const parts = [];
  if (entry.vk) parts.push(info.vkReady ? 'vulkan*' : 'vulkan');
  if (entry.sw) parts.push(info.swReady ? 'browser*' : 'browser');
  return `[${parts.join('/')}]`;
}

function buildCatalog(opts) {
  const master = opts.localOnly ? null : listWorktrees(false).find((w) => w.branch === 'master');
  const worlds = WORLD_VARIANTS.map((w) => ({ ...w, root: w.master && master ? master.path : ROOT })).filter(
    (w) => !w.needs || existsSync(join(w.root, w.needs))
  );
  const rattlibs = scanRattlibExamples(opts);
  return { worlds, rattlibs, all: [...worlds, ...rattlibs] };
}

function printCatalog(catalog, localOnly) {
  const nameW = Math.max(16, ...catalog.all.map((e) => e.name.length));
  const modeW = 19;

  console.log('--- FangWorld & Survival Variants ---');
  catalog.worlds.forEach((e, i) => {
    const idx = String(i + 1).padStart(2, ' ');
    console.log(`  [${idx}] ${e.name.padEnd(nameW, ' ')} ${worldModeLabel(e).padEnd(modeW, ' ')} ${e.summary}`);
  });

  const scope = localOnly ? 'current checkout only' : 'live scan across all git worktrees';
  console.log(`\n--- Rattlib Examples (${scope}) ---`);
  catalog.rattlibs.forEach((e, i) => {
    const idx = String(catalog.worlds.length + i + 1).padStart(2, ' ');
    const src = e.source ? ` ${e.source}` : '';
    console.log(`  [${idx}] ${e.name.padEnd(nameW, ' ')} ${rattlibModeLabel(e).padEnd(modeW, ' ')} ${e.summary}${src}`);
  });
  console.log('\n  (* = binary built and, for FangWorld on Vulkan, up to date; @branch = discovered in another agent worktree)');
}

function printHelp() {
  console.log(`FangEngine unified launcher (FangWorld, Survival variants & live rattlib scanner)

Usage:
  tools\\rattlib.cmd [options] [name]        (Windows)
  bash tools/rattlib.sh [options] [name]    (Linux/WSL)

Options:
  --list              List all FangWorld/Survival variants and scanned rattlib examples
  --all               Include rattlibcheck in the rattlib scan
  --local-only        Scan only this checkout (skip other git worktrees)
  --browser           Prefer software + browser bridge for rattlib examples
  --check <name>      Run examples/<name>/play.txt headless (builds if needed)
  --dry-run <name>    Print the build/launch commands without running them
  --help, -h          Show this help text

Interactive menu (no name given):
  Enter a number or name to launch, 'b <N>' for browser mode, 'c <N>' to check play.txt,
  'r' to rescan all git worktrees, or 'q' to quit.`);
}

function formatEnvPrefix(envObj) {
  if (!envObj || Object.keys(envObj).length === 0) return '';
  return Object.entries(envObj)
    .map(([k, v]) => `${k}=${v}`)
    .join(' ');
}

function buildWorldCommands(entry) {
  const info = worldBinInfo(entry);
  const wslRoot = IS_WIN ? toWslPath(entry.root) : entry.root;
  const steps = [];
  if (entry.mode === 'vulkan') {
    if (!info.vkReady) {
      if (IS_WIN) {
        steps.push({
          label: `wsl -d ${DISTRO} -u root -- env RUSTUP_TOOLCHAIN=${TOOLCHAIN} bash -l ${wslRoot}/tools/build-vk-win.sh`,
          cmd: 'wsl',
          args: ['-d', DISTRO, '-u', 'root', '--', 'env', `RUSTUP_TOOLCHAIN=${TOOLCHAIN}`, 'bash', '-l', `${wslRoot}/tools/build-vk-win.sh`],
          cwd: entry.root,
        });
      } else {
        steps.push({
          label: `bash ${entry.root}/tools/build-vk-rustc.sh`,
          cmd: 'bash',
          args: [join(entry.root, 'tools', 'build-vk-rustc.sh')],
          cwd: entry.root,
        });
      }
    }
    const envPrefix = formatEnvPrefix(entry.env);
    const launch = IS_WIN
      ? {
          cmd: info.vkPath,
          args: [],
          cwd: entry.root,
          env: { ...process.env, ...entry.env },
          label: `${envPrefix} ${info.vkPath}`.trim(),
        }
      : {
          cmd: info.vkPath,
          args: ['--window'],
          cwd: entry.root,
          env: { ...process.env, ...entry.env },
          label: `${envPrefix} ${info.vkPath} --window`.trim(),
        };
    return { steps, launch, fallback: info.vkExists };
  }

  // software world via browser bridge
  if (!info.swReady) {
    if (IS_WIN) {
      steps.push({
        label: `wsl -d ${DISTRO} -u root -- env RUSTUP_TOOLCHAIN=${TOOLCHAIN} EXAMPLES=world bash -l ${wslRoot}/tools/build-rustc.sh`,
        cmd: 'wsl',
        args: ['-d', DISTRO, '-u', 'root', '--', 'env', `RUSTUP_TOOLCHAIN=${TOOLCHAIN}`, 'EXAMPLES=world', 'bash', '-l', `${wslRoot}/tools/build-rustc.sh`],
        cwd: entry.root,
      });
    } else {
      steps.push({
        label: `EXAMPLES=world bash tools/build-rustc.sh`,
        cmd: 'bash',
        args: [join(entry.root, 'tools', 'build-rustc.sh')],
        cwd: entry.root,
        env: { ...process.env, EXAMPLES: 'world' },
      });
    }
  }
  const server = join(ROOT, 'bridge', 'server.mjs');
  const envArgs = Object.entries(entry.env || {}).map(([k, v]) => `${k}=${v}`);
  const launch = IS_WIN
    ? {
        cmd: process.execPath,
        args: [server, '--', 'wsl', '-d', DISTRO, '-u', 'root', '--', 'env', ...envArgs, `${wslRoot}/build/world-rustc`],
        cwd: entry.root,
        env: { ...process.env, ...entry.env },
        label: `node bridge/server.mjs -- wsl -d ${DISTRO} -u root -- env ${envArgs.join(' ')} ${wslRoot}/build/world-rustc`,
      }
    : {
        cmd: process.execPath,
        args: [server, '--', info.swPath],
        cwd: entry.root,
        env: { ...process.env, ...entry.env },
        label: `${envArgs.join(' ')} node bridge/server.mjs -- ./build/world-rustc`.trim(),
      };
  return { steps, launch };
}

function buildRattlibCommands(entry, mode) {
  const info = rattlibBinInfo(entry);
  const wslRoot = IS_WIN ? toWslPath(entry.root) : entry.root;
  const steps = [];

  if (mode === 'vulkan') {
    if (!info.vkReady) {
      if (IS_WIN) {
        steps.push({
          label: `wsl -d ${DISTRO} -u root -- env RUSTUP_TOOLCHAIN=${TOOLCHAIN} TARGET=${entry.vk} bash -l ${wslRoot}/tools/build-vk-win.sh`,
          cmd: 'wsl',
          args: ['-d', DISTRO, '-u', 'root', '--', 'env', `RUSTUP_TOOLCHAIN=${TOOLCHAIN}`, `TARGET=${entry.vk}`, 'bash', '-l', `${wslRoot}/tools/build-vk-win.sh`],
          cwd: entry.root,
        });
      } else {
        steps.push({
          label: `EXAMPLES=${entry.vk} bash ${entry.root}/tools/build-rattlib.sh`,
          cmd: 'bash',
          args: [join(entry.root, 'tools', 'build-rattlib.sh')],
          cwd: entry.root,
          env: { ...process.env, EXAMPLES: entry.vk },
        });
      }
    }
    const launch = IS_WIN
      ? { cmd: info.vkPath, args: [], cwd: entry.root, label: `${info.vkPath}` }
      : { cmd: info.vkPath, args: ['--window'], cwd: entry.root, label: `${info.vkPath} --window` };
    return { steps, launch };
  }

  if (!info.swReady) {
    if (IS_WIN) {
      steps.push({
        label: `wsl -d ${DISTRO} -u root -- env RUSTUP_TOOLCHAIN=${TOOLCHAIN} EXAMPLES=${entry.sw} bash -l ${wslRoot}/tools/build-rattlib.sh`,
        cmd: 'wsl',
        args: ['-d', DISTRO, '-u', 'root', '--', 'env', `RUSTUP_TOOLCHAIN=${TOOLCHAIN}`, `EXAMPLES=${entry.sw}`, 'bash', '-l', `${wslRoot}/tools/build-rattlib.sh`],
        cwd: entry.root,
      });
    } else {
      steps.push({
        label: `EXAMPLES=${entry.sw} bash ${entry.root}/tools/build-rattlib.sh`,
        cmd: 'bash',
        args: [join(entry.root, 'tools', 'build-rattlib.sh')],
        cwd: entry.root,
        env: { ...process.env, EXAMPLES: entry.sw },
      });
    }
  }

  if (mode === 'browser') {
    const server = join(ROOT, 'bridge', 'server.mjs');
    const launch = IS_WIN
      ? {
          cmd: process.execPath,
          args: [server, '--', 'wsl', '-d', DISTRO, '-u', 'root', '--', `${wslRoot}/build/${entry.sw}-rustc`],
          cwd: ROOT,
          label: `node bridge/server.mjs -- wsl -d ${DISTRO} -u root -- ${wslRoot}/build/${entry.sw}-rustc`,
        }
      : {
          cmd: process.execPath,
          args: [server, '--', info.swPath],
          cwd: ROOT,
          label: `node bridge/server.mjs -- ${info.swPath}`,
        };
    return { steps, launch };
  }

  const runArgs = entry.playTxt
    ? ['--run', IS_WIN ? `${wslRoot}/examples/${entry.name}/play.txt` : entry.playTxt]
    : [];
  const launch = IS_WIN
    ? {
        cmd: 'wsl',
        args: ['-d', DISTRO, '-u', 'root', '--', `${wslRoot}/build/${entry.sw}-rustc`, ...runArgs],
        cwd: entry.root,
        label: `wsl -d ${DISTRO} -u root -- ${wslRoot}/build/${entry.sw}-rustc ${runArgs.join(' ')}`.trim(),
      }
    : {
        cmd: info.swPath,
        args: runArgs,
        cwd: entry.root,
        label: `${info.swPath} ${runArgs.join(' ')}`.trim(),
      };
  return { steps, launch };
}

function chooseRattlibMode(entry, preferBrowser) {
  if (preferBrowser && entry.sw) return 'browser';
  if (entry.vk) return 'vulkan';
  if (entry.sw) return 'browser';
  return null;
}

function runCommandAsync(cmd, args, opts) {
  return new Promise((res) => {
    const child = spawn(cmd, args, { stdio: 'inherit', ...opts });
    child.on('error', (err) => {
      console.error(`failed to launch: ${err.message}`);
      res(1);
    });
    child.on('exit', (code) => res(code ?? 0));
  });
}

async function executePlan(entry, mode, dryRun) {
  const { steps, launch, fallback } =
    entry.kind === 'world' ? buildWorldCommands(entry) : buildRattlibCommands(entry, mode);
  if (dryRun) {
    console.log(`Target:  ${entry.name} (${entry.kind}, mode: ${entry.kind === 'world' ? entry.mode : mode})`);
    console.log(`Source:  ${entry.root}${entry.source ? ` (${entry.source})` : ''}`);
    if (steps.length === 0) console.log('Build:   (already built)');
    for (const s of steps) console.log(`Build:   ${s.label}`);
    console.log(`Launch:  ${launch.label}`);
    return 0;
  }

  for (const s of steps) {
    console.log(`> ${s.label}`);
    const r = spawnSync(s.cmd, s.args, { stdio: 'inherit', cwd: s.cwd || ROOT, env: s.env || process.env });
    if (r.error) {
      console.error(`failed to run ${s.cmd}: ${r.error.message}`);
      return 1;
    }
    if (r.status !== 0) {
      if (!fallback) return r.status || 1;
      console.log('\nWARNING: the build failed; starting the previous build, which is older than the sources.\n');
    }
  }

  const effectiveMode = entry.kind === 'world' ? entry.mode : mode;
  if (effectiveMode === 'browser') {
    console.log('Starting browser bridge on http://localhost:8787 (Ctrl+C to stop)...');
  }
  console.log(`> ${launch.label}`);
  return await runCommandAsync(launch.cmd, launch.args, {
    cwd: launch.cwd || ROOT,
    env: launch.env || process.env,
  });
}

function findEntry(catalog, query) {
  if (/^\d+$/.test(query)) {
    const idx = Number(query) - 1;
    return idx >= 0 && idx < catalog.all.length ? catalog.all[idx] : null;
  }
  return (
    catalog.all.find(
      (e) => e.name === query || (e.kind === 'rattlib' && (e.sw === query || e.vk === query))
    ) || null
  );
}

function ask(rl, prompt) {
  return new Promise((res) => rl.question(prompt, res));
}

async function runMenu(opts) {
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  try {
    while (true) {
      const catalog = buildCatalog(opts);
      console.log('\n================================================================================');
      console.log('                              FangEngine Launcher                               ');
      console.log('================================================================================');
      printCatalog(catalog, opts.localOnly);
      console.log('================================================================================');
      const answer = (
        await ask(rl, "Select [1-N / name], 'b <N>' browser, 'c <N>' check, 'r' rescan, 'q' quit: ")
      ).trim();
      if (!answer) continue;
      if (/^q(uit)?$/i.test(answer)) break;
      if (/^r(escan)?$/i.test(answer)) continue;

      const parts = answer.split(/\s+/);
      let explicitMode = null;
      let target = parts[0];
      if ((parts[0] === 'b' || parts[0] === 'c') && parts[1]) {
        explicitMode = parts[0] === 'b' ? 'browser' : 'check';
        target = parts[1];
      }

      const entry = findEntry(catalog, target);
      if (!entry) {
        console.log(`Unknown entry: ${target}`);
        continue;
      }

      if (entry.kind === 'world') {
        if (explicitMode === 'check') {
          console.log(`${entry.name} is a FangWorld variant (use 'tools\\check-all.sh' to test).`);
          continue;
        }
        await executePlan(entry, entry.mode, false);
        continue;
      }

      const mode = explicitMode || chooseRattlibMode(entry, opts.preferBrowser);
      if ((mode === 'browser' || mode === 'check') && !entry.sw) {
        console.log(`${entry.name} has no software crate for ${mode} mode.`);
        continue;
      }
      await executePlan(entry, mode, false);
    }
  } finally {
    rl.close();
  }
}

async function main() {
  const args = process.argv.slice(2);
  let listOnly = false;
  let includeAll = false;
  let localOnly = false;
  let preferBrowser = false;
  let dryRun = false;
  let checkTarget = null;
  let target = null;

  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === '--help' || a === '-h') {
      printHelp();
      return;
    } else if (a === '--list') {
      listOnly = true;
    } else if (a === '--all') {
      includeAll = true;
    } else if (a === '--local-only') {
      localOnly = true;
    } else if (a === '--browser') {
      preferBrowser = true;
    } else if (a === '--dry-run') {
      dryRun = true;
    } else if (a === '--check') {
      checkTarget = args[++i];
      if (!checkTarget) {
        console.error('error: --check requires an example name');
        process.exit(2);
      }
    } else if (a.startsWith('-')) {
      console.error(`error: unknown option ${a}`);
      process.exit(2);
    } else if (!target) {
      target = a;
    } else {
      console.error(`error: unexpected argument ${a}`);
      process.exit(2);
    }
  }

  const opts = { includeAll: includeAll || checkTarget === 'rattlibcheck', localOnly, preferBrowser };
  const catalog = buildCatalog(opts);

  if (listOnly) {
    printCatalog(catalog, localOnly);
    return;
  }
  if (checkTarget) {
    const entry = findEntry(catalog, checkTarget);
    if (!entry || entry.kind !== 'rattlib' || !entry.sw) {
      console.error(`error: no testable rattlib example named '${checkTarget}'`);
      process.exit(2);
    }
    process.exit(await executePlan(entry, 'check', dryRun));
  }
  if (target) {
    const entry = findEntry(catalog, target);
    if (!entry) {
      console.error(`error: unknown target '${target}' (run with --list to see available targets)`);
      process.exit(2);
    }
    const mode = entry.kind === 'world' ? entry.mode : chooseRattlibMode(entry, preferBrowser);
    if (!mode) {
      console.error(`error: '${entry.name}' has no launchable target`);
      process.exit(2);
    }
    process.exit(await executePlan(entry, mode, dryRun));
  }
  await runMenu(opts);
}

main();
