# rattlib: a small game library for programs written by agents

raylib's scope (a window, a loop, shapes, text, 3D, a camera, input, collisions), made for an author that cannot see the screen and works
in a loop of edit, build, run, read. Three rules follow, and they decide every question the text below leaves open:

1. **Everything can be read as text.** A run without a window prints the program's own state and what is on the screen, by name.
2. **Every run can be repeated exactly.** No clock, no global randomness: the same script of input gives the same text and the same pixels.
3. **A mistake says so.** What a human would see at a glance (it is behind the camera, off the screen, the text does not fit) is a warning
   with a name, the numbers, and what to change.

## A program

```rust
use rattlib::{App, Color, Key, vec3};

fn main() {
    let mut app = App::new("roller", 640, 360);
    let mut x = 0.0;
    while app.next() {
        if app.down(Key::Right) { x += 3.0 * app.dt(); }

        app.clear(Color::SKY);
        app.camera_look(vec3(x, 4.0, 8.0), vec3(x, 0.0, 0.0));
        app.name("floor").cube(vec3(0.0, -0.5, 0.0), vec3(20.0, 1.0, 20.0), Color::GREEN);
        app.name("ball").sphere(vec3(x, 1.0, 0.0), 1.0, Color::RED);
        app.name("title").text(8, 8, 2, Color::WHITE, "ROLL");

        app.state_f("x", x);
        app.check(x < 10.0, "the ball stays on the floor");
    }
}
```

A plain loop, plain functions and plain data. No traits to implement, no macros, no closures, no lifetimes in the author's code, no error
values to handle in the common path. The signatures above are the shape, not the letter; keep them that simple.

## Crates

- `rattlib/` depends on `fang` only, so that the Rattle proofs cover it. Drawing calls go into a list (`DrawList`, plain data: kind, name,
  numbers, colour). `next()` finishes the frame before: it renders the list with fang's software renderer, prints what was asked for,
  presents, and reads the next input.
- `rattlib-vk/` depends on `rattlib`, `fang` and `fangvk` and plays the same list back on Vulkan, windowed or offscreen. Only the loop's
  first lines differ. Meshes are handles made once (`app.mesh(...)` returns an id), which suits both backends.

## Running (the same for every program, read from the command line by App::new)

| Command | What it does |
|---|---|
| `prog` | speaks FANG v2 on stdin and stdout (the bridge page and `bridge/snapshot.mjs`), as every example does |
| `prog --run SCRIPT` | no window: plays the script and prints text |
| `prog --window` | (rattlib-vk) a window |
| `prog --help` | lists these, the keys the program has asked about and the names of its state values |

A script is text, one step on a line: `right 60` (hold for 60 frames), `right+space 1`, `wait 30`, `mouse 5 0 10`, `print` (state now),
`look` (what is on the screen now), `shot FILE.png`, `expect score 3`, `expect x > 2.5`. A frame is 1/60 s. A line that is not
understood stops the run and names the line and what was expected. The exit status is 0 only when every `expect` and every `check` held.

Text comes out one fact on a line, `word key=value ...`, so that grep and diff work:

```
state frame=60 x=3.000 score=1
see frame=60 name=ball kind=sphere screen=402,181 size=38x38 depth=8.1 visible=100%
warn frame=60 name=coin behind the camera: it is at (0, 1, 12), the camera is at (0, 4, 8) looking towards -z
fail frame=61 check="the ball stays on the floor"
done frames=120 checks=2 failed=0 pixels=9f31c0de
```

`see` tells what a player would see: the screen box and the share of its pixels that nothing covers. `pixels` is a hash of all frames.

## What is in the first version

- 2D: rectangle, outline, line, circle, triangle, text (with its width as a function), numbers.
- 3D: cube, sphere, cylinder, cone, plane, grid, line, a mesh built from triangles; position, turn and size; camera by look-at, orbit and follow.
- Input: `down`, `pressed` (this frame), `released`, mouse motion, buttons and wheel, for the keys of FANG v2 as an enum.
- Collisions as pure functions: point, circle, rectangle (2D); sphere, box, ray (3D).
- Seeded random numbers (`app.random(lo, hi)`), time (`dt`, `time`, `frame`), colours, sin and cos that are the same on every build.
- Not there, and said so in the documentation: textures, sound, files, networking. (Sound and pictures came after the first version: below.)

## Warnings (each once per name, then a count)

As built: the first four are said at the end of the run, for names that were visible in no frame. A thing that leaves the view is ordinary
play; if it warned, authors would take its name away and lose the text about it.

Behind the camera; outside the screen; smaller than a pixel; fully hidden by one named thing; NaN or infinite numbers; text past the edge
of the screen; drawing before `clear`; a name used twice in a frame; a state value that changes its type; nothing drawn at all.

## Documentation

`rattlib/README.md` is written for an agent that has never seen the library and will read nothing else: one page to start from, every
function in one line with its units and axes, the script language, a table of warnings with their usual cause, and how to build and run a new
program. Whatever a reader would have to guess is a fault in the page.

## Done when

- Two example programs (one 2D, one 3D), each with a script that passes, and the same text and pixels from the rustc and the Rattle build.
- Every warning has a program in the check that triggers it, and a run of the examples triggers none.
- An agent given only the README writes a new small game whose checks pass. (The lead runs this one.)

## Sound

The author cannot hear, so every sound is also text. Calls, in the style of the drawing calls:

| Call | Meaning |
|---|---|
| `app.play(sound)` | start it once. `sound` is a ready one (`Sound::JUMP COIN HIT SHOOT EXPLOSION CLICK WIN LOSE BOUNCE POWERUP`) or a made one |
| `app.play_loop(sound)` | repeat until stopped; calling it again while it loops only sets volume and pitch, so it may be called every frame |
| `app.stop(sound)`, `app.stop_all()` | end what plays; silent if nothing does |
| `app.volume(v)`, `app.pitch(p)` | said before `play` or `play_loop`, as `turn` is before a shape |
| `app.sound(name, Tone) -> Sound` | a made one: wave, start and end frequency, length, attack, fade, volume |
| `app.music(name, wave, beat, "C4 E4 . G4:2") -> Sound` | a line of notes as one sound |
| `app.load_sound("x.wav") -> Sound` | a 16-bit PCM WAV; a bad file is a clear error and exit 2 |

The mix is mono, 44100 Hz, 735 samples a script frame; whole-number sums, so a script gives the same bytes in every rustc and Rattle
build. Text: one `sound frame= name= length= peak= loudness= hz=` line for each start (and `stop` when a call ends something), all measured from the
samples (peak and the loudest 50 ms in percent of full scale, frequency from the zero crossings); `playing` lines in `look`;
`expect sound.coin 3` counts starts and `expect playing.engine true` asks what sounds now; `--run S --wav F` writes the whole mix, and
the last line gains `sounds=` and a hash. Warnings: `too loud` (the sum is cut off), `silent`, `started every frame` (5 frames in a
row). A sound starts at most once a frame, at most 32 play at a time.

The device is `fangsound`, a crate of its own behind three `Backend` methods that do nothing by default: winmm on Windows, fed from the
frame loop to stay 60 ms ahead of the play position, no thread and no lock. `FANG_SOUND=0` opens none, `FANG_SOUND_VOLUME=0` sends zeros, and a hidden
window always sends zeros. A program that makes no sound prints what it printed before.

Left out: Linux output (the WSL distro has no libasound to try a `dlopen` against, and untried device code is worse than none), stereo and
position, a master volume, filters and effects, recording, streaming long files (a WAV is held in memory, 5 minutes at most).

## Pictures

A picture is made once (before the loop) and drawn by id, like a mesh.

| Call | Meaning |
|---|---|
| `app.image_text(&["..r..", ...], &[('r', Color::RED)]) -> ImageId` | one character a pixel; `.` and space are clear. The main way: an agent can write and read it |
| `app.image(w, h, &[Option<Color>]) -> ImageId` | the same from code, row by row; `None` is clear |
| `app.load_image("hero.png") -> ImageId` | our own PNG reader; a missing or unreadable file ends the run with status 2 and says why |
| `app.image_size(id) -> (i32, i32)` | the only way to learn the size of a loaded file without seeing it |
| `app.sprite(id, x, y, scale)` | like `text`: top left corner in pixels, whole-number scale 1 to 64, in call order with the other 2D |
| `app.part(x, y, w, h)`, `flip(left_right, upside_down)`, `rotate(angle)`, `tint(color)` | said before `sprite`, as `name` and `turn` are: a piece of a sheet, mirrored, turned about its middle (counterclockwise), colours multiplied |
| `app.texture(id)` | said before `cube`, `plane` or `draw_mesh`: the shape wears the picture, its colour argument multiplies it (`WHITE` keeps it) |
| `app.mesh_uv(&corners, &uvs) -> MeshId` | a mesh with a picture position per corner, (0, 0) top left to (1, 1) bottom right; beyond that the picture repeats |

**Meaning.** Pixels are sampled nearest, so pixel art stays sharp. A pixel with alpha below half is left out: it hides nothing and is not
counted by `visible=`. On a cube each face wears the whole picture, upright on the four sides; on the top the picture's top is towards
-z, on the bottom towards +z. On a plane the picture's top is towards -z. A modifier before a call it does not apply to, or before no
call, is a warning that says which call takes it.

**Two renderers.** Both sample at pixel centres with the same arithmetic. In Vulkan a 2D sprite is its pixel-aligned box and the fragment
shader discards what is outside it, so multisampling cannot soften it: 2D is the same pixel for pixel. A 3D picture differs from the
software one as every 3D shape does, on the smoothed edges of triangles.

**Left out.** Blending (partly clear pixels): the two renderers would differ and `visible=` would no longer be a count. Scales that are
not whole numbers: texel edges would fall on pixel centres. Smaller bit depths, 16 bits and interlace in PNG. `part`, `flip` and
`rotate` on 3D (use `mesh_uv`); pictures on spheres, cylinders and cones; mipmaps (a small picture far away shimmers); a tile map call
(a loop with `part` is short).
