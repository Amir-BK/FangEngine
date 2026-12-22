#!/usr/bin/env node
// Scans examples/*/src/main.rs for rattlib / rattlib_vk games and launches or checks them from one place.
// Zero dependencies (Node built-ins only). Run via tools\rattlib.cmd (Windows) or bash tools/rattlib.sh (Linux/WSL).

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { spawn, spawnSync } from 'node:child_process';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(__dirname, '..');
const EXAMPLES_DIR = join(ROOT, 'examples');
const BUILD_DIR = join(ROOT, 'build');
const IS_WIN = process.platform === 'win32';
const DISTRO = process.env.RATTLE_DISTRO || 'rattle';
const TOOLCHAIN = process.env.RUSTUP_TOOLCHAIN || 'nightly-2026-08-15';

function toWslPath(winPath) {
  const norm = winPath.replace(/\\/g, '/');
  const m = norm.match(/^([A-Za-z]):\/(.*)$/);
  return m ? `/mnt/${m[1].toLowerCase()}/${m[2]}` : norm;
}

const WSL_ROOT = IS_WIN ? toWslPath(ROOT) : ROOT;

function firstComment(text) {
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    if (!trimmed.startsWith('//')) break;
    const clean = trimmed.replace(/^\/\/\s*/, '').trim();
    if (clean) return clean.length > 76 ? `${clean.slice(0, 73)}...` : clean;
  }
  return '';
}

function scanExamples(includeAll) {
  const groups = new Map();
  if (!existsSync(EXAMPLES_DIR)) return [];
  for (const dir of readdirSync(EXAMPLES_DIR, { withFileTypes: true })) {
    if (!dir.isDirectory()) continue;
    const crate = dir.name;
    if (!includeAll && crate === 'rattlibcheck') continue;
    const mainPath = join(EXAMPLES_DIR, crate, 'src', 'main.rs');
    if (!existsSync(mainPath)) continue;
    const text = readFileSync(mainPath, 'utf8');
    const usesVk = /\brattlib_vk\b/.test(text);
    const usesSw = /\brattlib\b/.test(text);
    if (!usesVk && !usesSw) continue;

    const base = usesVk && crate.endsWith('vk') ? crate.slice(0, -2) : crate;
    const entry = groups.get(base) || { name: base, sw: null, vk: null, playTxt: null, summary: '' };
    if (usesVk) {
      entry.vk = crate;
      if (!entry.summary) entry.summary = firstComment(text);
    } else {
      entry.sw = crate;
      entry.summary = firstComment(text);
    }
    const play = join(EXAMPLES_DIR, base, 'play.txt');
    if (existsSync(play)) entry.playTxt = play;
    groups.set(base, entry);
  }
  return [...groups.values()].sort((a, b) => a.name.localeCompare(b.name));
}

function binInfo(entry) {
  const vkPath = entry.vk
    ? join(BUILD_DIR, IS_WIN ? `${entry.vk}.exe` : `${entry.vk}-rustc`)
    : null;
  const swPath = entry.sw ? join(BUILD_DIR, `${entry.sw}-rustc`) : null;
  return {
    vkPath,
    vkReady: vkPath ? existsSync(vkPath) : false,
    swPath,
    swReady: swPath ? existsSync(swPath) : false,
  };
}

function modesLabel(entry, info) {
  const parts = [];
  if (entry.vk) parts.push(info.vkReady ? 'vulkan*' : 'vulkan');
  if (entry.sw) parts.push(info.swReady ? 'browser*' : 'browser');
  return `[${parts.join('/')}]`;
}

function printList(entries) {
  const nameW = Math.max(8, ...entries.map((e) => e.name.length));
  const modeW = 19;
  entries.forEach((e, i) => {
    const info = binInfo(e);
    const idx = String(i + 1).padStart(2, ' ');
    const name = e.name.padEnd(nameW, ' ');
    const mode = modesLabel(e, info).padEnd(modeW, ' ');
    console.log(`  [${idx}] ${name} ${mode} ${e.summary}`);
  });
  console.log('  (* = binary already built)');
}

function printHelp() {
  console.log(`rattlib examples scanner & launcher

Usage:
  tools\\rattlib.cmd [options] [name]        (Windows)
  bash tools/rattlib.sh [options] [name]    (Linux/WSL)

Options:
  --list              List discovered rattlib examples and exit
  --all               Include rattlibcheck in the scan
  --browser           Prefer software + browser bridge over native Vulkan
  --check <name>      Run examples/<name>/play.txt headless (builds if needed)
  --dry-run <name>    Print the build/launch commands without running them
  --help, -h          Show this help text

Interactive menu (no name given):
  Enter a number [1-N] to launch, 'b <N>' for browser mode, 'c <N>' to check play.txt, or Q to quit.`);
}

function runSyncOrFail(cmd, args, label) {
  console.log(`> ${label || [cmd, ...args].join(' ')}`);
  const r = spawnSync(cmd, args, { stdio: 'inherit', cwd: ROOT });
  if (r.error) {
    console.error(`failed to run ${cmd}: ${r.error.message}`);
    process.exit(1);
  }
  if (r.status !== 0) process.exit(r.status || 1);
}

function buildCommands(entry, mode) {
  const info = binInfo(entry);
  const steps = [];
  if (mode === 'vulkan') {
    if (!info.vkReady) {
      if (IS_WIN) {
        steps.push({
          label: `wsl -d ${DISTRO} -u root -- env RUSTUP_TOOLCHAIN=${TOOLCHAIN} TARGET=${entry.vk} bash -l ${WSL_ROOT}/tools/build-vk-win.sh`,
          cmd: 'wsl',
          args: ['-d', DISTRO, '-u', 'root', '--', 'env', `RUSTUP_TOOLCHAIN=${TOOLCHAIN}`, `TARGET=${entry.vk}`, 'bash', '-l', `${WSL_ROOT}/tools/build-vk-win.sh`],
        });
      } else {
        steps.push({
          label: `EXAMPLES=${entry.vk} bash tools/build-rattlib.sh`,
          cmd: 'bash',
          args: [join(ROOT, 'tools', 'build-rattlib.sh')],
          env: { ...process.env, EXAMPLES: entry.vk },
        });
      }
    }
    const launch = IS_WIN
      ? { cmd: info.vkPath, args: [], label: `build\\${entry.vk}.exe` }
      : { cmd: info.vkPath, args: ['--window'], label: `./build/${entry.vk}-rustc --window` };
    return { steps, launch };
  }
  if (mode === 'browser') {
    if (!info.swReady) {
      if (IS_WIN) {
        steps.push({
          label: `wsl -d ${DISTRO} -u root -- env RUSTUP_TOOLCHAIN=${TOOLCHAIN} EXAMPLES=${entry.sw} bash -l ${WSL_ROOT}/tools/build-rattlib.sh`,
          cmd: 'wsl',
          args: ['-d', DISTRO, '-u', 'root', '--', 'env', `RUSTUP_TOOLCHAIN=${TOOLCHAIN}`, `EXAMPLES=${entry.sw}`, 'bash', '-l', `${WSL_ROOT}/tools/build-rattlib.sh`],
        });
      } else {
        steps.push({
          label: `EXAMPLES=${entry.sw} bash tools/build-rattlib.sh`,
          cmd: 'bash',
          args: [join(ROOT, 'tools', 'build-rattlib.sh')],
          env: { ...process.env, EXAMPLES: entry.sw },
        });
      }
    }
    const server = join(ROOT, 'bridge', 'server.mjs');
    const launch = IS_WIN
      ? {
          cmd: process.execPath,
          args: [server, '--', 'wsl', '-d', DISTRO, '-u', 'root', '--', `${WSL_ROOT}/build/${entry.sw}-rustc`],
          label: `node bridge/server.mjs -- wsl -d ${DISTRO} -u root -- ${WSL_ROOT}/build/${entry.sw}-rustc`,
        }
      : {
          cmd: process.execPath,
          args: [server, '--', info.swPath],
          label: `node bridge/server.mjs -- ./build/${entry.sw}-rustc`,
        };
    return { steps, launch };
  }
  // check mode (headless play.txt or rattlibcheck)
  if (!info.swReady) {
    if (IS_WIN) {
      steps.push({
        label: `wsl -d ${DISTRO} -u root -- env RUSTUP_TOOLCHAIN=${TOOLCHAIN} EXAMPLES=${entry.sw} bash -l ${WSL_ROOT}/tools/build-rattlib.sh`,
        cmd: 'wsl',
        args: ['-d', DISTRO, '-u', 'root', '--', 'env', `RUSTUP_TOOLCHAIN=${TOOLCHAIN}`, `EXAMPLES=${entry.sw}`, 'bash', '-l', `${WSL_ROOT}/tools/build-rattlib.sh`],
      });
    } else {
      steps.push({
        label: `EXAMPLES=${entry.sw} bash tools/build-rattlib.sh`,
        cmd: 'bash',
        args: [join(ROOT, 'tools', 'build-rattlib.sh')],
        env: { ...process.env, EXAMPLES: entry.sw },
      });
    }
  }
  const runArgs = entry.playTxt
    ? ['--run', IS_WIN ? `${WSL_ROOT}/examples/${entry.name}/play.txt` : entry.playTxt]
    : [];
  const launch = IS_WIN
    ? {
        cmd: 'wsl',
        args: ['-d', DISTRO, '-u', 'root', '--', `${WSL_ROOT}/build/${entry.sw}-rustc`, ...runArgs],
        label: `wsl -d ${DISTRO} -u root -- ${WSL_ROOT}/build/${entry.sw}-rustc ${runArgs.join(' ')}`.trim(),
      }
    : {
        cmd: info.swPath,
        args: runArgs,
        label: `./build/${entry.sw}-rustc ${runArgs.join(' ')}`.trim(),
      };
  return { steps, launch };
}

function chooseMode(entry, preferBrowser) {
  if (preferBrowser && entry.sw) return 'browser';
  if (entry.vk) return 'vulkan';
  if (entry.sw) return 'browser';
  return null;
}

function executePlan(entry, mode, dryRun) {
  const { steps, launch } = buildCommands(entry, mode);
  if (dryRun) {
    console.log(`Example: ${entry.name} (mode: ${mode})`);
    if (steps.length === 0) console.log('Build:   (already built)');
    for (const s of steps) console.log(`Build:   ${s.label}`);
    console.log(`Launch:  ${launch.label}`);
    return;
  }
  for (const s of steps) {
    console.log(`> ${s.label}`);
    const r = spawnSync(s.cmd, s.args, { stdio: 'inherit', cwd: ROOT, env: s.env || process.env });
    if (r.error) {
      console.error(`failed to run ${s.cmd}: ${r.error.message}`);
      process.exit(1);
    }
    if (r.status !== 0) process.exit(r.status || 1);
  }
  if (mode === 'browser') {
    console.log('Starting browser bridge on http://localhost:8787 (Ctrl+C to stop)...');
  }
  if (mode === 'check') {
    runSyncOrFail(launch.cmd, launch.args, launch.label);
    return;
  }
  console.log(`> ${launch.label}`);
  const child = spawn(launch.cmd, launch.args, { stdio: 'inherit', cwd: ROOT });
  child.on('error', (err) => {
    console.error(`failed to launch: ${err.message}`);
    process.exit(1);
  });
  child.on('exit', (code) => process.exit(code ?? 0));
}

function findEntry(entries, query) {
  if (/^\d+$/.test(query)) {
    const idx = Number(query) - 1;
    return idx >= 0 && idx < entries.length ? entries[idx] : null;
  }
  return entries.find((e) => e.name === query || e.sw === query || e.vk === query) || null;
}

function runMenu(entries, preferBrowser) {
  console.log('================================================================');
  console.log('                    rattlib Examples Launcher                   ');
  console.log('================================================================');
  printList(entries);
  console.log('================================================================');
  const rl = createInterface({ input: process.stdin, output: process.stdout });
  rl.question("Select [1-N], 'b <N>' browser, 'c <N>' check play.txt, or Q to quit: ", (answer) => {
    rl.close();
    const raw = answer.trim();
    if (!raw || /^q(uit)?$/i.test(raw)) return;
    const parts = raw.split(/\s+/);
    let mode = null;
    let target = parts[0];
    if ((parts[0] === 'b' || parts[0] === 'c') && parts[1]) {
      mode = parts[0] === 'b' ? 'browser' : 'check';
      target = parts[1];
    }
    const entry = findEntry(entries, target);
    if (!entry) {
      console.error(`Unknown example: ${target}`);
      process.exit(2);
    }
    const chosen = mode || chooseMode(entry, preferBrowser);
    if ((chosen === 'browser' || chosen === 'check') && !entry.sw) {
      console.error(`${entry.name} has no software crate for ${chosen} mode.`);
      process.exit(2);
    }
    executePlan(entry, chosen, false);
  });
}

function main() {
  const args = process.argv.slice(2);
  let listOnly = false;
  let includeAll = false;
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

  const entries = scanExamples(includeAll || checkTarget === 'rattlibcheck');
  if (entries.length === 0) {
    console.error('No rattlib examples found in examples/.');
    process.exit(1);
  }
  if (listOnly) {
    printList(entries);
    return;
  }
  if (checkTarget) {
    const entry = findEntry(entries, checkTarget);
    if (!entry || !entry.sw) {
      console.error(`error: no testable rattlib example named '${checkTarget}'`);
      process.exit(2);
    }
    executePlan(entry, 'check', dryRun);
    return;
  }
  if (target) {
    const entry = findEntry(entries, target);
    if (!entry) {
      console.error(`error: unknown example '${target}' (run with --list to see available examples)`);
      process.exit(2);
    }
    const mode = chooseMode(entry, preferBrowser);
    if (!mode) {
      console.error(`error: '${entry.name}' has no launchable target`);
      process.exit(2);
    }
    executePlan(entry, mode, dryRun);
    return;
  }
  runMenu(entries, preferBrowser);
}

main();
