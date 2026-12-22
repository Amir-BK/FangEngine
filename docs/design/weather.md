# Weather

Rain, thunderstorms, snow, blizzards and wind in the world, after ZombieGame's (`weather.js`, `public/engine/weather/`). Off by default, and then every frame and every
text is byte for byte as before.

## Decisions

- **The rules are an exact port, the drawing is our own.** What the weather is (which spell, how strong, the wind, a gust, where lightning strikes, how much snow lies, how wet
  the ground is) is a pure function of the world's seed and of seconds, in `worldgen/src/weather.rs`, compared number for number with the JavaScript by
  `tools/golden/weather.mjs`. How it looks is written for this renderer; the original's look numbers are taken where they fit.
- **Three layers.** `worldgen/src/weather.rs`: the rules, no state of the game. `worldlib/src/skies.rs`: `Skies`, the state in `Game` (`game.skies: Option<Skies>`), moved on by the
  steps' own dt, never by a clock on the wall. `worldvk/src/weather.rs`: what is drawn. Nothing in the first two knows how it is drawn.
- **Switch.** `FANG_WEATHER=auto` (the seed's own spells) or `clear`, `windy`, `rain`, `storm`, `snow`, `blizzard` (held); the console's `weather WORD` the same while playing.
  A change by hand eases in over some seconds, `FANG_WEATHER` starts with the ground already wet or white. `tools/survive.cmd` sets `auto`; `tools/fly.cmd` does not, as it has not got the richer look.
- **It is seen in the richer look** (`FANG_VK_LOOK=1`), and brings a time of day with it (12:00 if none is set): the weather changes the block of light that `daylight.rs` already
  sends, so the scenery, the sky, the distant ground and the clouds stay one picture. All shader code for it is inside `LK_TIME`: the pictures without a time cannot change.
- **Survival reads it as the original does**: in rain zombies see (up to 35 %) and hear (up to 40 %) less far. Being cold and wet waits for the slice that brings warmth.

## What draws what

| Thing | How |
|---|---|
| Light | sun and shadows fade, sky and ambient go grey (storm: slate), stars and moon go, exposure as it was; lamps and windows come on in a dark storm |
| Clouds | the share of the sky covered rises (`Gpu::close_sky`), the wind drives them faster (their clock runs faster) |
| Haze | rain and snow thicken the air near the ground: a haze with a density and a height, in `lk_haze`, so that from an aeroplane it lies below |
| Ground | wet: darker, glossy, puddles where it is flat, rings in them; snow: by the way a surface faces, soft ground first, roads later and never all |
| In the air | streaks and flakes in two boxes round the camera, repeating through the world; none under a building's roof |
| Lightning | the strikes of the rules: a flash of the sky and the light, and a bolt; never more than three flashes a second |

## Not in this slice

Sound (rain, thunder, wind with the weather): the branch `audio-design` rewrites every sound file; it came in while this was made, so the sound of the weather is the next slice. Tracks in the snow, wet or white cars that shed it,
warmth, slippery roads, wind on aeroplanes.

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

Not done: plants do not sway more in a wind (only the clouds, the rain and the snow feel it); puddles lie under porches too; the rain is kept off by a building's box, so a
porch or a tree gives no shelter; there is no fog spell, as the original has none; the hour of the weather is not saved, a run starts at the seed's first spell.
