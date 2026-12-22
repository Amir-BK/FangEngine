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
3. **The text that names old paths**: comments, READMEs, design documents, `AGENTS.md`, `tools-index.md` (regenerated). A plain rewrite
   of the paths, scripts included, changed 128 lines in 58 files. A short `world/README.md` says what each crate is.
4. **The engine stands alone.** `build-rustc.sh` compiles the world's libraries only for programs that need them; today even `asteroids` cannot be
   built without them. A new `tools/check-engine.sh`, added to `check-all.sh`, builds the engine crates and `examples/` from a copy without
   `world/`, and fails if a tracked file still names a moved crate under `examples/`.
5. **The README, later.** The world's sections (most of lines 129 to 520 of 673) move to `world/README.md`. Six of the
   seven active branches looked at edit `README.md`, so this waits until they are merged.

## Open branches

Trial merges of the 14 open branches that touch the world, against today's master and against a trial tree: the 26 folders moved and the old
paths rewritten by pattern. The trial tree has neither `crates.sh` (step 1) nor the changed `build-rustc.sh` and `check-all.sh` (step 4), so these are
the least conflicts to expect:

| | Conflicting files today | Against the trial tree |
|---|---|---|
| `edit-mouse` `ez-trees-gen` `heli-dynamics` `houses-all` `island` | 0 | 0 |
| `codex/civic-buildings` `town-names` `weather` `weather-rules` | 0 | 1: `tools/build.sh` |
| `ez-trees` | 0 | 2: `tools/build.sh`, `fangvk/README.md` |
| `settings-menu` `surv-rivers` `launcher-fresh` `fang-expansion` | 1, 2, 6, 8 | the same |

- This needs `merge.directoryRenames=true`. Without it git also stops on every file that a branch adds to a moved crate (up to 8 more per branch).
  Agents that merge master into their own branch need it too, so it belongs in the repository's git config, which all worktrees share. That is a
  setting on the owner's machine: ask first.
- **More conflicts are likely in the scripts that steps 1 and 4 change:** `codex/civic-buildings` and `weather` also edit `build-rustc.sh` and
  `check-all.sh`, `surv-rivers` edits `build-rustc.sh`, and `ez-trees` edits `prove.sh`.
- **Uncommitted work is not in the table.** `replay` has 21 changed files, seven of them new, and edits `build-vk-rustc.sh` and
  `build-vk-win.sh`, which step 1 changes; `houses-all` has one in `walkcheck`.
- The `build.sh` conflict is one long line with a list of names: keep both sides' names.
- **What git does not see:** a branch that adds a script with an old path merges cleanly and then fails. `check-engine.sh` (step 4) catches it.
- New world crates (`weathercheck`, `rivercheck`, `civiccheck`, `eztreecheck`, `namecheck`) arrive in `examples/`. They build there, because of
  `crate_dir`; the lead moves each with `git mv` when merging, and adds its name to the check's list.

The renames do not have to wait for the open branches; the scripts are where the cost is. So: build steps 1 to 4 on a branch, repeat the trial
merges against the real commits, and land them together if the conflicts stay in a few script lines. Otherwise first merge the branches that
conflict. Either way `replay` commits before the move lands.

## Done when

- `bash tools/check-all.sh` passes, with the proofs, and prints the same hashes as master before the move.
- Every program in `world/` that compiles with rustc before the move compiles after it. Three are built by no script today (`farhousecheck`,
  `furnishview`, `tourscript`), so this takes a loop over the folder.
- These give the same result as before the move. They build or run moved crates, or read `examples/`, and are not in `check-all.sh`: `check-rattlib.sh`,
  `check-golden.sh`, `check-houses.sh`, `check-organic.sh`, `check-relief.sh`, `check-lakes.sh`, `check-cars.sh`, `check-walk.sh`, `check-survhud.sh`,
  `check-edit-play.sh`, `check-pop.sh --quick`, `hear.sh`, `build-vk-win.sh`.
- The trial merges have been repeated against the real commits, and the table above is updated.
- `git log --follow world/worldlib/src/lib.rs` reaches back past the move.

Tried already, in a scratch clone with the move and the path edits: `build-vk-rustc.sh` and `build-rustc.sh` build, and `check-frames.sh` passes
for both renderers. Without `world/`, `rollervk` (which uses the whole engine: `fang`, `fangvk`, `fangsound`, `rattlib`) builds. Not tried: the
Rattle builds, the proofs, the Windows build and the other checks. `.gitignore` does not match anything under `world/`.

If it goes wrong it is undone by reverting the commits; no data or format changes.

## Not part of this

Taking the world's own passes and shaders (far terrain, clouds, streets, trees, night) out of `fangvk`. That is a design job of its own, and what
really decides whether a second repository makes sense.
