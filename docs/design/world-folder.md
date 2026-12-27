# Moving the world to its own folder

Status: steps 1 to 4 are done on the branch `world-folder`, 2026-12-23. Step 5 was done on 2026-12-27: the text is in `world/GUIDE.md`, beside `world/README.md`.

The procedural world has outgrown `examples/`. This moves it to a top-level `world/`, in the same repository, so that `examples/` holds only
small programs that show the engine. It changes paths and scripts, not behaviour: every picture, hash and program name stays as it is.
A separate repository is a later question, and this is the first step towards it either way.

## What moves

| To `world/NAME` (27 crates, 167 files) | |
|---|---|
| Libraries | `worldgen` `worldlib` `flightlib` `survival` |
| Programs | `world` (software renderer) `worldvk` (Vulkan) `flightview` `furnishview` `hear` `tourscript` `worldbench` |
| Checks | `worldcheck` `flightcheck` `aircheck` `survivalcheck` `carcheck` `editcheck` `walkcheck` `housecheck` `farhousecheck` `furnishcheck` `towncheck` `streetcheck` `civiccheck` `plantcheck` `treecheck` `reliefcheck` |

Stays in `examples/`: `asteroids` `bricks` `demo` `pictures` `pictureslib` `picturesvk` `radiance` `rattlibcheck` `roller` `rollerlib` `rollervk`
`rules` `skyhop`. None of them uses a world crate.

- **Flat, and no crate is renamed.** `world/NAME` maps one to one from `examples/NAME`, which is what lets git carry open branches across.
  Binaries keep their names (`build/worldvk-rustc`), so `.claude/launch.json`, the `.cmd` files and the picture hashes need no change.
- **`tools/`, `sounds/`, `bridge/` and `docs/` stay.** One set of scripts still serves both halves.

## The steps

Each step is one commit that builds, in this order.

1. **Scripts find a crate by name.** `tools/crates.sh`, sourced by the others, has `crate_dir NAME`: `world/NAME` if it exists, else
   `examples/NAME`. The scripts that build with rustc use it. The builds with the Rattle compiler and the proofs work from a copy of the sources
   anyway: there every crate is still under `examples/`, so their long lists of names and paths, which most branches edit, did not change.
2. **The move**, as pure renames and nothing else, so that `git log --follow` and blame keep working. It builds because of step 1.
3. **The text that names old paths**: comments, READMEs, design documents, `AGENTS.md`, `tools-index.md` (regenerated). `world/README.md` says what
   each crate is.
4. **The engine stands alone.** `build-rustc.sh` compiles the world's libraries only for programs that need them; before, not even `asteroids` could
   be built without them. `tools/check-engine.sh`, a step of `check-all.sh`, builds the engine crates and `examples/` from a copy without `world/`, and
   fails if a program of the world is in `examples/` or a file still names an old path.
5. **The README, later.** The world's sections (most of lines 129 to 520 of 673) move to `world/README.md`. Six of the
   seven active branches looked at edit `README.md`, so this waits until they are merged.

## Merging an open branch after the move

    git -c merge.directoryRenames=true merge BRANCH      # without it git stops on every file a branch adds to a moved crate
    bash tools/tools-index.sh                            # if tools-index.md conflicts: it is generated
    bash tools/wsl.sh tools/check-engine.sh              # names the crates to `git mv` to world/ and the old paths to change

The last line matters: a branch that brings a new world crate or a script with an old path merges without a conflict and is wrong. Merging master
into a branch needs the first line's setting too. `git config merge.directoryRenames true` sets it for the repository and all its worktrees.

Trial merges of the 22 open branches against master and against steps 1 to 4:

| | Files that conflict because of the move |
|---|---|
| `accept-*` (4) `desert-balance` `ez-trees-gen` `fang-expansion` `heli-dynamics` `island` `launcher-fresh` `replay` `surv-rivers` | none |
| `edit-mouse` `map` `agy-merge` `settings-menu` `town-names` `weather` `weather-rules` | `tools-index.md` |
| `houses-all` | `tools-index.md`, `docs/design/houses.md` |
| `ez-trees` `ez-trees-merge` | `tools/prove.sh`, `fangvk/README.md` |

Nine of them also conflict with master as it is, in one to eight files, and still do. Uncommitted work in the worktrees is not counted. `map` was
merged as a rehearsal, by the three lines above: `check-engine.sh` named `namecheck` and three old paths, and passed once they were changed.

## Checked

Every check was run on master `3ab6ab1` before the move and on the branch after it, each in its own copy, and the outputs were compared:

- `check-all.sh` with the proofs: ALL PASS before and after, the same hashes and the same default pictures.
- Also the same text and files before and after: `check-rattlib.sh --vk --rattle`, `check-golden.sh`, `check-houses.sh`, `check-organic.sh --rattle`,
  `check-relief.sh`, `check-lakes.sh`, `check-cars.sh`, `check-walk.sh`, `check-survhud.sh`, `check-edit-play.sh`, `check-pop.sh --quick`, `hear.sh`,
  `hear-world.sh`, `edits.sh`, and `build-vk-win.sh` for `worldvk` and `rollervk`.
- The programs of the Rattle compiler are the same but for the name of the temporary folder and an 8-byte stamp, which also differ between two builds
  of the same sources.
- Every program in `world/` builds with rustc, also those that no script builds by default (`farhousecheck`, `furnishview`, `tourscript`).
- No line of code changed in any `.rs` file, only comments, and the history of a moved file goes back past the move.

Undoing it is reverting the commits; no data or format changed.

## Not part of this

Taking the world's own passes and shaders (far terrain, clouds, streets, trees, night) out of `fangvk`. That is a design job of its own, and what
really decides whether a second repository makes sense.
