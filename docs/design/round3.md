# Round three: people, cars, streets, night, and pictures and sound for rattlib

Round two (look2.md) gave the world gardens, plants, water, soft shadows and a clean screen. On pictures at eye height the weakest things are now the person (a few flat facets, no
face, no clothes to speak of), the cars (boxes), the road (hard-edged squares of two greys, a black gap along the kerb, blurred ground close up), and that it is always the same bright day. rattlib
has no pictures and no sound. Six slices, one branch and one worktree each, built side by side from the same commit of `world2`.

## Rules for all six

The rules of look2.md ("Rules for all five") hold: off is byte for byte as before, nothing the game's rules depend on moves, about 1 ms a frame at most, no pops, the dialect, only our own work, no visible window, no Rattle
compiler, no proofs, no push, no merge. Also:

- **Stay in your files.** Each slice names what it owns. In a file somebody else owns or everybody touches (`worldvk/src/main.rs`, `gpu.rs`, `look.frag`, `look.glsl`, `chunk.rs`, the READMEs) make one small local change. New code goes into new files.
- **Numbers that are shared.** Materials (`worldlib::mats::MAT_*`, below 32): people 20 to 22, cars 23 to 25, streets 26 to 28, night 29 to 31. `MAT_LIT = 32` and `MAT_INDOOR = 64` are added to a material. Prop kinds: streets 23 to 27, nobody else. Switches: only night adds any (`FANG_TIME`, `FANG_DAY`). Keys of the world: only night takes one.
- **What shines.** In the look the alpha a scenery shader writes is how much it glows (the bloom reads it): 1 is not at all. Write 1 unless the thing really shines. A thing that can give light (lamp glass, a window, a tail lamp) gets `MAT_LIT`; the night slice alone decides what
  that looks like, so mark yours and leave the glow to it. By day a marked thing must look right without it.
- **fang and fangvk are shared with rattlib.** A slice that changes `fang/` or `fangvk/` also passes `bash tools/check-rattlib.sh --vk`. In `fang/src/skin.rs`, `fang/src/batch.rs` and `fangvk/src/mesh.rs` only add; change no existing function. No new field in `Environment` (rattlib-vk builds one): give a new setting its own call on `Gpu`.
- **Another session** works on the far terrain, far roads, far trees, sky and frame timing in `master` now: do not touch `far*.rs`, `far.frag`, `tree.vert`, `sky.vert`, `trees.rs`, `airfield.rs`, `frames.rs` or `tools/pop`.
- **Costs** you measure now are measured while others build: twice, back to back with the base, and the lead measures again when it is joined.
- **Shaders:** `bash tools/wsl.sh tools/shaders.sh` after a change; never edit `spv.rs`.
- **Checks that must still pass** for a slice in the world: `check-frames.sh`, and the rustc builds of walkcheck, towncheck, carcheck (plain and with the argument `look`) and plantcheck:
  `bash tools/wsl.sh EXAMPLES="world walkcheck towncheck carcheck plantcheck" tools/build-rustc.sh`, then the binaries `build/NAME-rustc` in WSL. For a slice of rattlib: `bash tools/check-rattlib.sh --vk`.
- **Pictures:** `bash tools/shot.sh NAME X Y ALT HEADING PITCH FANG_VK_LOOK=1 FANG_CARS=1 FANG_HOUSES=1 FANG_VK_HUD=0`. The start street is `40 -180 66 0 -2`, a garden `-1700 -1650 149 330 -14`, a meadow `-4500 12500 82 0 -8`, a house front `560 200 90 25 -8`.
  To press keys, copy shot.sh to a file of your own under `build/` and give it another script (segments `[frames, keys]`, or `[frames, keys, dx, dy, buttons, wheel]`; the key bits are in `fang/src/host.rs`: C is 256, O is 8192, up is 4). Look at your own pictures, at eye height, and compare with the same place before.
- **Commands** over about two minutes go to the background; run independent slow things at the same time; never two builds at once in one worktree. Put helper scripts under your own worktree's `build/`, not in a shared folder.
- **Leave behind:** "As built" under your slice here (what it is, what it costs, what is not done), checks where there is logic, one sentence in the README if the user has something new to press or switch, everything committed.

## 1. People (branch `look-people`)

Owns: `body.rs`, new `people.rs` and shaders for figures, the drawing side of `onslaught.rs` (looks, not movement), the figure calls in worldvk. Port from ZombieGame's own `body-shapes.js`, `body-mesh.js`, `appearance.js`, `zombie-look.js`,
`cloth-look.js`: smoother bodies (smooth normals where the body is round, clear edges at the clothes), a face that reads from three metres (eyes, brows, nose, mouth), hands, several hair cuts, clothes as shapes over the body (jacket, shirt with collar, jeans with
cuffs, boots, a cap), cloth, skin and hair with their own shading in the look. Zombies: a table of looks (clothes, pallor, dirt and blood), several silhouettes, so that a crowd has no twins next to each other; darkest parts still readable
against the road. The crowd stays instanced: 800 zombies may cost at most 1 ms more. The skeleton, the clips and the speed of everything stay. Never use vendor/, assets/, hat or face models that did not come from the game's own code, nor anything of Mixamo.

**As built.** Only the Vulkan look (`FANG_VK_LOOK=1`) draws the new figures; the software renderer, plain Vulkan and the naive horde path draw the old ones, byte for byte as before. There is nothing new to press or switch.

- **Body:** `worldlib/src/people.rs` makes our own meshes on the same skeleton and scale: rings of shared vertices with smooth normals, hard edges where clothes end, and each vertex blended between two bones, so elbows and knees bend without a gap (`SoftMesh` in `fang/src/skin.rs`, `push_soft` in `fangvk/src/mesh.rs`).
- **Player:** teal jacket with a darker yoke and a mustard stripe, cream shirt with a collar, belt with buckle and loop, jeans with back pockets and turn-ups, boots with soles, fingers, a face, two-tone hair in flat locks.
- **Zombies:** one mesh for all per level of detail; four bytes per instance pick clothes, pallor, hair, boots, shirt, cap, collar, hood, skirt, shorts, short sleeves, torn patches and how much blood, and `people.vert` drops the parts that a zombie does not wear. The bytes come from a hash of the zombie's number, so the game draws the same random numbers and a run plays the same. Width and height vary a little in the drawn matrix only.
- **Light:** skin, cloth and boots are materials 20 to 22 (`fangvk/shaders/people.glsl`). Alpha stays 1.
- **Shadows:** the same vertex shader, so a shadow has the same parts as its owner.
- **Cost:** 800 zombies, 1280x720, look on, base and new back to back while other builds ran, two runs each of a raised view and the figure's own. New minus base, raised view twice then figure's view twice: record + submit + GPU wait -0.4, -0.9, +1.0, +0.3 ms; the GPU wait alone +0.7, +0.7, +1.1, +1.0 ms. The CPU side gains because a pose is now skinned once and kept (base spends 0.5 to 0.9 ms on it every frame), so a GPU-bound frame pays the second row: about 1 ms, at the limit, worth measuring again on a quiet machine. Triangles per zombie: near 1840 (before 1240), far 628 (before 324).
- **Not done:** faces do not move; skirts and jacket hems are rigid with their bones; a zombie's face is only a few shapes and hardly reads past 10 m; at arm's length the crowd's heads and hair show their facets; the far level of detail has no fingers, shirt collar, hood or ears; the naive horde path keeps the old clay mesh.

## 2. Cars (branch `look-cars2`)

Owns: `carmodel.rs`, new `carbody.rs`, `worldvk/src/cardraw.rs`. The plain model stays as it is (tools/golden/cars.mjs compares it). In the look a car gets a body with shape: bonnet, windscreen and rear window that slope, wheel arches, bumpers, lamps with glass, grille, door lines, handles,
mirrors, number plates, tyres with rims, seats and a steering wheel behind glass one can see through a little; paint with a soft reflection of the sky. Sedan, pickup and police, and two or three more shapes of our own (hatchback, van, estate) **only if** the choice can be made from the same draw of the random numbers, so that
places, sizes and obstacles stay. Old or worn cars now and then (dull paint, rust, a dent, after `car-damage.js`). Front wheels steer, wheels turn, brake lamps light when braking. A cheap version for far away with no visible change-over. Same footprint and roof height as now.

### As built

`worldlib/src/carbody.rs` is the car of the look: a lofted body with wheel arches and wells, sloped windows in a cabin narrower than the
body, bumpers, lamps, grille, number plates in letters of our own, door and bonnet lines, handles, mirrors, wipers, spoked wheels, and
seats, dashboard and steering wheel inside. Footprint 180 x 90, roof 57 (a police light bar stands above it, as on the plain car),
wheels where they were. With the look off nothing of it is used; `carmodel.rs` is untouched.

- **Six shapes** (sedan, hatchback, estate, pickup, van, police) and **old cars** (about one in seven: dull paint, rust, a dented door,
  a broken head lamp or a bare wheel). Both come from draws `parkedcars.rs` already made (`carbody::variant`): a sedan of the rules may
  look like a hatchback or estate and a pickup like a van. Where cars stand, their paint and the number of draws are as before. A
  police car is parked only before a police station (`parkedcars::station_candidates`, in a world with public buildings); an edit file cannot place one.
- **Glass** is one layer that covers three of the four samples (`gl_SampleMask` in look.frag), so the inside shows through faintly in
  any draw order with no blending; at one or two samples a pixel the windows are opaque. A broad and a thin stripe of glare are
  painted across the windscreen and the rear window.
- **Materials** 23 paint, 24 glass, 25 tail lamp; lamp glass carries `MAT_LIT` for the night slice. The drawing knows tail lamps by
  `MAT_TAILLAMP + MAT_LIT` and brightens them while the car brakes (`Driven::braking`); a night that wants the same must keep that.
  Head lamps and the police light bar are `MAT_CARPAINT + MAT_LIT`.
- **Far mesh:** a chunk farther than 60 m from the camera draws its cars without cuts, handles, grille bars, wipers, letters and half
  the wheel. Stills from 5 to 200 m differ by at most a few dozen pixels from the same view with near meshes only.
- **Triangles:** about 2,450 to 2,750 a near car and 1,500 to 1,700 a far one (the boxes: 520 to 650).
- **Cost:** about 0.25 ms a frame on the average of four back-to-back pairs over two views of a town with cars at 1280x720 (+0.12,
  +0.31 and -0.01, +0.55 ms; a shared machine, where runs of the same program differ by up to 0.9 ms). A street view at 2560x1440
  with no car in sight gave -0.28 and +0.17 ms, and +0.37 and +0.14 ms with cars switched off. These were measured before the last
  small changes (the glare stripes, headrests, the wing over the arch). The shader now writes `gl_SampleMask`, which can cost the early
  depth test: offscreen at 1440p the wait for the GPU with and without that write was 2.83 and 2.76 ms (medians of three runs).
- **Not done:** no damage from crashes, no driver in the seat, no head lamp light on the road (the night slice's), and no suspension.
  (`docs/look-drive.jpg` replaced the old picture later.)

## 3. Streets and ground (branch `look-streets`)

Owns: the road and kerb parts of `town.rs` in the look, the ASPHALT, CONCRETE and GROUND parts of `look.frag`. Asphalt without the hard-edged squares: soft repairs, cracks, tar lines, worn wheel tracks, stains, drains and manholes; kerbs with a face, joints and a dark but not black foot; pavement slabs; crossings and stop
lines at junctions where they make sense; a clean join at corners and between a drive or path and the road; gravel or worn verges where grass meets kerb. Everything that changes a mesh is behind `pal.rich`. The colour of grass ground comes from `meadow()` in look.frag, which the blades use too: change it there or the tufts stop matching. The ground close to the eye sharp instead of blurred: soil, small stones, short grass as detail that fades in below about 15 m and does not shimmer. Heights of roads, `lift` and where cars
and people can go stay the same. Highways and organic towns too, not only the lattice.

## 4. Night (branch `look-night`)

Owns: the light in `look.glsl` (sun, sky, ambient), the look's part of `sky.frag`, what `MAT_LIT` looks like, new `worldvk/src/daylight.rs`. The time of day as one number: `FANG_TIME=HH:MM` sets it (unset: exactly the light of now), a free key steps it (find one; Shift with it goes back) and `FANG_DAY=MINUTES` lets a day pass in that many minutes of game time. Dawn, noon, dusk, a dark blue moonlit night with stars, all still readable.
At night: street lamps glow with a pool of light on the road (many lamps, so a cheap way: light from the lamps near the camera in a small uniform array, the far ones as glow only), about two windows in five lit warm from inside by a hash of the house and room (`lit-windows.js`), porch lamps, whatever else carries `MAT_LIT`, the light of the headlamps of the car being driven on the road before it (from the car's place in the game; its lamps themselves belong to the cars), a dim light in open houses so one can
walk there. The far terrain is drawn by files that are not yours: pass it the light, colours of sun and sky and fog that it already takes, so that it is about right, and write down what it would need. Shadows follow the sun, then the moon, without crawling when the time moves. At noon with FANG_TIME unset everything is as before in the look too.

**As built (night).**

- *Switches and key.* `FANG_TIME=HH:MM`, `FANG_DAY=MINUTES`, the period key (`.`; with Shift back). The key is mapped by the X, Win32 and browser windows and nothing else used it. Shift also climbs in free flight and is the plane's throttle, so there one taps. The first press with no time set starts from 12:00. All of it needs `FANG_VK_LOOK=1`.
- *Off is off.* The night is other shader variants (`-DLK_TIME`: `TIME_FRAG`, `TIME_SKY_FRAG`, `TIME_FAR_FRAG`) and pipelines made at the first use of `Gpu::look_day(Some(..))`; the old SPIR-V arrays are unchanged, so with no time set the picture cannot differ. The one visible change then: the key hint of the first ten seconds now names `.`.
- *The light* is one function of the time, `worldvk/src/daylight.rs`: sun and moon on fixed paths (sun up 05:45 to 19:15), a table of colours read between its rows, one uniform block (`night.glsl`). Shadows follow the sun from 05:36 to 19:30 and the moon otherwise; their direction moves with every frame (it went in steps of 2 minutes at first, and the end of the radio tower's shadow jumped 8 m at each) and they have no strength at the two hand-overs. The maps' grids of texels turn about the middle of each map (`look_begin`), so edges creep a little towards its rim, most in the two wide maps and on a fast day, but do not shimmer everywhere.
- *Lamps.* Of those whose light can reach into the view, the nearest 32 street lamps (to 75 units, 225 m) and 16 porch lamps (to 36 units) to a point ahead of the camera, each fading out towards the first one left out; lamps beyond about 18 units also get a point of light that grows with distance. No lamp casts a shadow. Each chunk lists its lamps (`Chunk::lamps`).
- *Windows.* A house has four parts a storey; 0.4 of them have somebody at home, by a hash of house and part (`nightlights.rs`), the same open or closed. In an open house the rooms that go with a lit window are lit. They do not change as the night goes on.
- *Marks, for the other slices.* `MAT_LIT` on window glass (the palette's blue) makes a warm pane (one in eight the blue of a television); on `MAT_LAMP` (29) a lamp; on anything else it shines only within the driven car, as its head lamp (white or yellow) or tail lamp (red) while the lamps are on. The car slice marks its lamps; until then the driven car lights the road but its own lamps are dark.
- *Far terrain.* `far.frag` gets the hour's light without a change, through `look.glsl` (the look's set is bound as its set 1, so a set 1 of its own would clash). Not done there, because the files are another session's: stand-in houses have no lit windows and there are no lamps beyond the chunk view. `farhouses` and `tree.vert` would need the day block and a lit-window hash per house (the same `at_home`), and `farroads` or `farforest` a point of light per town lamp.
- *Cost.* Still camera on the start street, hidden window, no vsync, 2560x1440, RTX 5080 through dzn, two passes back to back while others built: base 7.55 and 7.05 ms, 12:00 7.46 and 7.11 ms, 22:00 7.42 and 7.37 ms. No difference above the noise of about 0.4 ms. The first press of the key makes the night's pipelines, one hitch (not timed).
- *Not done.* Lamps cast no shadows; windows do not go out late at night; only the driven car has headlamps; no glint of lamps on water; not tried on the native Windows build or the browser renderer (the look is Vulkan's).

## 5. rattlib: pictures (branch `api-pictures`)

Owns: new `rattlib/src/image.rs`, `inflate.rs`; textures in `raster.rs`, `rattlib-vk`, new `fangvk/src/gpu/sprite.rs` and shaders. The reader is an agent with only `rattlib/README.md`: few calls, plain names, hard to misuse. Wanted: `app.image(width, height, &pixels) -> ImageId`, `app.image_text(&["..#..", ...], &[('#', Color::RED), ...])`
(a sprite an agent can write by hand, `.` and space are clear), `app.load_image("path.png")` (our own PNG reader: 8-bit grey, RGB, palette, RGBA; a missing or bad file is a clear error and exit 2), `app.sprite(image, x, y, scale)`, a part of a picture for sheets and tiles, flips, a quarter-turn or free rotation, and a picture on a cube, plane or mesh as something said before the call the way `turn` and `name` are.
Transparent pixels are left out (alpha below half); real blending only if it is the same in both renderers. `see`, `look`, the warnings and `visible=` work for sprites like for the rest. Software and Vulkan show the same thing, pixel art stays sharp. Design it in docs/design/rattlib.md first (half a page), then build. rattlibcheck grows with it, and one small game (`examples/`, with play.txt) uses pictures.

**As built.** The calls are the ones in "Pictures" in docs/design/rattlib.md and in the README: `image_text`, `image`, `load_image`, `image_size`, `sprite`, then `part`, `flip`, `rotate`, `tint` before a sprite and `texture` before a cube, plane or `mesh_uv` mesh. New files `rattlib/src/image.rs` and `inflate.rs`,
`fangvk/src/gpu/sprite.rs`, `picture.vert`/`.frag` (`gpu.rs` only gained lines); the PNG reader is in `rattlib/src/png.rs` beside the writer. One new warning, `only clear pixels`. Clear means alpha below half; there is no blending. `examples/skyhop` is the game, `examples/pictures` (and `picturesvk`) draw every picture call.
Software against Vulkan (llvmpipe, `check-rattlib.sh --vk`): the 2D page has 0 of 57600 pixels different with 1 sample and with 4; the 3D page at most 168 with 1 sample, all on its sphere, which wears no picture: it goes through fang's own shader, which rounds the light differently (165 of 167 such pixels in one frame differ by 1 in 255, two on the outline by more); and at most 952 with 4 samples, the rest of which are smoothed edges.
Cost: programs without pictures print the same bytes and run as fast as before (bricks and roller timed against the old binaries).
Past the overlay's 10000 rectangles the sprites are painted on the returned picture with the rest (tried once: 0 pixels differ). Not done: blending, fractional scales, PNG with 16 bits, fewer than 8 bits or interlace, part/flip/rotate on 3D, pictures on sphere, cylinder and cone, mipmaps. On Vulkan with FANG_VK_LOOK=1 (which rattlib never sets) a program with pictures ends with a line that says to unset it. Not run: the Rattle compiler builds and the proofs, a real GPU, a window.

## 6. rattlib: sound (branch `api-sound`)

Owns: new `rattlib/src/sound.rs`, `synth.rs`, `wav.rs`; new crate `fangsound` for the device; `tools/build-vk-win.sh` for games. `rattlib` itself has no `extern` and no unsafe: the device is behind `Backend` (a default that does nothing), and only the crates that open a window link `fangsound`. List in your report every build script whose table of crates needs the new crate; change the rustc ones yourself. **All our own:** a synthesiser you write. Nothing from ZombieGame's `sfx/`, `music/`, `audio-bench/` or `fonts/`; its `sounds.js` is a table for a synthesiser that is not ours (ZzFX), so do not copy it either. Sounds are made, not loaded, first: `app.sound(Tone::...)`-like, a few named ready ones an agent reaches for (`jump`, `coin`, `hit`, `shoot`, `explosion`, `click`, `win`, `lose`) and a small set of numbers to make others; then WAV files (16-bit PCM). `app.play(sound)`, volume, pitch, a loop that can
be stopped, simple music from a line of notes. **An agent cannot hear**, so sound must be readable: each play is a line in the text (`sound frame=N name= length= loudness=`), `expect` can test that a sound was played, warnings for the faults a player would hear (too loud, clipped, the same sound started every frame, a silent one), and `--wav FILE` writes the whole run. The mix is worked out from the frame clock, so two runs give the same bytes; with no sound call the output of a program is
byte for byte as before. In a window it plays for real: Windows (winmm through `extern "system"`), and Linux ALSA only if it can be opened at run time without making libasound a link requirement; no device is no error. `tools/build-vk-win.sh` also builds a rattlib game as an exe (`TARGET=rollervk`, default as before), so the owner can play one on Windows. Never play sound out loud in a check: write files. Design in docs/design/rattlib.md first (half a page), then build; rattlibcheck grows with it; bricks gets sounds.

### As built (sound)

- **What it is.** `rattlib/src/synth.rs` (our own synthesiser: five waves, slide, rise and fall; ten ready sounds; lines of notes; what is
  measured of the samples), `wav.rs` (16-bit PCM, written and read), `sound.rs` (the calls and the mixer), and the crate `fangsound`
  (winmm; nothing on other systems) behind three `Backend` methods with do-nothing defaults. The calls and the text are in
  `rattlib/README.md`, the reasons in [rattlib.md](rattlib.md) under "Sound". bricks and roller have sounds and their `play.txt` asks
  for them.
- **Checks.** `check-rattlib.sh --vk`: 202 cases (74 new), each game's mix in `build/rattlib/NAME.wav` compared between two runs and,
  for rollervk, with roller's; `rattlibcheck` leaves each ready sound in `build/rattlib/sound-NAME.wav`. bricks and roller as they
  were before print byte for byte what they printed. The Windows `rollervk.exe --run` writes the same text and WAV as the Linux build.
- **The device**, measured hidden and muted on Windows: 60 to 70 ms of samples ahead of the play position, so a new sound is at
  least that late (what the system adds after that is not measured). One frame of up to 41 ms never ran the device dry (6 runs);
  one of 51 ms did in 4 of 6; after a gap the sound goes on.
- **Cost.** A program without sound mixes 735 zeros a frame. Not measured in frame time.
- **Not done.** Linux output (`fangsound/src/none.rs`; ALSA by `dlopen` would go there). Nobody has listened to any of it. The Rattle
  builds of the changed table in `tools/build-vk.sh` and of the new code are not run. A Windows game has no console, so a message such
  as a missing WAV file is not seen on a double click (`CONSOLE=1` builds it with one). bricks has no Vulkan version, so only roller
  is an exe.

Slices 5 and 6 both touch `app.rs`, `lib.rs`, `README.md`, `script.rs` and rattlibcheck: add blocks of your own at the end of the section they belong to, and do not reorder what is there.

### 3. Streets and ground

worldlib/src/street.rs (new: geometry and data), fangvk/shaders/street.glsl (new: the surfaces), hooks in town.rs, townprops.rs, look.frag and shadow.vert. Only with the look on; materials 26 to 28. world/streetcheck checks that the road heights are the same with the look on and off
and that every street corner carries its data (`bash tools/wsl.sh EXAMPLES=streetcheck tools/build-rustc.sh`, then build/streetcheck-rustc in WSL).

- **The dark line at the kerb's foot** was a gap: the kerb was a flat strip 2 units above the asphalt with no face, so the ground showed under it, in its own shadow (without the ambient occlusion the line stays). It has a face now, lit partly as the ground is.
- **Direction and distance across.** A street's corners carry data where other triangles carry a colour and a normal: the distance from the centre line, the road's direction, how far from a junction (where wheel tracks and cracks fade out), and half the asphalt's width. It goes through
  `Batch`'s smooth lists, which cover the first vertices of a batch: the ground, the water, then the roads. So the roads must stay right after the water in chunk.rs; streetcheck fails if they do not.
- Asphalt: chips of three sizes, soft repairs with sealed edges, cracks along and across, sealed tar lines, wheel tracks, drips, grit in the gutter, drains and manholes, all in the shader and filtered by the size of a pixel on the ground.
- Kerbstones and pavement slabs with joints, round all corners of a junction; a sloped gravel verge down to the ground (the tufts already keep 20 units off paving, so none grow on it); paths cut into slabs; paths and drives ramp up onto the pavement, a drive goes on to the road.
- Stop lines and crossings only at lattice junctions of three or four streets (`street::arm_marks`), so the roads between towns have none.
- Ground near the eye: short blades, worn soil, crumbs and pebbles over the colour of `meadow()` (which is unchanged, so the tufts match), gone by about 14 m.
- Organic streets: bends are mitred, the same surfaces follow them.
- Cost: at 1280 x 720 the frame is limited by the CPU and two street views showed no difference beyond noise (medians of three back-to-back runs: 6.40 base against 6.31 ms, and 7.20 against 6.96 ms). At 3840 x 2160, where the GPU shows, they cost 0.5 ms more
  (9.64 base against 10.17 ms), which is about 0.06 ms at 1280 x 720. Towns have 2 to 7% more triangles.
- Known fault: the gravel verge and the ramps lie over ground that walkers stand on (`lift` marks only the paving, as before), so feet there are drawn up to 7 units (21 cm) inside them.
- Not done: organic junctions have no rounded corners, crossings or stop lines. The stand-ins past the drawn chunks still show plain road.
- An older fault seen on the way (with `FANG_ORGANIC=1` the start position `FANG_VK_START` was lost, because the organic restart ran after it) is gone: towns are organic from the start.
