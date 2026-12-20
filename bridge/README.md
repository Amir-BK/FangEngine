# FANG bridge

Shows a FANG v1 game's frames in a browser. Setup: `npm install` (dep: `ws`).

Server (open http://localhost:8787, or set PORT):

    PORT=8787 node server.mjs -- node fake-game.mjs
    PORT=8787 node server.mjs    # default: wsl -d rattle -u root -- /mnt/d/Rattlesnake/build/asteroids

Headless snapshot (PNG, fps, mean RGB):

    node snapshot.mjs --frames 60 --keys 0x02 --out test.png -- node fake-game.mjs
    node snapshot.mjs --frames 120 --every 30 --out shot.png -- node fake-game.mjs
    node snapshot.mjs --script plan.json --out end.png -- node fake-game.mjs   # [[frames, mask], ...]

Keys: arrows/WASD move, Shift thrust, Space fire, Enter restart, X brake; C, Q, E (second key byte, used by the world example: camera mode, strafe left/right); - and + (or [ and ]) change the world's view distance (bits 11 and 12); O (bit 13, 0x2000) starts and ends the world's onslaught mode (zombie hordes with an automatic weapon: a test of drawing many skinned figures; see examples/worldlib/src/onslaught.rs); T (bit 14, 0x4000) switches the world between grid towns and organic towns (free-angle streets and lots, generated in place, same seed and position; the HUD says ORGANIC while on). `FANG_ORGANIC=1` in the environment of the world binary starts with organic towns on.
The page shows the frames per second displayed and, from the server's `stats` messages, the time the game takes per frame.
The key mask is 16 bits: bits 0..7 are packet byte 0, bits 8..15 packet byte 2 (`--keys 0x0104` = up + C; `0x2000` = O, `0x4000` = T). A snapshot script that presses O has to release it again before pressing it a second time, since the mode toggles on the rising edge.
