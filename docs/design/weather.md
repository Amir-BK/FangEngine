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
  A change by hand eases in over some seconds, `FANG_WEATHER` starts with the ground already wet or white. `tools/fly.cmd` and `tools/survive.cmd` set `auto`.
- **It is seen in the richer look** (`FANG_VK_LOOK=1`), and brings a time of day with it (12:00 if none is set): the weather changes the block of light that `daylight.rs` already
  sends, so the scenery, the sky, the distant ground and the clouds stay one picture. All shader code for it is inside `LK_TIME`: the pictures without a time cannot change.
- **Survival reads it as the original does**: in rain zombies see (up to 35 %) and hear (up to 40 %) less far. Being cold and wet waits for the slice that brings warmth.

## What draws what

| Thing | How |
|---|---|
| Light | sun and shadows fade, sky and ambient go grey (storm: slate), stars and moon go, exposure as it was; lamps and windows come on in a dark storm |
| Clouds | the share of the sky covered rises (`Gpu::cloud_cover`), the wind drives them faster (their clock runs faster) |
| Haze | rain and snow thicken the air near the ground: a haze with a density and a height, in `lk_haze`, so that from an aeroplane it lies below |
| Ground | wet: darker, glossy, puddles where it is flat, rings in them; snow: by the way a surface faces, soft ground first, roads later and never all |
| In the air | streaks and flakes in a box round the camera, places a pure function of time; none under a roof |
| Lightning | the strikes of the rules: a flash of the sky and the light, and a bolt; never more than three flashes a second |

## Not in this slice

Sound (rain, thunder, wind with the weather): the branch `audio-design` rewrites every sound file; it comes after that is merged. Tracks in the snow, wet or white cars that shed it,
warmth, slippery roads, wind on aeroplanes.
