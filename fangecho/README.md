# fangecho

What the walls round an ear do to a sound. You give it plain upright boxes (walls, floors, ceilings, and furniture as `SOFT`, which swallows
sound but stops no way), the height of the ground and the places a
sound gets through (open doorways, windows, corners of houses). It tells you which echoes come back, how long and how dull the place rings, how
much of the sound goes off into the sky, and which way a sound takes to the ear when a wall is between. It uses the engine's `fang::math` only,
and has no clock and no chance in it: the same boxes give the same answer in every build.

```rust
use fangecho::scene::{BRICK, GRASS};
use fangecho::{Scene, Tracer, Wall, Ways};

// One brick wall, 30 m long, 20 m east of the ear. x and y lie flat, z is up.
let wall = Wall { x: 20.0, y: 0.0, ux: 0.0, uy: 1.0, hu: 15.0, hv: 0.15, z0: 0.0, z1: 6.0, stuff: BRICK };
let scene = Scene::new(vec![wall], Vec::new(), 0.0, GRASS);
let mut tracer = Tracer::new(600);
tracer.begin([0.0, 0.0, 1.7]);
while !tracer.step(&scene, 60) {} // in a game: one step a frame
let answer = tracer.answer();
for echo in &answer.echoes[..answer.count] {
    println!("after {} s, {} as loud as at 1 m", echo.late, echo.gain);
}
let way = Ways::new(&scene).find(&scene, [0.0, 0.0, 1.7], [30.0, 0.0, 1.7]);
println!("heard {} times as loud as in the open, up to {} Hz", way.gain, way.hz);
```

A `Ways` remembers which openings see each other, so make a new one when the scene changes. `examples/echocheck` checks all of it on made-up walls;
`echocheck time` prints how long the work takes.

## What it does not do

- It answers for the ear only: a shot far off rings as the place where it is heard, not as the place where it is fired.
- A sound bends only by way of the openings you give it. There is no bending round a wall otherwise.
- The sharp slap straight back off a wall is found only for walls that one of the rays hit first, so a small wall far off can be missed. Echoes
  off two walls in turn are only in the scattered part.
- Two echoes within 8 ms of each other are one, even when they come from opposite sides.
- Walls are upright boxes. No slopes, no roofs at an angle, no moving things.
- It plays no sound.
