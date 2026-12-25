# The multiplayer server

Plain Rattle with contracts, proved, for Linux. The design is [docs/design/multiplayer.md](../../docs/design/multiplayer.md). It has the island that single player's survival has,
walks every player on it by the step the clients use, and tells each of them who is near. Doors and cupboards open and shut for everybody, what lies in the houses can be taken, once, and dropped for others, and the world is still as
it was left when the server is started again. Where nobody has been for a while the houses are full again and the doors shut. One wears clothes with pockets and carries things in a grid ([inventory.md](../../docs/design/inventory.md)). There is nothing else on it yet: no zombies, and what one has can be worn, moved and dropped but not used.

```
bash tools/wsl.sh tools/build-server.sh       # proves and builds, to build/worldserver
bash tools/check-server.sh                    # that, and clients, cheats, floods and random bytes against it
bash tools/wsl.sh tools/check-together.sh     # eight scripted players of the game's own client code, with 100 ms of delay
node tools/check-online.mjs                   # two hidden browsers and the hidden Windows exe walk on one island, into one house and to one cupboard
bash tools/check-container.sh                 # the container of Dockerfile, with 32 players in it for a minute, stopped and started
bash tools/wsl.sh tools/check-saves.sh        # killed a hundred times while it saves, torn and damaged saves
build/worldserver --listen 127.0.0.1:3020 --word sesame --save work/world
build/worldserver --check work/world          # what is in a save
```

**The mode** is chosen when a server is started: `--mode arcade` (Survival Arcade, also without it) or `--mode hardcore` (Hardcore Survival; [docs/design/modes.md](../../docs/design/modes.md)). The list of servers in the launcher and
the console show it. It is not in the save: started again without it, a server is arcade. Nothing in play differs yet, since nothing that the modes differ in is on a server: zombies, crates, fights.

The game joins with the launcher's mode "Online" (your name, then "Choose a server": a list, the server's password, "Join"), or straight away with `FANG_ONLINE=1 FANG_SERVER=... FANG_NAME=... FANG_WORD=...`. A page
in a browser lists the server at `ws` beside itself (`wss://.../FangSurvival/ws`); one on `localhost` for port 3020 of the same machine.

**A server on this machine**, to try things: `tools\server.cmd` (after `tools/build-server.sh`) runs one in its window until Ctrl-C, with an island of its own that only this machine reaches. The Windows game
finds it by itself: its list has a row "This machine" as long as it runs, beside the servers of `fang-servers.txt`. `--mode hardcore` makes it Hardcore Survival. Without `--word sesame` it asks for no password. It prints the secret for its console, which it
makes once and keeps in `work/server-here/secret`. `FANG_HOME=ADDRESS` makes the game look elsewhere for it, and an empty `FANG_HOME` nowhere.

| Crate | What it is | What is proved, for every input |
|---|---|---|
| [`wire`](../wire) | the messages | What is written is what is read (`there_and_back`), and nothing else is read as a message. No bytes can crash it or keep it busy for ever |
| [`gate`](../gate) | WebSocket for one connection, its limits, SHA-1, SHA-256, base64 | No bytes can crash it or keep it busy for ever. A message has at most 4096 bytes and costs one from the allowance. A line that waits has room for more bytes, or has used up its allowance |
| [`gate`'s `pace`](../gate/src/pace.rt) | how many steps a player gets | In n ticks at most n + 3, whatever is sent |
| `worldserver` | sockets, clock, who is here and where | Memory safety, no overflow, no index out of bounds. It may end by a panic of the library |
| [`gamerules`](../gamerules) | what a player wears and carries: the list, the grids, the places on the body | Every function keeps the count of every item; no two things overlap and all lie where they may (`neat`, `loose`); "no" changes nothing |
| [`areas`](../areas) | what the world remembers, as bytes for a file; the book of doors; bags and what is gone from the houses; what lies on the ground; what becomes as it was, and when | What is written is what is read, and nothing else is read as a save. `near` gives just the doors in reach, in the book's order; `put` changes no other door. What `take` puts into a bag is just what is then gone from the house, of that thing and no other, and never more than lay there; moving things about changes no count. What is moved between a player's list and the ground, with what is in it, is in one of the two, never in both or in neither; the lists stay in order. A list read from a file is in order or the file is refused; a format 3 file's pockets come over with nothing lost. Nothing is reset before its time or with a player within 5 chunks |
| [`netcheck`](../netcheck) | made-up messages and saves, for the check | the same as `worldserver` |
| [`wire_rs`](../wire_rs) | `wire` without its contracts, for the clients, which `rustc` builds | Nothing. `tools/strip.sh` writes it; never edit it. `tools/check-server.sh` compares it with `wire` on 160,000 messages |

**The prover was tried** with thirteen planted bugs (2026-12-24), and refused every one: fields swapped in writing and in reading, a missing limit on a text, bytes after the end accepted, one figure too few read and a wrong count written; a frame that is not all there, a payload longer than the inbox, a message that costs nothing, room for a byte too many, a key too long for the hash, a header read past its end, a round too many in SHA-256.

**Not proved:** that `gate` follows the WebSocket standard, and that the hashes are right. For those there are checks against Node's client, the standard's own example, and Python's hashes and frames.

**An unproved build of these crates is not safe**, since plain Rattle checks no index at run time. So `tools/build-server.sh` has no such option, and it stops when a crate's Bazel file asks for one.

## The console

`console.html` is one file for the server's owner, on a PC or a phone: how the server is, who is on it and where, a message to everybody, the password, sending a player off, a restart and the log. It
needs nothing else: open it from the disk, or let any web server hand it out. It speaks to the server over the server's own WebSocket (message 5).

There is a console only if the server was given the hash of a secret. Make a long random secret, keep it, and give the server its SHA-256:

```
secret=$(openssl rand -base64 30)
echo "$secret"                                                   # for the console; keep it somewhere safe
printf %s "$secret" | openssl dgst -sha256 -r | cut -c1-64       # for the server
build/worldserver --listen 127.0.0.1:3020 --word sesame --keeper HASH
```

Then open the page, type the server's address and the secret, and press "Open". The address is filled in from `?server=` in the page's own address, else it is `ws` beside the page
(`/FangSurvival/ws`) or `ws://127.0.0.1:3020/`. A page that came over https can only use `wss://`. "Remember on this device" keeps address and secret in the browser; leave it off on a computer that
others use. A restart needs something that starts the server again (Docker's restart policy).

`node tools/check-console.mjs` checks the page against the server.

## Messages

A WebSocket binary frame holds one message. Numbers have their lowest byte first; a text has its length in one byte before it. `PROTOCOL` in `src/main.rt` (and in `world/netplay`) goes up with every change here.

| From the client | |
|---|---|
| 1 hello | protocol u16 (now 7), world u32 (the sign of the client's own world, see below), key (0 or 16 bytes), name (up to 24), password (up to 32; case and spaces round it do not count), looks (up to 16: a byte for each field of `people.rs`'s `Outfit`; of these the colours, hair, skin and the trousers that jeans are drawn as are the player's, the rest is what it wears) |
| 2 step | number u32, ahead u8, aside u8 (128 is nothing), held keys u16, yaw u16 (65536ths of a turn), pitch u16 |
| 3 looks | looks: one has changed one's clothes |
| 4 who | nothing: a list of servers asks, before any hello. This and its answer stay as they are in every version |
| 5 keep | the keeper's secret (up to 64), a line of words (up to 250): the management console, `src/keeper.rt` has the words |
| 6 door | the house's lot as the bits of two f64, the door's number in the house u16, 1 to have it open and 0 to have it shut u8 |
| 7 house | a lot as above: what is in this house? Answered only for a house within 3 chunks (90 m) of one's figure |
| 8 take | lot, id u64, u8: 1 takes the thing, or opens the front; 0 shuts the front |
| 9 move | id u32, from cell, to cell, turned u8, count u16: that many of what is in a cell go to another, onto its like, onto the body or into the hands. A cell is place u8, x u8, y u8; place 24 is a cell of the garment `id` that lies on the ground (else `id` is 0) |
| 10 drop | cell: what is in it to the ground, with all that is in it |
| 11 pick | id u32, place u8, x u8, y u8, turned u8: what lies there into that cell; place 255: wherever there is room, as much of a stack as goes |
| 12 open | id u32: what is in the garment that lies there? Told now, and again when it changes, until another open; 0: no more, and nothing is told |

| From the server | |
|---|---|
| 1 welcome | your number u16, step u32, a new key (or empty), seed (up to 32), island's radius u32, options u16 (as in 6) |
| 2 no | why u8: 1 version or world (also when the first message is none), 2 password, 3 name, 4 no room, 5 your key has come on another line, 6 the keeper sent you off |
| 3 came | number u16, name, looks. Again when somebody has changed clothes, once a second at most |
| 4 left | number u16 |
| 5 now | step u32, last input used u32, inputs that wait u8, own figure, count u8 (up to 63), that many others |
| 6 here | protocol u16, world u32, players u8, the most there can be u8, options u16 (1: a password is asked for; bits 1 to 3: the mode, 0 arcade, 1 hardcore), the server's name (up to 32) |
| 7 notice | text (up to 250) from the keeper, for everybody to read |
| 8 kept | a line of the answer to 5; the last one is empty |
| 9 door | lot and number as above, state u8 (1 open, 2 a front door, 4 barred), points u16, how often it was mended u8 |
| 10 house | lot, seed u32, count u16 (up to 1024), that many marks: id u64, count u16 |
| 11 mark | lot, id u64, count u16: one mark is so from now on |
| 12 bag | count u8 (up to 250), that many entries: item u8, count u16, place u8, x u8, y u8, turned u8 (gamerules' `Entry`). One's own, all of it, whenever it has changed |
| 13 lies | id u32, item u8, count u16, x, y, z u32 as others have them: so a thing lies on the ground from now on; a count of 0: it is gone |
| 14 cargo | id u32, there u8, count u8 (up to 250), entries as in 12: the garment (in the hands) and what is in it (place 16); or `there` 0 and no entries: it is gone, out of reach, or nothing to look into |

- **Own figure** (58 bytes): x, y, z, the road's height and the water's depth as the bits of an f64, then yaw, speed, aside and legs as those of an f32, then the state u16. To the bit, so that the client walks on from exactly there.
- **Another** (20 bytes): number u16; x, y, z u32 in 256ths of a unit from -2^31; yaw u16, speed u16, aside u8, state u8.

## Who and where

- **The world's stamp** is a hash of what stops a walker at chosen places, and of the plan of the whole island: roads, airfields, lone buildings, the ground and floors of the landmarks, the cable car (`walker::stamp` in `worldlib`). The server prints its own when it starts. A client whose world has another one is refused: it would walk through other walls.
  What both compare is that stamp together with a sum over the tables that loot is rolled from (`walker::sign`), so that nobody sees a can where the server has an apple.
- **The key is the player.** A new one gets 128 random bits, and the server remembers only their SHA-256, of 512 players. When one more comes, somebody who is not there is forgotten, with what was in the bag: first those with nothing in it, and of them the one that has played the least. The newest line with a key has the figure:
  two tabs of one browser are the same player, so a second player on the same computer needs another browser profile, a private window, or the Windows exe.
- **When the server is started again** the games that are running find back by themselves within some seconds. With `--save` it knows everybody and they stand where they stood; without it, those who come with a key that it
  has never seen are new players who keep that key.
- **Arrival:** the first by the landing on the coast, the others 60 to 150 m from somebody who is there.
- **Leaving:** the figure stands where it is for 15 s, and only then are the others told. Who comes back later, while the server runs, is where they were.
- **Being sent away:** a line whose key comes on another line, or whose player the keeper sends off, is told why and kept for a second more, in which nothing it says counts. Closed at once it could lose that word (4 of 20 did), and the game would come back by itself.
- **Others are told of** within 1 km, 15 times a second.

## Doors

A client asks for a door by its house's lot and its number there, and says how it wants it. The server looks for itself: is there such a door, is it whole, is the figure within reach of it with nothing between, does nobody stand in it.
If not, nothing happens and nobody is told. It works one door for a player every 7 steps, and at most 4 wait.

**In a step everybody walks first, and then the doors are worked.** The client hears of a door right after the report of that same step, so it knows which of its inputs came before the door and which after it, and walks the later ones again.
That is why a door needs no correction. A client is told of the doors within 14 chunks (420 m) of it that are not as the generator made them, and of any that changes there.

## Houses and bags

What lies in a house is not stored. It is laid out from a seed, by the same code as in single player (`worldlib`'s `shelves.rs`), and the seed is a hash of the lot, of how often the house was filled again, and of 16 random bytes
that only the server and its save have: nobody can work out where the guns are. A client that comes near a house asks for it and gets the seed and the *marks*, all that is not as the seed has it: how many of a thing are taken, which
fronts stand open. An id is the thing's own number there, or that of a front with bit 62 set.

A wish to take something is worked like one for a door, and waits in the same line. The server lays the house out itself and looks: is there such a thing, is some of it left, does the front that it lies behind stand open, is the figure
within reach (25 units more than the game allows, since it walks on meanwhile) with nothing between, is there room? If not, nothing happens. If so, the list and the mark change in one step, everybody near hears of the mark, and
the player of the list. Two who reach for the same thing get it once: the claim is proved in [`areas`](../areas) (`goods.rt`).

Moving, dropping and picking up are wishes of the same line; the client says cells and a count and nothing else, and the server looks for itself: is there a thing in that cell, does it go there, is the thing on the ground there and
within reach. A move, or a pick, onto a place of the body that is taken is a change of clothes (`areas`' `dress`): what was worn goes into free hands, else onto the ground. After a drop, a pick or a change the next wish waits 6 steps. A look into a garment (`open`) is no wish: it is answered in the next step.

**What the others see** of a player's clothes is worked out by the server from the list (`worldlib`'s `clothes::worn`, as in single player) over the looks that the player chose, once a second when it has changed.

## On the ground, and again

What a player drops lies beside its feet, a little way round from the one before, or at its feet where a wall or water is in the way. A swimmer drops nothing. At most 4096 things lie there in all, and 64 in one chunk: what does not go there stays
on one. A garment lies there with all that is in it. To pick a thing up, or to take from it or put into it, one needs it within reach with nothing between, as in a house. A client has just what lies within 8 chunks of the place that its news go by, which follows it every 4 chunks: it is told of what comes within that, and that the rest is
gone.

What nobody has touched for long enough becomes as it was, by real time, so also while the server is off:

| | after |
|---|---|
| a house is full again, with other things in it, and its fronts are shut | 45 min |
| a door is shut and whole | 2 h |
| what was dropped is gone | 30 min |

**Never near anybody:** nothing within 5 chunks (150 m) of a figure changes, whoever's it is and however long it has stood there. That is one function, `is_due` in [`areas`](../areas)' `resets.rt`, and proved. A client lets go of a house long before it is so far away, so it need not be told; a door it
keeps, so everybody on the island hears of one that is as it was made. Each step looks at 64 records of each kind and changes 8 at most.

`--sooner N` makes all of it come N times sooner, to try it out: with `--sooner 60` a house is full again after 45 s.

## What it keeps

`--save FILE` keeps the players (the hash of the key, name, chosen looks, place), what each wears and carries, the doors and houses that somebody has touched, what lies on the ground, the secret of the houses, and the password in one file, which [`areas`](../areas) writes and reads. It is saved every 30 s while somebody is there, and at
the end: on `SIGTERM`, `SIGINT` or a restart from the console the server tells everybody, goes on for a second, saves and ends.

- **Never half a world.** Each save goes to `FILE.new`, is made sure to be on the disk, and takes the name `FILE`; the one before is `FILE.prev`. The first of every hour is kept a day as `FILE.h00` to `FILE.h23`.
- **At the start** the newest whole one of `FILE`, `FILE.new` and `FILE.prev` is taken. A damaged `FILE` is put aside as `FILE.bad`. If there are saves but none can be read, the server does not start (exit status 3) and leaves them as they are.
- **A save of another world** (the generator has changed since) keeps its players, who arrive anew. Its doors, its houses and what lies on its ground are left out, and the file is put aside with that world's stamp in its name.
- **Other loot tables** in the same world: doors and bags stay, and the houses are full again. The file is put aside with the number of its tables in its name.
- The file is of format 4. A list in it that is not in order (two things in one cell, a garment with things in it inside another) makes it a damaged file.
- **Formats before it** are still read. In one of format 3 whoever had pockets gets a T-shirt, jeans and a tactical pack, with the things in them; what has no room is owed, and laid at the player's feet when it is next there. Of format 2 there is nothing lying on the ground; format 1 has no bags or houses either.
- **The password** that was set in the console holds after a restart too, unless the server is started with another `--word` than the time before.
- The files can be read by their owner only.

## Limits

Only the proxy in front (Caddy) may reach the port: the server believes what `X-Forwarded-For` says last, and a line without it counts for no address.

| | |
|---|---|
| Lines | 96, 32 of them players; 8 from one address, as the proxy in front tells it |
| Greeting | 4096 bytes, within 10 s; the hello too within 10 s |
| Frames | 4 a step on average, 240 saved up; hung up on after 3 s over it |
| Silence | 60 s |
| Steps | one input a step, 3 saved up at most; 12 inputs may wait, and a client is told how many do |
| Behind | no more reports until the last has gone; hung up on at 256 KB unsent |
