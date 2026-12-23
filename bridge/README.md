# FANG bridge

Shows a FANG v2 game's frames in a browser. Setup: `npm install` (dep: `ws`).

Server (open http://localhost:8787, or set PORT):

    PORT=8787 node server.mjs -- node fake-game.mjs
    PORT=8787 node server.mjs    # default: wsl -d rattle -u root -- /mnt/d/Rattlesnake/build/asteroids

Every WebSocket connection starts a game process, so the server listens on 127.0.0.1 only; `HOST=address` chooses another address
(a warning is printed if it is not a loopback one; there is no password, so anyone who reaches it can play). At most 4 games run at
once (`MAX_GAMES` changes it; more get status 503). Refused with status 403: a Host header that names neither this machine's loopback
nor `HOST` with the server's port (with `HOST=0.0.0.0` or `::`, any IP address or localhost), and a WebSocket from a page of another
host or port (a client without an Origin header is not a browser and may connect). A message over 1024 bytes closes the connection.
`npm test` checks all this with the fake game.

Headless snapshot (PNG, fps, mean RGB):

    node snapshot.mjs --frames 60 --keys 0x02 --out test.png -- node fake-game.mjs
    node snapshot.mjs --frames 120 --every 30 --out shot.png -- node fake-game.mjs
    node snapshot.mjs --script plan.json --out end.png -- node fake-game.mjs   # [[frames, mask], ...]

## Page controls

Keyboard: arrows/WASD move, Shift thrust, Space fire, Enter restart, X brake; C, Q, E (camera mode, strafe left/right in the world
example); - and + (or [ and ]) change the world's view distance; O starts and ends the world's onslaught mode (zombie hordes with an
automatic weapon; see examples/worldlib/src/onslaught.rs); T switches the world between grid towns and organic towns
(`FANG_ORGANIC=1` in the environment of the world binary starts with them on). G puts the world's figure and camera on the apron of the nearest airfield (`FANG_AIRFIELD=0` in the environment of the world binary turns airfields off, and with them the key; `FANG_COLLIDE=0` lets the figure and the zombies walk through buildings, trees and rocks again). `FANG_RELIEF=1` in the environment of the world binary adds mountain ranges to the ground (off by default; with it off every frame is as before; ranges up to about 1,000 m with sharp crests and side valleys, the area within 7.2 km of the start unchanged, no town, road, lake or airfield in or next to a range, see the README; in the software renderer the mountains appear at the edge of the view distance; the Vulkan `worldvk` has `FANG_VK_FAR=1`, a distant-terrain pass that draws them out to about 16 km (and `FANG_VK_TREES=1` with it, stand-in trees out to `FANG_VK_TREES_KM` km, default 4 and at most 8, so that the forests go on beyond the chunks and hide behind the ridges; `FANG_VK_TREES_RATE` tiles built a frame, default 2; about 120,000 stand-ins at 4 km, 29,000 drawn on average and 0.28 ms of frame time on the RTX 5080 at 1280x720), see fangvk/README.md; with it on the light is a low sun (27 degrees up, from the west-south-west) unless `FANG_VK_SUN=azimuth,elevation` in degrees sets the light direction (also useful for the test pictures), and `FANG_VK_START=x,y,altitude,heading[,pitch]` puts the camera there, in game units and degrees) F R V B, 1 to 4, Tab, PageUp, PageDown, comma and period
are sent too (protocol v2; the examples do not use them yet). Keys with Alt or Meta held are left to the browser, and so are Ctrl combinations other than Ctrl itself with the arrows, Space or Shift (Ctrl is the throttle-down key aboard an aircraft; Ctrl+W would close the tab, so hold Ctrl with the arrows).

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
| 1 | 0x2 | right (Arrow Right, D) | 17 | 0x20000 | G: airfield / landing gear |
| 2 | 0x4 | up (Arrow Up, W) | 18 | 0x40000 | R: flaps |
| 3 | 0x8 | down (Arrow Down, S) | 19 | 0x80000 | V: camera view |
| 4 | 0x10 | thrust (Shift) | 20 | 0x100000 | B: assist |
| 5 | 0x20 | fire (Space) | 21 | 0x200000 | 1 |
| 6 | 0x40 | restart (Enter) | 22 | 0x400000 | 2 |
| 7 | 0x80 | brake (X) | 23 | 0x800000 | 3 |
| 8 | 0x100 | C: camera / mode | 24 | 0x1000000 | 4 |
| 9 | 0x200 | Q: strafe left | 25 | 0x2000000 | Tab |
| 10 | 0x400 | E: strafe right | 26 | 0x4000000 | PageUp |
| 11 | 0x800 | view distance down (- or [) | 27 | 0x8000000 | PageDown |
| 12 | 0x1000 | view distance up (+ or ]) | 28 | 0x10000000 | comma |
| 13 | 0x2000 | O: onslaught mode | 29 | 0x20000000 | period |
| 14 | 0x4000 | T: organic towns | 30 | 0x40000000 | Ctrl (either one): throttle down aboard an aircraft |
| 15 | 0x8000 | Escape (the window path of worldvk only; the page never sends it and games do not see it) | 31, 32 | 0x80000000, 0x100000000 | A, D (set together with left, right) |
| | | | 33 | 0x200000000 | I: the bag (survival) |
| | | | 34..38 | 0x400000000 .. 0x4000000000 | 5 6 7 8 9: the hotbar (survival) |
| | | | 39 | 0x8000000000 | M: map (survival, to come) |
| | | | 40 | 0x10000000000 | F2: edit mode on / off (world) |
| | | | 41 | 0x20000000000 | Z: undo in edit mode (world) |
| | | | 42..63 | | unassigned |

Bits 0..15 are what v1 sent as bytes 0 and 2 (`--keys 0x0104` = up + C). Toggles (C, O, T, Enter, F...) act on the rising edge: a
snapshot script that presses O has to release it before pressing it a second time.

## Scripts

A script (`snapshot.mjs --script`, `tools/bench/frames.mjs --script`, `FANG_VK_SCRIPT` of worldvk's window mode) is a JSON array of
segments. `[frames, mask]` holds the key mask for that many frames, as ever. `[frames, mask, dx, dy, buttons, wheel]` adds the mouse
(missing trailing fields are 0): `dx`, `dy` (pixels of the frame) and `wheel` (notches) are applied on EVERY frame of the segment, so
`[60, 4, 6, 0]` runs forward for 60 frames while moving the mouse 6 pixels right per frame; `buttons` is held for the segment. For a
single wheel notch use a one-frame segment. Masks above 16 bits are plain JSON numbers (`67108864` = PageUp, `1073741824` = Ctrl). `gameproc.mjs` exports
`parseScript` and `encodeInput`, which the tools share.

## Flying

The world games (`examples/world`, `examples/worldvk`) have an Antonov An-2 biplane (`examples/flightlib`) on the apron of every airfield.
`G` takes the figure to the nearest airfield, a few metres from the plane; `F` within about 6 m boards it, `F` again leaves it (on the
ground, below 5 km/h; the figure steps out beside the door). After a crash `F` (or `G`) puts a fresh plane back on the apron.
Aboard (the assist is on, `B` toggles it): Up/Down or `W`/`S` elevator (Down/`S` pulls), Left/Right or `A`/`D` aileron, `Q`/`E` rudder,
throttle up with Shift, PageUp or the mouse wheel up and down with Ctrl, PageDown or the wheel down (`X` too; the keys ease the lever at
40%/s, a wheel notch is 5%; in the page the wheel reaches the game only while the pointer is captured), Space wheel brakes, `R` flaps
(0, 1/2, 1, 1/2, ...), `V` camera (chase, cockpit, fly-by), `-`/`+` view distance, the mouse the stick (as in `flightview`). Flying
takes priority: while aboard the wheel is the throttle, not the free-fly speed. On the ground the rudder keys are the whole pedal: the
tail wheel and the main wheel on the inside of the turn brake (`Controls.steer_brake`), so the plane pivots in a circle of about 17 m
at taxi power and a 90 degree turn onto the runway at 10-25 km/h takes about 6 s of pedal; the braking fades out by 80-100 km/h and
the steering with it. The first 30% of the lever ask for a taxi speed (10, 17 and 24 km/h at 10, 20, 30%), above 40% it is plain
power. The parking brake is on when you board and lets go on the first throttle-up key press (or wheel notch up) or a tap of Space;
Space held is the wheel brakes. With the assist on the plane holds the heading it has when you let go of the pedal (it never swings
back to an older one). The HUD shows IAS, ALT (MSL and above the ground), VS, HDG, the lever, RPM, flaps, G, assist, PARK BRAKE (with a
banner) or BRAKES, a blinking STALL, and `CRASHED: <reason> - F TO RESET`. Crashing is flying into the ground badly or into a
building, tree or rock. The zombies of the onslaught mode do no damage to a player more than 3 m up.

For scripted runs: `FANG_AUTOPILOT=takeoff` boards the plane, taxis onto the runway, lines up and takes off and climbs straight;
`FANG_AUTOPILOT=circuit` also flies a left-hand circuit and lands on the same strip (`flightlib`'s `Pilot::landing` does the final
approach and flare); `FANG_FLIGHT_CAM=chase|cockpit|flyby` is the camera it starts with. Both work in both hosts and are a function
of the seed and the input only. Key masks for a script: `F` 0x10000, `G` 0x20000, `R` 0x40000, `V` 0x80000, `B` 0x100000, `Q` 0x200,
`E` 0x400, Shift 0x10, `X` 0x80, Ctrl 0x40000000, Space 0x20 (`build/shots/board.json` takes off from the keyboard; `crash.json` taxis across the runway into the scenery beyond it; `board-old.json` and `crash-old.json` are the scripts of the old controls, which now both crash).
Traffic: `FANG_TRAFFIC=n` (up to 16; off by default) puts other An-2s in the sky, in both hosts (`worldlib/src/traffic.rs`). They
follow scripted paths, not the flight model: taxi, take off, fly to another airfield, fly its pattern, land, taxi back, wait, go
again, never by a route over a mountain. While the player is aboard near the home airfield none of them flies below 125 m inside the player's circuit or uses its
strip. They are drawn out to 6.5 km with `FANG_VK_FAR=1`, else as far as the view; `FANG_TRAFFIC_TRACE=n` (Vulkan) prints where
each is every n frames. They have no sound and nothing collides with them.

`tools/check-air.sh` is the headless check (`examples/aircheck`: the parked plane, take-off and circuit on six seeds, a crash into a
hangar; the same text from rustc and from both Rattle builds). With the mountain layer on (`aircheck relief`) it also checks that chunk borders in the ranges, including the steepest ground, agree bit for bit; `aircheck relief film X Y` flies the scripted circuit from the airfield nearest to game point (X, Y) in the layer's world (seed `dead-signal`). `tools/check-relief.sh` is the settlement check of the layer: three seeds, the world with the layer off against on, no kept town, road, lake, airfield or lot on or within 18 m of lifted ground, found by direct sampling.

