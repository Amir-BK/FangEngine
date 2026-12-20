# rules: a proved rules kernel for the onslaught mode

The bookkeeping of the horde mode (hit points, XP, levels, the weapon, how many zombies are alive, the spawn budget) as
integer code with machine-checked promises. It is a feasibility spike: it is not used by the game (see "Why the game does
not call it" below). Movement, aiming and anything with floats are not here.

## What is in the folder

| Path | What it is |
|---|---|
| `src/lib.rt` | The code, and next to it its **contracts** (`requires`, `ensures`) and the **invariant** of `Run`. `.rt` is Rattle's own syntax; a `.rs` file cannot hold a contract. |
| `specs/Lib.antt` | The vocabulary the contracts use (`xp_need`, `spent`, `tier`...), written in AnTT, the proof language. Read this and the contracts and you know what is promised. |
| `proofs/` | The evidence: `Invariants.antt` (what stays true on each pass of the levelling loop), `Table.antt` (three facts about the XP table) and `Lib.antt` (the tactic that closes everything else). The checker re-checks all of it; you do not have to read it to trust the result. |
| `app/` | A small binary that plays a scripted run and prints it. `scripted` has a stated result, so it is proved too. |
| `probe/` | Throwaway Rust-dialect callers for the question "can ordinary code call the kernel?" (`tools/prove-rules.sh probes`). |

## One contract, read aloud

```
pub fn spawn(run: Run, budget: u32) -> (Run, u32)
    ensures exact { result.1 ≡ min budget (run.cap - run.alive) }
```

"Whatever the run and the budget, the number of zombies spawned is exactly the smaller of the budget and the room that is
left under the cap." Together with `Run`'s invariant `alive ≤ cap` this means no sequence of events can put more zombies
on the field than the cap. The build fails if the body is wrong, e.g. if it hands out one zombie too many.

## What the theorem says

Every function is `#[total]` (the crate says `#![total]`): for every input that meets its `requires`, it does not panic,
it terminates, no `+`, `-`, `as` or index can overflow or go out of range, and its `ensures` hold. `Run` carries an
invariant (hp in 0..=100, level in 1..=99, `xp < xp_need level`, `alive ≤ cap`, overrun exactly when hp is 0) that no
function can break: building a `Run` that violates it does not compile. So for every valid run and every `Event`,
`step` returns a valid run. Nothing is assumed beyond Rattle's own trusted base (no extra axioms).

## What it does not say

- It does not say the rules are the *right* rules. A wrong `ensures` is proved just as happily.
- Contracts can be too weak. `kill` also states that the XP is conserved (`specs.spent`) for that reason.
- Running out of stack or heap can still kill the process; no contract rules that out.
- Floats are not covered at all (the default tactic does not know them); this crate has none.
- Foreign code, the front end that turns source into MIR, and the compiler are trusted.
- It says nothing about time, and nothing about the rest of the game.

## Why the game does not call it

`.rt` is not Rust, so the "also builds with rustc" property is lost the moment `worldlib` depends on this crate (rustc
stops at the first `≤ℤ` in the contracts). A Rust-dialect (`.rs`) program can call it and keeps the guarantees: a call to a
function with a `requires` becomes a goal in the caller, so it needs a `proofs/Lib.antt` that names the default tactic; calls
to functions without one (`step`, `spawn`, `hit_player`, `Run::new`) need no proof files at all. `tools/prove.sh` copies
only `src/`, which would have to change too.

## Re-running it

From a shell inside the WSL distro that has Rattle (as root), at the repository root:

```
bash tools/prove-rules.sh          # full proof + verdict (about 7 s when warm, 110 s the first time)
bash tools/prove-rules.sh dev      # incremental re-check while you edit, no verdict
bash tools/prove-rules.sh only kill   # only the functions called kill*
bash tools/prove-rules.sh probes   # the Rust-dialect caller: one good call builds, one bad call is refused
```

A failing proof prints the open goal, the facts known at that point and usually a concrete counter-example.
