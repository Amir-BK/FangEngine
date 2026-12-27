# fangsynth - game sounds written as text

A **patch** is a text that says how a sound is made: oscillators, noise, filters, pipes and arithmetic. The game drives its inputs while it sounds,
such as the revolutions of an engine. A **mixer** plays many of them at once, each at its place, and gives 16-bit stereo at 44,100 Hz. There are no
recordings in it, and no sound device: you get samples and play them with whatever you have, or write a WAV file.

Uses [fang](https://github.com/Amir-BK/FangEngine/tree/master/fang) for its vectors and nothing else. MIT.

```
bell add fangsynth
```

## A first sound

```rust
use fangsynth::patch::parse_patch;
use fangsynth::voice::Voice;
use fangsynth::RATE;

const HUM: &str = "patch hum
in    rpm     900       600..3000   What the game drives
knob  level   0.5       0..1        Loudness
low   = saw      hz=rpm/60
high  = pulse    hz=rpm/30 width=0.3
both  = 0.6*low + 0.4*high
soft  = lowpass  in=both hz=rpm/3
out   = level*soft
";

fn main() {
    let patch = parse_patch("hum", HUM).unwrap(); // an error names the line and what is wrong with it
    let rpm = patch.input("rpm").unwrap();
    let mut voice = Voice::new(&patch, None);
    let mut piece = vec![0.0f32; RATE / 60]; // a sixtieth of a second, 1.0 is full scale
    let mut loudest = 0.0f32;
    for frame in 0..120 {
        voice.set(&patch, rpm, 900.0 + 15.0 * (frame as f32));
        voice.render(&patch, &mut piece);
        for s in piece.iter() {
            loudest = loudest.max(s.abs());
        }
    }
    println!("two seconds, {}", if loudest > 0.1 && loudest < 1.0 { "heard and not too loud" } else { "wrong" });
}
```

It prints:

```text
two seconds, heard and not too loud
```

`bins/bicycle_bell` goes on from here: the mixer, a sound that is played once, one that rides past from left to right, and a WAV file
(`bell x fangsynth bicycle_bell` once it is published).

## Patches

One line each, read from top to bottom. A line uses only names from the lines above it.

| Line | |
|---|---|
| `patch NAME`, `about TEXT`, `# ...` | its name, what it is, a comment |
| `in NAME DEFAULT [UNIT] LOW..HIGH [smooth N ms] [TEXT]` | what the game drives |
| `knob NAME DEFAULT [UNIT] LOW..HIGH [TEXT]` | what a person turns |
| `pick NAME DEFAULT ONE\|TWO\|THREE [TEXT]` | a knob with words for values: 0, 1, 2 |
| `once SECONDS` | it is played once and is over after so long, not held |
| `NAME = BLOCK key=VALUE ...` | a step made by a block; no blanks inside a value |
| `NAME = VALUE` | or by arithmetic: `+ - * / ( ) min max clamp pow` |
| `out = ...` | the last step, which is what is heard |

The blocks (`patch::blocks()` lists them with their keys and defaults): `sine` `saw` `pulse` `noise`, the filters `lowpass` `highpass` `bandpass`,
`tube` (a pipe open at one end), `drive` `limiter`, `grains` (rain, gravel, fire), `envelope` (one rise and fall), `engine` (the pressure pulses of a
four-stroke engine, by cylinders and layout), and the slow ones `drift` `clock` `chance`.

**Presets** set the knobs of a patch: `preset NAME`, `label TEXT`, then a knob and its value on each line. `parse_presets(file, text, &patch)` reads
them, and `Voice::new(&patch, Some(&preset))` or `Mixer::add(patch, presets)` takes them.

## Many sounds at their places

`Mixer::add` gives a patch a number. Every frame, `hear` takes the list of all that is heard now, each with a `key` that stays the same while it
lasts: what is new in the list starts, what is gone fades out. `render` then fills left and right in turn. `place(at, right, near)` turns a place
seen from the listener (metres) into loudness, side and dullness, and `doppler` gives the factor for the pitch.

At most 48 voices sound at once (20 in a browser build); `Mixer::dropped` counts those that found none.

## What to know

- The same patch and inputs give the same samples.
- Inputs outside their range are held at its end; a number that is none counts as the default.
- Proved memory-safe by Rattle; that says nothing about how it sounds.
- FangEngine's own sounds are in `sounds/` of its repository, some forty files to learn from. They are not in this package.
