# Spike: a proved server in plain Rattle

Throwaway code behind [docs/design/multiplayer.md](../../docs/design/multiplayer.md), which has what it showed. The game does not use it. `door/`, `server/` and `strip.py` have grown into
`world/gate`, `world/wire`, `world/worldserver` and `tools/strip.sh`; look there, not here.

| | |
|---|---|
| `door/` | WebSocket frames, the handshake, a client's input: total, for any bytes |
| `server/` | 20 ticks a second; owns where everybody is |
| `clients.mjs` | two players, one of them cheating, and 300 connections of random bytes |
| `strip.py` | plain Rattle to Rust, by leaving out what only the prover reads |
| `push_out/` | one function (a crate each) in `f64`, `MaybeNan<f64>` and whole numbers, to compare what each leaves to prove |
| `walk/` | a figure walks in the real world, from plain Rattle |
| `promise/` | a function that does IO and still has an `ensures` |
| `world.sh` | builds or checks `walk`, `promise` and `push_out` |
| `prove.sh`, `Dockerfile` | the proved build; an image with nothing but the binary |
