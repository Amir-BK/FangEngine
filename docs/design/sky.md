# The sky: clouds in layers, air, and the night

Asked for: better clouds that stay cheap and fit the style, layers of cloud for the aircraft, an atmosphere with haze and scattered light, and a night
sky with phases of the moon. It is all part of the richer look (`FANG_VK_LOOK=1`); the clouds need `FANG_VK_CLOUDS=1`, the air and the night a time of day.

## What was wrong

- The heaps stood evenly to the horizon, all about as large, with little open sky between them.
- They were lit like clay: a hard skin, a flat grey underside, no light through thin parts.
- Nothing was above them. From an aeroplane on top the sky was an empty gradient.
- One veil of haze whatever the height; no shafts of light. One moon, always full; stars of one kind, spread evenly, that stood still.

## Why not Cloud Lab itself

[Cloud Lab](https://github.com/lovisdotio/cloud-lab) (MIT) draws one formation in a box from volumes baked for each seed, with up to 1024 steps a ray and
the last frames to average over. Our sky has no end, repeats nothing for 23 km, keeps no last frame and has to run in a browser. So our own march
stays, and what makes Cloud Lab's clouds good is taken over in small: shapes put together from lobes of unequal size, and light that goes through a
cloud in several orders, each reaching deeper and spreading wider than the one before.

## The layers

| Layer | Height | How it is drawn |
|---|---|---|
| Cumulus | 690 to 1,560 m, as before (the weather and the lightning count on it) | marched |
| Altocumulus, a deck of small cells with holes | 2,400 m | a sheet crossed once a ray |
| Cirrus, drawn-out ice | 7,200 m | a sheet crossed once a ray, on a curved Earth |

A sheet is seen from below and from above, passes in front of or behind the others by the way the ray goes, and thins out round an eye that flies through it.

## The moon

A month is eight days of the game, so that every night differs from the last. The moon goes round as the real one does: a new moon is up by day, a
full one all night, the first quarter sets about midnight. Its light on the ground follows its phase and its height; without it there is starlight, which is
darker but enough to walk by. No rule of the game reads any of it. The first night has a moon just short of full. `FANG_MOON=0..1` sets the phase at
the start (0 new, 0.5 full).

## What it costs

1920x1080, a still camera on a GPU that other agents shared (wall-clock; differences under about 15% are noise):

| View | No clouds | Clouds before | Clouds now |
|---|---|---|---|
| Below the layer, clouds to the horizon | 9.4 ms (on a quieter machine) | 11.6 ms | 11.7 ms |
| Inside the layer | 8.3 ms | 9.9 ms | 10.5 ms |

Of the open sky, 0.003% of the pixels flicker by more than 4 of 255 from frame to frame on the take-off run; before, 0.18%.
Frames of more than 1280x720 pixels now march at half size (before: more than 2560x1440). The night sky is a few lookups a pixel of open sky.

## What the march needs

Found by breaking them; each showed as a torn or stepped rim:

- **Short steps at the skin.** The first steps inside a cloud are a quarter, a half and three quarters of a full one. A full one is sampled beyond a thin rim's far side.
- **No step over 36 units** (`STEP_LONG`), and the first short one on the fixed places too. Far away longer ones jumped over small clouds in every other pixel.
- **Steps to the sun that grow slowly** (by 1.35). With 1.75 each step's end was a band on a cloud lit from low down.
- **The weather map read twice**, half a texel apart, or its texels show as flat faces.

## Limits

- No last frame to average with: at half size a cloud's rim is as soft as at half the resolution.
- The two sheets are flat: they cast no shadow on the ground or on the heaps, and an aeroplane goes through them in a moment.
- The stars are a picture, not an almanac: 64 bright ones in their real places, turning about the pole; no planets.
