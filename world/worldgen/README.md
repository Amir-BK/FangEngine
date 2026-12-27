# worldgen - an island from a name

Give it a name and a size, and there is an island: hills, cliffs and beaches, lakes and rivers, forests and swamps, towns with streets and names of
their own, roads that join them, grass runways, and weather. The same name gives the same island on every machine. It draws nothing:
it answers questions, and the picture is yours to make.

It uses nothing but Rattle's standard library. MIT, with two notices in `THIRD-PARTY-NOTICES.md`.

```
bell add worldgen
```

## A first island

```rust
use worldgen::land::{Land, Size};

fn main() {
    let mut land = Land::island("hollow-creek", 2.0); // the name, and about how many kilometres from the middle to the shore
    for p in land.places() {
        let size = match p.size {
            Size::Hamlet => "hamlet",
            Size::Village => "village",
            Size::Town => "town",
        };
        println!("{}, a {} at {:.0} {:.0}", p.name, size, p.x, p.y);
    }
    let here = land.at(300.0, 200.0); // metres: x east, y south
    println!("{:.1} m above the sea, {}", here.height, if here.water.is_some() { "wet" } else { "dry" });
    println!("{} roads, {} runways", land.roads().len(), land.runways().len());
}
```

It prints:

```text
Staraya Dubrava, a town at 0 0
Sosnovka, a hamlet at -346 -1238
Novaya Dubrava, a hamlet at 1152 115
Vzletny, a village at -115 950
40.6 m above the sea, dry
29 roads, 1 runways
```

`bins/island_map` draws the map of an island into `island.ppm` and prints its weather (`bell x worldgen island_map` once it is published).

## The interface: `worldgen::land`

Metres everywhere: x runs east, y south, (0, 0) is the middle of the island, heights are above the sea.

| | |
|---|---|
| `Land::island(name, km)` | makes the island, 1.5 to 24 km; lays its rivers, towns and roads, which takes a second or a few |
| `at(x, y)` | what is there: `height` of the ground, `water` (the height of its surface, if any), metres to the nearest `road`, `forest`, `swamp` |
| `shore(x, y)` | metres to the shore, below 0 at sea; much quicker than `at` |
| `places()` | towns, villages and hamlets, with names, sizes and circles |
| `roads()` | the roads between them as lines; the streets in a town are only in `at(..).road` |
| `runways()` | grass runways of 600 m, with the height of the level ground they lie on |
| `weather(seconds)` | the weather and the wind so long after the world began: `spell` (`weather::WORDS` names it), `intensity`, wind `strength` and `gust` from 0 to 1, `dir` in radians |

The ground is worked out in squares of 30 m and the last 256 are kept, so ask for neighbours one after the other. At a waterfall `water` runs
down as a slope and not as a step.

## The other modules

There are some fifty more, and they are public because FangEngine's game is built on them: lots and house plans, furniture, signs, bridges, ski lifts. They
work in game units (100/3 to a metre, `land::UNITS_PER_METRE`) and **change whenever the game needs it**, in any version. `Land::seed` gives the seed they
take. Of use on their own are `noise` (value noise), `weather` (`Timeline`, `Winds`, lightning in `strikes_in`), `townname` and `houseplanner`.

A new version may also change the island a name gives. A game that keeps things in its worlds should stay on one version.

## What to know

- Proved memory-safe by Rattle. That does not say that an island is a good one.
- Many modules are ports of an earlier game of the same author, written in JavaScript, and agree with it to the last bit; comments name its files.
