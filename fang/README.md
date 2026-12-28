# fang

A small software 3D engine in Rattle's Rust dialect: it needs only `std`, and `rustc` builds it too. It draws into memory. There is no
window, no sound and no GPU in this package; the [FangEngine repository](https://github.com/Amir-BK/FangEngine) has a Vulkan renderer,
a page that shows a game in the browser, and a game made with it.

| Module | What is in it |
|---|---|
| `render` | the renderer: flat shading, z-buffer, clipping, fog, lines and points in 3D |
| `frame`, `color`, `font` | the RGBA8 picture with rectangles and lines, colours, a 5x7 bitmap font |
| `camera`, `math` | the camera, `Vec3`, `Quat`, `Mat4`, `sin`, `cos`, `tan`, `atan2` |
| `mesh`, `batch` | meshes and a few generated shapes; still scenery with a colour for each triangle |
| `skin`, `anim` | skinned meshes, skeletons, clips and fading between them |
| `host`, `pad` | input and frames over stdin and stdout, one frame for each input; a gamepad as that input |
| `rng` | a small generator that gives the same numbers for the same seed |
| `reports` | the folder in which rattlib keeps recorded sessions and what was reported about them (`FANG_REPORT=1`) |

## A picture

`src/main.rs` of a program, which writes `cube.ppm`:

```rust
use std::io::Write;

use fang::color::Color;
use fang::font;
use fang::math::{Mat4, Quat, Vec3};
use fang::mesh;
use fang::render::Renderer;

fn main() {
    let mut r = Renderer::new(320, 180);
    r.camera.position = Vec3::new(0.0, 0.0, 6.0); // it looks along -z, +y is up
    let cube = mesh::cube(2.0);
    let turn = Quat::from_axis_angle(Vec3::new(1.0, 1.0, 0.0), 0.7);

    r.begin_frame(Color::rgb(20, 24, 40)); // once a frame, after moving the camera
    r.draw_mesh(&cube, &Mat4::trs(Vec3::ZERO, turn, 1.0), Color::rgb(80, 150, 230));
    font::draw_text(&mut r.fb, 8, 8, 2, Color::rgb(255, 255, 255), "HELLO");

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice("P6\n320 180\n255\n".as_bytes());
    let mut i = 0;
    while i + 3 < r.fb.color.len() {
        out.push(r.fb.color[i]);
        out.push(r.fb.color[i + 1]);
        out.push(r.fb.color[i + 2]);
        i += 4;
    }
    let mut file = std::fs::File::create("cube.ppm").expect("cube.ppm");
    file.write_all(&out).expect("cube.ppm");
}
```

For a game loop use `host::Host`: `poll` gives the next input and `present` sends the frame. A run depends only on its inputs, so it can
be repeated exactly. The protocol is described at the top of `src/host.rs`. For a small game,
[rattlib](https://rattlebell.com/packages/rattlib) on top of this package is easier.

## What is proved

Memory safety: no access outside its bounds. It is not proved that the pictures are right, and a program may still panic. The sources are
`.rs` files without contracts, so the proof says nothing about what a function returns.

MIT. The dead zone in `src/pad.rs` is adapted from gilrs (THIRD-PARTY-NOTICES.md). Versions are `0.x`: names may still change.
