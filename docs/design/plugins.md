# Parts of the game as plugins of the engine

Status: proposed on 27 December 2026, nothing moved yet. The owner wants parts of the game to be usable in other games. This goes on from the layers of
`worldlib` (`world/worldlib/layers.txt`), whose next step was always the vehicles.

## What a plugin is

A crate that another game can add without taking ours:

1. It uses the engine and other plugins only, never `worldlib` or `survival`.
2. What it needs of a world it asks through a small trait, as `flightlib` does: `Ground` gives a height and a surface, and `FlatGround` is one to start with.
3. It has a README that can be read alone, and a small program in `examples/` that uses it without `world/`.
4. It proves memory-safe. To be a package on rattlebell it must also call no function of another language, so nothing that uses `fangvk` can be one.

The game uses the same crate. A plugin is not a copy.

## How far the parts are

| Part | Now | What is missing |
|---|---|---|
| Aircraft (`flightlib`) | uses `fang` only; the registry's proof accepts it | a name of its own, an example |
| Sounds (`fangsynth`) | uses `fang` only; accepted | a README |
| World from a seed (`worldgen`) | uses nothing; accepted | 45 public modules and no front: say which few are the interface. Its notice (FastNoiseLite), a README |
| Cars | about 5 files of `worldlib`; they ask `World` for ground and obstacles, `survival` for harm | a crate like `flightlib`: driving, drivetrain, meshes, dents |
| Boats, bicycles | the same, and the figure that sits on them | after the cars |
| Getting in and out, seats, a shared fleet | tied to the figure, the world and the network | stays in the game until the three above are out |
| People and their motion | the figure knows every way to sit, ride and fall (6 links up) | it must be handed a pose |
| Sky, weather, trees, streets | passes and shaders inside `fangvk` that are written for this island | a way to add a pass from outside; in the repository only, not as a package |
| Buildings and rooms | 100 modules that use each other in circles | not soon |

## Order

1. **The three that stand alone:** README, notices, an example each.
2. **Cars:** the pilot for taking something out of `worldlib`. Done when a small program drives a car over ground of its own, and the game's
   driving steps and pictures are the same bits as before.
3. **Boats and bicycles** the same way.
4. **People**, then **the passes of `fangvk`**.
