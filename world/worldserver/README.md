# The multiplayer server

Plain Rattle with contracts, proved, for Linux. The design is [docs/design/multiplayer.md](../../docs/design/multiplayer.md). It has the island that single player's survival has,
walks every player on it by the step the clients use, and tells each of them who is near. There is nothing else on it yet: no zombies, no loot, and the doors stand open.

```
bash tools/wsl.sh tools/build-server.sh       # proves and builds, to build/worldserver
bash tools/check-server.sh                    # that, and clients, cheats, floods and random bytes against it
bash tools/wsl.sh tools/check-together.sh     # eight scripted players of the game's own client code, with 100 ms of delay
node tools/check-online.mjs                   # two hidden browsers and the hidden Windows exe walk on one island, and into one house
bash tools/check-container.sh                 # the container of Dockerfile, with 32 players in it for a minute
build/worldserver --listen 127.0.0.1:3020 --word sesame
```

The game joins with the launcher's mode "Online" (your name, then "Choose a server": a list, the server's password, "Join"), or straight away with `FANG_ONLINE=1 FANG_SERVER=... FANG_NAME=... FANG_WORD=...`. A page
in a browser lists the server at `ws` beside itself (`wss://.../FangSurvival/ws`); one on `localhost` for port 3020 of the same machine.

**A server on this machine**, to try things: `tools\server.cmd` (after `tools/build-server.sh`) runs one in its window until Ctrl-C, with an island of its own that only this machine reaches. The Windows game
finds it by itself: its list has a row "This machine" as long as it runs, beside the servers of `fang-servers.txt`. Without `--word sesame` it asks for no password. It prints the secret for its console, which it
makes once and keeps in `work/server-here/secret`. `FANG_HOME=ADDRESS` makes the game look elsewhere for it, and an empty `FANG_HOME` nowhere.

| Crate | What it is | What is proved, for every input |
|---|---|---|
| [`wire`](../wire) | the messages | What is written is what is read (`there_and_back`), and nothing else is read as a message. No bytes can crash it or keep it busy for ever |
| [`gate`](../gate) | WebSocket for one connection, its limits, SHA-1, SHA-256, base64 | No bytes can crash it or keep it busy for ever. A message has at most 4096 bytes and costs one from the allowance. A line that waits has room for more bytes, or has used up its allowance |
| [`gate`'s `pace`](../gate/src/pace.rt) | how many steps a player gets | In n ticks at most n + 3, whatever is sent |
| `worldserver` | sockets, clock, who is here and where | Memory safety, no overflow, no index out of bounds. It may end by a panic of the library |
| [`areas`](../areas) | what the world remembers, as bytes for a file, and the book of doors (the server does not use it yet) | What is written is what is read, and nothing else is read as a save. `near` gives just the doors in reach, in the book's order; `put` changes no other door |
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
others use. A restart needs something that starts the server again (Docker's restart policy), and the server knows none of its players afterwards.

`node tools/check-console.mjs` checks the page against the server.

## Messages

A WebSocket binary frame holds one message. Numbers have their lowest byte first; a text has its length in one byte before it. `PROTOCOL` in `src/main.rt` goes up with every change here.

| From the client | |
|---|---|
| 1 hello | protocol u16 (now 3), world u32 (the stamp of the client's own world), key (0 or 16 bytes), name (up to 24), password (up to 32; case and spaces round it do not count), looks (up to 16: a byte for each field of `people.rs`'s `Outfit`) |
| 2 step | number u32, ahead u8, aside u8 (128 is nothing), held keys u16, yaw u16 (65536ths of a turn), pitch u16 |
| 3 looks | looks: one has changed one's clothes |
| 4 who | nothing: a list of servers asks, before any hello. This and its answer stay as they are in every version |
| 5 keep | the keeper's secret (up to 64), a line of words (up to 250): the management console, `src/keeper.rt` has the words |

| From the server | |
|---|---|
| 1 welcome | your number u16, step u32, a new key (or empty), seed (up to 32), island's radius u32, options u16 |
| 2 no | why u8: 1 version or world (also when the first message is none), 2 password, 3 name, 4 no room, 5 your key has come on another line, 6 the keeper sent you off |
| 3 came | number u16, name, looks. Again when somebody has changed clothes, once a second at most |
| 4 left | number u16 |
| 5 now | step u32, last input used u32, inputs that wait u8, own figure, count u8 (up to 63), that many others |
| 6 here | protocol u16, world u32, players u8, the most there can be u8, options u16 (1: a password is asked for), the server's name (up to 32) |
| 7 notice | text (up to 250) from the keeper, for everybody to read |
| 8 kept | a line of the answer to 5; the last one is empty |

- **Own figure** (58 bytes): x, y, z, the road's height and the water's depth as the bits of an f64, then yaw, speed, aside and legs as those of an f32, then the state u16. To the bit, so that the client walks on from exactly there.
- **Another** (20 bytes): number u16; x, y, z u32 in 256ths of a unit from -2^31; yaw u16, speed u16, aside u8, state u8.

## Who and where

- **The world's stamp** is a hash of what stops a walker at chosen places (`walker::stamp` in `worldlib`). The server prints its own when it starts. A client whose world has another one is refused: it would walk through other walls.
- **The key is the player.** A new one gets 128 random bits, and the server remembers only their SHA-256, of the last 512 players, until it ends. The newest line with a key has the figure:
  two tabs of one browser are the same player, so a second player on the same computer needs another browser profile, a private window, or the Windows exe.
- **When the server is started again** it knows nobody. The games that are running find back by themselves within some seconds, and those who come with a key that it has never seen are
  new players who keep that key.
- **Arrival:** the first by the landing on the coast, the others 60 to 150 m from somebody who is there.
- **Leaving:** the figure stands where it is for 15 s, and only then are the others told. Who comes back later, while the server runs, is where they were.
- **Others are told of** within 1 km, 15 times a second.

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
