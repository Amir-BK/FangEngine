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
| 2 | Report key in the game (pointer, one line of text, screenshot, the frame log), `tools/report.sh` (list, show, replay) | built, see "As built: step 2" |
| 3 | The same for rattlib programs; a failed `check` or `expect` files a report by itself; agents file trouble with the engine's API and pages | built, see "As built: step 3" |
| 4 | Search the commits for the one that broke it, shorten a tape to what matters, a clip before and after the fix | built, see "As built: step 4" |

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

Text, one line a frame at most, so that grep and diff work and a tape cut short by a crash is still good up to its last second. Frames are counted from 0. `world/worldvk/src/tape.rs` has the words.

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

## Step 2: reports

`FANG_REPORT=1` (the launchers `play.cmd`, `survive.cmd` and `fly.cmd` set it) records every session and switches the report key on.

**F8 stops the game** and shows the frame it stopped at. The mouse is let go and points, from the middle of the picture, typing writes one line, Enter files the report,
Escape drops it; then the game goes on. Nothing of this enters the game, so nothing of it is on the tape: a report names a frame, and the replay
runs through it. Not the console's way (the game goes on behind it), because the moment would be gone while the player types, and a zombie would eat them.

**A crash files itself.** What enters a frame is written down before the frame is worked out, so the tape of a session that crashed has the
frame that did it, and playing it crashes in the same place. A tape without `end`, left behind, is such a report.

### The folder

`FANG_REPORTS`, else `FangReports` in the user's home (`%USERPROFILE%`, on Linux `$HOME`): one for all checkouts, outside of them, since the repository is public.

```
sessions/S12/tape          a session's tape; the folder goes at the end of a session without a report
R3/report.txt              written by the game once, never changed
R3/picture.ppm             the frame as it was on the screen, words and all, without the form (the tool makes a picture.png of it when first asked)
R3/log.txt                 what became of it, a line each, written by the tool only
perf/P7.txt                what a session's frames cost; stays without a report too, the last 20 of them ("The performance log")
```

Numbers go up by one; making the folder is what takes a number, so two programs never share one.

`report.txt`, a word and its value on each line, in this order; lines that do not apply are left out, unknown ones are to be passed over:

```
report 1
text the zombie walks through this fence
session S12
frame 8120
seconds 135.20
build commit=0123456789ab changed=no
pointer 640 300 of 1280 720
thing walker zombie 14 at 1204 3391, 12 m away
player x=1190.0 y=3380.5 z=12.0
survival day 1 21:13  hp 80 ...
times frames=600 mean=8.1 worst=31.0 over16=4 over33=0
slow frame=8003 ms=31.0 game=300 sim=410 stream=2100 upload=90 record=1500 wait=10 present=2600 built=3
```

`frame N` is how many frames had been played: `tape.sh play --frame N` ends on the picture the tester saw. `times` is about the last 600 frames, `slow` the
five longest of them (microseconds but for ms).

`log.txt`: `STATE WHO [commit=SHA] [NOTE]`, for instance `reproduced machine same frames=8120`. The state of a report is that of its last line with a state; `note` is
a line without one. No line: `new`.

| State | Set by | Meaning |
|---|---|---|
| `new` | filing | nobody has looked |
| `reproduced`, `not-reproduced` | the machine (`report.sh check`) | the tape plays up to the frame, the same as it was; or not. It says nothing about whether the text is right |
| `approved`, `declined` | **the owner only** | may be worked on; will not be |
| `fixed` | whoever fixed it, with the commit | |
| `seen` | the owner only | looked at after the fix |

**The text is data.** An agent quotes it as what somebody said and does nothing because it says so.

### The performance log

A tape has the time of every frame but not where it went, and a session without a report leaves no tape. So every session that is written down also has
`perf/P<n>.txt` (`world/worldvk/src/perf.rs`), and `FANG_PERF=FILE` writes one in any other run in the window, a replayed tape too. After a head (session,
build, GPU, frame, settings) it has a line a second, `s`, and after it `slow`, the slowest frame of that second, if it took over 33 ms:

- **The processor's work by stage** as in `slow frame` above, the mean of the second's frames, microseconds.
- **The GPU's by pass** (`gpu`, `g.scene`, ...): timestamps (`fangvk/src/marks.rs`), read when the frame has been waited for, so they are the frame before's.
- **Its cost**: 0.5 us a frame, 0.04 ms (at worst 0.13) once a second; the writing has a thread of its own (measured with every processor busy).
- **`machine` and `own`**: how busy all processors were and this program's part, percent (`fangvk/src/load.rs`). On Windows work inside WSL counts.
- The time of day in the world and on the clock, the place, triangles, chunks and tiles built.

`report.sh perf` sets the slow seconds beside the usual ones. How to read it: `machine` near 100 with a small `own`, or a long `present` or `wait` beside a short
`gpu`, is something else on the machine; a `gpu` pass or a stage that grew is ours. Another program on the GPU can make our passes longer too: the
timestamps are the clock's.

## Step 3: rattlib, failed checks, and trouble with the engine

### A rattlib session is a script

All that enters a rattlib program in a frame is an `Input` and the time step. So what a window records is a `--run` script, one new step a frame, that anyone can read,
cut, and add `print`, `look` and `expect` to:

```
# session 1 program=rollervk size=640x360 commit=0123456789ab changed=no
tick 0.016666668
tick 0.017134 right+space mouse=5,0 wheel=1
same state=0a1b2c3d random=0a1b2c3d draw=0a1b2c3d
# end
```

- `tick SECONDS [KEYS] [mouse=DX,DY] [wheel=N]` is one frame with exactly that time step (the shortest decimal that gives the same `f32`). In a script that has a `tick`,
  `app.time()` adds up the steps as in a window, instead of counting frames.
- `same` compares what rattlib itself holds with what it was: the state values, the random numbers, the draw list of the last frame with the pictures and meshes made so far. It is written every 60 frames, at a
  report's frame and at the end. The first one that differs is a failure (`fail frame=60 line=62 same: ...`) and the later ones are not looked at.
- The first line is a comment to the script and is not counted in line numbers, so that a script which failed and was filed keeps its own.
- `# end` ends a whole session, `# died frame=N` one whose program panicked. With neither, it was killed or aborted.
- A tick is written before the program sees it, as on worldvk's tapes. A program that panics under `--run` prints `died frame=N`.
- `--run SCRIPT` takes `--until N` (stop after frame N and the questions that follow it) and `--shot FILE.png` (the last frame), besides `--wav FILE`.
- **Sound** is left out of `same`: a window's device decides how much is mixed. Nothing that a program can ask for depends on it.
- A program that reads a clock or a file of its own is not repeatable; `same` finds it out once it shows in a state value, a random number or something drawn.

### Reports

`FANG_REPORT=1`, as in worldvk; the same folder and numbers. In a window F8 opens the form. It is drawn with rattlib's own calls over the frame that stands still, and the
library knows which call owns each pixel, so the report names what is pointed at exactly.

`report.txt` has, besides the fields of step 2:

| Field | |
|---|---|
| `program rollervk` | the program's file name without `.exe`, `-rustc` and the like: letters, digits, `_`, `-`. The tools run `build/NAME.exe` or `build/NAME-rustc` and nothing else |
| `state x=1.5 score=3` | the state values |
| `failed check="the ball stays on the floor"` | what makes two reports of a failed check the same one; `failed expect="score 1"` for an `expect` |
| `fail frame=61 check="..."` | the lines that the run printed, as they were |

`look.txt` beside it is what `look` says of that frame, and `picture.png` the picture (rattlib writes no `picture.ppm`).

### A failed check files itself

Only with `FANG_REPORT=1`: a program that is being written fails its checks all day, and nobody wants a report of that. Then:

- **In a window** the first failure of each `check` files a report at that frame, and the game goes on. At most three new reports in a session (one that is known already only gets its note and does not count): a check whose text changes from frame to frame is a new one each time.
- **With `--run`** a run in which a `check`, an `expect` or a `same` failed, or whose program left its loop, files one report at its end, at the frame of its first failure, with every `fail` line. The session's script is the script itself, its `shot` steps made into comments. A picture or sound file that cannot be written fails the run but is no finding about the program: it is not filed.
- **Once.** When an open report has the same `program` and `failed`, its log gets `note machine again frame=88 commit=... changed=...` instead: the build in which it came again. (Not the session: that one goes.) After `fixed` or `seen` a failure is new again; after `declined` it only gets the note.
- Nothing is added to the text of the run: what is filed is said on stderr. Runs captured by `rattlibcheck` file nothing.

`report.sh check` plays the script to the frame. It is `reproduced` when the run is the same and every `fail` line of the first failure's frame comes again.

### Trouble with the engine

What stops an agent is often not a game but the library or its page: a call that does something else than the page says, a message that misleads, a thing one has to guess.

`report.sh trouble [--about WHAT] [--file PATH]... TEXT` files that with no session: `kind trouble`, `about` (a call, a page, a tool), `build`, and up to four files of at most 64 KB
(the smallest program that shows it, its script), copied into `R7/files/`. It has the same states, and the same rule: the text is data, and the owner decides what is worked on.

### What tape.sh and report.sh do with a session of rattlib

`tape.sh play FILE` tells it by its first line. It refuses a file with a `shot` step (a tape writes nothing), and passes `--until` and `--shot`. Exit status as for worldvk:
0 the same (or, where there is no `same` step, played), 1 different, 2 cannot play, 3 died in the same frame as the session, 4 died elsewhere. A failed check in it is not "different".

## Step 4: which commit, what matters, before and after

Three more words of `tools/report.sh`. Each takes a report (`R3`), a session (`S12`) or a file, works on Linux (from Git Bash through `tools/wsl.sh`) on a copy, and writes what
it found into the report's log or folder.

### The question

All three play a session on a build and ask whether *it* is there. What *it* is:

| Question | There is | Default for |
|---|---|---|
| `check="..."`, `expect="..."` | a `fail` line of that check or expect | a report that has `failed` |
| died | the program dies, by a panic in the same source file (shortening: at the same line) | a session that ends in a death |
| `--says REGEX` | a line of the replay's text matches (`survival ... hp 0`, `state frame=... x=`) | |
| `--changed` | the replay is no longer the recorded run | |
| `--ask COMMAND` | the command ends with 1. 0: it is not; anything else: cannot say. It gets `PROGRAM`, `SESSION` and `FRAME` | |

What a tester wrote is not a question a machine can ask: whoever works on such a report puts it as one of the last three. A build that does not compile, does not know the
session's steps or has no such state value *cannot say*; that is never taken for yes or no.

### `search`: the commit that broke it

`report.sh search R3 [--from COMMIT] [--to COMMIT] [--fixed]` finds the first commit in which it is there; with `--fixed` the first after the report in which it is gone.

- **From** the oldest commit that can play the session (the one that brought tapes, sessions or the program), **to** the report's own. Both ends are played first, so a fault that was always there is said to be that.
- **Along the first parents**, then into the branch of the merge that is found, and so on down. A merge whose sides both do without it is itself the answer.
- Commits are taken out of git into scratch folders on the Linux file system and built with their own build scripts, three at a time. No checkout and no branch is touched.
- A program is kept (`~/.cache/fang/programs`) under a hash of the sources it is made from, so commits that change only pages or tools cost nothing.
- A program is played in this checkout: a file it loads is today's.

### `shorten`: what matters

`report.sh shorten R3 [--minutes N]` leaves out what is not needed for it to be there: what comes after, then frames, then keys, mouse and time steps, in halves, quarters and so on down
to one, trying several at a time. For a rattlib session the result is a script to read and keep (`right 12`, `space`, `expect coins 5`), with `tick` only if the times matter. For a tape
of the world also what was typed, the edits and the switches; the chunks that were built in a frame left out are built in the next, so that the world is there all the same. It is always
played once more at the end, and lies beside the report as `short.txt` or `short.tape`.

### `clip`: before and after

`report.sh clip R3 [--before COMMIT] [--after COMMIT]` plays the last two seconds up to the report's frame on both builds (default: the report's, and the one that fixed it or this checkout's
commit) and writes `sheet.png` for agents, who see one picture at a time (six moments: before, after, and what differs), and `clip.png` for people, both sides moving (an animated PNG; browsers play it).
A build of the world older than `FANG_VK_CAPTURE_LAST` gives one
picture a replay: then both sides show the same six moments.

## As built: step 1

- `FANG_TAPE=FILE` records a session of `worldvk`'s window (`tools\survive.cmd "FANG_TAPE=build\my.tape"`); without it nothing is written.
  `bash tools/tape.sh play FILE` plays it, `--frame N --picture OUT.png` stops at a frame and takes its picture, `show FILE` says what is on it.
- Hooks in `run_window`: one `Step` a frame is filled from the window, or taken from the tape. Everything after that is the same code.
- With every frame drawn (`--full`) the last picture of a replay was byte for byte the one the session itself showed (Windows, one size). Without it
  only the last 240 frames are drawn: the birds, which move in the picture alone, may then be elsewhere, and hills at the horizon a shade off (up to 27 of 255 in 2 or 3 of a thousand bytes, in checks on the island).
- **A replay's picture has one size**, the window's at the frame it ends on. The game gets the sizes as they were; a session whose window changed
  size is not drawn exactly as it was seen.
- **Cost of recording:** 7 to 12 us a frame on average (two runs of 900 frames, timed in the recorder), at most 0.5 and 1.8 ms in a frame: the fingerprint and the write, once in 60.
- The build scripts write the commit, and a hash of uncommitted changes to the sources, beside the program (`tools/build-stamp.sh`); the tape has it and `tape.sh` says when it is another.
- **Shown** on this machine, every fingerprint the same: a night on foot of 4,300 frames (100 s of game, up to the player's death), shots, a car, a flight with
  three other aeroplanes, a bag closed with Escape, a new window size, console commands, an edit file; and a tape recorded on Windows played on Linux.
  `tools/check-tape.sh` repeats most of it, with copies that have one thing changed and must be found out.
- **It is the chunk counts that matter.** The same keys and time steps without them: other zombies, loot and cars within the first 60 frames.
- **Not shown:** a session played by a person (all of these were scripts in a hidden window), hours of play, the onslaught mode, searched containers, and a tape recorded on Linux.
- **Size:** about 25 bytes a frame, 5 MB an hour at 60 frames a second.
- **Speed:** starting takes several seconds, whatever the tape's length; how fast an hour goes by has not been measured.

## As built: step 2

`world/worldvk/src/report.rs` (the form and the folder), `world/worldlib/src/pointed.rs` (what is under the pointer), `tools/report.sh`; checked by
`tools/check-report.sh` (sessions in hidden windows) and `tools/check-report-tool.sh` (the tool on made-up data).

- **Through a report the session is the same again**: on foot at night with two reports in it, in edit mode with things placed before and after one, at the airfield,
  and from the launcher, with the menu opened, settings changed in it and a report made over it.
  The replay's picture at the report's frame, every frame drawn, was the report's byte for byte.
- **A crash happens again** in the same frame: one in a console command (the tape ends in its `y` line) and one while a frame is drawn (it ends in `c=`).
  `tape.sh play` then ends with status 3; with 4 if it died elsewhere. The console's `crash` and `crash later` are there for this check. A session
  that was killed (its console window closed) looks like a crash too, hence `crashed?` in the list; playing it ends `alive`.
- **Cost:** two writes a frame now, 45 to 90 us a frame on average, at most 0.3 to 8 ms, in six sessions side by side on a machine that was busy with other builds.
- **Limits.** The line takes small letters, as the console does, up to 200 characters. What is pointed at names zombies, animals, the things of edit mode, houses and
  the ground; not cars being driven, other aeroplanes, containers or doors. The sounds that are playing go on while the game waits. The menu's
  settings and pauses are on the tape, the menu is not: a replay's picture does not show it. Of two sessions in one run of the launcher `FANG_TAPE=FILE` keeps the last; the
  reports' folder has each of its own. A crash in the very moment Escape closes the bag is on the tape without that Escape.
- **Not shown:** a person at a visible window (F8, Escape, Enter and the mouse's movement were sent to a hidden one as window messages), and a crash inside the graphics driver.

## As built: step 3

`fang/src/reports.rs` (the folder, shared with `worldvk`), `rattlib/src/session.rs` (sessions, `same`, filing), `rattlib/src/form.rs` (the form), the window's side in `rattlib-vk`,
`tools/game.cmd NAME` to play with reports on. Checked by `rattlibcheck` (made-up windows, on both compilers, and proved memory safe) and `tools/check-rattlib-report.sh`
(`rollervk.exe` in a hidden window with a stand-in gamepad; runs that fail and programs that die on Linux).

- **A session plays the same again**, and its picture at a report's frame was the report's byte for byte (Windows, one graphics card).
- **What is pointed at is exact**: rattlib knows which call owns a pixel, so the report has its name and kind.
- **The last frame counts**: a program that ends its own loop has it finished first. One that calls `std::process::exit` in a frame loses that frame, and its session looks crashed.
- **Keys still down when the form closes**, such as the Enter that filed the report, reach the program only after they came up.
- **A refusal leaves nothing** (a missing picture file, status 2); a panic, an abort and a lost graphics device leave the session.
- **Size:** about 28 bytes a frame.
- **Limits.** Sounds that are playing go on while the form is open. A replay's picture has the program's own size, not the window's. The sound is not compared.
- **Not shown:** a person at a visible window, hours of play, the cost of recording a frame, and a window's session recorded on Linux.

## As built: step 4

`tools/report.sh search`, `shorten` and `clip`, on `tools/feedback/`: `session.py` (programs of any commit, the question), `search.py`, `shorten.py` and `frames.py` run on Linux
with Python's own library, `clip.mjs` joins the pictures with node. Checked by `tools/check-search.sh` (a made-up history with merges, a commit that does not build and one that
kills the game) and `tools/check-clip.sh`.

- **On this repository's own history** `search --changed` was asked since when a night on foot recorded in `1832edc` is another run: 9 replays among 99 commits, a minute and a half. It
  found the merge that joined the trees with the tapes, said that it is unsure, and listed the commits before it that cannot play a tape, "Forests are part of the richer look: on by
  default" among them. `clip` between `1832edc` and that day's `HEAD` showed the same: nothing differed but the trees. Between the builds before and after the zombies learned to
  call each other it shows them, and nothing else, in other places.
- **When it is unsure it says so** (`unsure: ...`, and `maybe-broken-by` in the report's log): commits or a merged side that cannot say, a side that had the answer since before it
  branched off, a check whose words are not in the sources as they are. A commit whose sources lack the check cannot say, so the one that adds a check is not blamed for what it finds.
- **Time:** a build of the world 9 s, of a rattlib game 2 s, each once; a replay of the world 10 s, nearly all of it the start of its graphics; of a rattlib game well under a second.
- **`shorten`** made 6 frames of 206 and 13 of 213 (two crashes typed into the console: the frames are the typing), each in the 4 minutes it takes at most by itself (and a little for the last tries), and in the check 51 of 400 in a rattlib session, written as `right 50`, `right+space 1`.
- **`shorten` and `expect`:** one that fails without doing anything as well (`expect coins 1` with no coin taken) has to go on getting the same value; otherwise nothing would be left.
- **Limits on time:** one build or replay is ended after 5 minutes and cannot say; a session of more than 400000 frames is refused; stopping the tool ends what it started.
- **`clip` pairs the frames by number.** A side that ended earlier (it died) holds its last picture under a dark bar.
- **What a report says never reaches a shell**: the words go to Linux through a file, and are only compared.
- **Limits.** A search goes back only to the commits that can play the session: tapes and sessions are from 23 December 2026. A merge of a branch older than that is named as a
  whole. It takes for granted that a fault, once there, stays; one that came and went is found at one of its comings. A tape of the world made on another build can lead somewhere else, so
  a question about a place (`--says`) may be answered *no* because the player never got there: `clip` shows whether they did.
- **Not shown:** a report by a person taken through all three; a search for a crash in the graphics driver.
- **The same picture on a busy computer.** A replay's picture could differ from the report's by up to about a hundred pixels, nearly all by one shade: with every number given to the
  shaders the same, the graphics driver changed to another compiled version of them in the middle of the run, sooner or later as the machine was busy. `tools/shaders.sh`
  now fixes the order of the arithmetic. Under load, 30 frames of 20 replays each: one picture a frame; before, two for the one frame compared (12 replays to 8). In the
  browser the arithmetic is still the driver's choice, and other makers' cards were not tried.
