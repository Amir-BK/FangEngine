# World edits: hand-made changes on top of the seed

The world is a pure function of its seed. An edit file is a short text that says what is different in one world: this tree is gone, a car stands
here. It is the saved half of an editor: a person or an agent writes the file, and later the in-game console and pointer write the same file.

`FANG_EDITS=FILE` (both renderers) applies it. Without it every frame, obstacle and text is as before.

Three rules decide what is left open below:

1. **An edit changes only what it names.** Taking a tree away brings no bush, fence or second car in its place, and moves nothing.
2. **The answer does not depend on who asks.** A thing is edited by its own place alone, so a chunk, its neighbour, its far variant and the
   distant stand-ins agree, in any order of loading.
3. **A mistake says so**, with the line, what was expected, and what is there instead.

## The file

```
# comments and empty lines are skipped; the order of the lines means nothing, but world comes first
world dead-signal organic
remove tree 1214 3391
remove car 1250 3380
remove all 2000 2000 within 300
place tree pine 1200 3400 size 1.2
place rock 1300 3420 size 0.8
place car pickup 1250 3380 turn 90 paint 2
place lamp 1310 3390 turn 180
```

- Places are game units as the console's `where` and `tp` have them: x east, y south, 1000 to a chunk, 0.03 m each.
- `turn` is in degrees, 0 facing east, 90 south. For a lamp it is where the arm points.
- `world SEED grid|organic` says which world the places belong to; the game's towns are `organic` (a file for `grid` only applies to a recorded session of the time when towns were a choice). In any other seed (Enter) the edits do nothing, and they are back when that world is.
  A seed the game does not have is an error; a file for another world than the one the program starts in is a line on stderr that names both.
- At most 4000 edits. A number that is not finite, or beyond 1e8, is an error.

**remove KIND X Y [within R]** takes away every generated thing of that kind whose own place is no farther than R (default 12, at most 2000) from the
point. No "nearest": that would depend on what else is loaded. 12 units hold one thing of a kind (a house's two bins stand 30 apart) and forgive a rounded number. It never touches what the file places:
to undo a placing, delete its line.

**KIND** for remove: `tree` (cacti and cypresses too), `rock`, `car`, and of the towns' dressing `lamp pole mailbox bin bench hydrant sign shed washing
veg flowers table shrub fence` (picket, rail, board) `hedge path drive paving soil`. `all` is all of these and the bushes. A fence or a path is made of short pieces, each with its own middle.
A pole takes the wires that end at it. `house` is a house ("Houses" below); `all` does not take it. Roads, water, ground, grass and airfields cannot be removed.
What stands in the rooms has `remove` lines of its own, with their own kinds and `floor N` ("Furniture" below).

**place** `tree pine|leafy|autumn|cypress|cactus`, `rock`, `car sedan|pickup`, `lamp`, `mailbox`, `bin`, `bench`, `hydrant`, `sign`, `shed`, `table`, `shrub`, `house small|medium|large` ("Houses" below), then X Y and in any order:

| Option | For | Default |
|---|---|---|
| `size S` (0.5 to 2) | tree, rock | 1 |
| `turn D` | car, the dressing, house | 0 |
| `paint N` (0 to the number of paints less 1) | car | 0 |
| `storeys N` (1 to 3) | house | 1 for small, else 2 |
| `walls N`, `roof N` (0 to 3) | house | 0 |
| `shape long\|front\|flat` | house | long |
| `door left\|right`, seen from the street | house | left |

What a hash of the place decides for a generated thing (exact height, tint, the small differences) it decides for a placed one. The dressing is there with the richer look only, like the towns' own.
Nothing stops a thing from being placed on a road or in a wall; the check says it.

## How it is applied

- `worldgen/src/edits.rs`: `Edits` (plain data: the world, the removals, the placings, each with its line number), `parse(text) -> Result<Edits, Vec<String>>`
  (every bad line, not only the first), `Edits::near(rect)`, and the one question every generator asks: `gone(kind, x, y) -> bool`. No file access.
- `Cache` carries the edits that hold in the current world (empty in others). `Ctx::new` copies those that can matter to the chunk and its neighbours into `ctx.edits`,
  so the generators get them without a new argument. With none the cost is one test of an empty list.
- `World` keeps the file's edits. One function puts the matching set (or none) into `self.cache`, called by `set_edits`, `set_seed` and `set_organic` (which keeps its cache).
  `World::set_edits` also drops the chunks and raises `World::edits_stamp`.
  The cars' groups (`cars.rs`) and the stand-ins' tiles (`worldvk/src/trees.rs`) start over when the stamp changes, as they do for another seed.
  A car the player took is remembered by its number among the chunk's generated cars, counted before the removals, so an edit does not bring it back or hide another.
- **Trees and rocks** (`scatter.rs`): the test comes after all the generator's own rules, just before drawing, and a cell emptied by an edit does not
  go into `empty` (no bush). Placed ones are drawn, near and far, by the same code as the generated. `townprops.rs` still sees the removed tree where it keeps gardens off trees.
- **Stand-ins** (`farforest.rs`): the same test; placed trees go through a pass of their own after the cells
  (the cell loop leaves early for deserts, towns and by its rolls), thinned and enlarged by band like the others, by a hash of their place. Band 0 holds all.
- **Dressing** (`townprops.rs`): on the finished list of `list_props`, also where it returns early for want of a town.
- **Cars** (`parkedcars.rs`): on the finished list, so the limit of three a chunk does not let another in. Placed ones follow, above the limit.

## Checking a file

`world/editcheck`, wrapped by `tools/edits.sh`:

- `check FILE` reads it, builds the chunks it touches and prints one line an edit, then a total. Exit status 0 when there is no error and no warning.
  ```
  line 3: remove tree 1214 3391: takes 1
  line 4: warning: remove car 1250 3380: nothing there; the nearest car is at 1294 3385, 45 away
  line 7: warning: place rock 1300 3420: on a road
  ```
  Warnings: nothing to remove; on a road; in water; in a house; on another placed thing.
- `things SEED grid|organic X Y R` lists what can be removed there, nearest first, as `thing kind=tree x=1214 y=3391 away=17`, in whole units, good to be copied into a remove line.
- Both build the world with the richer look, cars and without the mountain layer (`relief` as a last word turns it on: it takes trees off the heights), and print those switches first.
- No argument: the self-check, `PASS` and `FAIL` lines and `ALL PASS`, as the other checks: the parser's errors, each rule above, chunk against neighbour and far variant, and with an edit
  file loaded band 0's stand-ins equal to the chunks' trunks.

## Not now

Fences to place, ground and roads. (Houses and furniture: sections of their own below.)

## As built

What differs from the design above, or was not said there:

- **The mistakes worldgen cannot see** (a seed the game does not have, a paint past the last) are added by `worldlib/src/editfile.rs`, which also holds `FANG_EDITS` for the hosts.
  `World::set_relief` puts the edits back too (it replaces the cache).
- **Bushes** are judged with what was removed still in the way and without what was placed, so a removal grows no bush and a placing takes none. A bush can
  therefore stand inside a placed thing. The ground a removed path, drive, paving or bed covered stays as bare as it was.
  The grass and leaf litter of the ground cover follow what stands there: they grow where a tree was and keep off a placed thing.
- **A placed tree** is remembered on its obstacle (`Obstacle::grown`, `size`), because the ground cover makes a tree's leaf sprays again from the trunk.
- **To see them:** placed dressing needs the richer look (`FANG_VK_LOOK=1`) and cars need `FANG_CARS=1`.
- **A placed thing faces `turn`:** a lamp's arm, a mailbox's flag, a shed's door, a bench's front, a car's nose. A bench is the street's kind, a sign a roadside one.
- **A car the player took** that the file had placed is forgotten when the edits are replaced; a generated one stays taken.
- **`editcheck`** exits 1 for warnings and 2 for a wrong file. `things` leaves out bushes (no line can name one) and wires (they go with their pole).
  `check` calls "on a road" whatever the road surface covers, runways included.

Cost: without a file each generated thing tests an empty list. Building a detailed chunk of the start town's country (rustc, richer look, 800 builds, twice): mean 473 and 491 us
without edits, 519 and 522 us with 4000 edits spread over 400 chunks, 483 and 504 us with 4000 removals on one chunk of them. `tools/check-edits.sh` takes about 20 s with the builds, the
self-check alone about 6 s (rustc).

Tried by hand, not in the self-check: a file for an organic world takes effect there (12 trunks of a chunk removed, one placed); survival starts with `start.txt`, and its things stand
round the player.

Not done, or not checked: the self-check finds no mailbox near the start town, so removing one is covered only by the shared mapping; the limit of three parked cars was not shown with a
full chunk; the stand-ins' release when `edits_stamp` changes is not exercised (nothing replaces the edits while the game runs yet); the Windows exe was built but not run with a file.

# Editing while playing: the console

The console (`` ` `` or F1) edits the same text the file holds. By hand in the window, or without one: `FANG_CMD="place tree pine 1200 3400; save my.txt"`.

| Command | What it does |
|---|---|
| `place THING [X Y] [options]` | a line of the file, `place` as above. Without X Y: where you look. Without `turn`: a thing or car faces you |
| `remove` | the thing you look at |
| `remove KIND [X Y] [within R]` | without X Y: the thing of that kind you look at, or with `within R` all of them round the point you look at. `all` needs `within R` |
| `what` | what you look at: its kind, place, distance, and whether the seed or the file put it there |
| `undo` | takes back the last change, one after the other, back to how the program started |
| `save [FILE]` | writes the text: to FILE, else to the file it came from (FANG_EDITS or the last save) |
| `edits` | how many edits there are, how many changes are not saved, which file |
| `help edit` | these |
| furniture | has the same commands, and `remove furniture` ("Furniture" below) |

- **One truth, the text.** `Editor` (worldlib/src/editor.rs, on `Game`) keeps the file's lines, comments included, and the parser is the only reader of them: a command makes, adds or deletes lines,
  and the whole is parsed again. What the console did and what is written to the file therefore cannot differ. `undo` is the list of lines as it was before. `Editor` has the eye and the direction handed to it, so that the checks can drive it without a renderer, and what it finds does not
  depend on which chunks are loaded.
- **Every answer is said**, as the line written and what it did: `remove tree 1214 3391: takes 1 (2 changes not saved)`. A command that would change nothing adds no line and says why, with the nearest thing of that kind.
- **`remove` takes what one sees.** A thing of the seed gets a `remove` line; a thing the file placed loses its `place` line. If the default radius would take a second thing of the kind with the
  one looked at, the line says `within 1`.
- **Looking.** The ray through the middle of the view, to 8000 units. A thing is an upright cylinder, a tree with its crown's; the first one hit counts, but nothing behind the ground or a house.
  If none is hit, the thing nearest to where the ray meets the ground, within 60. Looking at the sky: it says so. While the console is open a small cross marks the middle of the view.
- **What is not shown is not touched.** Without `FANG_CARS=1` there are no cars to remove, and `place car` is refused with the switch to set; the same for the dressing without the look. A car the player took or left is not an edit's.
- **Another world.** When the text is for another world than the one shown, editing is refused with both names. With no text yet the first edit writes the `world` line of the world shown.
- **`save`** refuses to write over a file it neither read nor wrote: `save FILE over` does it. A file that cannot be written is said, and the changes stay unsaved.

## Only what was touched is made again

`World::set_edits` drops every chunk: right at the start, a blink of the whole view in play. `World::change_edits(edits)` replaces the edits and finds the rectangles in which old and new differ: a placing's own place, a removal's
circle, and for `pole` and `all` 480 more, for the wires.

- `World::edits_stamp` counts the changes and a log keeps the rectangles of each. `World::touched(since, rect) -> bool` is the one question the keepers of anything built ask: chunks, the cars' groups, the stand-ins' tiles.
  `set_edits` logs the whole plane. (The log grows by 32 bytes a change and is never cut.)
- A touched chunk stays live and is marked stale; `next_job` builds stale ones again in place, by distance, before chunks that are missing farther out, with the detail and the rooms they have (a house does not close because of an edit beside it).
  The old one is drawn until then. A chunk has a number of its build (`Chunk::made`),
  which the hosts' copies (main.rs `Resident`, plants.rs) compare, since place, variant and epoch are now the same.
- A touched tile of the trees' or the distant houses' stand-ins is built again in place as for a change of band. The distant roads take no part: no edit changes them.
- A car the file placed is numbered by a hash of its place (at least MAX_PER_CHUNK, no two alike in a chunk), not by its rank, so that other edits do not turn it into another. One the player took is forgotten when its line goes, so placing it again shows it.

Proof that this is enough: after any list of changes and the streaming that follows, every chunk, group and tile is the same as in a world that had the resulting text from the start; and what is not touched is not built again.
In the renderer: a run that types the commands once the view is full, and saves, ends in the same picture, byte for byte, as a run started with the saved file. `FANG_CMD_AT=N` runs `FANG_CMD` at frame N for that.

## As built: the console

`worldlib/src/editor.rs` (the commands), `things.rs` (the listing of a chunk's things, now the game's and the checker's), `world.rs` (`change_edits`, `touched`). `console.rs` only forwards the line
with `Game::view`, the eye and direction of `cam_pos` and `cam_orient`, which every mode's camera ends up in.

What differs from the design above:

- `World::stream` also builds the stale chunks among those it must have (beside the camera), at once and whatever its budget: a figure or a car stands on them, and some callers never ask `next_job`.
- A touched group of cars keeps standing and is worked out again in place (two a frame); one too far off for that starts over when the camera comes to it.
- `remove all` needs `within R` with X Y too. `remove KIND X Y within R` takes out the `place` lines of what was placed there, and adds its `remove` line only if the seed has something there.
- A `place` without X Y looking at a house lands in front of it, on your side and clear of the wall; straight down on a roof, or indoors, it says that there is no room.
- A bush has no name: `what` and a bare `remove` pass it over.
- The HUD's font got `( ) [ ] ' _ = ; #` (fang/src/font.rs): they were blanks in answers and in a typed line.
- After a `tp` in a script the view is the new place's at once. Before the first frame the view is the camera as it was put (`FANG_VK_START`); walking, the boom is not out yet, so a script that looks should use `FANG_CMD_AT` (N: after the Nth frame's update).
- `save` with no edits yet writes the `world` line alone.

Checked by `world/editcheck` (the console's commands without a renderer, and partial rebuilds against worlds that had the text from the start) and `bash tools/check-edit-play.sh` (the same picture from typing and from
`FANG_EDITS`). That check draws the stand-ins only out to 6 km and fills them first: out to 24 km they are still streaming in a short run, and then the picture depends on what else was built; with 2100 frames to
settle the two are the same there too.

Cost of one edit, measured in the start town (the world's part on one CPU core, without the hosts' uploads): a command that has to look or to list what is there (`what`, `remove`, `place` without X Y) 30 to 50 ms, all in
the frame it is typed in; `place` with X Y and `undo` under 1 ms; then about 1.2 ms for each touched chunk built again (9 chunks 11 ms, 36 chunks 48 ms).

Typed into a hidden window key by key (`FANG_VK_TYPE`, free flight and survival), with the last frames looked at: the text, the cross and what was placed. No frame of those 16-second runs took longer than 29 ms.

Not done: the looks from a driven car and from the plane are not tested apart from the camera's.

# Edit mode: aim and click

F2, or `edit` in the console, turns it on and off, in any mode of the game. One aims with the middle of the view, as the console does: the mouse is what looks around, and there is no second cursor to learn. Every click
is a console command under the hood: the same lines, the same answers, the same `undo` and `save`.

| | With an empty hand | With a thing in the hand |
|---|---|---|
| shown | a frame round the thing aimed at, its name, distance and origin | the thing itself, see-through, where it would stand |
| left button | picks up a thing that the file placed, to move it | puts it there; the hand keeps one more (a moved thing: the hand is empty again) |
| right button | removes the thing | empties the hand (a moved thing stays where it was) |
| wheel | - | turns it by 15 degrees; with Ctrl the size of a tree or rock by a tenth |
| R | - | the next colour of a car |
| Q, E | the last or the first thing of the list in the hand | the one before or after it; past the ends the hand is empty |
| Z | takes back the last change | the same |

Indoors, furniture goes by the same cells, with its own wheel, R and comma, and every piece is picked up ("Furniture" below).

- **Two states, no guessing.** Whether a click places or takes is seen before it is made: with something in the hand things are not aimed at, without they are.
- **A click does what the last picture showed**, though the view has moved a little since. Only the thing or the place is remembered, never a line number: the line is looked up when the click comes. When the edits change by another way
  (Z, a typed command) the aim starts over and a thing being moved is let go.
- **The list in the hand**: tree pine, leafy, autumn, cypress, cactus, rock, car sedan, pickup, lamp, mailbox, bin, bench, hydrant, sign, shed, table, shrub; what the console would refuse here (cars without FANG_CARS=1, dressing without the look) is left out.
- **The ghost is the thing.** It is drawn by the code that draws a placed one, from the line that the click would add, on the ground that is there. So what lands is what was seen (a tree in the richer look gets its fine sprays of leaves only when it stands). Without a place for it (the sky, too far, a
  house without room before it) there is no ghost and the label says why.
- **Turn**: a thing faces you, to the nearest 15 degrees, plus what the wheel has added; so it stays in line with a street while one walks. One being moved keeps the turn it stood with instead. The size and the added turn stay with the hand until another thing is taken.
- **Moving** is one change: the `place` line is replaced, where it stands in the text, when it is put down, not when it is picked up, so that one `undo` brings it back and leaving the mode loses nothing.
- **A seed's thing is not moved**: its exact look has no line to be written in. The label says that the right button removes it. (A piece of furniture is: its look is all in a line's options, "Furniture" below.)
- **Reach**: 3000 units (90 m), against 8000 for a typed command. One wants to see what one clicks at.
- **The keys of the mode are not the game's** while it is on: no shots, no weapon change, no doors. Everything else goes on (walking, flying, driving, zombies). The mouse buttons and keys that are down when the mode changes count only
  after they were let go. While the console or the survival game's bag is open the mode does nothing and hides its frame and ghost.
- **A window that cannot capture the mouse** (Linux) looks round with the right button held: there the right button counts when it is let go without having moved more than 4 pixels.
- At the bottom a line of keys, the thing in the hand, the changes not saved; the last answer for four seconds. Leaving the program does not ask: `save` is typed.

## How it is made

- `worldlib/src/pointer.rs`, without a renderer: `Pointer` on `Game`. `keys(game, &Input) -> Input` before the game's update takes the mode's clicks and keys out of the input and does what they say (everything after it in
  the frame gets that input, the bag and the instruments too); `aim(game)` after it finds what `Game::view`
  looks at. What the host draws is read from it: the frame's cylinder, the ghost's batch and place, the texts.
- **The listing is kept.** A look of the console builds the listings of all chunks on its way, 30 to 50 ms. `Editor` keeps them now (`Chunks`), asks `World::touched` for each, starts over with another `World::epoch` or look, and drops the farthest beyond 48, never during a look. `aim` builds at most one
  missing listing a frame and has no target until the way is complete (a click does nothing then). The console's commands use the same ones and are quicker for it. The answers do not depend on what is kept.
- The ghost is built again only when its line or the ground under it changes.
- worldvk draws the ghost with `draw_dynamic_blend` and the frame as eight corners on the HUD, round the projected cylinder, so that it is seen through leaves and at night.
- F2 and Z are new bits of the key mask (`fang::host`, both windows of fangvk).
- Off, the mode costs nothing and changes no picture.

Checks: `editcheck` drives `Pointer` with scripted `Input`s, every cell of the table and every bullet, and compares the ghost's triangles with those that the chunk (or the cars' group) gets when it is put down.
`tools/check-edit-play.sh` gets a run that clicks: what was clicked together and saved gives the same picture as the saved file loaded.

## As built: edit mode

`worldlib/src/pointer.rs` (the mode), `editor.rs` (its way into the commands: `point`, `click_place`, `click_move`, `click_remove`, `click_undo`), `things.rs` (the kept listings), `worldvk/src/pointerdraw.rs` (ghost, frame,
words). The ghost uses `scatter::draw_placed`, `townprops::draw_placed` and `Cars::ghost`, each the code that draws the placed thing.

What differs from the design above:

- The screen of death in survival hides the mode too, like the open bag.
- The line of keys has "Left move" only while the thing aimed at is a placed one.
- Ctrl and 1 to 9 stay the game's. Q and E are the mode's, so while it is on they neither strafe nor work the rudder. Survival's line of keys and its `E ...` prompts still name E.
- Looking down with nothing within reach the label is "too far to reach: come nearer"; with an empty hand the right button on bare ground answers as `remove` does, with the nearest thing.
- `edit` closes the console when it turns the mode on.
- The frame is the rectangle round the projected cylinder, at least 28 pixels each way (a lamp far off is a few pixels wide).
- The words: in the richer look the keys are at the foot and the hand's line and the answer over the line "F drive"; in survival, in a car and aboard the three are over the bars or the instruments. In the plain look they are over its
  bottom rows. The richer look's own line of keys is not shown meanwhile.
- The ghost is left out of a frame that has no room for it in the dynamic vertex buffer (`Gpu::dynamic_free`): a buffer that overflows ends the run. A tree's ghost is 2 to 11 KB of the 8 MB and a car's (richer look) 156 KB;
  8.1 MB were free in survival with 40 zombies.
- `FANG_CMD` got `at N`: what follows runs after frame N (the play check turns the mode on at the start and saves after the clicks). With a `FANG_CMD`, the answers to clicks go to stderr (`worldvk: edit:`).

Checked by `world/editcheck` (`pointer.rs`: scripted `Input`s, and the ghost against what the chunk or the cars' group gains, for every entry of the list, both looks, also in a forest) and `bash tools/check-edit-play.sh`
(clicked together, saved and loaded: the same picture).

Cost: with the listings kept, a `what` in the start town takes 22 ms the first time and under 0.1 ms again (`editcheck times`; with nothing kept, `what`, `remove` and `place` take 15 to 18 ms).

In the frame (`pointer::aim`: the look, at most one listing, the ghost), measured in the flights below: with an empty hand 23 us a frame on average, 1.6 ms at worst (1901 frames); with a car in the hand, its ghost made again as one flies, 0.1
and 0.3 ms on average, 7 and 12 ms at worst (the second with the machine loaded by others).

Frame times of the Windows program in a hidden 1280x720 window (vsync off, richer look, cars, houses), flying over the start town for 8 s, in turns, mean / worst in ms:

| | first | second | third | `aim` and what goes with it, us a frame |
|---|---|---|---|---|
| mode off | 2.39 / 34 | 2.34 / 47 | 2.00 / 36 | 1 |
| mode on, empty hand | 2.51 / 46 | 3.05 / 38 | 2.59 / 15 | 38 to 43 |
| mode on, a car in the hand | 2.52 / 16 | 2.21 / 28 | 2.98 / 11 | 147 to 165 |

The machine was loaded by others (load 44), so the means are noise beyond the last column; the worst frames are no worse with the mode on.

A hidden window took F2, E, a left click and two right clicks from `FANG_VK_SCRIPT` (it cannot capture the mouse, so the right button counted on release).

The Windows program did the same clicks from a script in a hidden window (place, turn, colour, move, undo, leave, save).

Not done: no mouse or keyboard was at the game, so how the keys and the clicks feel is untried. The new key codes of the two windows were never hit by a real key (scripts give the mask), and that
F2 types nothing into the console rests on reading `fangvk/src/typing.rs`. The Rattle compiler built worldvk, and that binary was not run. The times above are with a few lines of
edits. In a car and aboard only one thing each was placed, and the layout looked at.

# Houses

A house can be taken away and put anywhere, in the file, from the console and in edit mode. Furniture is the next section's, not this one's.

```
remove house 1480 -640
place house medium 1200 3400 turn 90 storeys 2 walls 1 roof 3 shape front door right
```

**remove house X Y [within R]** takes the generated house whose footprint's middle is that near (town.rs `house_centre`; default 12, as for the others). Lattice, organic and country houses and the civic buildings of towns alike, each with all that `town.rs` and `civic.rs` build on it: steps, porch lamp, rooms, signs, what is on its roof. The buildings of the outposts
(`civic` from `outposts::NUCLEAR` on: prisons, bases, lookouts) are parts of a larger thing and stay; the check and the console say so.
Its garden, path, drive and level ground stay, as rule 1 says: they are things with names of their own. `remove all` does **not** take houses (`Edits::gone` tests `ALL` for every kind but this one): a file that clears trees must go on meaning what it meant.

**place house small|medium|large X Y**, the footprint's middle at (X, Y), its front door towards `turn`:

| Option | Default |
|---|---|
| `turn D` | 0 |
| `storeys N`, 1 to 3 | 1 for small, 2 for the others |
| `walls N`, `roof N`, 0 to 3, the palette's | 0 |
| `shape long\|front\|flat`: a gable along the street, one facing it, a flat roof | long |
| `door left\|right`, seen from the street | left |

Sizes (width by depth): small 512 by 416, medium 608 by 480, large 768 by 544: what the generator makes, and exact in the distant record's steps of 32. Every size must have a plan that fits with 1, 2 and 3 storeys: all of them can be walked into, as the generated ones can.
No option is drawn by a hash: while one aims, the place changes all the time and the look must not. Only what is inside (plan, furniture, loot) comes from the place.

## Three rules more

1. **A house brings its own ground.** The ground under a placed house and 60 round it is level, at the height that the seed's ground has at its middle, and runs out into the land over the next 160. That is a pad as the generated lots have, but it
   enters `Ctx::ground` only, not `relief_node`: the hills beyond the bank stay as they are. And it gives way: with `s` the summed weight of the generated pads (at most 1), `w` that of the placed ones and `free` the ground without pads, the ground is what it
   was plus `(1 - s) * w * road * (level - free)`, where `road` is 0 within `ROAD_HALF + 40` of a road's middle line (`road_near`) and rises to 1 over the next 100. So no street tilts and no neighbour's floor or plot moves, and a house put where one was removed stands on that one's level. The height is found once, by the context of the middle's own chunk without any placed house, and kept in `Cache`, so that every chunk that asks gets the same number.
2. **A house takes what stands in it.** Every generated tree, rock, bush, car and piece of dressing whose own place is in the footprint or within 40 of it is gone, as if a removal named it. This is in `Edits::gone`, so the far variant, the listing and the distant
   trees agree without knowing about houses. Not taken: other houses, and what the file places. The answer of the command counts them: `adds 1, and 3 things that stood there go`. They are back when the line goes.
3. **A house is named by its place** (`lcx`, `lcy`), as now, for its plan, doors, loot and residents. Two at one place are a warning of the check. When a line changes at the same place (more storeys, turned), what is kept under the name is dropped: plan, door records. So the marks that `change_edits` compares must hold every option.

A house on another house, on a road, in water, or on ground that differs by more than 60 under it is a warning of `check`, not an error. Placed by command or click it is refused only if the player would stand inside (`you are standing there: step back`).

## How it is made

- `worldgen/src/edits.rs`: kind `house` at the end of the list (the numbers of the others stay); `Place` gets the options, parsed like the present ones; `near` counts a house by its reach, not its middle.
- `town.rs` gets one function that lists a chunk's houses, as `(HouseSpec, owner's place)`: lattice lots, `olots`, placed ones, without the removed. `openable_lots`, `add_buildings` and whoever else needs the houses that are really there use it instead of their own loops.
  What generates (the gardens of `townprops.rs`, the parked cars) still reads the lots: a garden does not move because its house is gone. Only the porch goes with the house.
- `HouseSpec::door` asks a side set by the file before its hash, and `Obstacle` carries it, since `survive_foes.rs` makes a spec from the obstacle.
- `farhouses.rs`: the same test on every lot, and the placed houses of the tile. The far map's ground under one is not changed; the record's gap already lifts a house out of it. `worldvk/src/trees.rs` rebuilds touched tiles of the houses' kind too.
- `World::change_edits`: a house's rectangle reaches 1500 round it (neighbours keep its obstacle that far). Chunks are rebuilt one after another as now; the one that is seen stays until its successor is ready.
- **Rooms.** A chunk with rooms (`Chunk::inner`) is built with them only when all its houses have plans, so a new house without one would shut the others, with people inside. The plan and the furniture of a house placed in such a chunk are therefore made at once, before the chunk
  is built again; what that costs is measured. `DoorAt` counts the open houses of a chunk, so whoever keeps one over a frame must not after the chunk was built again.
- **Survival**, with a house removed or placed while playing: residents whose house is gone are where they are, out of doors; nothing waits for a house that is not there; what lay on its floors lies on the ground; the player on an upper floor falls. Nothing panics.

## In edit mode

- Aiming at a wall aims at the house: a frame round its box, `house, 22 m, of the seed: right button removes it`. A thing before the wall comes first. A placed house is picked up and moved like any placed thing, with its whole look.
- `house small`, `house medium`, `house large` are in the list of Q and E, after shrub. Wheel: turn; Ctrl+wheel: storeys; R: next wall colour; G: next roof colour (one more key of the mode's). The rest is typed.
- The ghost is the closed house, see-through, standing on the level it would get: the same function as the placed one's, with one kept context for the chunk aimed at (as `taller` is kept), never one made for each place. Aimed at another house, it stands before that one with its whole size free.
- `what`, `remove house`, `place house` in the console as for the others; `things` of `tools/edits.sh` lists houses.

Checks: `editcheck` gets a topic `houses`: the parser's errors; removed in the chunk, its far variant, the neighbours' obstacles and the distant tile, for a lattice, an organic and a civic house; placed likewise, with the ground level under it and the same height from every chunk that sees it, and unchanged beyond the bank, on the street before it and on the neighbour's plot; `remove all` over a house leaves it;
what stood there gone in all of them; a plan for every size at 40 places, and the door on its side open and closed; a rebuild after each command equal to a fresh build, also when only an option changed; the other houses of an inner chunk open throughout; the ghost against what lands (but for the foot of the walls). `survivalcheck`: a lived-in house removed under everybody. `check-edit-play.sh`: a house placed, moved and one removed, near and
at some kilometres. Without houses in the file every picture and text is as before.

Built in four slices, each with its checks: **A** `remove house` in the file; **B** `place house` in the file; **C** both while playing (marks, plans, doors, survival); **D** console, edit mode, the play check. Furniture comes after these, with a design of its own.

### As built: houses, removing

Slice A, `remove house` in the file. What differs from the design above, or was not said there:

- **One list.** `town::houses(ctx, cx, cy, reach)` gives the houses that stand, with their owner's places (a lattice lot's origin, the middle of an organic one); `add_buildings` and `openable_lots` ask it, and `farhouses.rs` asks
  the same question (`town::house_gone`) of its own lots. `Edits::near` gives a house's removal `HOUSE_OFF` (1000) more reach, since a chunk may keep the box of a house whose middle is farther out than the chunk looks for edits.
- **What stays.** The porch leaves the list of props, so its lamp goes, but the ground it covered stays bare, as a removed path's does. Grass grows where the house stood. No bush does: the lot's pad keeps bushes off, house or not.
  A town's forecourt stays.
- **From the console and by look** it is taken since slice D, below, which also says which building is an outpost's.
- **The check** builds its world without the public buildings, as before: a town's police or fire station is listed and taken as the house on its lot, which has the same middle. An outpost's buildings are looked for with them on, so that
  `remove house` there says why it takes nothing. A thing placed where the file removed a house is not "in a house".
- **While playing** is slice C, below.
- **Survival** rolls a chunk's residents from the houses round it, so with a house gone from the file the chunks next to it can have other residents.

### As built: houses, placing

Slice B, `place house` in the file. What differs from the design above, or was not said there:

- **The house.** `town::houses` lists placed ones after the lots' (`town::placed_spec`: the line's place is the house's name and the middle of its footprint). The door's side is in `HouseSpec::door_side` and in the
  `Obstacle`. It has no garden, path, drive or porch lamp: those grow from lots. Outside, only which windows are lit still comes from the place (`nightlights::at_home`).
- **Ground.** `Ctx::ground` is the seed's ground (`Ctx::seed_ground`, which also says a level for any place of the context's chunk) plus the term above. Levels are found by `terrain::house_level` and kept in
  `Cache::levels`, which `World` empties whenever it drops every chunk (a new file, seed, layout and the like); an edit made while playing keeps them. Where the banks of two placed houses meet, each keeps its own level under itself. Where a footprint reaches a lot's
  plot or bank, the plot wins, and the ground there is not level. The road's distance (`Ctx::road_near`) holds right up to the chunk's far border:
  else two chunks would give a bank two heights along the border they share, and the ground two colours. The mesh has a node every 100 units, so right beside a wall on a slope it can be a little off (0.4 in the check), far below the floor.
- **What stood there.** Besides `Edits::gone`, what the chunk judges by the ground's height (water, the tree line) is judged by the seed's mesh (`Ctx::seed_hn`), so that a bank takes nothing. A house's box keeps bushes 45 off on each
  side, so one a little past the 40 goes too (up to 64 away off a corner), and the check's count leaves it out. A fence piece or a wire whose own place is outside stays, though it reaches in.
- **The check** says `adds 1, and N things that stood there go` (`adds 1` when none did) and warns: on a road, in water, on ground that differs by more than 60 under it, on another house (the seed's, an
  outpost's or a placed one), at the same place as another placed one, and at the very origin of a lot, whose house would share its name (plan, doors).
- **While playing:** what `change_edits` does with houses is below, the console and edit mode after that.
- **Cost.** A chunk's context takes about 0.2 ms with no placed house and the same with 50 in the file (40 near), within the noise of the measurement; the first contexts round them find the levels, 1 to 3 ms each, once.

### As built: houses, while playing

Slice C: `World::change_edits` with houses placed, changed or removed.

- **What is rebuilt.** The marks hold every option of a placed house. A placed house's rectangle reaches 1500 round its place; a removal's reaches 2500 round its circle, since the chunks keep a box by the house's name, up to 1000 from
  the middle the circle goes by. Trees, cars and dressing that a placed house took come back with the chunks, groups and
  tiles that are built again; the branching trees are lists of their chunk and follow it. The distant houses' tiles are now built again like the forest's (`worldvk/src/trees.rs`).
- **Which houses changed** (`housechange.rs`): those listed for a chunk under the old edits and not under the new, and the other way, compared by all they are built from but the level of the ground. Only their names lose what is kept under
  them: the plan and the door records at once (`change_edits`), a house beside keeps both. The old house stays open until its chunk is built, so what is noted at its doors meanwhile is dropped then.
- **Rooms.** A stale chunk that had rooms gets every plan it lacks in the step that builds it (`World::rooms_anew`), not in `change_edits`: until then the old house is still open and must not meet the new one's plan. So a change shows
  no house shut, and it goes by no clock, so a replayed tape does the same. A plan with its furniture costs about 4 ms for a small house, 6 for a medium and 9 for a large one (rustc -O), once per changed house.
- **Levels** of placed houses are kept over a change, all of them: each is of the seed's ground at one place, which no edit changes. (Finding one anew costs about 0.9 ms, `editcheck times`.) The list grows by a place tried until every chunk is dropped.
- **Indices of doors.** `DoorAt` counts a chunk's open houses, sheds among them. Its holders are `Foes::knocks` and `Survival::door`, and both are filled and read within one step. The console, edit mode, the pad, the tape and the reports hold none.
- **Survival** (`Survival::follow_houses`). At once: a search or container on a piece of a changed house ends, what its cupboards held is forgotten, and its residents, in the world or waiting, are out of doors. Once no chunk in view is stale:
  zombies, bodies and things in a new house's footprint are moved beside it, what was on a floor that is gone is on the ground, and a body by a changed house is let fall again. The player falls by `Game::update`. A changed option counts as
  the old house gone and a new one come.
- **Kept as it was:** the residents already drawn for a chunk (a chunk drawn later counts the houses that are there then), and that a house's floor things have been laid out: a changed or returned house gets no new ones.
- **A house placed over the player, a car or an animal** is decided by the editor, which alone changes the edits while playing: slice D, below.
- **The check** also warns "on another house" for a house placed on an airfield's hangar or control tower, which stay. A garden shed under one goes, without a warning.

### As built: houses, console and edit mode

Slice D: the console, edit mode, the map and the play check. What differs from the design above, or was not said there:

- **Console.** `place house` without X Y stands where one looks; a look that meets a house comes back from there towards the eye, in steps of 10, to the first place where the whole footprint is clear of the listed boxes, of houses, hangars, towers and walls (none before the eye:
  `no room for it there`). `remove house` takes a placed one's line out, else adds `remove house` at the house's middle. Outposts' buildings, hangars and towers are named as buildings that stay (a world without public buildings has no outposts to speak of). The count after placing is of what would be
  seen to go: the seed's trees, rocks, bushes, and in the richer look cars and dressing, not what the file places.
- **Where a house may not go.** `place`, a move by click and `undo` are refused with `you are standing there: step back` when a house would rise round the player: the figure (also while the free camera is elsewhere), the car he drives, with its half
  diagonal round it, or the plane on the ground, with 150. In the air nothing is refused. `remove house` typed inside a house is not refused (the player on an upper floor falls, as slice C has it); `remove` alone, looking at its wall or floor, is (since
  the furniture's slice C).
- **What is moved aside** (`housechange.rs`, `Raised`): the cars the player left and the animals under a new house go beside it (`housechange::beside`); zombies, bodies and loose things by `Survival::follow_houses`. Not moved: a parked
  plane, the onslaught's zombies (their collision does it), and what the file places, which stays by rule 2.
- **Aiming.** A wall or a roof is the house, unless a thing comes first; so is the ground inside its footprint. The frame is round the house's box. From inside an open house its walls are the house. Its furniture is told apart from it with an empty hand ("As built: furniture, edit mode").
  The right button and picking up are refused while the player is in that house. Houses are not in a chunk's listing of things: what is aimed at is made from the obstacle that stopped the look.
- **Keys.** The comma goes round the storeys, 1, 2, 3, not Ctrl+wheel: Ctrl is the throttle down aboard an aircraft, where the mode works too; a pad has Ctrl only there (LT); in a browser Ctrl held with W closes the tab, which a page cannot
  prevent, and `web/input.mjs` drops other keys while it is held. G, the next roof colour, is also the mode's (outside survival it would take the player to the airfield).
- **Gamepad.** As for other things: nothing on a pad opens edit mode or the console. In survival with the mode on, the pad puts and removes (RT, LT), turns (LB, RB), takes the next thing (A) and the next wall colour (X). It has no key for the
  previous thing, undo, the roof, the storeys or leaving.
- **The ghost** is `town::ghost_house`: the closed house without lit windows (which are lit goes by the name, which changes as one aims), on `Ctx::seed_ground` of one kept context, that of the chunk aimed at. In the start town (rustc -O,
  600 frames, each twice), `aim` took on average 20 and 23 us a frame with an empty hand, 44 and 39 us with a medium house held still, 131 and 159 us flying with it (worst 1.9 ms), and drawing the ghost 60 and 49 us still, 45 and 49 us moving.
- **The map** (`worldmap.rs`) keeps every house of the seed and marks the removed, and lists the placed ones apart, again after every change of the edits (`World::edits_stamp`): an open map is right without being made anew.
- **Undo** takes back the last change; there is no redo.

Checked by `world/editcheck` (`byhand.rs`), and by `tools/check-edit-play.sh`: houses typed (near, and 2 km off where the stand-ins show them) and clicked, each the same picture while playing and loaded at the start, and undone the picture of the world
without edits. Not done: no hand was at the keys or a pad.

# Furniture

All four slices ("Slices" below) are built: `remove` and `place` in the file, the check, the listing, the console, changes while playing and edit mode. What stands in the rooms can be taken away, added and moved, in the file, from the console and in edit mode.

```
remove sofa 1482 -655
remove table-lamp 1390 -702 floor 2
remove furniture 1480 -640 floor 2
place sofa 1455 -655 turn 90
place bed 1390 -700 floor 2 turn 180 wide 54 deep 70
place picture 1512 -640 turn 270 up 42
```

**A piece is named as everything else is**, by its kind and its own middle in the world, and by its storey: `floor N`, 1 for the ground floor, which is also what a line without `floor` means. The console, the check and edit mode write all of it, so nobody has to measure.

**KIND**: `bed nightstand table-lamp wardrobe dresser desk chair bookshelf sofa armchair coffee-table tv rug dining-table counter stove fridge kitchen-sink bath toilet basin floor-lamp plant picture mirror shoe-cabinet coat-stand`: the generator's 27, with names no thing outdoors has (`table` and `lamp` stay the garden's and the street's).

**remove KIND X Y [floor N] [within R]** takes the generated pieces of that kind on that floor, by the rule of the other removals (default 12). **remove furniture X Y [floor N]** empties the house that stands at (X, Y): all that the seed put on that floor, without `floor` on every floor. It takes no `within`: the house is its measure.
`remove KIND … within R` goes by the pieces' places alone, whatever houses its circle meets. `remove all` takes nothing indoors, for the reason it takes no house. As everywhere, no removal touches what the file places.

**place KIND X Y** and in any order:

| Option | Default |
|---|---|
| `floor N`, 1 to 10 (the control tower's) | 1 |
| `turn D`, the way its front looks | 0 |
| `wide W`, `deep D`, `high H`, units | the generator's first choice for the kind |
| `up U`, its bottom above the floor: `table-lamp`, `picture`, `mirror` only | 17, 40, 34 |
| `look N`, which of the house's fabrics, books, picture: 0 to 4294967295 | what the room's own piece of the kind has |

- **Sizes** go from the smallest to the largest that the generator makes of the kind (public buildings included), one table in `furnish.rs`; a number outside is an error that names both ends. So every piece of the seed can be written as a line, and no mesh is asked for a shape it was not made for.
- **To a tenth of a unit.** Lines for furniture are written with one decimal, places and sizes (elsewhere whole units do): a gap at a wall is 4 units. `look` is the piece's whole `tint`. A line made from a piece of the seed always has it, so the look is the same in another room and in a public building too, where the tint goes by the number in the list.
- **Turn** is a quarter turn of the house, whatever way the house stands: `D` is taken to the nearest of its four. Collision, the search in survival and the zombies' way round a piece all work with boxes along the walls. The check warns when `D` is more than 10 degrees off, with the four that fit.
- **Colours** are the house's, as for its own pieces.

## Rules

1. **Nothing else moves.** The rooms are furnished as ever, then the edits are applied to the finished list. A removed piece keeps its place in that list, marked, and placed ones come after it: what a cupboard holds is rolled over the list of the room, and what was searched is remembered by the number in it.
   So with a sofa gone every other cupboard holds what it held. What the rolls put into a removed piece is gone with it. One exception: a loose thing on the floor is laid where nothing stands, so in a world begun with the edits it can lie elsewhere.
2. **What stands on a piece goes with it.** A generated lamp on a removed nightstand would hang in the air, so it counts as named too, as with what stands where a house is placed. A lamp the file placed stays, by the rule for all placed things, and the check says that it hangs.
   Nothing gives way to a placed piece: where it stands in another, the check says so.
3. **The house decides, once.** A line belongs to the house whose footprint its place is in; no chunk, neighbour or stand-in has to know, because furniture is only made for houses with rooms, close by. Where no house stands the line does nothing and the check says so. Every house with furniture takes part, the public ones, the outposts', control towers and hangars too; a tower's cab reaches beyond its walls, and that counts as footprint. Where two houses overlap, which is warned about already, a placed piece stands in both.
   A piece belongs to the room its middle is in; to none if that is in a wall or on the stairs, and then its contents are rolled as for a hall.

**Placed cupboards are not empty.** One is rolled by its own place and the kind of its room, as a cupboard alone in such a room would be. Placed pieces take no part in the rolls of the room. What is in one, once searched, is remembered by its place, so other edits do not change or refill it.

**A moved house leaves its furniture lines behind.** Walls and doors come from the house's place, so in its new place it has other rooms, and the old positions mean nothing there. The answer says how many lines were for the old place; undo brings all back. The same holds when its size, storeys, door or turn change: plan or frame are others then. Colours, roof and shape change nothing indoors. To furnish a house by hand, settle where it stands first.
(Rooms that stay the same wherever the house goes would need a plan the file can name. Not now.)

**A blocked door.** Walkers cannot step over furniture and zombies do not break it, so a wardrobe in a doorway shuts it for them as well. This is allowed, and warned about.

## Checking

- `check` gives a line per edit as before. Warnings: nothing to remove (with the nearest of the kind on that floor and its distance), in no house, no such floor, in a wall, on the stairs, in another piece, in a doorway, before a window that is lower than it is high, hangs in the air, no wall behind a picture or mirror, turn off by more than 10 degrees, and that a door or the stairs can no longer be reached.
  The last is the placer's own walking test. In public buildings, towers and hangars, which are not made by the planner, only the footprint, the floor, the stairs and the other pieces are tested.
- `things SEED grid|organic X Y R rooms` lists, instead of what is outdoors, the rooms of the houses there: `room floor=1 kind=living x0= y0= …` with its corners, its doors and windows, and `thing kind=sofa floor=1 x= y= turn= wide= deep= high=`. Enough to furnish a room from the text alone, without looking.

## How it is made

- `worldgen/src/edits.rs`: removals and places of furniture are lists of their own (`Edits::pieces_gone`, `pieces_placed`), so the generators outdoors never look at them and `gone(kind, x, y)` stays as it is.
- `Piece` gets `state`: of the seed, removed, or placed. `PlanSlot::apply(edits)` marks and appends, always from the seed's list. The slot notes the `edits_stamp` it was applied at; whoever builds a chunk's rooms from it, or looks at a copy of `Editor`'s, applies again first if that is another. So a house whose rooms are ready but not yet open is not left behind.
  Every reader of the list:

  | Reader | Removed | Placed |
  |---|---|---|
  | `town::draw_pieces` | skipped | drawn |
  | `HouseWalk::add_pieces` (walkers, `round_furniture`) | skipped | in the way |
  | `survive_loot::room_things` (the rolls) | counted | skipped |
  | `find_target`, `roll_source` (E) | skipped | found, with contents of its own |

- **Keys.** `Key.n` stays the number in the list for the seed's pieces; a placed one has the top bit set and a hash of floor, kind and place, no two alike in a house (as placed cars have). `Target` carries the place in the list beside the key: `roll_source` must not use the key as an index any more.
- **While playing.** An edit of a room changes neither the house's spec nor its plan, so the marks of `change_edits` get one more sort, which `World::touched` leaves out: only chunks with an open house that the place or the circle meets go stale, one for a single piece. The forest, the cars, the distant houses and the neighbours are not built again. `rooms_anew` applies the edits to the houses of that chunk in the step that builds it, without furnishing anew and by no clock.
- **Survival.** A search or an open window on a piece that goes ends. What had been taken from a cupboard is still taken when undo brings it back. A zombie in a placed piece is pushed out by the collision there is.
- **Answers do not depend on what is loaded.** For a typed place in a house that has no rooms yet, `Editor` makes the plan and the furniture for itself and keeps the last few (4 to 9 ms a house).
- Without `FANG_HOUSES=1` or survival there are no rooms: the console refuses with the switch to set.

## In the console and in edit mode

- `what`, `remove`, `place KIND` with or without X Y, `undo` as for the rest. `remove` takes the nightstand's lamp along and says so.
- **Aiming** meets the box of a piece, through doors and windows too; what comes first counts. Tested are the houses that the look enters within 2000 of the eye, from `Editor`'s own copies and not from what happens to be open; at most one is made a frame, and until all are there nothing is aimed at (as with the listings). A wall is still the house. The frame is round the box.
- **Every piece can be moved, the seed's too.** A tree of the seed cannot, since no line says how it looks; a piece's look is all in its options. Left button picks it up, left button puts it down: a `remove` and a `place` line, one change, one undo, and it looks the same in this house (in another it takes that one's colours). What stands on it comes along. Its contents do not: a moved cupboard is a new one.
- **The list of Q and E** is the furniture while the eye is in a house and the outdoor list otherwise. What is in the hand stays in it through the door.
- **Where it stands.** Aimed at the floor: there, its front towards you, to the nearest quarter. Aimed at a wall: with its back to it, as the generator puts it; a picture or a mirror at the height aimed at. A table-lamp aimed at the top of a piece stands on it.
- **Keys:** wheel, a quarter turn; comma, the next of the sizes the generator uses; R, the next look.
- The label gives the check's warning before the click. Only one thing is refused: a piece that would stand round you.

## Checks

`editcheck`, topic `furniture`: the parser's errors; every kind removed and placed, in a town house, a placed one, an organic one and a public one, at four angles; a seed's piece written as a line gives the same triangles, to a tenth of a unit; a rebuild after each command equal to a fresh world with that text, and for one piece only the one chunk built again; a house furnished but not open yet when the edit comes; pieces in a wall, on the stairs and in the tower's cab; the ghost against what lands; `rooms` read back.
`survivalcheck`: after removing and after placing a piece, each other cupboard of the house has the same contents, searched or not; a search ends when its piece goes; undo refills nothing. `check-edit-play.sh`: typed, clicked and moved, the same picture as the saved file. `check-tape.sh` gets a session that edits a room. `furnishcheck` as it is. Without furniture lines all pictures and texts are as before.

## Slices

**A** `remove` in the file, `check`, `things … rooms`, loot unchanged. **B** `place` in the file: options, sizes, collision, contents, warnings. **C** while playing and the console. **D** edit mode, moving, the play check.

Not in it: furniture outdoors, new kinds, free angles, colours of one's own, clearing one room at a time, a floor plan that travels with its house.

### As built: furniture, removing

Slice A. What differs from the design above, or was not said there:

- **No house of the seed has a table lamp.** The generator tries one on a nightstand and never fits it: the lamp's bottom is at the nightstand's top, and `fits` wants more room than that between two pieces. Fixing it would change pictures, so it
  stays. What stands on a removed piece goes with it all the same, and `editcheck` tries that with a lamp put there by hand. "Stands on" means: on the same floor, its bottom above the floor and at the other's top, its middle over it; a picture and a
  mirror hang on the wall and never do.
- **`remove furniture` and two houses.** Where the footprints of two houses hold the point, both are emptied.
- **Where the marks are made.** `World` applies the lines before it builds a chunk, after it has furnished a house ahead of time, and after a change of the edits. `PlanSlot::apply` first puts every piece back to the seed's, so it may run again.
- **The check and `rooms` have the public buildings**, as survival has them, and say so (`check` for houses outdoors goes on without them). Without survival a town's police station and the like are plain houses with other rooms, and a line takes what
  it finds there.
- **The check says** `takes N` (with "and the lamp on it" and the like), and when it takes nothing: `nothing there` with the nearest of the kind on that floor, `in no house`, `in a house without rooms` or `no such floor`.
- **The listing.** Each house has a line `house x= y= turn= wide= deep= floors= away=`, nearest first, with `rooms=none` for one that has none. A room's line has `n=`, its number on the floor, and four corners `x0= y0=` to `x3= y3=`; a door or window is
  `door floor= x= y= wide=`. Where a second piece of the kind is within 12 the line needs `within 1`.
- **From the console** a furniture line could not be typed until slice C. A file's furniture lines were kept, saved and counted among the removals.


### As built: furniture, placing

Slice B. What differs from the design above, or was not said there:

- **Sizes.** `furnish::SIZES` is one list of (kind, wide, deep, high), the generator's choices, a kind's first choice first; the limits are the smallest and largest of each number over a kind's rows. Slice D's comma can go through the same rows. A width of a
  picture is drawn between 22 and 34, so only its ends are in the list. `up` is from 0 to 84, the ceiling above a storey's floor.
- **The check's test** is `furnish::trouble` (the plan, the house's size, the list after the edits, the piece), which returns codes and, for another piece, its place in the list; `PlanSlot::trouble` calls it for a house. A call takes about 0.2 ms
  (rustc) or 0.35 ms (Rattle) on average over the pieces of the seed, under 1 ms when the slow ones are timed again. It lets pass what the generator does: things that only touch (0.2), a lamp on a stand, a rug under anything but a rug, a chair up
  to 7.5 under a table's or a desk's top. It walks with a body of 14 where the placer tries 14.5.
- **The lookout's desk** stands over the opening of the stairs that come up to it. On that storey the opening counts as floor, for the test and for the room of a piece.
- **All warnings of a line are in one**, with `;` between. `in another piece` says `in the seed's sofa` or `in the sofa of line 7`. Two lines at the very same place, storey and kind share their contents; the later one says so. `through the ceiling` and what goes
  by walls, doors and windows are only said in a house of the planner's. `in a house without rooms` was not met in any world tried: every house has some.
- **A tower's cab** is footprint on every storey, so a line out there on a lower floor stands outside that floor's walls, and the check says `in a wall`.
- **Contents.** A placed cupboard is rolled by the house's loot seed, its storey, kind and place (to a tenth), over a list of itself alone; what that roll would lay on the floor is not laid. Its room's kind is the roll's; in no room it is a hall's.
  In a public building it is the building's, wherever in it the piece stands, so a lobby's cupboard is not always bare. A public building's cupboard holds one thing or, one time in three, nothing.
- **The look without `look`** is, in a house of the planner's, the tint the room's own pieces of the kind have or would have; in a public one, that of its first piece of the kind (in the room if there is one).
- **The rooms listing** now puts a room's corners where its walls are: they stand half a cell beyond the plan's rectangles, and the corners of slice A were those.
- **From the console** `place` of a piece was refused as `remove` was, until slice C.

A bedroom corner by hand, in the big room west of the hall of the start town's house at 996 3445 (`check` warns of nothing):

```
world dead-signal grid
remove furniture 996 3445
place bed 692 3396 turn 270
place nightstand 745 3424 turn 270
place table-lamp 745 3424 turn 270
place picture 649 3400 turn 0
place bookshelf 654.5 3285 turn 0
place sofa 770 3251.5 turn 90
```

### As built: furniture, while playing and the console

Slice C. What differs from the design above, or was not said there:

- **What is rebuilt.** The marks of furniture lines are apart from the others: `World::touched` does not answer to them. Only a chunk whose open houses a piece's place or a removal's circle meets goes stale (`remove furniture`: the point), one for one
  piece, none where no room is open. A house's pieces change in the step that builds its chunk, so what E finds and what stops a walker change with the picture; a house furnished ahead of time takes the lines after its rooms. `World::pieces_changed` counts
  the changes.
- **One place for the words.** `worldlib/src/indoors.rs` says what a furniture line does in the world's houses, for the check and the console alike; `editor_rooms.rs` has the console's commands, which `editor.rs` calls.
- **Copies.** The console furnishes houses for itself and keeps the last 8, so what it finds does not depend on which rooms are made or open.
- **Looking.** The ray meets the pieces of the open houses it enters within 2000 of the eye; what comes first counts, a thing outdoors, a piece, a wall or a floor. A closed house is its walls. The storey is that of the height met. The console makes all the
  copies a look needs at once, edit mode one a frame. The report's "looking at" does not see pieces.
- **`place`** always writes `floor`; typed with a place and no `turn`, the front is to you. Without a place the line comes from the look (`indoors::line_from_look`, which edit mode calls every frame). A piece that would add nothing gets no line.
- **`remove KIND`** by look takes the piece looked at; another kind there is said, with the nearest of the kind asked for. A lamp the file placed on a piece that goes loses its line in the same change. Typed, `remove KIND X Y` and `remove furniture` take
  the file's own `place` lines there out too. `remove` alone at a wall or a floor means the house, and is refused while you are in it.
- **Refused:** `place` and `undo`, when a piece that stops walkers would come to stand round you (also while the free camera is elsewhere); removing never is. Furniture commands where there are no rooms name `FANG_HOUSES=1`.
- **A house taken or changed** with furniture lines in it: the answer ends `; N lines of furniture were for the house as it was`. Not said by `undo`.
- **A garden's name** for what is indoors (`remove table` at a dining table) names the indoor word.
- **Survival** (`Survival::follow_furniture`). A search or a window on a piece that goes, or whose line is changed, ends; on another piece of the house it goes on. What was taken stays taken. Once the chunks in view are built, zombies standing in a new
  piece are pushed out by the collision there is; where that would leave one in a wall or take it through one (about a quarter of those tried), it goes to the nearest clear place of the same floor instead. Things on floors and bodies stay.
- **Cost** (start town, rustc -O, the world's part on one core): the first look into a house 19 ms (its furniture is made), then 0.02 ms. A command, all in the frame it is typed in: `place` 7 to 9 ms (10 to 12 before edit mode, when the check furnished the house anew), `remove` by
  look 4 ms, `undo` 2 ms; then 1.8 ms to build the one chunk again. The longest frame: 14 ms.

Checked by `world/editcheck` (`inroom.rs`: every command against a fresh world with that text, what is built again, what a look meets), `survivalcheck` (searches, what was taken, zombies), `tools/check-edit-play.sh` (furniture typed in a room, and
undone) and `tools/check-tape.sh` (a session that edits a room).

### As built: furniture, edit mode

`worldlib/src/pointer_rooms.rs` (the piece in the hand, its ghost and the words), which `pointer.rs` calls; `editor_rooms.rs` (`lift`, `would`, `set_down`, `take_piece`); `indoors.rs` (`line_from_look`, `Copies`). What differs from the design above, or was not said there:

- **One look.** An empty hand meets what the console's `what` meets (`editor.rs`, `look`). Every look, with a thing in the hand too, now stops at the walls of an open house whose own chunk is not along the way; before, it went through them.
- **The house one is in**, on foot or with the flying camera, is not taken by a click or a bare `remove`, so that a click beside a lamp does not cost the house: the label says `the house you are in`. `remove house X Y` still takes it.
- **One copy a frame** (`Copies::ready`): the aim has no target until every house the look needs is furnished. All that are needed are kept, however many, so that it comes to an end; else the last 8.
- **Moving** writes one change. A piece of the seed: a `remove` line (`within 1` where the default radius would take a second one) and a `place` line with every size that differs from the first choice, to a tenth, `up` for what may rise, and `look` always.
  A placed one: its line replaced, a note after it kept; put down where it already stands: `it is there already`. What stands on it keeps its place on it (moved in where the new size is smaller) and turns with it. A click that is refused lets go, as with a house.
- **Turn.** The wheel adds quarter turns to what the look gives. A piece being moved keeps its own turn, plus the wheel, on a floor, and puts its back to a wall it is aimed at. Once the wheel has been used, that turn stays at walls too: in a corner it
  does not change under one as the aim crosses from one wall to the other. In another house the turn goes to the nearest of that house's four.
- **The lists.** In a house: with the eye inside an open house's walls, on any storey; a garden shed is no house. What is in the hand stays in it through the door. The next Q or E goes by the list that holds where one then is: from a thing of that list to
  its neighbour; from a thing of the other list, E takes the first and Q the last. Without rooms there is one list.
- **Keys.** Comma goes on from the size in the hand, to the first where the size is none of the generator's. R: the room's own look, then 0 to 7; a piece picked up has its own until R is pressed, which leads to the room's own. Comma is named only for a kind
  with more than one size, R only for one whose look shows (bed, rug, bookshelf, plant, picture, coat-stand). On a pad in survival: LB, RB turn, A takes the next, X the next look; it has no key for the size.
- **Beside a wall** (`indoors::off_walls`, so the console's `place` without X Y does it too): a piece that would reach into a wall beside it, or stands within 4 of one, is moved along the wall it is aimed at, or off the wall on a floor, until it is 4 clear.
  The walls are those the check's "in a wall" goes by; a doorway is none. One that does not fit is left where it was aimed, and the warning says so. A lamp looked at the top of a piece is not moved.
- **The label** gives the check's words, asked again when the line or the world's edits change, and `you are standing there: step back` for what would rise round the player. Only that is refused.
- **The ghost** is `town::draw_pieces`, the chunk's own drawing, for the pieces the click's lines say.
- **Cost** (`editcheck times`, a room in the start town, rustc -O, 600 frames): `aim` took with an empty hand 3 us a frame still and 6 to 9 us turning (worst 1.2 ms), with a sofa held still 3 to 7 us, and with it moving, a new line in most frames, 0.4 to
  0.5 ms (worst 1.3 to 1.7 ms). One ask of the check, parsing and all, was 0.4 ms in the middle and 0.7 ms for 1 in 100; the worst single one seen was 1.3 ms, but of 2800 asks in the start town and its houses, and 3100 in eight large houses of 768 by 544, each
  timed 7 times and the best taken, none was over 0.9 ms (in a public building there is no walking test). So the walking grid is not kept.

Checked by `world/editcheck` (`handroom.rs`), `tools/check-edit-play.sh` (a run that clicks in a room) and `tools/check-tape.sh` (a piece moved by click). Not done: no hand was at the keys or a pad.
