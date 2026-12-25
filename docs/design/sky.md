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
darker but enough to walk by. In survival, whose nights are
much darker as it is, a night never has less than 0.6 of a full moon's light (`DARK_LEAST`). No rule of the game reads any of it. The first night has a moon just short of full.

## What it costs

A still camera, `FANG_TIME=16`, the best of one to four usable runs each. Other agents' builds and flights shared the machine and single runs went up
to twice as high, so these are a rough guide: measure again on a quiet machine before relying on a difference under 1 ms.

| View | Frame | No clouds | Clouds before | Clouds now |
|---|---|---|---|---|
| Below the layer | 1280x720, both full size | 10.4 ms | 12.3 ms | 11.6 ms |
| Inside the layer | 1280x720, both full size | 9.0 ms | 11.2 ms | 12.1 ms |
| Below the layer | 1920x1080 as it comes: before full size, now half | 9.4 ms | 9.9 ms | 11.7 ms |
| Inside the layer | 1920x1080 as it comes: before full size, now half | 8.3 ms | 9.9 ms | 10.5 ms |

So a ray through the clouds costs more than it did (more steps to the sun, shorter steps far away), up to about half as much again inside them. If that is
too much, `STEP_LONG` and `LIGHT_STEPS` in the half-size variant (`LOW`) are the first things to relax; `STEP_LONG` of 60 brings back holes in small far clouds.

Of the open sky, 0.003% of the pixels flicker by more than 4 of 255 from frame to frame on the take-off run; before, 0.18%.
Frames of more than 1280x720 pixels now march at half size (before: more than 2560x1440). The night sky is a few lookups a pixel of open sky.

The table is of the first version. The thinner clouds need more samples; frames of more than 2560x1440 pixels therefore march at a third of the size
(`THIRD_ABOVE`). At 3840x2160 (Windows, best runs on a very busy machine) the first version took 13 to 14 ms a frame and the thinner clouds, still at half
size, 16 to 17; at a third, and with bases at different heights, they took 17 to 18 ms at cloud height where the first version took 14 to 18 in the same
minutes: up to about 3 ms more, and often less than the noise. The price of the third is a crawling line, a few pixels high, where a near cloud's base
passes in front of a bright far one.

### One loop

The thinner clouds made the clouds' pass twice as dear on the circuit at 1280x720 (`g.clouds` of `FANG_PERF`: 2.2 to 4.2 ms), and most of that was waiting: the
search for slivers, the way back to the surface and the way to the sun were loops inside the step's loop, and the card runs neighbouring pixels together, so
all of them waited for each in turn. Now `march` is one loop with one call of `cloud_density`, and `mode` says what the look is for. The pictures
are the same and the pass takes 1.7 to 1.9 ms. So:

- **Do not call `cloud_density` anywhere else in `march`.** With the way to the sun left in a loop of its own it was slower than before (5.3 ms).
- The search for a sliver is a golden section: every look but the first two serves twice, 6 looks instead of 10.
- `g_gap` lets a ray in long steps jump over the air under and above all that a cloud can reach over a place. Not one in short steps: it would go back and forth
  between the two until its steps ran out, and undersides had bites taken out of them.
- On large frames a pixel whose surface stands in the layer (a mountain) is marched at full size, unless the small march met nothing round it or the
  surface lies under every base there (`under_all`). At 3840x2160 (Windows) at cloud height beside a mountain with clouds on it, the clouds took 6.5 ms in all and
  now 4.4; the first version, whose clouds did not come down to that mountain, 3.2.

## What the march needs

Found by breaking them; each showed as a torn or stepped rim:

- **The same places for every ray.** With a random start in each pixel a thin rim was found in one pixel and not in the next: dots that crawled in flight.
- **A look for slivers** (`PEAK`): where a ray comes close to a cloud between two steps and goes away again, it searches the stretch in between. Without
  it slivers thinner than a step came and went, and a rim was a stack of see-through shells.
- **No cliffs in the weather map** (`soften` in clouds.rs). Spread evenly, a small cloud's cover rose from nothing to all in one texel; the billows
  could not shape it, and it was a smooth lump.
- **Short steps at the skin.** The first steps inside a cloud are a quarter, a half and three quarters of a full one. A full one is sampled beyond a thin rim's far side.
- **No step over 36 units** (`STEP_LONG`), and the first short one on the fixed places too. Far away longer ones jumped over small clouds in every other pixel.
- **Steps to the sun that grow slowly** (by 1.35). With 1.75 each step's end was a band on a cloud lit from low down.
- **The weather map read twice**, half a texel apart, or its texels show as flat faces.

## How thick a cloud is

The first version let one see about 20 m into a cloud: a hard skin, nothing wispy, and a white screen for an aeroplane inside. Now:

- `EXTINCTION` is about half of what it was, and the density rises slowly from the rim inwards; light on its way in still meets more (`SHADING`), for form.
- The rim is frayed by a noise drawn out along the wind, and small clouds and the outskirts of large ones are thin all through.
- Close to the eye a cloud is thinner still (`THIN_NEAR`, up to `THIN_FAR`), so that inside one the aeroplane and the folds going by can be seen.

## How high, and how many

- **No common floor** (`base_at` in cloud.frag). Real fair-weather clouds do share a height, because the air under them is alike, but not to the metre. The base
  drifts by up to 150 m either way over some kilometres, tall clouds hang lower than their neighbours and small ones higher, and undersides sag. `SWING`
  is the most all of that can add up to: the march and the steps to the sun look that much beyond the layer. The waves fit a whole number of times into `PERIOD`.
- The ground's shadows start at each cloud's own base; water mirrors them all at the common one.
- **Fewer** (`fair_cover` in worldvk's weather.rs): on a fair day 7 to 23% of the map has clouds, changing over 25 minutes; in a wind 24%; before, always 27%. `weather clear`
  leaves 3%, in practice none, and thin high streaks. Bad weather closes the sky as before. With few clouds the high sheets are fewer too (`few`).
- Smaller shreds close to the eye were tried and taken out: they drew hard-edged scraps inside a cloud, for more time.

## Limits

- No last frame to average with: at half size a cloud's rim is as soft as at half the resolution, and a
  low sun's rim shows faint lines when looked at closely.
- The two sheets are flat: they cast no shadow on the ground or on the heaps, and an aeroplane goes through them in a moment.
- The stars are a picture, not an almanac: 64 bright ones in their real places, turning about the pole; no planets.
