# Moving the world to its own folder

Status: a plan, nothing is moved yet. Measured on master `0d03231`, 2026-12-23.

The procedural world has outgrown `examples/`. This moves it to a top-level `world/`, in the same repository, so that `examples/` holds only
small programs that show the engine. It changes paths and scripts, not behaviour: every picture, hash and program name stays as it is.
A separate repository is a later question, and this is the first step towards it either way.

## What moves

| To `world/NAME` (26 crates, 162 files) | |
|---|---|
| Libraries | `worldgen` `worldlib` `flightlib` `survival` |
| Programs | `world` (software renderer) `worldvk` (Vulkan) `flightview` `furnishview` `hear` `tourscript` `worldbench` |
| Checks | `worldcheck` `flightcheck` `aircheck` `survivalcheck` `carcheck` `editcheck` `walkcheck` `housecheck` `farhousecheck` `furnishcheck` `towncheck` `streetcheck` `plantcheck` `treecheck` `reliefcheck` |

Stays in `examples/`: `asteroids` `bricks` `demo` `pictures` `pictureslib` `picturesvk` `radiance` `rattlibcheck` `roller` `rollerlib` `rollervk`
`rules` `skyhop`. None of them uses a world crate.

- **Flat, and no crate is renamed.** `world/NAME` maps one to one from `examples/NAME`, which is what lets git carry open branches across.
  Binaries keep their names (`build/worldvk-rustc`), so `.claude/launch.json`, the `.cmd` files and the picture hashes need no change.
- **`tools/`, `sounds/`, `bridge/` and `docs/` stay.** One set of scripts still serves both halves.

## The steps

Each step is one commit that builds, in this order.

1. **Scripts find a crate by name.** A new `tools/crates.sh`, sourced by the others, has `crate_dir NAME`: `world/NAME` if it exists, else
   `examples/NAME`. All scripts that name a path to a world crate use it, and the ones that copy `examples` for a build copy `world` too, if it is there:
   `build.sh`, `build-rustc.sh`, `build-vk.sh`, `build-vk-rustc.sh`, `build-vk-win.sh`, `build-flight.sh`, `hear.sh`, `prove.sh`, `edits.sh`,
   `check-edits.sh`, `organic/linux-check.sh`. `prove.sh` changes only where it copies from; its scratch workspace keeps the `//examples/NAME` labels.
2. **The move**, as pure renames and nothing else, so that `git log --follow` and blame keep working. It builds because of step 1.
3. **The text that names old paths**: comments, READMEs, design documents, `AGENTS.md`, `tools-index.md` (regenerated). In a trial, steps 1 to 3
   together changed 128 lines in 58 files. A short `world/README.md` says what each crate is.
4. **The engine stands alone.** `build-rustc.sh` compiles the world's libraries only for programs that need them; today even `asteroids` cannot be
   built without them. A new `tools/check-engine.sh`, added to `check-all.sh`, builds the engine crates and `examples/` from a copy without
   `world/`, and fails if a tracked file still names a moved crate under `examples/`.
5. **The README, later.** The world's sections (most of lines 129 to 520 of 673) move to `world/README.md`. Six of the
   seven active branches looked at edit `README.md`, so this waits until they are merged.

## Open branches

Trial merges of the 14 open branches that touch the world, against today's master and against the moved tree:

| | Conflicting files today | After the move |
|---|---|---|
| `edit-mouse` `ez-trees-gen` `heli-dynamics` `houses-all` `island` | 0 | 0 |
| `codex/civic-buildings` `town-names` `weather` `weather-rules` | 0 | 1: `tools/build.sh` |
| `ez-trees` | 0 | 2: `tools/build.sh`, `fangvk/README.md` |
| `settings-menu` `surv-rivers` `launcher-fresh` `fang-expansion` | 1, 2, 6, 8 | the same |

- This needs `git -c merge.directoryRenames=true merge BRANCH`. Without it git also stops on every file that a branch adds to a moved crate
  (up to 8 more per branch).
- The `build.sh` conflict is one long line with a list of names: keep both sides' names.
- **What git does not see:** a branch that adds a script with an old path merges cleanly and then fails. `check-engine.sh` (step 4) catches it.
- New world crates (`weathercheck`, `rivercheck`, `civiccheck`, `eztreecheck`, `namecheck`) arrive in `examples/`. They build there, because of
  `crate_dir`; the lead moves each with `git mv` when merging, and adds its name to the check's list.

So the move does not have to wait for the open branches. Steps 1 to 4 land together, at a moment when the lead is not in the middle of a merge.

## Done when

- `bash tools/check-all.sh` passes, with the proofs, and prints the same hashes as master before the move.
- `check-rattlib.sh`, `check-golden.sh`, `check-houses.sh`, `check-organic.sh`, `check-relief.sh`, `build-vk-win.sh` and `hear.sh` pass: they name
  moved crates or `examples/`, and are not in `check-all.sh`.
- `git log --follow world/worldlib/src/lib.rs` reaches back past the move.

Tried already, in a scratch clone with the move and the path edits: `build-vk-rustc.sh` and `build-rustc.sh` build, and `check-frames.sh` passes
for both renderers. Without `world/`, `rollervk` (which uses the whole engine: `fang`, `fangvk`, `fangsound`, `rattlib`) builds. Not tried: the
Rattle builds, the proofs and the Windows build.

If it goes wrong it is undone by reverting the commits; no data or format changes.

## Not part of this

Taking the world's own passes and shaders (far terrain, clouds, streets, trees, night) out of `fangvk`. That is a design job of its own, and what
really decides whether a second repository makes sense.
