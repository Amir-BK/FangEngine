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
world dead-signal grid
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
- `world SEED grid|organic` says which world the places belong to. In any other (Enter, T) the edits do nothing, and they are back when that world is.
  A seed the game does not have is an error; a file for another world than the one the program starts in is a line on stderr that names both.
- At most 4000 edits. A number that is not finite, or beyond 1e8, is an error.

**remove KIND X Y [within R]** takes away every generated thing of that kind whose own place is no farther than R (default 12, at most 2000) from the
point. No "nearest": that would depend on what else is loaded. 12 units hold one thing of a kind (a house's two bins stand 30 apart) and forgive a rounded number. It never touches what the file places:
to undo a placing, delete its line.

**KIND** for remove: `tree` (cacti and cypresses too), `rock`, `car`, and of the towns' dressing `lamp pole mailbox bin bench hydrant sign shed washing
veg flowers table shrub fence` (picket, rail, board) `hedge path drive paving soil`. `all` is all of these and the bushes. A fence or a path is made of short pieces, each with its own middle.
A pole takes the wires that end at it. Houses, roads, water, ground, grass and airfields cannot be removed.

**place** `tree pine|leafy|autumn|cypress|cactus`, `rock`, `car sedan|pickup`, `lamp`, `mailbox`, `bin`, `bench`, `hydrant`, `sign`, `shed`, `table`, `shrub`, then X Y and in any order:

| Option | For | Default |
|---|---|---|
| `size S` (0.5 to 2) | tree, rock | 1 |
| `turn D` | car and the dressing | 0 |
| `paint N` (0 to the number of paints less 1) | car | 0 |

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

`examples/editcheck`, wrapped by `tools/edits.sh`:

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

The console commands (`place`, `remove`, `undo`, `save`), the pointer, houses and furniture, fences to place, ground and roads.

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
