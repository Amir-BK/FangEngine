# Working on Fang as an agent

Several agents work on this repository at the same time. These rules keep them out of each other's way.

## One checkout each

- Work in your own git worktree on your own branch, never in the main checkout. `build/` is git-ignored, so every checkout has its
  own build folder and two agents never overwrite each other's binaries.
- Every script in `tools/` works on the checkout it lives in. From Git Bash on Windows, run the Linux ones through
  `bash tools/wsl.sh tools/NAME.sh` (it passes this checkout's path to the WSL distro). Do not write `/mnt/d/Rattlesnake/...` by hand.
- Commit on your branch when your checks pass. Do not push, and do not merge into `master`: the lead merges.
- `tools-index.md` lists every tool in one line each; each script's header has its usage (`--help` prints it). After adding or
  changing a tool run `bash tools/tools-index.sh`.

## The loop inside a worktree

| Step | Command (Git Bash, in your worktree) | Time |
|---|---|---|
| Build | `bash tools/wsl.sh tools/build-vk-rustc.sh` (warnings are errors) | about 30 s |
| Default pictures unchanged | `bash tools/wsl.sh EXAMPLES=world tools/build-rustc.sh` once, then `bash tools/check-frames.sh` | 20 s |
| A still picture | `bash tools/shot.sh NAME X Y ALT HEADING PITCH` | 20 s |
| Popping: stand-ins, the 480 m detail ring, in flight | `bash tools/check-pop.sh` (`--detail`; `--motion`: the circuit; `--quick`: three views), after the build | 80 s, 80 s, 4 min |
| Frame times in flight | `bash tools/wsl.sh tools/flight-timing.sh NAME` | 1 min, queued |
| Windows exe | `bash tools/wsl.sh tools/build-vk-win.sh` | 1 min |

- Never open a visible window: every tool above runs hidden or offscreen.
- The GPU and the CPU are shared. Timed flights queue behind a lock, but other agents' builds still make times noisy: run each
  measurement twice, back to back with its baseline.
- After changing a shader run `bash tools/wsl.sh tools/shaders.sh`; it regenerates `fangvk/src/spv.rs`. Never edit or hand-merge
  that file.

## What only the lead runs

The Rattle compiler builds (`tools/build-vk.sh`, `tools/build.sh`), the proofs (`tools/prove.sh`) and the three-way checks
(`tools/check-air.sh`, `tools/check-flight.sh`) use one compiler checkout and one cache for the whole machine. The lead runs them
once per merge. The code must stay in the dialect both compilers take: no crates, no macros beyond those already used, and no
feature that the files around yours do not already use.

## Files several slices touch

`examples/worldvk/src/main.rs`, `README.md` and `fangvk/README.md` are edited by most slices. Keep your change there small and
local (one block, one paragraph), so that merges stay mechanical.
