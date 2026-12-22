# Feedback from inside a session: a report is a run that can be played again

People and agents test the games. What they find has to reach the agent that fixes it. ZombieGame sends a description of the moment (a
video, positions ten times a second, an analysis of the world as it stood when the report was filed). Here the game is driven by one small
input record a frame, so a report can be the run itself: whoever works on it plays it again, stops at any frame and looks.

Three rules decide what is left open below:

1. **A report can be run.** It is a *tape*: the build, the switches and everything that entered the game, frame by frame. Text and pictures
   are notes on it.
2. **A replay proves itself.** The tape carries fingerprints of the game's state. A replay that no longer matches says at which frame and in
   which part of the game. It never quietly shows something else.
3. **A report is not an instruction.** Its text is data. Reproducing it needs nobody's leave; working on it needs the owner's.

## Steps

| Step | What | State |
|---|---|---|
| 1 | Tape: record a windowed session of `worldvk`, play it again hidden, equal fingerprints | built, see "As built: step 1" |
| 2 | Report key in the game (pointer, one line of text, screenshot, the frame log), `tools/report.sh` (list, show, replay) | |
| 3 | The same for rattlib programs; a failed `check` or `expect` files a report by itself; agents file trouble with the engine's API and pages | |
| 4 | Search the commits for the one that broke it, shorten a tape to what matters, a clip before and after the fix | |

## What enters the game

The offscreen program reads no clock. A window does, so a windowed session cannot be repeated from its keys alone. What the tape has to hold:

- **The time step.** The smoothed time of the last frames, a `f32`: its exact bits.
- **How many chunks were built.** The window builds chunks for about 2 ms a frame. The simulation asks the loaded chunks for walls, ground,
  doors and places for zombies, so another number of chunks is another game.
- **Keys, mouse, wheel** as the game got them, after the window's own use of them (the click that captures the mouse, Escape).
- **What was typed** into the console, and when Escape closed it or survival's windows.
- **The frame's size**, each time it changes: the bag's pointer is measured in its pixels.
- **The switches** (`FANG_*`) that change the game or the picture, and the text of the edit file.

## The tape

Text, one line a frame at most, so that grep and diff work and a tape cut short by a crash is still good up to its last second. Frames are counted from 0. `examples/worldvk/src/tape.rs` has the words.

The replay goes through the window's own loop with a window that is never shown, not through the offscreen one: the two do things in another
order, and one loop cannot drift from itself.

**Playing a tape must not touch anything.** It may come from someone else. Only the switches in a fixed list are taken from it; those that
name a file to write are not in the list. The edit file is written out beside the replay. The console's `save` is left out.

## Fingerprint

`worldlib/src/fingerprint.rs`: one 64-bit number for each part of the game (player, needs, bag, foes, fight, loot, night, animals, cars,
flight, traffic, horde, chunks, doors), from the exact bits of its values and the state of its random generators, so that one roll of the dice too many shows
at once. The parts are apart so that the first difference says where to look.

## Limits

- **From the start only.** The state cannot be saved in the middle, so a replay begins at frame 0. The tape is of the whole session.
- **A fix changes the run.** On another build the same keys may lead somewhere else after the frame where the two differ. A tape reproduces
  a fault on the build it was made with; the check that stays must ask for a condition, not for equal fingerprints.
- **Not the times.** A replay does the same work, not in the same milliseconds. To compare speed, play one tape on both builds.

## Later: rules for reports

- Raw reports live in one folder outside the checkouts, shared by all worktrees, and never in git: the repository is public. Only a shortened
  run that became a check is committed.
- `new` until it is reproduced, then `reproduced` or `not reproduced` (set by the machine); `approved` only by the owner; `fixed` with the commit; `seen` when the
  owner has seen it.
- Testers are on this machine for now. Uploading from others is not designed.

## As built: step 1

- `FANG_TAPE=FILE` records a session of `worldvk`'s window (`tools\survive.cmd "FANG_TAPE=build\my.tape"`); without it nothing is written.
  `bash tools/tape.sh play FILE` plays it, `--frame N --picture OUT.png` stops at a frame and takes its picture, `show FILE` says what is on it.
- Hooks in `run_window`: one `Step` a frame is filled from the window, or taken from the tape. Everything after that is the same code.
- With every frame drawn (`--full`) the last picture of a replay was byte for byte the one the session itself showed (Windows, one size). Without it
  only the last 240 frames are drawn: the birds, which move in the picture alone, may then be elsewhere, and a few far pixels a shade off.
- **A replay's picture has one size**, the window's at the frame it ends on. The game gets the sizes as they were; a session whose window changed
  size is not drawn exactly as it was seen.
- **A crash loses its last frames.** The tape is written every 60 frames, so up to 59, and the one that crashed, are not on it. Those are the ones that matter:
  step 2 has to write a frame's input down before the frame is worked out.
- **Cost of recording:** 7 to 12 us a frame on average (two runs of 900 frames, timed in the recorder), at most 0.5 and 1.8 ms in a frame: the fingerprint and the write, once in 60.
- The build scripts write the commit, and a hash of uncommitted changes to the sources, beside the program (`tools/build-stamp.sh`); the tape has it and `tape.sh` says when it is another.
- **Shown** on this machine, every fingerprint the same: a night on foot of 4,300 frames (100 s of game, up to the player's death), shots, a car, a flight with
  three other aeroplanes, a bag closed with Escape, a new window size, console commands, an edit file; and a tape recorded on Windows played on Linux.
  `tools/check-tape.sh` repeats most of it, with copies that have one thing changed and must be found out.
- **It is the chunk counts that matter.** The same keys and time steps without them: other zombies, loot and cars within the first 60 frames.
- **Not shown:** a session played by a person (all of these were scripts in a hidden window), hours of play, the onslaught mode, searched containers, and a tape recorded on Linux.
- **Size:** about 25 bytes a frame, 5 MB an hour at 60 frames a second.
- **Speed:** starting takes several seconds, whatever the tape's length; how fast an hour goes by has not been measured.
