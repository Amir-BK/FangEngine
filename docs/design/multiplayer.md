# Multiplayer: one island, a server, a world that remembers

Several players on the same island, on a server that owns the truth: who stands where, which zombie is alive, which door is broken, what is left in a
cupboard. It keeps running, and what players did to the world is still there tomorrow. The server and its simulation are **plain Rattle**
(`.rt`, proved), run on Linux in a container, and are reached by the browser build and the Windows exe.

**State: slices 1a, 1b, 2, 3 and 4 are built.** Players walk about on one island together, from a browser and from Windows, on a proved server that walks every figure itself. They open and shut doors, and the server remembers
them and the players when it is started again. What lies in the houses can be taken into a bag, once, and dropped for others; and where nobody has been for a while all is as it was. The zombies of the island are the server's, the same for everybody: they notice, choose somebody and come. Real fights are slice 5; until then a zombie that gets hold of somebody sends them back to a landing place, and one punch kills it ([the stand-in](#the-stand-in-until-slice-5)). Nothing else can be done with things yet. Slice 2 is on staging since 24 December 2026, slice 3 since the 25th; slice 4 is not. A spike (`probes/server/`) came first.

**Added after the owner had played it with a second player** (24 December 2026, protocol 3): everybody is seen in the clothes that they chose themselves; the launcher lists servers and takes a server's password; the
server's owner has a [console](../../world/worldserver/README.md#the-console); and a server on one's own machine appears in the list by itself. Protocol 4 (slice 3a) came the same day, before 3 was on staging, and so did 5 (slice 3b).

## What the owner asked for

A server and multiplayer; the world keeps what players do to it, with barricades and destroyed buildings to come; loot and zombies that come back, by simple timed resets for now;
a thought for where players appear and for basic measures against cheating; existing Rust solutions may be adapted; a Linux container on the staging server. And (2026-12-24): **the server and the server-side
simulation in real `.rt` Rattle.**

## What this design proposes

| Question | Answer |
|---|---|
| Who is right | The server. A client sends what its player presses, never where they are, what they hit or what they have |
| Language | All that only the server decides is plain `.rt` with contracts. The Rust dialect (`#![dialect(Rust)]`) does not count as that |
| **What stays `.rs`** (the owner agreed, 24 December 2026) | The world generator and its geometry (`worldgen`, chunks, walls, the figure's walking, what stops it, what blocks a view). Client and server must have the same wall in the same place, and the clients are built by `rustc` |
| How clients share `.rt` rules | A tool strips the contracts and writes a `.rs` file, as `shaders.sh` writes `spv.rs`. Never edited by hand |
| What ships | Only the binary of the proved Bazel build. Never `rattle build --unproved` (why: "Plain Rattle") |
| Transport | WebSocket. A browser has nothing else that is simple, and the Caddy on the server already does its TLS |
| What is saved | The seed, and what differs from it. One whole file, replaced in one go |

**Modes** (the owner, 24 December 2026): a server is started as Survival Arcade or Hardcore Survival, `--mode`; it says so in `options` and the list shows it. Slices 4 and 5 must ask the mode ([modes.md](modes.md)) who is sent, how
fast zombies are and what a kill gives; battle royale is planned there and comes after slice 5.

**Defaults, until the owner says otherwise:** co-op without player damage; up to 16 players, 32 at most; no accounts; an invite word on staging; foot only at
first; single player stays as it is until the last slice.

## What the spike showed

`probes/server`: a WebSocket server in plain Rattle, 400 lines with its handshake (SHA-1, base64), and 54 lines of invariants and proofs. Measured 2026-12-24.

- **The door is total.** For every string of bytes a client can send, the frame reader answers and never crashes: proved, no axioms. Proof and optimised build: 83 s from a workspace
  that had `std` built, 1 to 3 s for a check after an edit. That is a server with no world behind it.
- **It runs.** 248 KB, static, in an empty container (`FROM scratch`): 2.75 MB of memory, 0.1% of a core at 20 ticks a second. Two Node clients saw each other; one that asked for 128 times the
  speed walked like the other; 300 connections of random bytes changed nothing.
- **Plain Rattle can stand on our world.** `walk`, a `.rt` program that calls `worldlib`, walks a figure for ten seconds with the walls and trunks of the start town. Proof of it all, the world included, and the
  optimised build: 66 s, 2.7 MB. It ends on the same bits as the same steps built by `rustc`, which is what a client's own walking needs.
- **Floats are the price of proofs.** One ten-line function (a walker pushed out of a trunk), three ways:

  | Numbers | Open goals | |
  |---|---|---|
  | `f64` | 14, one for every operation | each asks for a proof that the result is no NaN; some are false as they stand (infinity less infinity) |
  | `MaybeNan<f64>` | 0 | nothing to prove, and nothing is said about the answer |
  | whole numbers | 2, both signed divisions; 0 after dividing without the sign | needs bounds on what goes in |

- **Stripping works.** `examples/rules` without its contracts builds with `rustc` and prints the same text as the proved binary; the spike's own files and the `MaybeNan` version build too. The tool that did it is 90 lines
  and has seen about 700 lines of Rattle: it must refuse what it does not know.
- **Today's chunk store holds one player.** `World::slot_of` is a ring. Two players a ring apart (390 m) take each other's slots: 98 chunks built again each tick, 84 ms. That comes first.
- **A player is cheap otherwise.** 7 x 7 chunks: 25 to 40 ms to build from nothing on the owner's PC, about 0.3 MB of what stops a walker, about 10 MB of meshes that a server
  throws away. The world itself takes 3.9 s to start and about 56 MB. Staging has one slower core and 1 GB, shared with other services: measure there before trusting these.

## What slices 1a and 1b showed

Measured 2026-12-24 on the owner's PC. Staging is slower and still not measured.

| Chunks for many (`World::for_many`, `worldlib/src/manyeyes.rs`), 9 x 9 chunks a player, no pictures | |
|---|---|
| Memory of the process: nobody, 1, 2, 16, 32 players apart | 31, 32, 34, 50, 72 MiB |
| A tick with 32 players standing still, 2592 chunks | 0.06 ms |
| A chunk, two players walking 256 chunks apart, houses opened | about 0.7 ms (one of them alone 0.5 to 0.9) |
| Of that, meshes that a server throws away | at least a fifth. Not worth a second way of building yet |
| Two players at the island's ends | no chunk built twice, and round each the same walls, doors, heights and water as in the game's own store |

- **The game itself is as it was:** the same pictures and check texts to the byte, the same frame times. One camera still has its ring.
- **A server calls** `set_eyes`, `stream_many` and `prefetch_house_many` every step. The last one also forgets the plans of houses that nobody is near.
- **Grows without end:** `World::log` and `house_log`, by an entry or more for each change of the edits. Slice 3 has to trim them, since every barricade is such a change. The generator's `levels` gets an entry for each
  house that an edit places. (Read in the code, not measured. So is that an island of 24 km, the largest, may be too much for the 256 places of the organic towns' cache; ours has 10 km and 84 towns.)
- **The network layer** is 1,110 lines of plain Rattle in `gate` and `wire`, with 300 of specs and proofs; proof and build of the whole server take 15 s to 3 min. The prover refused thirteen of thirteen planted bugs. A step costs 0.2 to 0.4 ms with
  a minute of random bytes on 8 lines at a time (10 MB), and nobody waited half a second for a report.
- **What the prover did not find,** clients did: reports that stopped while news of others kept coming, and a line that could keep its place with pings alone. Proofs hold what they are asked, so `tools/check-server.sh` stays.

## What slice 2 showed

Measured 2026-12-24, on the owner's PC where nothing else is said. How to join and how it behaves is in [the server's README](../../world/worldserver/README.md).

| | |
|---|---|
| 32 players walking for a minute, the server in an empty container with 256 MB and one core | 1.1 ms a step on average, 21 ms at worst, of 33; 91 MB; 10 KB a second to each |
| The same on the staging machine, one core shared with three other containers | 1.4 ms on average; 82 ms at worst, a step that was caught up; 88 MB; nobody waited longer than 88 ms for a report |
| Two browsers and the Windows exe on staging, over the internet, through Caddy and `wss` | no correction; 1 input unanswered in the middle, 4 at most |
| Eight scripted players, 100 ms each way and 40 more or less: answers that found a figure elsewhere than its client had it | 0 of 1,837 |
| Others are drawn | as they were 0.33 s ago; with no line between, 0.09 s; within 10 cm of their own way in 999 of 1000 looks |
| Two real browsers in one house | each draws the other within 5 cm of where that one stands |
| Through a door, up a step, through water, on four builds (Rattle, `rustc`, Windows, browser) | the same bits after every step |
| Three inputs sent for every step | no farther than an honest player |

- **Walking needs no correction at all** as long as nothing stands in the way that only the server knows. That is because client and server run the same code on the same bits. It will not stay at 0 with zombies and with doors that others shut.
- **A world's stamp instead of a version.** The client says a hash of the walls and heights at chosen places and of the island's whole plan, and one whose world differs is refused. Nobody has to remember to count a number up.
- **The game's frames are not the clock.** The game evens its frame times out, and their sum ran some percent ahead of the time. So a page sent its inputs too soon, they queued at the server, and the player's delay grew by up to a third of
  a second. `netplay/src/clock.rs` keeps the steps to the real time. The scripted players had not shown it, since they had no such frames; one of them has now.
- **A server that is started again** while people play is no harm yet: the games find back by themselves within some seconds, as new players near one another. With slice 3 they will be where they were.
- **The checks were tried** with five planted bugs (inputs not walked again, a correction not taken, a wrong direction sent, others drawn without a delay, the clock left out), and found each.
- **Not tried:** players far from the server or on a poor line, other than scripted ones; more than two pages at once; any browser but Chrome. No check of the repository has a certificate, so `wss` is tried only on staging, by hand.
- **Left for later on purpose:** no cars, boats or aircraft online (cars and bicycles have come since: [vehicles.md](vehicles.md), V4); F8 reports of a session online have no tape to replay; a page on itch.io has no server beside it.

## What slice 3a showed

Measured 2026-12-24 on the owner's PC, while other checks ran.

| | |
|---|---|
| Killed (`SIGKILL`) while it saved, a hundred times, on ten worlds | every time a whole world with every player. 94 of the kills came between the writing and the new name |
| 512 players with the longest names and 5,000 doors | 242 KB, 0.3 ms to put together, 0.4 ms to read |
| Doors opened and shut by eight scripted players, 100 ms each way and 40 more or less | no correction, neither for the one who opens it nor for those who watch |
| Two browsers in a house, the server started again | the same players, within 5 cm of where they stood, and the doors as they were |
| 32 players walking for a minute with doors that work, in the container | 0.7 to 1.1 ms a step on average, as without them; 92 MB |

- **The order in the step does it.** First every player walks, then the doors are worked, then comes the report, then the news of the doors. A client that hears of a door walks its unanswered inputs again, and so arrives where the server does. The
  design had expected a correction for whoever walks through at that moment.
- **Nobody is shut in a door**, and no door moves for somebody who cannot reach it. A walker stands in a doorway and asks for it to be shut; all eight ask for doors behind walls and far away. Both checks were tried with the rule taken
  out of the server, and both fail then.
- **`--check` looks at a file**, and does not ask a running server for its health, as was planned. The console and the list of servers do that.
- **More than twelve inputs at once cost a correction**, since the server lets the oldest go. Two runs of the two-browser check on a very busy PC had one, with 16 and 18 inputs unanswered and nobody at a door. What stood still then
  is not known; the check now has the pages log their own pauses. Both protocols, twice each in turn on the same busy PC: 3 to 5 unanswered 19 of 20 times, 6 at most, no pause, no correction.
- **Not tried:** a full disk, and a machine that loses its power.

## Plain Rattle

**An unproved `.rt` program is less safe than a `.rs` one.** In the dialect a bad index or an overflow aborts. In plain Rattle nothing is checked at run time, because the proof is the
check. So a server built with `--unproved` could be made to read and write out of bounds from the network. The build script of the server has no such option.

How each kind of number is written:

- **What is counted is a whole number with a contract:** health, stacks, rounds, a door's points, planks, ids, ticks, timers in milliseconds.
- **What only steers is `MaybeNan<f64>`:** which way a zombie turns, how far a bullet's ray goes. Code ported from `worldlib` keeps its arithmetic. A NaN must never get further than one step: what is stored goes
  through a function that puts a NaN or a place off the map back to the last good one.

What we ask the prover for, beyond memory safety:

| Crate | Promise |
|---|---|
| `gate` | Any bytes: an answer, never a crash |
| `wire` | `read (write m)` is `m`; anything else is refused |
| `areas` | `read (write save)` is the save; a damaged file is an error, not a crash and not half a world |
| `gamerules` | Things that move between bag, ground, cupboard and body are as many after as before: no duplication |
| `gamerules` | Health and door points stay in range; what is broken stays broken until something mends or resets it |
| `areas` | A reset never touches an area with a player near, nor what a player built |
| `gamerules` | In n ticks a client gets at most n + 3 steps, whatever it sends |

What a proof does not say: that the rules are fun, that a port is faithful (the golden comparisons do that), or that the server never stops. `sim` asks the generator, so it cannot be total; its functions can still have
an `ensures`, which holds whenever they return (checked: `probes/server/promise`). **A panic ends the process**, for everybody, with no destructors. The
crates above are total and cannot panic. The generator is dialect code and may. Hence the restart policy and the save every 30 s below.

### Crates

All in `world/`, since they use the world. About a thousand lines each at most: a build proves a changed crate as a whole.

| Crate | Total | For clients too | What |
|---|---|---|---|
| `gate` | yes | no | WebSocket, handshake, limits of one connection |
| `wire` | yes | stripped | every message, both ways |
| `gamerules` | yes | stripped | begun with the inventory ([inventory.md](inventory.md)); then needs, items, bag, weapons, doors, barricades. Takes over from the crate `survival` file by file |
| `areas` | yes | no | what differs from the seed, resets, the save's format |
| `sim` | no: it asks the generator | in the last slice | players, zombies, fights, loot, night: one step for many players |
| `worldserver` | no: it does IO | no | the program: sockets, clock, files |

`gate`, `wire` and a first `worldserver` are there, with their messages and limits in [their README](../../world/worldserver/README.md).

Tools: `tools/strip.sh` (writes the `.rs` files, to `world/NAME_rs`; `check-all.sh` fails when one is out of date or when the compilers' answers differ) and `tools/build-server.sh` (the proved build, to `build/worldserver`).

## Netcode

One thread, one loop, no async runtime: at most 32 sockets.

- **30 steps a second**, always the same length. ZombieGame's fixed loop: a late step is caught up, at most five.
- **Inputs:** one a step, numbered: keys, the direction of the view, and actions by name ("take 3 from what is open"). The client repeats nothing; the socket is reliable.
- **Own figure at once.** The client walks its own figure with the same code and the same step, keeps the inputs the server has not answered, and when an answer differs it starts from the server's place and
  walks them again. Small differences are eased away over 0.1 s.
- **Everybody else a moment ago.** 15 snapshots a second; zombies and other players are drawn between two of them, 100 ms in the past and as much more as the line is uneven.
- **Only what is near.** Zombies and things within 3 chunks, players within 1 km. A snapshot holds what changed since the last one sent, which is simple because the socket loses nothing. A zombie is about 12 bytes.
- **A slow client** gets no new snapshot while the last is still unsent. One that is 256 KB or 10 s behind is let go.
- **Shots** are decided by the server, along the client's direction from where the server has the player. Zombies are put back to where that player saw them; how far at most is for slice 5 (200 ms, as first planned here, is too little: [below](#for-slice-5-what-the-player-saw)).
- **The same world, or none.** The first message has the protocol's and the generator's version. A client of another version is told to reload.

The seams in the client exist: `Onslaught::prepare_figures` draws a list of `Figure`, whoever fills it, and screen and sound read `Survival::events`. Online, both come from the socket.

**Ways in.** Browser: `web/net.mjs` and a wasm import beside `gpu`. Windows: the WebSocket of WinHTTP, part of Windows, TLS included, bound like XInput. Linux: plain, to the same machine, for the checks.

**What we adapt.** Less than hoped: `renet` and `netcode` are about UDP, encryption and reliability, which TCP and Caddy give us here. `tungstenite` (MIT or Apache-2.0) is the reference for the corners of
WebSocket: control frames, close codes. From ZombieGame: `input-queue.js` (inputs, credits), `fixed-loop.js`, `save-store.js`, `roster.js`, the population's `killed, killedAt`. SHA-256 from RustCrypto's `sha2`, if its licence allows.
UDP for the native clients is a later choice, behind `gate`.

## What the world remembers

**An area is one chunk** (30 m), and it is the unit of three things: what is saved, what a client is sent when it comes near, and what is reset. A house belongs to the area of its lot's middle. An area nobody has
touched has no record.

| In an area's record | Named by | Today |
|---|---|---|
| Doors: open, points left, planks | lot and number | `World::doors` |
| Windows and walls: points left, planks | lot and number | new, the same record as a door |
| A building gone | lot | `remove house` in an edit file: only touched chunks are built again |
| What players built | id, kind, place, points, who, when | new |
| Taken from cupboards | lot, piece, how many | `Loot::gone` |
| Lying on the ground, and bodies with what they hold | id, place | `Loot::ground`, `stored` |
| Residents killed, and when | the resident's number | new (`areas::graves`) |
| `round`: how often its loot was filled again | number | new |

Beside them: players, vehicles, the clock, the weather's dice, the next id.

**Barricades and broken walls are one mechanism:** a part of a building has points and planks, and everything that hurts a part goes through one function. A door is the first part; windows and walls follow. A building whose
walls are mostly gone becomes "gone" and leaves rubble. The last step needs geometry for a hole in a wall and for rubble, which is the generator's and the client's work, not the server's.

### Saving

- The whole state every 30 s and at the end (`SIGTERM`, by `std::signal::Signals`, which must be made before any thread is started): written to a new file, `fsync`, renamed over the old one, which is kept as `.prev`; a copy each hour, 24 of them. Writing is on a second thread, putting the bytes together is not.
- **No journal.** A crash loses at most 30 s, for everything alike: a thing cannot be both in the bag and back in the cupboard.
- The file has a format, the generator's version, a length and a checksum. If it cannot be read the server takes `.prev`, and says so. If neither can, it stops. It never starts an empty world over a save.
- **The generator becomes a promise.** Records name houses by their lots. A change that moves lots makes them meaningless. The world's stamp says so by itself, without a version to count up: under another one areas start over and players keep their bags. On staging that is fine. On a
  production server it is a new season, announced. Whoever uploads runs `--check` on a copy of the save first, and tells the owner what would start over.

### Resets (for now)

By real time, a table in `areas`, only where no player is within 5 chunks (150 m) and never where a player has built:

| What | Comes back after |
|---|---|
| Loot | 45 min since something was last taken there; `round` goes up, so it is other loot |
| Zombies | 20 min after the last of their chunk was killed the first third, 10 and 20 min later the others |
| Doors, windows | 2 h |
| Dropped things | gone after 30 min; a dead player's body after 60 |
| Cars | 2 h after they were last used, back where they stood |
| Buildings that are gone | 24 h |
| Barricades | wear off if nobody has been near for 3 days |

With nobody on, the simulation and the island's clock stand still. These times go on.

## Players

- **Who one is.** The server gives a new player a random 128-bit key, which the client keeps (`localStorage`, the settings file). The server keeps its SHA-256. No password, no e-mail. Another device is another player.
- **First arrival.** With others on: 60 to 150 m from a living player of your choice, since on 245 km² nobody would ever meet. Alone: at the edge of a village by the coast. The spot is dry, open, not in a building, not in sight of a zombie within 40 m; the
  chunks are built before the player is let in. Nothing bites for 10 s, or until they attack.
- **Death** is a new life with a tin, a bottle and a bat, 300 to 800 m from the body and out of its sight. The bag stays with the body for 60 min.
- **Leaving.** The figure stands there for 15 s, then is saved. Coming back within that takes it over again, from the newest connection only.
- Beds and a claimed house to wake up in: later, with building.

## Cheating

The rule is that a client can only ask. What follows from it, and what does not:

| Attempt | Answer |
|---|---|
| Speed, flying, walking through walls | The server walks the figure. One input a step, at most 3 saved up |
| Taking from afar, through a wall, too fast | Reach, a clear line and the time a search takes are checked again on the server |
| Endless ammunition, faster shots, no spread | Rounds, cooldown and spread are the server's |
| Duplicating | One function moves things, and it is proved to keep the count |
| **Knowing all loot from the seed** | A client has the seed and the generator, and today loot is a function of both. The server mixes in a secret of its own and `round`, and says what is in a cupboard when it is opened. The same for residents |
| Seeing through walls | Only within 3 chunks: more is never sent |
| Aiming by machine | Not stopped. Shots and hits are logged |
| Console words (`give`, `tp`, `heal`, `night`) | Not there online, but for keys on the server's list |
| Flooding | Limits on message size and number, on half-open connections (10 s), on connections of one address (Caddy tells which; the port is open to this machine only) |
| Hash flooding | Maps with keys from outside use `RandomState`: Rattle's `HashMap::new()` has a fixed seed. Or a `BTreeMap` |

## Running it

- A `FROM scratch` image with the one file (`world/worldserver/Dockerfile`, tried by `tools/check-container.sh`). `--memory 256m`, restarts by itself, listens on `127.0.0.1:3020`. A volume holds the saves (`-v fang-world:/world`, `--save /world/world`), and `docker stop` ends it by `SIGTERM`,
  so that it saves first.
- Caddy (its live file, which has more in it than the copy in ZombieGame's repository) gets one route, `/FangSurvival/ws`, before the catch-all, like `@hordes_coop`.
- Page and server go up together, since their versions must agree. **Only when the owner asks**, each time, as for the browser build.
- A line a minute: players, zombies, areas with a record, mean and worst step, bytes out. A step over 33 ms is logged with what took it.

## Slices

Each ends with a check that runs without a window. From slice 2 on a check has scripted clients, with 100 ms of delay and jitter as well.

| | Slice | Done when |
|---|---|---|
| 1a (done) | **Chunks for many** (`.rs`). `World` keeps chunks for several eyes: found by place, let go when far from all; built without keeping meshes for a server | players at both ends of the island build nothing twice; the default pictures and all checks unchanged |
| 1b (done) | **`strip`, `gate`, `wire`** from the spike, with SHA-256 and the version check | proved; stripped files equal in all compilers; random bytes for a minute |
| 2 (done) | **Walk together.** `worldserver`, players, prediction, others drawn as figures, browser and Windows ways in, the key, arrival | two browsers walk through one house; a cheating client gets nowhere. First version for staging |
| 3a (done) | **A world that remembers.** `areas`, saving, `SIGTERM`, `--check`; players keep their place, doors work and stay as they were left | stop it, start it: the same world. Killed while saving, a hundred times: always a whole one |
| 3b (done) | **Loot for many.** A bag that the server keeps, things taken from houses and cupboards | two players at one cupboard: one of them has the thing, the other sees it gone; the count is proved |
| 3c (done) | **On the ground, and again.** Dropped things, and the resets of the table above | nothing comes back near a player; after its time the loot is there again, and other loot |
| 4 (done) | **Zombies for many.** Residents by area, senses and minds with several players to choose from | 16 scripted players in 16 places within a step's time on one core |
| 5 | **Fights, needs, death.** The crate `survival` becomes `gamerules`; the night's pack comes for groups | the golden comparisons still pass; a scripted life with two players |
| 6 | **Barricades, breaking, and Voxel Build Mode.** Parts with points and planks; holes and rubble; the cubes, where the server's mode has them ([modes.md](modes.md)). The cubes are a good first test of a world that changes and is kept (the owner, 25 December 2026) | the same house, and the same wall of cubes, for a client that watched, one that came later, and after the server was stopped and started |
| 7 | **Cars and boats**, the driver's own at once | |
| 8 | **One simulation.** `sim` stripped for the clients: single player is a server of one in the same process, and the old `survive_*.rs` go | single player's checks pass on it |

### Slice 3, cut in three

Looked up in the code on 24 December 2026, before any of it was written:

- **Doors that work are another world.** `walker::dress` has `doors.worked` off; on, the houses have other cuts and hollow furniture (`HouseWalk::new`). So the world's stamp changes, all four builds with it, and page and server go up
  together. It is a protocol of its own (4), not a part of 3.
- **A door is an input of the step.** Whether it is shut decides where a figure ends, and both ends must agree on when it was. The server works a door between two of its steps and says after which; the client has it from then on. A player who
  walks through at that moment is corrected once: `check-together.sh` has to say how often and how far. One's own door is not guessed ahead at first.
- **A door is named** by its lot (the bits of its two numbers) and its number in the house, as `DoorRecord` has it. Never by `DoorAt`, which is good only until the chunk is built again.
- **`areas` has the book, `World::doors` a copy** that the walls are made from. What counts (points, planks) is a whole number in `areas`.
- **No survival runs online yet** (`Game::update_horde` returns at once), so there is no bag, no list of pockets and nothing that E does. 3a needs only the door in front of one (`find_door`); 3b brings the bag and its windows, with zombies,
  hunger and blows left out until slices 4 and 5.
- **Loot goes over the line as one number a house.** `lay_house` makes all that lies in a house from a seed, and only `Survival::house_loot_seed` makes that seed. Online the server says it, for houses within 3 chunks: a hash of a secret of its own, the
  lot and `round`. Then come only the things taken and the fronts that stand open. Nobody can know a house's loot from afar, and a reset is a `round` more. The server lays the same house to know what thing it is and where; the sizes that takes
  (`item_meshes`) are made without a screen.
- **`Signals::wait` blocks.** It needs a thread of its own that tells the loop, and has to be made before any other thread.
- The keeper's password and who was sent off are saved from 3a on, too.

### Slice 3b: loot for many

Written on 24 December 2026, before any of it. The aim is small: E opens a cupboard and takes a thing, everybody sees it open and the thing gone, and what was taken is in one bag and nowhere else, also after a restart. Not in it: dropping things
(3c), eating, wearing and holding them (with hunger and blows, slices 4 and 5), bodies and crates.

- **A house has marks.** What is not as the seed has it is a list of (id, count) per house. A thing's id is `Thing::id`, its count how many were taken; a front's id is its `piece_key` with bit 62, its count 1 while it stands open. So one
  message says a change (`Tell::Mark`), and one says a house (`Tell::House`: its seed and all its marks, in place of what the client had).
- **A client asks for a house** (`Ask::House`, its lot) when it has its rooms round the player, at most two a step. The server answers for a lot within 3 chunks of the figure and is silent for others. It keeps nothing about who asked: a change
  goes to everybody within the reach that doors have (14 chunks), and a client lets go of what it has not asked for. A client forgets a house long before it is that far away, so it misses nothing.
- **The seed** is the first four bytes of SHA-256 over a secret of the world (16 random bytes, in the save), the lot and `round`.
- **E is a wish** (`Ask::Take` with the id; for a front whether it is to be open), worked between steps like a door, with the same four that wait and the same six steps from one to the next. The server lays the house as the client does (`lay_house`), so it knows
  what the thing is and where. It asks: is it there and not taken, is its piece open, is it within reach with nothing between (the client's rule and 25 units more).
- **The bag is the server's.** After a change the player hears all of it (`Tell::Bag`, 20 pockets at most). `Ask::Move` moves a stack. The client guesses nothing ahead.
- **Proved in `areas`:** for `add`, what is in the bag of an item afterwards is what was there and what it answers, of every other item what was there; no pocket holds more than its item's stack; `move_slot` changes no item's count. Of a
  house's marks: a thing is marked with what was marked and what went into the bag, never more than there was. The save is format 2 with bags, secret, houses; a file of format 1 is still read, by the reader there is now, which stays as it is (nobody has a bag then).
- **Another number for the tables.** Client and server must roll the same things, or an apple is a can. But the save compares `walker::stamp`, and with the tables in it every change of one would forget doors and places. So the walls' stamp stays as it is for the save,
  and what Hello and Here say is that number mixed with a sum over the rolls, the stack sizes and the laid houses of a few seeds (`rules`). The save keeps the sum it was made with: under another one the houses' marks are dropped, bags stay.
- **The four builds lay a house alike**, although `spots::lay` goes by f32 sines and the bounds of meshes: 14,190 things in 226 houses, 3,704 of them behind fronts, the same in Rattle's build and `rustc`'s for Linux, Windows and the browser, places to the last bit
  (`stepcheck`, 24 December 2026). Laying one takes 0.9 ms, so the server keeps the last few.
- **The stack size comes from `item.rs`**, which nothing proves: what is proved of the bag holds for any size, 0 too.
- **One set of rules for what E would do.** `survive_loot.rs` has it inside `Survival`. What asks only for the houses (keeping, fronts, the search for the target, drawing) moves into `shelves.rs` with the `Seeker` of doors, and both games use it. Single player
  must not change by a bit: `check-survival`, the tapes and `check-frames` say so.
- **Bags of the window.** I opens the pockets (the window of single player, without what one cannot do yet), and what E would take is said as there.

### Slice 3c: on the ground, and again

Written on 25 December 2026, before any of it. X in the bag's window drops a stack, everybody sees it lie there, E picks it up; and houses, doors and dropped things become as they were when nobody has been near for long enough. Of the table under
"Resets" the rows of zombies, cars, buildings, barricades and bodies wait for their slices. Protocol 6, save format 3. The world's stamp and `rules` stay as they are within a slice, for nothing in it needs another island. A change of the island itself (a new town, other clearings) brings a new stamp, and that is as it should be:
players and bags stay, everybody arrives anew, and doors, houses, what lies on the ground and the dead start over. So no code, check or document names a stamp's number.

- **The rule for a reset: it touches only what no client can still hold.** A client lets go of a house 2 chunks from it, and a reset keeps 5 chunks from everybody, so a house needs no news: whoever comes back asks again and is told another seed.
  A door is different: a client holds what it was told of a door until its next Welcome. So all who are on are told of a door that is as it was made again, wherever they are, and then the server forgets its record. The book of doors shrinks that way.
- **One gate for all three** (`areas`, `resets.rt`): `is_due` is true exactly if `touched + after <= now` and no eye is within 5 chunks both ways. Eyes are the chunks of all figures on the island, also of those that only stand on. The times are arguments, their values constants beside it.
- **A house that is full again** keeps its record: no marks, `round` one more. One without marks is not filled again. What was only left open is shut by it, too.
- **Little at a time.** Each step looks at 64 records of each kind, from where the last one stopped, and changes 8 of each at most. After a night without the server everything is due at once.
- **A thing on the ground** is a record: id, item, count, place (256ths of a unit from the corner, as other figures), chunk, when. It lies beside the feet, each a little way round from the one before, where a figure could stand and with nothing between; else at the feet.
  Not while swimming: then nothing happens. At most 4096 in all and 64 in a chunk; what does not go there stays in the bag. The next id is one more than the highest in the save.
- **What a client has is what lies within 8 chunks of the middle that its news go by** (`Guest::knows`, which moves on after 4), no more and no less: when the middle moves it is told of what is new in there, and that what is out of it is gone. So it needs no rule of its own and
  keeps no ghosts.
- **The messages.** `Ask::Drop { from }` (10) and `Ask::Pick { id }` (11) are wishes like Take. `Tell::Lies { id, item, count, x, y, z }` (13) says how a thing lies from now on; with a count of 0 it is gone.
- **Proved in `areas`** (`ground.rt`): with `put` and `pick`, what is in the bag and on the ground together is of every item as much as before; if they say that nothing was done, nothing was. `resets.rt`: nothing changes near an eye or before its time; what goes is that one record.
- **The save** is format 3: the body of format 2, then the things on the ground. Files of formats 2 and 1 are still read (staging has one of format 2).
- **`--sooner N`** makes everything come back N times sooner, for the checks and for trying it out.
- **How it is checked** (`check-together.sh`): two reach for one thing at the same moment and one has it; 24 stacks go down and up again and the bags hold what they held; the thing lies there after a restart. On a server 540 times sooner one player stands in a house for longer than all three times
  and nothing comes back. Another, on the same line all the while, goes 12 chunks off and knows neither the thing nor the house any more, hears of the thing again on its way back, and of the doors and the thing when the first has gone; in the house it then finds another seed and no marks, as one who joins does.
  `check-online.mjs` has two real browsers drop and pick up by keys.
- **From a ladder** a thing falls to the foot, as in the game for one, and a swimmer lets go of nothing: `check-step.sh` looks at both at every step of its tours.
- **Not tried:** the limits of 64 in a chunk and 4096 in all (proved of `put`, but no client has run into them).

### Protocol 7: the grid inventory

Slices 3b and 3c above are as they were built with pockets. Since 25 December 2026 the server has the grid inventory ([inventory.md](inventory.md), "As built: online"): protocol 7, save format 4, `areas/carry.rt` in place of
`bag.rt`, and `gamerules` under both ends. The messages and the file are in [worldserver/README.md](../../world/worldserver/README.md); formats 3, 2 and 1 are still read. The sum `rules` changed with the item tables, so the marks of
the houses in a save from before are dropped once.
The clients show and change it in the inventory window of single player ([inventory.md](inventory.md), "As built: the window online"); protocol, save and server are as they were for that.

### Slice 4: zombies for many

Written on 25 December 2026, and brought up to date the same day when it was built. Every zombie on the island is the server's: all players see the same ones at the same places, a zombie chooses between several players, and the killed come back by the table under "Resets". Protocol 8, save
format 5 (it was built as 7 and 4 beside the grid inventory, which has those numbers). Fights, wounds, needs and death stay in slice 5. In three steps, each with its check: **4a** residents that stand and stroll are told and drawn; **4b** senses, minds and the choice of a player, with the mode's speeds; **4c** the killed, their return and the save.

- **What it costs, measured before it was written** (16 towns far apart, everybody within 3 chunks of 16 players in the world at once, one core of the owner's PC; `manycheck horde 16`): 1,689 residents in 784 chunks, 1,586 of them in the world. A step of one that strolls takes 2.2 us, of one that is after somebody and goes
  round houses 5.8 us, a line of sight 1.3 to 4.5 us, planning a chunk 11 us. If all of them strolled that is 3.5 ms a step, of 33. So there is no cheap kind of zombie for the distance and no limit for each player, only one for the whole island (2,048).
- **They make way.** Whoever walks into a zombie pushes it along, whatever it does and whomever it is after, as in single player (`Herd::makes_way`). At first only those that were after somebody kept off, so one could stand inside a zombie that had not noticed anybody, or
  that drew back for a lunge, and it jumped up to 1 m aside when it went on. `check-horde`'s lane `meet` compares both places in the same step of the server, in every report.
- **Where the line runs between `.rt` and `.rs`.** Whatever is a rule is plain Rattle and proved, whatever asks for walls, doors or ways is worldlib's, which single player has too. A number that decides something never comes out of worldlib: it answers "seen or not", "so far came it".

| Plain Rattle | `worldlib::horde` (`.rs`) |
|---|---|
| `minds` (new, total): whom one is after, what it does and for how long, what it hears and from how far it sees, when it gives up | who lives in a chunk, by the plan of single player |
| `areas`: who is dead, when they come back, the save | where one stands when it comes into the world, in its house or before it |
| `wire`: the message | whether a line of sight is free |
| `worldserver`: who is awake, the order of a step, who is told what | one step on foot: the way through doors, walls, water, the others that push |

- **A resident is there once or not at all.** Its number is its chunk and its place in it. A chunk is planned when somebody is within 3 chunks of it, and its residents come into the world where nobody can see that happen (single player's rule: never within 9 m, within 57 m only out of sight), or around somebody who has only just arrived. One that is more than 4
  chunks from everybody is gone from the world, and is at home when somebody comes again. So a place needs no record unless somebody was killed there, and where a zombie stood is not saved.
- **Who lives where is secret.** The plan has a number mixed in that is made from the world's secret, as the houses' loot has. Whoever knows the seed does not know the residents.
- **Whom it is after** (`minds::choice`): the nearest of those it sees; the one that it is after already counts as if the square of its distance were half, so two who walk side by side do not have it run to and fro. It looks five times a second. Out of sight it knows for 15 s where that one is, as in single player. Who arrived less than 10 s ago is not noticed.
- **Noises** are the steps of the figures (sneaking 25 units, walking 110, running 160, swimming 60) and the cry of one that has noticed somebody. A wall takes a third of them.
- **It is always day**, for there is no clock on the server yet. They see as far as by day. The weather that players see goes by the server's steps ([weather.md](weather.md), "As built: everywhere"); the zombies do not know of it yet.
- **Zombies are not in the way of a player's step.** Client and server walk a figure without them, so walking stays free of corrections. It is they who keep off, as in single player.
- **How fast they are** goes by the mode's `fast` (`mode.rs`), and so does who is among them: arcade has more ferals.
- **The message** (`Tell::Herd`, 15): the step, the middle chunk, and every zombie within 3 chunks of it, at every report, 15 a second, not to a line that is behind. A zombie is 13 bytes: number, place (eighths of a unit from the corner of what is told, the height in halves), direction, kind, state. 105 of them, the most round one place in the measurement, are 20 KB a second; a village
  has a fifth of that. It is told whole each time, so a report that was left out costs nothing. (Leaving out those that stand still would save about a third.)
- **The client** draws them a moment in the past, between two messages, with everything single player has for it: figures, poses, voices. A zombie that is not in a message any more is gone. An online game keeps single player's zombies for it (`worldlib::mob`): each takes its place, direction and state from the server's list, and its walking, its bones and its voice go on by single player's own code, so it moans, is heard walking and calls out when it catches sight of somebody. The server does not tell whom it is after, so its head stays with its body.
- **The dead** are a record each (`areas`, `graves.rt`): number, chunk, since when. A resident's number says which third it belongs to (`id % 8 % 3`), and that how long it is dead: 20, 30 or 40 minutes. When another one of its chunk is killed all the dead there wait anew. The gate is `is_due`, as for doors and loot, so none comes back with somebody
  within 5 chunks. At most 4,096 are remembered; one more that is killed is back when somebody comes there again. They are in the save, format 5; formats 1 to 4 are still read.
- **Killing them** is a player's fist, by the stand-in below, or a word of the keeper's, `clear NUMBER`: all within 60 m of that player, also a button in the console. The word came first, so that their return could be tried from end to end, and it stays.
- **A place is made before somebody stands in it.** 16 who came at once cost one step of 4.5 s, and one who came into a town 0.2 s, for `settle` made all chunks and rooms round them at once; that was so before there were zombies. Now a step makes 3 rooms at least and goes on while it has used less than 14 ms, and who comes stands still until its surroundings are
  there: up to 0.7 s for eight who arrive together by the landing, 5 to 6 s when 16 come back into 16 towns at once, 15 s at most. Until then it is told nothing of the island (`Player::is_ready`), or it would set out and be put back. That holds only once, at the arrival: a player on its way is never held.
- **And before somebody crosses a border.** Rooms are made in a circle of 3 chunks round an eye, but the step into the next chunk asks for a square: up to 6 chunks were made in that very step, 43 ms at the worst. Now whoever is within 9 m of a border is an eye in the chunk behind it, too (`Feet::chunks_soon`). The server's log counts chunks that were late all the same.
- **What it takes now** (`check-horde.sh`, 16 players in 16 towns on a server that is kept to one processor of the owner's PC, their arrival among it): 4.7 ms a step in the mean, of 33, the worst of 1,500 steps 18 ms (21 ms in another run), no chunk late, 116 MB of memory. (The check lets 1 step in 100 be longer than 33 ms, for the PC is shared, but no chunk be late.) Everybody has 15 reports a second, 12 KB a second each,
  with 55 zombies in the mean and 143 at most. In the container, 32 players near each other: 1.3 ms a step, 93 MB.
- **How it is checked** (`check-horde.sh`, five servers at once): two in one town are told the same of every zombie at every step; one goes for the player that is near, and for the other one when that player leaves; none appears within 9 m or in sight, none leaps, none stands in a wall; after a restart the same live there. With a
  server 60 times sooner the killed come back by thirds, none of them near the player who stayed, and the dead stay dead over a restart. Hardcore's walkers are slower than arcade's. Eighteen planted bugs were refused by the prover, and three in the unproved order of things were caught by this check. `check-online.mjs` has two browsers draw the same zombies. `check-saves.sh` gives the server saves of another island in all five formats: the players are there with their bags, and nothing else.
- **Not in it:** climbing ladders after somebody, beating at doors, the night's pack, the director's hordes. A shut door holds them; that they break it belongs to the blows of slice 5.

### The stand-in, until slice 5

Zombies that only stand before one are no danger, and nobody could do anything about them. Asked on 25 December 2026, the owner chose: "Build the stand-in". A zombie that catches you sends you back to a landing place, one punch kills it, and all of this is thrown away once the real fights of slice 5 are in.

- **Caught.** A zombie that is after somebody and near enough draws back, lunges and gets its breath, each as long and as far as in single player: a walker draws back for 14 steps and lunges for 9, so there is about 0.8 s to step away. Which way it lunges is settled when it begins to draw back. Only at the end of the lunge does it count, and only if the server finds
  the player within reach then, on the same floor, with nothing between their chests: a shut door, a wall or a floor protects.
- **Sent away.** The player is looked for a spot like one who arrives, stands there as soon as its surroundings are made, and is not noticed for 10 s. Everything that it wears and carries stays, in both modes. No wound, no death, nothing dropped. Every arrival now passes by a spot with a zombie within 30 m, or that near to where the player was caught: six of those by other players, then fourteen round the landing, each up to 6 m farther out than the one before. (One that comes into the world only because the player is there can still be 9 m off, as at any arrival.) The client hears why (`Tell::Moved`), shows a line, and takes
  the next report as a new place: nothing is eased or counted as put right. Inputs that were still on their way are walked at the new place, or not at all.
- **Wolves and boars** catch by the same rule (`FaunaSim::bites`): they stand and draw back for 24 steps, and only then does it count ([ecosystem.md](ecosystem.md)). Slice 5 takes that out, too.
- **A blow.** The left mouse button, as in single player, whatever is in the hands. The client only says in its input that it strikes, and draws and sounds its own blow at once. The server strikes at most once in 20 steps, never for one who swims or climbs, and kills one: the nearest within single player's reach (2.25 m, 60 degrees to either side), on the same floor and in sight. There is nothing in it that could
  meet a player. The killed is buried as by the keeper's word, so its return and the save are those of slice 4. It is told for two seconds as one that falls; how long it lies there is the client's business.
- **Others** see somebody strike by a count of two bits in the figure's state, so a report that is left out loses nothing.
- **No looking back in time.** The server strikes where the zombies are when the input comes, not where the player saw them. They come nearer, not away, so a blow that looked good mostly is. Slice 5 needs more: [what the player saw](#for-slice-5-what-the-player-saw).
- **Proved** (`minds::standin`): a blow of a zombie takes its whole time, whom it is for and which way does not change on the way, and nobody is caught except at the end of a lunge; from one blow of a player to the next go at least as many steps as were asked for. Reaches, times and lines of sight are worldlib's, out of single player's own tables.
- **How it is checked** (`check-horde.sh`, lane `fists`, `world/netwalk`'s `standin.rs`): one steps aside three times and is not caught, then stands still and wakes elsewhere with the same full pack; one is behind a shut door with a zombie outside that hears it, strikes, and nothing happens to either until the player is outside again; the same is asked of the world with a zombie 1 m off, the door shut and open; one strikes with
  its back to them; a blow in every input comes no more often than it may; two fight, both see the same ones fall in the same step, and those stay dead over a restart. Nine planted
  faults were each found by the lane as it was first (its door and its blows are judged a little otherwise since): a lunge through the door, a blow through it, a blow backwards, one in every step, a hold on whoever has stepped aside, the bag emptied, the dead not written down, nobody told of the
  jump, nor of one that falls.
- **What it costs:** nothing that can be measured. 16 players in 16 towns for 65 s took the server 150.6 thousand million instructions, and 151.7 before the stand-in; the difference is chance.

**What slice 5 takes out:** the files `world/minds/src/standin.rt`, `world/worldserver/src/standin.rt`, `world/worldlib/src/standin.rs` and `world/netwalk/src/standin.rs`, and what is left without them, which the compilers name:

| Where | What |
|---|---|
| `minds` | `pub mod standin`, and `due` in `specs/Lib.antt` |
| `worldserver`, `horde.rt` | `Zombie.blow`, `Horde.standin`, `strike`, `forget`, `known`, and in `act` the lines after "the stand-in"; in `told` those that fall |
| `worldserver`, `island.rt` | `Player`'s `fists`, `aim`, `moved` and `left` (with the lines in `arrive` that ask for it), `is_caught`, `strike`, `take_away`. (`refused`, `BY_OTHERS`, `WIDER` and `Horde::nearest`, an arrival away from zombies, can stay) |
| `worldserver`, `main.rt` | `tell_moved`, the option `--caught stay` (three lanes of `check-horde.sh`, `check-together.sh`, `server-parts.sh` and `check-container.sh` use it, whose players stand about for something else), the two upper bits of a figure's state in `others` |
| `wire` | `Tell::Moved` (16), if a death is told otherwise; the states 5 to 8 of a zombie; bit 8 of an input's `held` |
| `worldlib` | in `led.rs` `strikes`, `blows`, `taken`; in `shared.rs` the left button and `arms_at`; in `mob.rs` and `throng.rs` the states 5 to 8, `attacks`, `fell`, `swings`; in `survive_sounds.rs` their sounds |
| `netplay`, `worldvk` | `moved` and its line; the `blows` of `online.rs` |
| Checks | the lane `fists`, also in `check-all.sh`'s step `check-horde`; that a scripted player can step aside (`dodges` in `netwalk`), if the real blows need something else; the blow in `check-online.mjs` |

### For slice 5: what the player saw

Two things to settle before the protocol of slice 5 is fixed. Reckoned on 26 December 2026 from the numbers in the code; neither is built or tried. The questions come from the lessons "lag compensation" and "who shot first" of
[gamedev-superpowers](https://github.com/gamedev-superpowers/gamedev-superpowers).

**1. How far back a shot looks.** What a player shoots at was drawn at least 3 steps (100 ms) in the past (`company.rs`, `LEAST`), and on the line of our own checks, 100 ms each way, the server hears of it 200 ms later. That is 300 ms, and more with an uneven line
or inputs that wait their turn. With a limit of 200 ms the zombie stands 100 ms from where it was aimed at: about 0.3 m for a walker and 0.5 m for a feral, whose radius is 0.4 m. A good shot at a feral that runs across would miss.

- **The client says which step it was drawing**, with the input that shoots or strikes. `Ask::Step` has no place for it, and the server can only guess it from the delay.
- **The server believes it within bounds:** not later than its own step, not earlier than the one said before, and not further back than the limit.
- **The limit** is the longest delay we want to be fair to, there and back, plus how far in the past things are drawn. Proposed to begin with: 12 steps (400 ms). Against zombies a long one harms nobody. Where players hurt players ([modes.md](modes.md), R1) it means being
  hit behind cover, so there it is to be chosen again.
- **Check:** a zombie runs across, and a scripted player shoots at the middle of what it sees, with 0, 50 and 100 ms each way: nearly all hit. With 500 ms each way the limit holds. The log has how far back each shot looked.

**2. Stepping aside at the last moment.** The same 300 ms count against whoever steps aside: the lunge is seen late, and the step arrives late. In single player a blow lands as soon as the player is in reach, from `hit_delay` into the lunge on; the stand-in's counts only at the lunge's end. So at the earliest:

| | The blow lands, from the start of the wind-up | Of that left at 300 ms |
|---|---|---|
| Walker, police, soldier | 0.54 s | 0.24 s |
| Feral | 0.39 s | 0.09 s |
| Brute | 0.75 s | 0.45 s |

So with single player's times a feral that is near could hardly be dodged on such a line.

- **Proposed:** the server judges a blow by where the player was when *he* saw it land. It waits for the first input that was made with that step drawn, but no longer than the limit above, and then says whether it hit. The lunge is drawn at once all the same; only the wound comes later. Who says old steps on purpose gains nothing beyond the limit.
- **Check:** the scripted player steps aside so that it is just out of reach on its own screen when the blow lands, and once a little too late, with 0, 50 and 100 ms each way: the server's answer is the one the player saw. The lane `fists` has somebody who steps aside, but not at the last moment.

**Not measured, not tried.** What `sim` costs to prove: `hello.rt` needed 25 lines of invariants for 126 of code, and `survive_foes.rs` alone is 2,858 lines full of indices, so slices 4 and 5 may be cut in smaller
ones after the first file. A save on `docker stop`, where the server is process 1. The step's time on the staging machine.

Slice 8 is why `sim` asks the world through one narrow trait: until then there are two sets of zombie rules, and a change to one must be made in the other.

In slice 2 the walking is `Character::step` as it is, called from `.rt`. It is the one part of the simulation that is not plain Rattle at first. It moves into `sim` with slice 8.
