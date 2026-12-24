# The multiplayer server

Plain Rattle with contracts, proved, for Linux. The design is [docs/design/multiplayer.md](../../docs/design/multiplayer.md). So far the server greets clients, checks that they are of its
version, tells everybody who comes and goes, and answers each step of input. Nobody has a place in the world yet, and the game does not connect to it.

```
bash tools/wsl.sh tools/build-server.sh       # proves and builds, to build/worldserver
bash tools/check-server.sh                    # that, and clients, cheats, floods and random bytes against it
build/worldserver --listen 127.0.0.1:3020 --word sesame
```

| Crate | What it is | What is proved, for every input |
|---|---|---|
| [`wire`](../wire) | the messages | What is written is what is read (`there_and_back`), and nothing else is read as a message. No bytes can crash it or keep it busy for ever |
| [`gate`](../gate) | WebSocket for one connection, its limits, SHA-1, SHA-256, base64 | No bytes can crash it or keep it busy for ever. A message has at most 4096 bytes and costs one from the allowance. A line that waits has room for more bytes, or has used up its allowance |
| `worldserver` | sockets, clock, who is here | Memory safety, no overflow, no index out of bounds. It may end by a panic of the library |
| [`netcheck`](../netcheck) | made-up messages, for the check | the same |
| [`wire_rs`](../wire_rs) | `wire` without its contracts, for the clients, which `rustc` builds | Nothing. `tools/strip.sh` writes it; never edit it. `tools/check-server.sh` compares it with `wire` on 160,000 messages |

**The prover was tried** with thirteen planted bugs (2026-12-24), and refused every one: fields swapped in writing and in reading, a missing limit on a text, bytes after the end accepted, one figure too few read and a wrong count written; a frame that is not all there, a payload longer than the inbox, a message that costs nothing, room for a byte too many, a key too long for the hash, a header read past its end, a round too many in SHA-256.

**Not proved:** that `gate` follows the WebSocket standard, and that the hashes are right. For those there are checks against Node's client, the standard's own example, and Python's hashes and frames.

**An unproved build of these crates is not safe**, since plain Rattle checks no index at run time. So `tools/build-server.sh` has no such option, and it stops when a crate's Bazel file asks for one.

## Messages

A WebSocket binary frame holds one message. Numbers have their lowest byte first; a text has its length in one byte before it. `PROTOCOL` in `src/main.rt` goes up with every change here.

| From the client | |
|---|---|
| 1 hello | protocol u16, world u32, key (0 or 16 bytes), name (up to 24), invite word (up to 32) |
| 2 step | number u32, ahead u8, aside u8 (128 is nothing), held keys u16, yaw u16 (65536ths of a turn), pitch u16 |

| From the server | |
|---|---|
| 1 welcome | your number u16, step u32, a new key (or empty), seed (up to 32), island's radius u32, options u16 |
| 2 no | why u8: 1 version, 2 word, 3 name, 4 no room |
| 3 came | number u16, name |
| 4 left | number u16 |
| 5 now | step u32, last input used u32, own figure, count u8 (up to 63), that many others |

- **Own figure** (50 bytes): x, y, z and the road's height as the bits of an f64, then yaw, speed, aside and legs as those of an f32, then the state u16. To the bit, so that the client walks on from exactly there.
- **Another** (20 bytes): number u16; x, y, z u32 in 256ths of a unit from -2^31; yaw u16, speed u16, aside u8, state u8.

## Limits

Only the proxy in front (Caddy) may reach the port: the server believes what `X-Forwarded-For` says last, and a line without it counts for no address.

| | |
|---|---|
| Lines | 96, 32 of them players; 8 from one address, as the proxy in front tells it |
| Greeting | 4096 bytes, within 10 s; the hello too within 10 s |
| Frames | 4 a step on average, 240 saved up; hung up on after 3 s over it |
| Silence | 60 s |
| Behind | no more reports until the last has gone; hung up on at 256 KB unsent |
