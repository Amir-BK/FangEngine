# FANG bridge

Shows a FANG v2 game's frames in a browser. Setup: `npm install` (dep: `ws`).

Server (open http://localhost:8787, or set PORT):

    PORT=8787 node server.mjs -- node fake-game.mjs
    PORT=8787 node server.mjs    # default: wsl -d rattle -u root -- /mnt/d/Rattlesnake/build/asteroids

Headless snapshot (PNG, fps, mean RGB):

    node snapshot.mjs --frames 60 --keys 0x02 --out test.png -- node fake-game.mjs
    node snapshot.mjs --frames 120 --every 30 --out shot.png -- node fake-game.mjs
    node snapshot.mjs --script plan.json --out end.png -- node fake-game.mjs   # [[frames, mask], ...]

## Page controls

Keyboard: arrows/WASD move, Shift thrust, Space fire, Enter restart, X brake; C, Q, E (camera mode, strafe left/right in the world
example); - and + (or [ and ]) change the world's view distance; O starts and ends the world's onslaught mode (zombie hordes with an
automatic weapon; see examples/worldlib/src/onslaught.rs); T switches the world between grid towns and organic towns
(`FANG_ORGANIC=1` in the environment of the world binary starts with them on). G puts the world's figure and camera on the apron of the nearest airfield (`FANG_AIRFIELD=0` in the environment of the world binary turns airfields off, and with them the key; `FANG_COLLIDE=0` lets the figure and the zombies walk through buildings, trees and rocks again). F R V B, 1 to 4, Tab, PageUp, PageDown, comma and period
are sent too (protocol v2; the examples do not use them yet). Keys with Ctrl, Alt or Meta held are left to the browser.

Mouse: click the picture to capture the mouse (pointer lock); then movement is relative look, the wheel and the three buttons are
sent, and Escape releases it. A note in the corner of the page says so. Motion is converted from CSS pixels to pixels of the game's
frame. In the world example, character mode: the mouse turns and tilts the camera around the figure, which runs where the camera
looks; free-fly (C): the mouse looks around, the wheel changes the flying speed. In asteroids it aims the ship.

The page shows the frames per second displayed and, from the server's `stats` messages, the time the game takes per frame.

## Protocol v2

Lockstep over the game's stdin/stdout. The game writes a 10-byte header: `FANG`, the protocol version (u16, 2), width (u16), height
(u16), all little-endian. For every input record it reads, it writes back one RGBA8 frame (width x height x 4 bytes). The game never
reads a clock, so a run is fully determined by its records.

Input record, 20 bytes, little-endian:

| Bytes | Field |
|---|---|
| 0 | dt in milliseconds (1..100) |
| 1 | mouse buttons held: 1 left, 2 right, 4 middle |
| 2 | wheel notches since the last record (i8; positive = scrolled away from the user) |
| 3 | protocol version (2). A v1 host has a zero spare byte here, which the game detects after reading 4 bytes and reports |
| 4..6 | mouse dx (i16): motion since the last record in pixels of the frame, + right |
| 6..8 | mouse dy (i16): the same, + down |
| 8..16 | key mask (u64) |
| 16..20 | reserved, zero |

Version checks: the bridge reads the version from the header (after 6 bytes, so a v1 game, whose bytes 4 and 5 are its width, is
refused at once with "protocol version mismatch"); the game checks byte 3 of the first 4 bytes of every record and exits with a message
on stderr if it is not 2. The page and the server exchange `hello` messages with the version too. The mouse deltas the server
holds are handed to the game one record at a time (clamped to 16 bits; the rest carries over to the next frame).

Key mask (a JS number below 2^53 on the bridge side; `fang::host::KEY_*` in the games):

| Bit | Mask | Key | Bit | Mask | Key |
|---|---|---|---|---|---|
| 0 | 0x1 | left (Arrow Left, A) | 16 | 0x10000 | F: board / leave a vehicle |
| 1 | 0x2 | right (Arrow Right, D) | 17 | 0x20000 | G: landing gear / spare |
| 2 | 0x4 | up (Arrow Up, W) | 18 | 0x40000 | R |
| 3 | 0x8 | down (Arrow Down, S) | 19 | 0x80000 | V: camera view |
| 4 | 0x10 | thrust (Shift) | 20 | 0x100000 | B: brakes |
| 5 | 0x20 | fire (Space) | 21 | 0x200000 | 1 |
| 6 | 0x40 | restart (Enter) | 22 | 0x400000 | 2 |
| 7 | 0x80 | brake (X) | 23 | 0x800000 | 3 |
| 8 | 0x100 | C: camera / mode | 24 | 0x1000000 | 4 |
| 9 | 0x200 | Q: strafe left | 25 | 0x2000000 | Tab |
| 10 | 0x400 | E: strafe right | 26 | 0x4000000 | PageUp |
| 11 | 0x800 | view distance down (- or [) | 27 | 0x8000000 | PageDown |
| 12 | 0x1000 | view distance up (+ or ]) | 28 | 0x10000000 | comma |
| 13 | 0x2000 | O: onslaught mode | 29 | 0x20000000 | period |
| 14 | 0x4000 | T: organic towns | 30..63 | | unassigned |
| 15 | 0x8000 | Escape (the window path of worldvk only; the page never sends it and games do not see it) | | | |

Bits 0..15 are what v1 sent as bytes 0 and 2 (`--keys 0x0104` = up + C). Toggles (C, O, T, Enter, F...) act on the rising edge: a
snapshot script that presses O has to release it before pressing it a second time.

## Scripts

A script (`snapshot.mjs --script`, `tools/bench/frames.mjs --script`, `FANG_VK_SCRIPT` of worldvk's window mode) is a JSON array of
segments. `[frames, mask]` holds the key mask for that many frames, as ever. `[frames, mask, dx, dy, buttons, wheel]` adds the mouse
(missing trailing fields are 0): `dx`, `dy` (pixels of the frame) and `wheel` (notches) are applied on EVERY frame of the segment, so
`[60, 4, 6, 0]` runs forward for 60 frames while moving the mouse 6 pixels right per frame; `buttons` is held for the segment. For a
single wheel notch use a one-frame segment. Masks above 16 bits are plain JSON numbers (`67108864` = PageUp). `gameproc.mjs` exports
`parseScript` and `encodeInput`, which the tools share.
