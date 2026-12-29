# Weather

Rain, thunderstorms, snow, blizzards and wind in the world, after ZombieGame's (`weather.js`, `public/engine/weather/`). On in every way to play since 2026-12-27 (the owner: "everything should"); off with
`FANG_WEATHER=off` or `FANG_PLAIN=1`, and then every frame and every text is byte for byte as before.

## Decisions

- **The rules are an exact port, the drawing is our own.** What the weather is (which spell, how strong, the wind, a gust, where lightning strikes, how much snow lies, how wet
  the ground is) is a pure function of the world's seed and of seconds, in `worldgen/src/weather.rs`, compared number for number with the JavaScript by
  `tools/golden/weather.mjs`. How it looks is written for this renderer; the original's look numbers are taken where they fit.
- **Three layers.** `worldgen/src/weather.rs`: the rules, no state of the game. `worldlib/src/skies.rs`: `Skies`, the state in `Game` (`game.skies: Option<Skies>`), moved on by the
  steps' own dt, never by a clock on the wall. `worldvk/src/weather.rs`: what is drawn. Nothing in the first two knows how it is drawn.
- **Switch.** `FANG_WEATHER=auto` (the seed's own spells) or `clear`, `windy`, `rain`, `storm`, `snow`, `blizzard` (held); the console's `weather WORD` the same while playing.
  A change by hand eases in over some seconds, `FANG_WEATHER` starts with the ground already wet or white. Without the switch it is `auto` wherever there is the richer look: launcher, battle royale, browser, online ("As built: everywhere").
- **It is seen in the richer look** (`FANG_VK_LOOK=1`), and brings a time of day with it (12:00 if none is set): the weather changes the block of light that `daylight.rs` already
  sends, so the scenery, the sky, the distant ground and the clouds stay one picture. All shader code for it is inside `LK_TIME`: the pictures without a time cannot change.
- **Survival reads it as the original does**: in rain zombies see (up to 35 %) and hear (up to 40 %) less far. Being cold and wet waits for the slice that brings warmth.

## What draws what

| Thing | How |
|---|---|
| Light | sun and shadows fade, sky and ambient go grey (storm: slate), stars and moon go, exposure as it was; lamps and windows come on in a dark storm |
| Clouds | the share of the sky covered rises (`Gpu::close_sky`), the wind drives them faster (their clock runs faster) |
| Haze | rain and snow thicken the air near the ground: a haze with a density and a height, in `lk_haze`, so that from an aeroplane it lies below |
| Ground | wet: darker, glossy, puddles where it is level, on soil too, with a rim and rings in them ("As built: puddles"); snow: by the way a surface faces, soft ground first, roads later and never all |
| In the air | streaks and flakes in two boxes round the camera, repeating through the world; none under a building's roof. The air goes along with a camera that moves (below) |
| Plants and trees | grass, flowers, bushes, trees and the trees' shadows bow with the wind's direction and strength, in gusts that run over the land |
| Lightning | the strikes of the rules: a flash of the sky and the light, and a bolt; never more than three flashes a second |

## What is heard

With the sound on (`FANG_VK_SOUND=1`) and weather on. Everything is synthesised (`docs/design/audio.md`), from three patches in `sounds/`; the game only says what the weather is.

| Sound | What it follows |
|---|---|
| `rain` | how hard it rains and how much of a storm it is: the wash of all drops, louder and brighter in a storm, and single drops over it that crowd as it rains harder. In a car or a cockpit drops drum on the roof |
| `gale` | the strength of the wind **with the gust of the moment**, over the breeze that is always there: three bands that whistle higher as it blows harder. Silent below a strength of 0.3, softer and lower in snow. A blizzard adds the hiss of driven snow |
| `thunder` | one for every strike, from the side where it struck. Within 3,500 units it cracks, the more the nearer; the farther off, the longer, duller and fainter it rolls |

- **The rules are ported, the timbre is a patch.** Loudness and pitch of the wind, what walls take away and the delay, loudness, crack and length of a thunder are `worldgen/src/weather_sound.rs`, compared
  with ZombieGame's `weather-sound-look.js` by the same golden check as the weather. Its numbers for the rain, the drops and the shape of a roll are knobs of the patches, to be tuned by ear.
- **Indoors** everything loses half its loudness and what is above 600 Hz; **in a car** or a cockpit a quarter and what is above 3,500 Hz. A car counts as closed although the camera is behind it, as in the original.
- **Thunder waits for its distance**: 2,500 units a second, at most 5 s, as in the original. That is the distance of the rules; the bolt is drawn eight times farther off, so by the eye the sound comes at about 600 m/s.
- **Every strike thunders**, also one whose flash was held back because another had just been. Strikes are looked for within 6,000 units, as in the original, so the end of the curve (silence at 12,000) is not reached.
  At most three ring at once; of four the quietest is left out, and the log says so.
- **Thunder is kept in `Skies`** (`claps`), on the weather's own clock: a pause holds back what is still on its way, and the same strike always gives the same thunder.
  The menu and the F8 question both stop that clock: a thunder due meanwhile comes after them, one that already rings rings out, and rain and wind go on sounding.
- **In the browser** it is the same mixer and the same patches; mixing everything in a storm takes about 1.5% of a core there, 0.6% without weather. The page keeps 80 ms of sound, so below about 12 frames a second any sound has gaps, this one too.
- **Height**: no drop is heard landing from 120 m above the ground on, only those on the roof of the cockpit; above the clouds there is no rain and no snow.

## Not in these slices

Tracks in the snow, wet or white cars that shed it, warmth, slippery roads, wind on aeroplanes.

## As built

- **Off is as before.** Pictures without `FANG_WEATHER`, with and without a time of day and clouds, hash the same as before the slice. That needed branches in the shaders: a term
  that is zero still changes how a driver rounds the sum around it (six pixels of a meadow, by the shadow of the flat clouds).
- **The rules** agree with the JavaScript in 702,822 numbers to 1.1e-12 (`tools/check-weather.sh`, then `tools/golden/weather.mjs` where node is).
- **A bolt is drawn eight times farther off than it strikes.** The rules let it strike within 6,000 game units, which is 180 m; here one looks to the horizon.
- **Lightning is rare**: about four strikes a minute within reach in a full storm, with quiet minutes between, as in the original.
- **Above the clouds the sun shines**: the gloom goes between 270 and 400 units of the camera's height (810 to 1,200 m).
- **Costs**: with the weather off none that can be measured. On, measured in pairs in one run (40 frames with, 40 without; street, 1280 x 720) while other agents kept the
  machine at a load of about 35, so that frames took 12 to 24 ms: a storm 0.6 to 2.4 ms, a blizzard 0.6 to 2.7 ms, rain 0.3 ms, a storm in flight 0.5 ms. Building the drops is
  0.35 ms (storm) and 0.55 ms (blizzard) of that on the CPU; the closed clouds cost nothing. The budget of about 1 ms a frame is **not shown to be kept**: measure again on a quiet
  machine. The number of drops (`DROPS`, `FLAKES` in `worldvk/src/weather.rs`) is what to turn down.
- **The seam to the distant ground** (`check-pop.sh --quick`): 0.7 % of its pixels differ in snow, 6.7 % on a clear day.

Not done: the distant stand-in trees and the plain trees (without the richer look) stand still, and the clouds drift one way whatever the wind; puddles lie under porches too; the rain is kept off by a building's box, so a
porch or a tree gives no shelter; there is no fog spell in the rules, as the original has none (mist is our own, "As built: mist"); the hour of the weather is not saved, a run starts at the seed's first spell.

## As built: mist

- **What was wrong.** Survival had fog every night: the linear fog of the scenery drawn in to 186 m. It hid all that stood behind it in the colour of the horizon, but not the sky. After
  sunset the horizon glows red and the sky over it is blue, so mountains stood there as flat red cut-outs; and from an aeroplane there was no ground.
- **A layer on the low ground** (`weather.glsl`, `wx_mist`): as thick as at its foot for 15 m down, thinner by e with every 15 m up. What a ray loses in it has a formula, so nothing is
  marched. Three looks at a noise that drifts with the clock make banks of it. It lies over the scenery, the distant ground, the sky and the clouds alike, so hills stand out of it and
  it is thin from above. Its foot is the lowest ground within 60 units (180 m) of the camera, eased.
- **Its light** is that of the sky all round and of the sun or moon behind it, not the horizon's.
- **When** (`weather.rs`, `mist_of`): about two nights in five, by the seed and the night's number, and after a wet day; it gathers after dusk, is thickest before dawn and gone by half past nine. Wind and
  rain drive it off. `weather clear`: none; `weather mist` (or `FANG_WEATHER=mist`): all of it at any hour. The rules stay an exact port: the amount is made in `worldvk`, no rule of the game reads it.
- **The far haze** of an evening (`lk_air_way`): with the sun low or gone a mountain takes the colour of the sky it stands against, not of the horizon under it. By day as before.

## As built: the wind, and weather that does not fly at the camera

- **What was wrong.** Drops had their place in the world and the streaks showed their way as the camera sees it. That is right, and looks wrong: a drop falls at 9 m/s and a flake at
  1.3, so to somebody who runs (5.5 m/s) or drives all of it comes straight at the eye. Now the air goes along with the camera, but for `own_way`: the camera's own speed counts in full
  up to about 1 m/s (snow 0.3) and by its logarithm beyond. Running leans the rain by about 12 degrees, flight at 60 m/s by about 25. The speed is eased, so a turn of a camera behind the figure does not whip the rain about.
- **Rain comes in sheets** (`sheet`): the share of drops that fall at a place follows a pattern that the wind carries over the land.
- **The wind in what grows** (`shaders/wind.glsl`, `Gpu::look_wind`). One float carries direction and strength, as the 128 bytes of push constants were full but for that one. The way the wind has come is summed on the
  CPU and taken off the plants' places, so gusts travel with it and nothing jumps when it turns or grows. Without weather the float is 0 and a branch keeps the old small sway: pictures without `FANG_WEATHER` were the same to the byte.
- **The windsocks** (`worldlib/src/windsock.rs`, drawn by `worldvk/src/sockdraw.rs`) hang on a chain of eleven joints that `Skies::wind` and `blow` push, in steps of 1/120 s of the game's time. The wind is the same
  everywhere, so one chain does for every airfield, near and far. The clouds do not turn with this wind (`cloud.frag` has its own, fixed), and aircraft do not feel it. `tools/check-weather.sh` checks how the sock hangs.
- **Drops keep their fall whatever the camera does**, so where one is now depends on the camera's way too. A tape replays that way, so it still plays the same (`tools/check-tape.sh`).

## As built: everywhere

- **One place** says it (`settings::weather`): the switch, else `auto`; nothing with `FANG_PLAIN=1`, and nothing on a tape that has no word of it, which was recorded without. A new tape always has the word. A scene ([scenes.md](scenes.md)) has the weather it names, else none.
- **A round of battle royale** begins somewhere in the first day of its island's weather (`Royale::weather_from`, by the round's seed), with the ground as the hour before has left it. The first minutes of
  every world are dry, and a round is hardly longer than those.
- **Online it goes by the server's clock.** Every report has the server's step; the weather is a function of the seed and of seconds, so nothing new is sent (`Skies::keep_to`). A client that is a little off
  catches up, one that is more than 20 s off is set, with the ground as it should be by then. `weather WORD` is not for a shared world. A server that is started again begins at the first spell again.
- **The server's zombies do not know of it**: they see and hear as far as in dry weather. That needs the rules in plain Rattle.

## As built: puddles

- **What was wrong.** Puddles were there from the first slice and nobody saw them. On a road they were dark stains without an edge; on grass and forest floor at most 2.5 % of the level
  ground had one, where ZombieGame has about a fifth; the rings were 6 cm wide.
- **Now** (`weather_scene.glsl`, `wx_puddle`): ZombieGame's shares and its way of growing (`puddle-mask.js`: small ones first, which then run together), with our own noise. Up to 4.4 degrees of slope
  they are whole, up to 8 they get smaller. Round them the ground is soaked dark, and a thin bright line marks where the water ends.
- **They give back more of the sky than still water does** (a fifth from straight above, not 4 %): with the true share a puddle at one's feet is a stain again. Only the sky and the lamps are in
  them, no trees and no houses.
- **Distance.** They fade before a pixel covers 1.3 units; wet soil is as dark near as far (0.30), so no line runs where the chunks end.
- **Pictures only.** Nothing in the game knows where a puddle is: no splash, no sound, no slip. ZombieGame's splashes need the same noise on the CPU, bit for bit.

## As built: breath

- **People's breath shows when it is cold** (`worldvk/src/breathdraw.rs`): the player, those who are not players, the others online, riders, rowers and the actors of a scene. Not the dead, nor the zombies, so breath also
  tells who is alive. Nobody has any in the water, in the air or behind the panes of a car or an aircraft.
- **Cold** is `Skies::chill`, 0 to 1: while it snows, as long as snow lies, and always up where the summits are white. Neither night nor rain is cold. In a house it is six tenths of that, in the bunker nothing. There is no temperature
  in the rules; when warmth comes, this is the place to ask it.
- **It goes with the chest** (`Motion::exhale`): 16 breaths a minute at rest, 45 thicker ones after a sprint or badly hurt, none while Shift holds the breath. Figures made at one moment start at different points of it.
- **A wisp stays where it was breathed**, slows down, rises and goes with the wind. One's own is a third as thick while one aims over the shoulder, and down the sights there is none.
- **Drawn as the dust and smoke are** (`Puff::breath`), but it is seen nearer to the eye, lets the light through, and says nothing to the passes after the scene (`gpu/puff.rs`, `BREATH`): with dust's own veil the whole
  picture changed a little with every breath. It thins out from 27 m and ends at 39 m. In mild weather nothing is drawn and the player's figure
  is as before; other people sway each in a time of their own.
- **To see it:** `bash tools/film.sh world/scenes/breath.scene`. `weathercheck` has the rule and the rhythm (`cold.rs`).

## As built: the sound

- **Off is as before**: without weather the six older recordings of `tools/hear-world.sh` and the 80 older sounds of `tools/hear.sh` have the same samples as before the slice.
- **The rules** agree with the JavaScript in 1,464 more numbers, to 2e-12.
- **`tools/hear-world.sh rain wind thunder`** (45 s) records the world and holds the recording against the log. Rain at 1 to 2 kHz: -43 dB in the open, -63 in a house, -47 in a car and -61 there after `weather clear`.
  The wind's band follows its strength with a correlation of 0.94, from a calm through `weather windy` with its gusts; driven snow brings 11 dB above 4 kHz. Three strikes, 2,138, 496 and 5,370 units
  away: each thunder begins within 20 ms of when it is due and stands 9 to 13 dB over the second before (250 to 500 Hz). A thunder made late or taken out of the log makes the run fail.
- **Loudness** was set by numbers: full rain a little under the footsteps, a storm 6 dB over that, a near thunder about as loud as a pistol. **Nobody has listened to it yet.** The first knobs to turn: `level` in each patch, `carry` for far thunder,
  `sharp` for how much the wind whistles, `drum` for the roof of a car.
- **Cost** (`hear.sh speed`, with rain, wind and crack at their full: `speed rain open rain=1 storm=1`): 0.2 % of a core for each voice of rain, wind or thunder, the same as the breeze; one of the runs on a machine under
  load showed up to 0.4 %. Rain and wind are two voices each, one on each side, so a storm with three thunders takes about 1.4 %, on the sound's own thread. Without weather nothing.

Not done: rain sounds the same on a road, on grass and on water; the engine and the tyres of a car are not muffled in it, as before; a porch or a tree gives no shelter for the ear either.
