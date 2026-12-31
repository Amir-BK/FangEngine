# fangray

A renderer for small places seen from near: textured, physically based materials, and all light found by following rays on the card's ray cores
(Vulkan 1.2 with `VK_KHR_ray_query`, in compute shaders). It stands beside `fangvk`, whose bindings and window it uses, and does not replace it: the world is far too large
for it, and it runs neither in a browser nor on a card without ray cores. [`examples/warehouse`](../examples/warehouse/README.md) shows it.

- **`model`**: textured models. `tools/bake-model.py` makes `.fmdl` files from GLB files and from surfaces (colour, normals, occlusion, roughness, metal; block-compressed, with
  mipmaps); `Model::load` reads them and checks every count in them. `face`, `block`, `plank`, `pipe` put shapes together in code. It knows nothing of the card, so
  another renderer can use it.
- **`tracer`**: `Scene` (models, places, lights, the room), `Tracer::new`, `Tracer::frame(view, sky, quality, window)`, `Tracer::read`, `Tracer::label` (lines of text over the corner).
- **`gpu`, `sys`**: the device and the bindings; `tools/check-ray-layout.sh` compares them with Vulkan's headers.

## A frame

`trace` follows one path a pixel (more with `Quality::paths`): the sun, twelve tries at lamps and openings of which one is looked at, then up to four or five bounces; film and glass let light
through; the dust gives one place along the ray. `steady` carries light over from the frame before, `smooth` evens it out where it still trembles, `join` puts it on the
surfaces and smooths the edges, `glow` and `show` make the picture (exposure, AgX). When nothing moves, frames are added up: first smoothed ones, clean after a second, and
between frames 1500 and 4000 the plain ones take over, which are smoothed nowhere.

After a change to `shaders/` run `bash tools/wsl.sh tools/shaders-ray.sh`; it writes `src/spv.rs`.

## Limits

- Windows only for a window. Built with `rustc` only: not tried with the Rattle compiler (`sys.rs` has a `union`, which it lacks), and not proved.
- Things stand still: a scene is loaded once. Moving things need their tree of places built again each frame, and motion for `steady`.
- Single paths that find something very bright are held to a bound that follows the exposure, so very strong small reflections come out a little too dark.
- 1024 textures, 1 texture coordinate a corner, no transparency by picture (leaves), no displacement.
