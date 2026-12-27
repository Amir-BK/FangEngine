## Example: 2D lights (`examples/radiance/`, about 700 lines)

A top-down room with walls, coloured lights and a patch of fog. You move a box around and switch
its lamp on and off. Light, soft shadows and colour mixing are solved for the whole 256 x 128 grid
every frame.

![2D lights](../../docs/radiance.gif)

The lighting method is reciprocal holographic radiance cascades, by Orion Reed:
[write-up and interactive demo](https://orionreed.github.io/radiance/reciprocal-hrc/),
[announcement](https://x.com/OrionReedOne/status/2134462440645808482). It builds on radiance
cascades (Alexander Sannikov) and holographic radiance cascades (Freeman, Sannikov and Margel).
`hrc.rs` is an independent implementation written from Reed's description and short PyTorch
listing. His listing gets the light by differentiating an energy with automatic differentiation;
Rattle has none, so this version runs the transposed merge by hand.

- **Checked against its own definition, not against Reed's code.** `check.rs` confirms on a random
  16 x 16 scene that the result equals the derivative of the energy (finite differences, agreement
  to 5e-7) and that light from p to q equals light from q to p. It has not been compared number for
  number with the original.
- **Direct light only.** Walls block and fog absorbs, but nothing bounces.
- **Speed.** About 14 ms a frame (about 70 frames/s headless) with the two families of lines on two
  threads; Rattle `-O3` and `rustc -O` are level, and the Rattle dev build takes about 22 ms.
- **Proved.** It is in `tools/prove.sh` with the other examples, threads included.
- **Same output everywhere.** Rattle dev, Rattle `-O3` and `rustc` give the same final frame on a
  scripted run through all three rooms, threads included.

Controls: arrows move, Space switches
the lamp, Enter the next room.
