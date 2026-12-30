# The multiplayer server

Plain Rattle with contracts, proved, for Linux. The design is [docs/design/multiplayer.md](../../docs/design/multiplayer.md). It has the island that single player's survival has,
walks every player on it by the step the clients use, and tells each of them who is near. Doors and cupboards open and shut for everybody, what lies in the houses can be taken, once, and dropped for others, and the world is still as
it was left when the server is started again. Where nobody has been for a while the houses are full again and the doors shut. One wears clothes with pockets and carries things in a grid ([inventory.md](../../docs/design/inventory.md)). The zombies are the server's too, the same for everybody: they see, hear, choose somebody and come. Cars, bicycles, boats, the ferry and aircraft can be got into, driven, flown, shared and left ([below](#cars-bicycles-boats-and-aircraft)). There are no real fights yet: who is caught wakes at a landing place, one punch kills a zombie, and what one has can be worn, moved and dropped but not used.

```
bash tools/wsl.sh tools/build-server.sh       # proves and builds, to build/worldserver
bash tools/check-server.sh                    # that, and clients, cheats, floods and random bytes against it
bash tools/wsl.sh tools/check-together.sh     # scripted players of the game's own client code, with 100 ms of delay: walking, doors, loot, ladders, cars, bicycles, boats, aircraft and jumps
node tools/check-online.mjs                   # two hidden browsers and the hidden Windows exe walk on one island, into one house and to one cupboard
bash tools/wsl.sh tools/check-horde.sh        # the zombies: the same for all, whom they go for and catch, blows, the dead and their return, 16 players in 16 towns on one processor
bash tools/check-container.sh                 # the container of Dockerfile, with 32 players in it for a minute, stopped and started
bash tools/wsl.sh tools/check-saves.sh        # killed a hundred times while it saves, torn and damaged saves
build/worldserver --listen 127.0.0.1:3020 --word sesame --save work/world
build/worldserver --check work/world          # what is in a save
```

**The mode** is chosen when a server is started: `--mode arcade` (Survival Arcade, also without it) or `--mode hardcore` (Hardcore Survival; [docs/design/modes.md](../../docs/design/modes.md)). The list of servers in the launcher and
the console show it. It is not in the save: started again without it, a server is arcade. What differs in play so far is how fast the zombies are and how many of them are ferals; crates and fights are not on a server yet.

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
| `worldserver` | sockets, clock, who is here and where | Memory safety, no overflow, no index out of bounds. It may end by a panic of the library. Its list of vehicles (`rides.rt`) is sound, always: that is part of the list's type |
| [`gamerules`](../gamerules) | what a player wears and carries: the list, the grids, the places on the body | Every function keeps the count of every item; no two things overlap and all lie where they may (`neat`, `loose`); "no" changes nothing |
| [`areas`](../areas) | what the world remembers, as bytes for a file; the book of doors; bags and what is gone from the houses; what lies on the ground; what becomes as it was, and when | What is written is what is read, and nothing else is read as a save. `near` gives just the doors in reach, in the book's order; `put` changes no other door. What `take` puts into a bag is just what is then gone from the house, of that thing and no other, and never more than lay there; moving things about changes no count. What is moved between a player's list and the ground, with what is in it, is in one of the two, never in both or in neither; the lists stay in order. A list read from a file is in order or the file is refused; a format 3 file's pockets come over with nothing lost. Nothing is reset before its time or with a player within 5 chunks. Who is buried is dead and nobody else, and only the dead of that chunk wait anew. Vehicles (`fleet.rt`): nobody sits in two places and a seat holds at most one; no vehicle is listed twice, and there are at most 256; an attempt that is refused changes nothing, and one that works changes that vehicle only; a vehicle with somebody in it is never taken away, and an empty one only when it is due |
| [`minds`](../minds) | what the zombies have in their heads: whom one is after, what it hears and from how far it sees, when it gives up | It goes for the one that weighs least of those it sees. It is after somebody only if it sees or has just lost that one, and after nobody else. Nobody is caught except at the end of a lunge, and no fist strikes sooner than it may. It cannot crash |
| [`netcheck`](../netcheck) | made-up messages and saves, for the check | the same as `worldserver` |
| [`wire_rs`](../wire_rs) | `wire` without its contracts, for the clients, which `rustc` builds | Nothing. `tools/strip.sh` writes it; never edit it. `tools/check-server.sh` compares it with `wire` on 160,000 messages |

**The prover was tried** with thirteen planted bugs (2026-12-24), and refused every one: fields swapped in writing and in reading, a missing limit on a text, bytes after the end accepted, one figure too few read and a wrong count written; a frame that is not all there, a payload longer than the inbox, a message that costs nothing, room for a byte too many, a key too long for the hash, a header read past its end, a round too many in SHA-256.

**Not proved:** that `gate` follows the WebSocket standard, and that the hashes are right. For those there are checks against Node's client, the standard's own example, and Python's hashes and frames.

**An unproved build of these crates is not safe**, since plain Rattle checks no index at run time. So `tools/build-server.sh` has no such option, and it stops when a crate's Bazel file asks for one.

## The console

`console.html` is one file for the server's owner, on a PC or a phone: how the server is, who is on it and where, a message to everybody, the password, having the zombies round a player killed, sending a player off, the vehicles that somebody has touched, each with a button that sends it home, a restart and the log. It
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

The words of the console (`src/keeper.rt`) take `vehicles`, one line for each record (its number, what it is, where in metres east and south as `players` has it, how it is, seconds since somebody last got in or out, who sits in it), and `home NUMBER`: that record goes back to where the seed has it at once, whoever is near, if nobody sits in it. It goes in the step in which it is asked, when everybody has moved.

## Messages

A WebSocket binary frame holds one message. Numbers have their lowest byte first; a text has its length in one byte before it. `PROTOCOL` in `src/main.rt` (and in `world/netplay`) goes up with every change here.

| From the client | |
|---|---|
| 1 hello | protocol u16 (now 17), world u32 (the sign of the client's own world, see below), key (0 or 16 bytes), name (up to 24), password (up to 32; case and spaces round it do not count), looks (up to 16: a byte for each field of `people.rs`'s `Outfit`; of these the colours, hair, eyes, skin and the trousers that jeans are drawn as are the player's, the rest is what it wears) |
| 2 step | number u32, ahead u8, aside u8 (128 is nothing), held keys u16 (1 runs, 2 sneaks, 4 faces that way, 8 strikes; in a vehicle its bits are `ride.rs`'s), yaw u16 (65536ths of a turn), pitch u16, turn u8 (the turn it was pressed in: one of another turn than the player's counts as nothing pressed) |
| 3 looks | looks: one has changed one's clothes |
| 4 who | nothing: a list of servers asks, before any hello. This and its answer stay as they are in every version |
| 5 keep | the keeper's secret (up to 64), a line of words (up to 250): the management console, `src/keeper.rt` has the words |
| 6 door | the house's lot as the bits of two f64, the door's number in the house u16, 1 to have it open and 0 to have it shut u8 |
| 7 house | a lot as above: what is in this house? Answered only for a house within 3 chunks (90 m) of one's figure |
| 8 take | lot, id u64, u8: 1 takes the thing, or opens the front; 0 shuts the front |
| 9 move | id u32, from cell, to cell, turned u8, count u16: that many of what is in a cell go to another, onto its like, onto the body or into the hands. A cell is place u8, x u8, y u8; place 24 is a cell of the garment `id` that lies on the ground (else `id` is 0) |
| 10 drop | cell: what is in it to the ground, with all that is in it |
| 11 pick | id u32, place u8, x u8, y u8, turned u8: what lies there into that cell; place 255: wherever there is room, as much of a stack as goes |
| 12 open | id u32: what is in the garment that lies there? Told now, and again when it changes, until an open with 0; up to 8 at once. 0: of none any more, and nothing is told |
| 13 board | kind u8 (0 car, 1 bicycle, 2 boat, 3 aeroplane, 4 helicopter), chunk u16, u16, which u16, id u32, place u8 (255: the first free one): into the vehicle with that record; `id` 0: into the seed's one of that kind, chunk and number (with another `id` those do not count). From a seat of the same vehicle: moving over |
| 14 leave | nothing: out of the vehicle, if it is slow enough and there is room; out of an aircraft that flies, from any place, into the air |
| 15 dress | carcass id u32: field-dress a dead animal within reach; meat and pelt go into the bag (or onto the ground if full) |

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
| 15 herd | step u32, the middle chunk u16, u16, count u16, that many zombies: all within 3 chunks of it, 15 times a second |
| 16 moved | why u8 (1: a zombie has caught it, 2: it was in an aircraft that has crashed, 3: it came down too fast, 4: a wolf or a boar has bitten it): the player's figure has been taken away, and the next "now" has it somewhere else |
| 17 seated | turn u8, id u32, place u8: from now on this is one's turn, and one sits in that place of that vehicle, or is out (`id` 0), and then the place says how: 0 got out, 1 fell and is down, 2 was taken out, 3 jumped and is in the air, 4 has landed (the turn is the same as in the air) |
| 18 ride | step u32, last input used u32, id u32, kind u8, then up to 200 bytes as a text: the vehicle one drives, as the game has it; or, with `id` 0 and kind 5, oneself in the air, after every "now" until one is down |
| 19 rolls | step u32, count u8 (up to 64), that many of: id u32, x, y, z u32 as others have them, heading u16, pitch u16, roll u16, front wheels u8 (an aircraft's engine; a boat's steering), speed u16 (25 bytes); of a boat pitch and roll are the oars' place in the stroke and how hard the engine works |
| 20 stands | id u32, kind u8, chunk u16, u16, which u16, how u8 (0 gone, 1 stands, 2 and 3 lies, 4 rolls or flies, 5 a wreck, 6 a car that waits, solid to all but itself), x, y and heading as the bits of f64, style, look, paint u8, height u32, pitch u16, roll u16 (of a wreck, else 0), count u8 (up to 8), that many u16: who sits in each place (0: nobody) |
| 21 heard | what u8 (1 a bicycle's bell, 2 somebody comes off one, 3 a car hits something, 5 a car knocks a zombie down), how fast in m/s u8, x, y, z u32 as others have them: heard once, told to those within 100 m but not to who did it (a zombie that is knocked down is heard by the driver too) |
| 22 broke | how u8 (0 stands again, 1 has just been broken, 2 lies: told to who comes in), kind u8, x, y as the bits of f64: a fence, post or other thing that cars knock down, by its kind and place |
| 23 fauna | step u32, the middle chunk u16, u16, count u16, that many animals (14 bytes each): all within 3 chunks of it, 15 times a second |

- **Own figure** (58 bytes): x, y, z, the road's height and the water's depth as the bits of an f64, then yaw, speed, aside and legs as those of an f32, then the state u16. To the bit, so that the client walks on from exactly there.
- **Another** (20 bytes): number u16; x, y, z u32 in 256ths of a unit from -2^31; yaw u16, speed u16, aside u8, state u8 (its two upper bits count the blows, round and round).
- **A zombie** (13 bytes): number u32; x, y u16 in eighths of a unit from the corner of what is told, z u16 in halves; direction u8 (256ths of a turn), kind u8, state u8 (0 stands, 1 strolls, 2 looks, 3 sees, 4 hunts, 5 draws back, 6 lunges, 7 gets its breath, 8 falls: dead, and told of for two seconds more).
- **An animal** (14 bytes): number u32; x, y u16 in eighths of a unit from the corner of what is told, z u16 in halves; direction u8 (256ths of a turn), kind u8, state u8 (0 idle, 1 grazes, 2 walks, 3 runs, 4 attacks, 5 dead, 6 dressed), flags u8 (bit 0 stag, bits 1–3 size, bits 4–7 altitude).

## Who and where

- **The world's stamp** is a hash of what stops a walker at chosen places, and of the plan of the whole island: roads, airfields, lone buildings, the ground and floors of the landmarks, the cable car (`walker::stamp` in `worldlib`). The server prints its own when it starts. A client whose world has another one is refused: it would walk through other walls.
  What both compare is that stamp together with a sum over the tables that loot is rolled from (`walker::sign`), so that nobody sees a can where the server has an apple.
- **The key is the player.** A new one gets 128 random bits, and the server remembers only their SHA-256, of 512 players. When one more comes, somebody who is not there is forgotten, with what was in the bag: first those with nothing in it, and of them the one that has played the least. The newest line with a key has the figure:
  two tabs of one browser are the same player, so a second player on the same computer needs another browser profile, a private window, or the Windows exe.
- **When the server is started again** the games that are running find back by themselves within some seconds. With `--save` it knows everybody and they stand where they stood; without it, those who come with a key that it
  has never seen are new players who keep that key.
- **Arrival:** the first by the landing on the coast, the others 60 to 150 m from somebody who is there, or by the landing, too, when six such places have a zombie within 30 m.
- **Until the world round it is there** (mostly under a second, 5 to 6 s when 16 come back into 16 towns at once, 15 s at most) who arrives or comes back is told nothing of the island, and its game goes on saying that it is joining.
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

## Cars, bicycles, boats and aircraft

Which there are follows from the island's seed; the server keeps a record only of what somebody has got into, at most 256 (`areas`' `fleet.rt`), and every one that nobody has touched stands where its seed has it. Standing ones stop a walker, on the server and in the clients, by one function (`worldlib`'s `fleet.rs`). One that somebody sits in, or that still rolls, is solid to nobody, except a car that waits (below).

**The loose ends** ([the design](../../docs/design/vehicles.md)), in `rides.rt` and `fences.rt`, by worldlib's rules:

- **Fences and posts** go down under a car that goes through them: `step_on` says which, and they are felled when everybody has moved, so that no list of what is solid changes in the middle of a step. Everybody is told after a report of that step (22), and who comes in is told all that lie. At most 512 lie at once. One stands again, one a step at most, when it has lain two hours with nobody within 5 chunks. They are not in the save: a server that is started anew has them all standing.
- **A stuck car.** The server counts the inputs in a row by which a driver presses on and the car stays where it was: after 11 what it leans on goes down, after 30 it is put on free ground near by. So one who holds a car against another that waits is moved after a second.
- **A car that waits** with somebody in it for a second, with no other car in use in it, is solid to all but itself (how 6), until it moves or everybody is out. Its record says that it rolls.
- **In the way.** Whoever stands on foot before a car that moves is pushed aside by the server, and is not hurt; the player's own game hears it in the next report.

A wish to get in (13) is worked like one for a door, after everybody has moved: on foot, not climbing (and not swimming, except into a boat), within reach, the vehicle slower than one gets out at, the place free. A driver drives it with his inputs, by the step that his own game takes too, and is told its bits after each report (18). Where it rolls is told (19) to those within 3 km of a car, 1 km of a bicycle and 6 km of a boat or an aircraft; everybody is told who sits where (20). `Seated` (17) gives a player the next *turn*: an input of another turn presses nothing, so that the keys one walked up to a car with are no throttle.

Three things are heard once (21), by everybody within 100 m but the one who did it, whose own game has sounded already: a bicycle's bell (the bit `ride::BELL` going down in a rider's input that counts, at most every 12 steps), a rider coming off, and a car running into something, also one that rolls with nobody at the wheel. An aircraft that crashes is not sent: whoever is told of it sees its record turn into a wreck.

**Boats** are the rowing boats, the motor boats and the ferry of the game for one (`fleetboat.rs`); a `Stands`'s style says which. A rowing boat has 2 places, a motor boat 4, the ferry 8. With nobody at the wheel nothing is pressed and she glides until she is slow, then lies there with a record, also on the open sea and after a restart. A hard grounding makes no sound and is not heard: the game for one has none.

- **Getting off** (below 90 units a second): ashore if that is near, else on the ferry's deck while she lies, else into the water beside her, swimming. So that the last one off the ferry finds a deck under him, she is put as lying first, if she is slow enough and nobody else is aboard, and she stops there; that goes also for who is put out by force.
- **The deck** is there only while she lies. It goes with the first one who gets in, whichever place he takes: whoever else stood on it is in the water with his next step (one who sends nothing is stepped once, so that he does not stay in the air), and climbs aboard from there.
- **Swimmers** get into boats as anybody does, and into nothing else. A boat that comes to lie where somebody swims pushes him out of her hull; the ferry takes him on to her deck.

**Jumping.** Who leaves an aircraft that flies (off its wheels and more than 3 m up) is in the air: every input of its is one step of the fall, by the code that the game has for it, and it is told its bits (18, kind 5, `id` 0). The parachute is pulled with the held keys, or opens by itself near the ground. One in the air without a line falls on as with nothing pressed, and opens no door, picks up nothing, strikes nobody and gets into nothing. The others within 6 km are told of it among what rolls (19), under 2^31 and its number, and not among those who walk. It lands on the ground, on a roof or in the water; who comes down so fast that it would kill somebody healthy is carried off (16, why 3).
However one leaves while off the ground (a line gone 15 s, the keeper, a place made for another), one is put on the ground below, or, over the sea or where there is no room, is looked for a spot as one who arrives.

Whoever has to get out, for a line gone 15 s, room made, the keeper, a fall from a bicycle or a zombie, gets out at any speed. One who has come off is down for 24 inputs. A car or bicycle that nobody drives rolls out and stands, or goes over and lies, and a boat glides until she lies. A pilot whose line is gone keeps the stick until then, and the aircraft flies on as with nothing pressed (let go of, it would fall). All of this is so as well when the line is there but has brought no input for a second, as from a browser's page that is not shown; then the seat is kept for as long as that lasts. One in the air falls on in the same way. Without a pilot the aircraft is alone, and who sits beside takes the stick by moving over (13, place 0), also in the air. The records are in the save, with their places empty after a restart.

**Aircraft** are the An-2 and the helicopter of each airfield, and vehicles like the others: who is at the stick flies with his inputs, and one whose input does not count (it was pressed in another turn) still looks where it looked.
One that crashes carries off everybody aboard, exactly as a zombie does whom it has caught (16, why 2). The wreck falls until it lies, and nobody gets into it; what lies there is told to everybody with its height and tilt (20), stays solid, and is gone 10 minutes after it has come to lie.

A record that nobody uses goes after two hours ([below](#on-the-ground-and-again)), and everybody is told (20, gone). When the list is full and somebody gets into one more, the record that has been unused the longest goes at once, of those that nobody is near; if there is none, one does not get in.

## Zombies

Every one is the server's, and a client only draws them. Who lives where follows from the island's plan and the server's secret. Those within 3 chunks of somebody are in the world, 2048 at most, and all of them think and walk; one with nobody within 4 chunks goes home. They come into the world where nobody can see it: never within 9 m, and
within 57 m only out of sight. Who has only just arrived is not noticed for 10 s.

One goes for the nearest of those it sees, but does not change its mind for a small difference; out of sight it still knows for 15 s where that one is. It hears steps, less through a wall and much less of who sneaks, and the cry of another one that has noticed somebody. How it chooses, sees and hears is proved (`minds`); walls, doors and ways
are asked of `worldlib` (`horde.rs`). A shut door holds them. It is always day on a server so far.

**Vehicles.** Who sits in a car, a motor boat, the ferry or an aircraft, or is in the air, is neither seen nor caught, but the zombies still come into the world round that one, and keep out of sight of it. On a bicycle or in a rowing boat one is seen and caught as on foot, and makes no sound of steps. A car, a motor boat or the ferry that moves is heard from 450 to 900 game units (13.5 to 27 m) by how fast it goes (the most from 18 m/s),
every 18 steps, also one that rolls with nobody in it, and an aircraft that moves as a car at its loudest; a car or an aircraft that runs into something from 650, a bicycle's bell from 330. A rider who comes off is heard by players and not by zombies, as in single player.

A car that drives into one of them knocks it down from 100 units a second (3 m/s), as a punch does, and keeps 90 % of its speed; everybody near hears it (21, what 5), and it is as loud to the others as a crash. A slower car shoves it aside.

**A stand-in for fights**, until the real ones come ([the design](../../docs/design/multiplayer.md#the-stand-in-until-slice-5)). A zombie near somebody whom it is after draws back and lunges, as in single player. If it has hold of the player at the end of the lunge, with nothing between, the player wakes at a landing place with all that it had. Who steps away in time, or stands behind a shut
door, is not caught. A blow with the left mouse button kills the nearest zombie that is in reach, in front and in sight; the client only says that it strikes, and the server lets it at most once in 20 steps. The rules are proved (`minds`, `standin.rt`).

`--caught stay` leaves who is caught where they are, for the checks that need their players in place.

The keeper can kill too: `clear NUMBER`, or "Kill zombies" beside a player in the console, for all within 60 m. The dead are in the save, and come back as the table below says.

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
| the zombies of a chunk live there again, a third at a time | 20, 30 and 40 min after the last of them was killed |
| a vehicle that nobody sits in and that does not move is back where the seed has it | 2 h |
| the wreck of an aircraft is gone, and the seed's one stands at its place again | 10 min |
| a fence or post that a car has knocked down stands again | 2 h |

**Never near anybody:** nothing within 5 chunks (150 m) of a figure changes, whoever's it is and however long it has stood there. That is one function, `is_due` in [`areas`](../areas)' `resets.rt`, and proved. A vehicle goes home only if nobody is near it and nobody near where its seed has it. A client lets go of a house long before it is so far away, so it need not be told; a door it
keeps, so everybody on the island hears of one that is as it was made. Each step looks at 64 records of each kind and changes 8 at most.

`--sooner N` makes all of it come N times sooner, to try it out: with `--sooner 60` a house is full again after 45 s.

## What it keeps

`--save FILE` keeps the players (the hash of the key, name, chosen looks, place), what each wears and carries, the doors and houses that somebody has touched, what lies on the ground, which zombies are dead, the vehicles that somebody has got into, the secret of the houses, and the password in one file, which [`areas`](../areas) writes and reads. The fences that lie are not in it. It is saved every 30 s while somebody is there, and at
the end: on `SIGTERM`, `SIGINT` or a restart from the console the server tells everybody, goes on for a second, saves and ends.

- **Never half a world.** Each save goes to `FILE.new`, is made sure to be on the disk, and takes the name `FILE`; the one before is `FILE.prev`. The first of every hour is kept a day as `FILE.h00` to `FILE.h23`.
- **At the start** the newest whole one of `FILE`, `FILE.new` and `FILE.prev` is taken. A damaged `FILE` is put aside as `FILE.bad`. If there are saves but none can be read, the server does not start (exit status 3) and leaves them as they are.
- **A save of another world** (the generator has changed since) keeps its players, who arrive anew. Its doors, its houses, its dead, its vehicles and what lies on its ground are left out, and the file is put aside with that world's stamp in its name. So before a new version goes up: `--check` on a copy of the save says its stamp and what is in it, and that is what starts over if the new server's stamp is another one.
- **Other loot tables** in the same world: doors and bags stay, and the houses are full again. The file is put aside with the number of its tables in its name.
- The file is of format 6. A list in it that is not in order (two things in one cell, a garment with things in it inside another, a vehicle listed twice or a player in two places) makes it a damaged file.
- **Vehicles.** When a save is read nobody sits anywhere. A record is taken if its ride can be read, the seed still has that vehicle at its home with the same looks, and its number is below 2^31; one that was in use stands, or a bicycle lies, as its ride says; a boat lies where she was, on the open sea too. An aircraft that was in the air, or lay wrecked, is not taken: the seed's one stands on its spot. New numbers are above all of them. The log says how many of the file's were taken (`2 of 2 vehicles`), and `--check` how many the file holds. Who was saved in a seat, or where a car or bicycle stands now, is put beside it when he comes back (who was aboard a boat into the water or ashore beside her, who was aboard the ferry on her deck); who flew or fell stands on the ground below, or where there is none, the sea, arrives as a newcomer does, with his bag.
- **Formats before it** are still read. One of format 5 has no vehicles, one of format 4 no dead. In one of format 3 whoever had pockets gets a T-shirt, jeans and a tactical pack, with the things in them; what has no room is owed, and laid at the player's feet when it is next there. Of format 2 there is nothing lying on the ground; format 1 has no bags or houses either.
- **The password** that was set in the console holds after a restart too, unless the server is started with another `--word` than the time before. It has at most 32 bytes, as much as a client sends; with a longer `--word` the server does not start.
- The files can be read by their owner only.

## Limits

Only the proxy in front (Caddy) may reach the port: the server believes what `X-Forwarded-For` says last, and a line without it counts for no address.

| | |
|---|---|
| Lines | 96, 32 of them players; 8 from one address, as the proxy in front tells it |
| Greeting | 4096 bytes, within 10 s; the hello too within 10 s |
| Frames | 4 a step on average, 240 saved up; hung up on after 3 s over it |
| Silence | 60 s |
| The log | a line a minute, or every `--log N` steps: lines, players, zombies, chunks, the mean and the longest step and what took it, and chunks that were made only when somebody walked into them (there should be none) |
| Steps | one input a step, 3 saved up at most; 12 inputs may wait, and a client is told how many do |
| Behind | no more reports until the last has gone; hung up on at 256 KB unsent |
