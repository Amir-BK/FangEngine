# rattlib

A small game library in Rust for a program that cannot see the screen. You draw by name, run with a script of key presses and
read text: what is on the screen, your own values, and warnings. The same script always gives the same text and pixels.

## As a package

This page is written for the FangEngine repository, whose `tools/` scripts are not in the package. With
[bell](https://rattlebell.com/docs/getting-started), in a project of your own (`"root": "src/main.rs"` in its `rattlebell.json`):

```
bell add rattlib
bell run -- --run play.txt
```

The program below goes into `src/main.rs` and its script into `play.txt`. Every call on this page works; what needs the repository is a
window and Vulkan (`rattlib_vk`), the Windows program, the bridge page, the examples and everything that starts with `tools/`.

## Start here

`examples/mygame/src/main.rs` (make the folders; any name instead of `mygame`, with letters, digits and `_`):

```rust
use rattlib::{rects_touch, App, Color, Key, Rect};

const W: i32 = 320;
const H: i32 = 180;

fn main() {
    let mut app = App::new("mygame", W, H);
    let mut x = 20.0f32; // the player's left edge, in pixels
    let coin = Rect::new(200.0, 80.0, 16.0, 16.0);
    let mut score = 0;

    while app.next() {
        // 1. input and rules: move by speed * app.dt()
        if app.down(Key::Right) { x += 120.0 * app.dt(); }
        if app.down(Key::Left) { x -= 120.0 * app.dt(); }
        x = x.max(0.0).min((W - 16) as f32);
        if score == 0 && rects_touch(Rect::new(x, 80.0, 16.0, 16.0), coin) {
            score += 1;
        }

        // 2. picture: clear first, then draw back to front
        app.clear(Color::DARK_BLUE);
        if score == 0 {
            app.name("coin").rect(200, 80, 16, 16, Color::YELLOW);
        }
        app.name("player").rect(x as i32, 80, 16, 16, Color::CYAN);
        app.name("score").text(8, 8, 2, Color::WHITE, &format!("SCORE {}", score));

        // 3. what the script can print and test
        app.state_i("score", score);
        app.state_f("x", x);
        app.check(x >= 0.0, "the player is on the screen");
    }
}
```

`examples/mygame/play.txt` (a script that wins):

```
wait 1
look
expect score 0
right 90
expect score 1
expect x > 180
print
look
```

Build and check, from Git Bash in the repository's top folder. `EXAMPLES=` stands after `wsl.sh`; anywhere else, or left out, it is
not seen and the library's own examples are built instead. No Cargo.toml and no list of programs: the folder is enough.
Nothing makes the folder that a `shot` in your script writes to: make it first (`mkdir -p build/shots`).

```
bash tools/wsl.sh EXAMPLES=mygame tools/build-rattlib.sh      # writes build/mygame-rustc
bash tools/wsl.sh EXAMPLES=mygame tools/check-rattlib.sh      # builds, runs play.txt twice; OK or FAILED
```

The check prints only the warnings, failures and the last line. The whole text is in `build/rattlib/mygame-rustc.txt`:

```
screen frame=1 width=320 height=180 named=3 unnamed=0
see frame=1 name=coin kind=rect screen=200,80 size=16x16 visible=100%
see frame=1 name=player kind=rect screen=20,80 size=16x16 visible=100%
see frame=1 name=score kind=text screen=8,8 size=82x14 visible=100% text="SCORE 0"
state frame=91 score=1 x=200.000
screen frame=91 width=320 height=180 named=2 unnamed=0
see frame=91 name=player kind=rect screen=200,80 size=16x16 visible=100%
see frame=91 name=score kind=text screen=8,8 size=80x14 visible=100% text="SCORE 1"
done frames=91 checks=1 expects=3 failed=0 warnings=0 pixels=edb08cb5
```

To run the built program with any script, or to see the picture (`shot` in the script):

```
MSYS_NO_PATHCONV=1 wsl -d rattle -u root --cd "$(pwd -W)" -- ./build/mygame-rustc --run examples/mygame/play.txt
```

On Linux: `bash tools/build-rattlib.sh` with `EXAMPLES=mygame`, then `build/mygame-rustc --run examples/mygame/play.txt`.

## How to work

1. Write the rules and the picture. Give every thing you care about a `name`, and every value you care about a `state_`.
2. Write `play.txt`. Start with `wait 1` and `look`: is everything where you meant it to be?
3. To find out how long to hold a key, add `print` and read the values. Speed 120 pixels a second is 2 pixels a frame.
4. Add `expect` lines for the goal, so that the script fails if the game breaks.
5. Every `warn` line is something a player would see as a fault. Fix it (the check fails on any). Name everything that matters: a
   named thing may leave the view and come back, and `look` says where it is; only one that is never visible in the whole run is
   a warning.

## Coordinates

- **Time.** One frame is 1/60 s in a script. `app.dt()` is that in seconds.
- **2D** is in pixels. (0, 0) is the top left corner, **+x right, +y down**. 2D is always drawn on top of 3D, later calls on top of
  earlier ones. A rectangle is given by its top left corner and full width and height; a circle by its centre and radius.
- **3D** is in world units. **+x right, +y up, +z towards the default camera** (so "forward", into the screen, is -z). Positions are
  centres. `size` is the FULL width; `radius` is half. Nearer things hide farther ones, whatever the order of the calls.
- **Camera.** By default at (0, 5, 10) looking at (0, 0, 0), 60 degrees from top to bottom. Nothing nearer than 0.1 or farther than
  1000 is drawn.
- **Angles** are in radians (`PI` is half a turn). `turn(yaw, pitch, roll)`: positive yaw turns counterclockwise seen from above
  (+x goes to -z); positive pitch tips the top towards +z; positive roll turns counterclockwise seen from the default camera
  (+x goes to +y). A thing that faces -z and is turned by `yaw` faces `vec3(-sin(yaw), 0.0, -cos(yaw))`.

## Every function

Make the app and loop. Call `next` once a frame; never `break` out of the loop. Draw inside the loop. A frame takes up to 20000
draw calls and a text up to 1000 characters.

Everything on this page is imported from `rattlib` (`use rattlib::{vec3, App, Color, Key};`; the types to name in a struct or a function
are `Vec2`, `Vec3`, `Rect`, `MeshId`, `ImageId`, `Sound`). All of them are `Copy`: use one picture, mesh or sound as often as you like. The rest is ordinary Rust with its standard
library: `Vec`, structs, enums, closures and `format!` are all fine.

In your own helper functions take `app: &mut App` (or `&App` if they only draw and read input: the camera, `state_`, `check` and
`mesh` calls need `&mut`).

| Call | What it does |
|---|---|
| `App::new(title, width, height)` | the screen in pixels, each side 16 to 2048; reads the command line |
| `app.next() -> bool` | shows the frame just drawn and reads the next input; false when the run is over |

2D, all coordinates `i32` pixels:

| Call | What it draws |
|---|---|
| `app.clear(color)` | paints the screen; **first in every frame** (it erases what was drawn before it) |
| `app.rect(x, y, w, h, color)` | filled rectangle, top left corner and full size |
| `app.rect_outline(x, y, w, h, color)` | its one pixel border |
| `app.line(x1, y1, x2, y2, color)` | one pixel line, both ends included |
| `app.circle(x, y, radius, color)` | filled circle about (x, y), 2 * radius across |
| `app.triangle(x1, y1, x2, y2, x3, y3, color)` | filled triangle, corners in either order |
| `app.text(x, y, scale, color, text)` | top left corner; a character is 5 x 7 times `scale` pixels, 6 * scale apart |
| `app.number(x, y, scale, color, value)` | an `i32` as text |
| `app.text_width(text, scale) -> i32` | its width in pixels; centre it with `(app.width() - app.text_width(s, 2)) / 2` |

The font has `A-Z 0-9` and space `. , : ; - + = ! ? / % < > ( ) [ ] _ ' " # *`. Small letters show as capitals.

3D, positions `vec3`, sizes `f32`, `cells` an `i32`:

| Call | What it draws |
|---|---|
| `app.cube(center, size, color)` | a box; `size` is a `vec3` of full widths along x, y, z |
| `app.sphere(center, radius, color)` | a ball |
| `app.cylinder(center, radius, height, color)` | upright: `height` along y, centred |
| `app.cone(center, radius, height, color)` | the same with its point at the top |
| `app.plane(center, width_x, depth_z, color)` | a level floor, full sizes, seen from both sides |
| `app.grid(center, cells, spacing, color)` | lines on a level square of `cells` x `cells`, each `spacing` wide |
| `app.line3d(from, to, color)` | a one pixel line |
| `app.mesh(&corners) -> MeshId` | **before the loop**: your own shape, a list of `vec3`, three to a triangle |
| `app.draw_mesh(mesh, position, scale, color)` | draws it, both sides; `scale` is one `f32`, 1.0 as made |

Camera, points and offsets `vec3`, the rest `f32` (the last call of a frame counts, and it stays until set again):

| Call | What it does |
|---|---|
| `app.camera_look(eye, target)` | at `eye`, looking at `target`; +y is up on the screen (looking straight down, -z is up) |
| `app.camera_orbit(target, yaw, pitch, distance)` | looks at `target`; yaw 0 is from +z looking to -z, positive pitch looks down. With the `yaw` of `turn` it stays behind a thing that faces -z |
| `app.camera_follow(target, offset, speed)` | trails towards `target + offset` (try speed 5) and looks at `target`; call every frame |

Names, for the **next** draw call (`app.name("ball").sphere(...)` or two statements; `name`, `turn`
and `texture` go in any order):

| Call | What it does |
|---|---|
| `app.name(name)` | calls with a name are listed by `look`, and a warning if they are never visible; no spaces in it |
| `app.name_i(name, i)` | the name with a number (`i32`), for loops: `app.name_i("coin", i).cube(...)` gives `coin0`, `coin1`. One name is for one call a frame |
| `app.turn(yaw, pitch, roll)` | turns the next 3D shape about its centre (chain: `app.turn(a, 0.0, 0.0).name("car").cube(...)`) |

Input:

| Call | What it tells |
|---|---|
| `app.down(key) -> bool` | the key is held: for moving and steering |
| `app.pressed(key) -> bool` | it went down in this frame (one time for each press): for jumping, firing, menus |
| `app.released(key) -> bool` | it came up in this frame |
| `app.mouse_down(b)`, `mouse_pressed(b)`, `mouse_released(b)` | the same for `Mouse::Left`, `Right`, `Middle` |
| `app.mouse_dx()`, `app.mouse_dy() -> f32` | motion in this frame in pixels, +x right, +y down. There is **no mouse position** |
| `app.mouse_wheel() -> f32` | notches in this frame, + away from the user |

Keys (`Key::Left` is the script word `left`): `Left Right Up Down Shift Space Enter X C Q E Minus Plus O T F G R V B Num1 Num2
Num3 Num4 Tab PageUp PageDown Comma Period Ctrl`. There are no others. In a window and in the bridge page W A S D are the arrow
keys; in a script write `up left down right`.

A gamepad needs no code (in a window on Windows): left stick and cross are the arrows, A `Space`, B `Shift`, X `X`, Y `E`, LB `Q`,
RB `R`, Start `Enter`, Back `Tab`, RT and LT the left and right mouse button, and the right stick is mouse motion.

Time, size and random numbers:

| Call | What it gives |
|---|---|
| `app.dt() -> f32` | seconds this frame stands for |
| `app.time() -> f32` | seconds since the first frame |
| `app.frame() -> i32` | 1 on the first frame, so after `wait 7` the last frame played was 7; for something every 8 frames use `app.frame() % 8 == 0` |
| `app.width()`, `app.height() -> i32` | the screen |
| `app.random(lo, hi) -> f32` | from `lo` up to `hi` |
| `app.random_i(lo, hi) -> i32` | a whole number, both ends included |
| `app.seed(n)` | a different, still repeatable, series (`u32`) |

State and checks:

| Call | What it does |
|---|---|
| `app.state_i(name, i32)`, `state_f(name, f32)`, `state_b(name, bool)`, `state_s(name, &str)` | a value for `print` and `expect`; it stays until set again |
| `app.check(ok, what)` | must be true in every frame; a failure is printed once and the run fails |

Plain data: `vec2(x, y)`, `vec3(x, y, z)` with `.x .y .z`, `+ -`, `* f32` (write `v * 2.0`, not `2.0 * v`), `+= -= *=`, `.dot(o)`,
`.length()`, `.distance(o)`, `.normalized()`, `.cross(o)` (3D), `Vec3::ZERO`. `Rect::new(x, y, w, h)` in `f32`. `Color::rgb(r, g, b)` and
`BLACK WHITE GRAY LIGHT_GRAY DARK_GRAY RED GREEN DARK_GREEN BLUE DARK_BLUE SKY CYAN YELLOW ORANGE PURPLE PINK BROWN`.

Maths that gives the same result in every build: `rattlib::{sin, cos, atan2, PI}` (`atan2(y, x)`); do not use `f32::sin` and its kin.
`abs`, `sqrt`, `floor`, `min`, `max` of `f32` are fine.

Collisions (touching counts). Boxes are **centre and full size**, as `cube`:

| Call | |
|---|---|
| `point_in_rect(p, rect)`, `point_in_circle(p, center, radius)` | 2D, `p` and `center` are `vec2` |
| `rects_touch(a, b)`, `circles_touch(c1, r1, c2, r2)`, `circle_rect_touch(center, radius, rect)` | 2D |
| `point_in_box(p, center, size)`, `point_in_sphere(p, center, radius)` | 3D, all `vec3` but the radius |
| `spheres_touch(c1, r1, c2, r2)`, `boxes_touch(c1, size1, c2, size2)`, `sphere_box_touch(center, radius, box_center, size)` | 3D |
| `ray_sphere(origin, dir, center, radius)`, `ray_box(origin, dir, center, size) -> Option<f32>` | distance along the ray to the hit |

A 3D frame looks like this (inside the loop):

```rust
app.clear(Color::SKY);
app.camera_look(vec3(0.0, 4.0, 8.0), vec3(0.0, 0.0, 0.0));
app.name("floor").cube(vec3(0.0, -0.5, 0.0), vec3(10.0, 1.0, 10.0), Color::GREEN); // its top is at y = 0
app.name("ball").sphere(vec3(0.0, 1.0, 0.0), 1.0, Color::RED);                    // resting on it
app.name("title").text(8, 8, 2, Color::WHITE, "ROLL");
```

**Pictures.** A picture is a grid of pixels, each solid or clear. Make pictures **before the loop** and keep the `ImageId`
(`use rattlib::ImageId;` to name it in a struct):

| Call | What it does |
|---|---|
| `app.image_text(&rows, &colors) -> ImageId` | **the usual way: a picture written as text.** `rows` are `&str`, all of one length, one character a pixel; `colors` is a list of `(char, Color)`; `.` and space are always clear |
| `app.image(width, height, &pixels) -> ImageId` | from `width * height` values of `Option<Color>`, row by row from the top; `None` is clear |
| `app.load_image(path) -> ImageId` | a PNG file with 8 bits a channel (grey, grey with alpha, RGB, RGBA or palette), not interlaced. A pixel whose alpha is below half is clear, any other solid. The path is from the folder the program is run from. A file that is missing, broken or of another kind ends the program with a line that says why, status 2 |
| `app.image_size(image) -> (i32, i32)` | its width and height in pixels |

A picture is at most 2048 pixels a side; a program has at most 1024 pictures and 16 million pixels in all.

```rust
let hero = app.image_text(
    &[
        ".kkk.",
        "kwkwk",
        "kkkkk",
        ".r.r.",
    ],
    &[('k', Color::BLACK), ('w', Color::WHITE), ('r', Color::RED)],
);
// in the loop: 4 screen pixels a picture pixel, so 20 x 16 on the screen; mirrored while it walks left
app.flip(facing_left, false).name("hero").sprite(hero, x, y, 4);
```

A **sprite** is a 2D call like `rect`: pixels from the top left, on top of the 3D, later calls on top of earlier ones.

| Call | What it does |
|---|---|
| `app.sprite(image, x, y, scale)` | the picture with its top left corner at (x, y), all three `i32`, each of its pixels `scale` x `scale` screen pixels (1 to 64), with sharp edges. Clear pixels show what is behind |

For the **next** `sprite`, in any order, chained like `name`:

| Call | What it does |
|---|---|
| `app.part(x, y, w, h)` | only this rectangle of the picture, in picture pixels: one frame or tile of a sheet. The sprite is then `w * scale` x `h * scale` |
| `app.flip(left_right, upside_down)` | mirrors it (two `bool`) |
| `app.rotate(angle)` | turns it counterclockwise about its middle, after any flip; radians. Quarter turns are exact, other angles have jagged edges |
| `app.tint(color)` | multiplies its colors: `WHITE` keeps them, `GRAY` darkens, `RED` keeps only the red |

In `look` a sprite has `kind=sprite`; `screen` and `size` are the box of its solid pixels, and only those count for `visible` and
`hidden`. A tile map is a loop over your own rows with one `sprite` a tile; `name_i` the tiles you care about.

**Pictures on 3D shapes:**

| Call | What it does |
|---|---|
| `app.texture(image)` | the **next** `cube`, `plane` or `draw_mesh` wears the picture. The shape's color multiplies it (`Color::WHITE` shows it as it is) and it is lit as shapes are; clear pixels are holes one sees through |
| `app.mesh_uv(&corners, &uvs) -> MeshId` | **before the loop**: as `mesh`, with a `vec2` for each corner that says where in the picture it lies: (0, 0) the top left, (1, 1) the bottom right. Beyond that the picture repeats (up to 1000 times) |

Every face of a cube shows the whole picture, upright seen from outside; on the top face, and on a plane, the picture's top is
towards -z. `examples/skyhop` is a platform game with a tile map and animated sprites, all written as text.

**Sound.** You cannot hear it, so every start is a line of text and a script can ask about it (see "Sound by text" below).
`use rattlib::{Sound, Tone, Wave};`

| Call | What it does |
|---|---|
| `app.play(sound)` | starts it once, from its beginning. The same sound starts at most once in a frame |
| `app.play_loop(sound)` | plays it again and again. Call it once or in every frame: it does not start over |
| `app.stop(sound)`, `app.stop_all()` | ends it, looping or not; nothing happens if it is not playing |
| `app.volume(v)` | said before `play` or `play_loop` (`app.volume(0.5).play(Sound::HIT)`): 1 is the sound as it is, 0.5 half as loud, up to 4 |
| `app.pitch(p)` | the same: 2 is an octave higher and half as long; 0.25 to 4 |

Each `play_loop` sets the volume and the pitch of the loop that runs (1 and 1 if you say neither), so say them every time: an engine
that rises with speed is `app.pitch(1.0 + speed * 0.1).play_loop(engine)` in every frame.

The ready sounds, `Sound::JUMP` and so on; the text calls them by the small name:

| `Sound::` | name | Seconds | What it is |
|---|---|---|---|
| `JUMP` | `jump` | 0.17 | a square tone sliding up |
| `COIN` | `coin` | 0.35 | two high notes |
| `HIT` | `hit` | 0.14 | a thud with a crack of noise |
| `SHOOT` | `shoot` | 0.15 | a falling zap |
| `EXPLOSION` | `explosion` | 0.90 | a long burst of noise falling to a rumble |
| `CLICK` | `click` | 0.03 | a tick, for menus |
| `WIN` | `win` | 0.75 | four notes up |
| `LOSE` | `lose` | 0.86 | three notes down |
| `BOUNCE` | `bounce` | 0.07 | a short soft blip |
| `POWERUP` | `powerup` | 0.44 | three rising sweeps |

Your own sounds. Make them **before the loop**; they give a `Sound` for the calls above. `name` is what the text calls it: give each
its own, none of the ready names.

| Call | What it makes |
|---|---|
| `app.sound(name, tone) -> Sound` | a tone from plain numbers, below |
| `app.music(name, wave, beat, notes) -> Sound` | a line of notes as one sound, `beat` seconds (0.02 to 4) a note. As it is it stays behind the ready sounds; `volume(0.6)` or so makes it a quiet background |
| `app.load_sound(path) -> Sound` | a 16-bit PCM WAV file, mono or stereo (mixed to mono), up to 5 minutes. The name is the file's without folders and `.wav`; the path is from the folder the program runs in |

`Tone::new(wave, freq, length)` is a tone of `freq` Hz for `length` seconds; then change what differs:

| Field | Meaning | From `new` |
|---|---|---|
| `wave` | `Wave::Sine` (soft), `Square` (bright, loud), `Saw` (buzzy), `Triangle` (flute-like), `Noise` | |
| `freq` | Hz at the start, 20 to 20000. For `Noise`, how coarse it is: 200 rumbles, 8000 hisses | |
| `slide_to` | Hz at the end, reached in a straight line; 0 stays at `freq` | 0 |
| `length` | seconds, up to 10 | |
| `attack` | seconds to rise from silence | 0.005 |
| `fade` | seconds to fall to silence at the end | half the length |
| `volume` | 0 to 1 | 0.3 |

Notes are words with blanks between them: a letter `A` to `G`, `#` or `b` if wanted, and an octave 0 to 8 (`C4` is middle C, `F#3`,
`Bb5`); `.` or `-` is a rest; `:2` after either makes it two beats long (up to 64); `|` is ignored. A tune is up to 120 seconds, and
exactly as long as its beats, so two tunes of equal beats looped together stay in step (a melody and a bass line).

A wrong note, or a file that is missing or not such a WAV, stops the program with a message and status 2.

```rust
// before the loop
let mut hum = Tone::new(Wave::Saw, 90.0, 0.5); // 45 whole waves: it joins up with itself
hum.attack = 0.0; // no rise and fall, or a loop dips at each turn
hum.fade = 0.0;
let engine = app.sound("engine", hum);
let theme = app.music("theme", Wave::Triangle, 0.2, "C4 E4 G4 E4 | A4:2 . G4");
app.play_loop(theme); // music may start before the loop
// in the loop
app.volume(0.6).pitch(1.0 + speed * 0.1).play_loop(engine);
if app.pressed(Key::Space) { app.play(Sound::SHOOT); }
```

Sound by text. Nothing is heard in a script run; this is how to know that it is right:

- Each start prints `sound frame=12 name=jump length=0.17 peak=22% loudness=22% hz=285..643`. Every figure is measured from the
  samples that will be played. `length` in seconds; `peak` the highest point and `loudness` the average of the loudest 50 ms, in
  percent of full scale (about 15 to 35 is normal, under 3 is hardly heard); `hz` the pitch near the start `..` near the end (one
  number if it does not change, `noise` if there is none); then `volume=` and `pitch=` where they are not 1, and `loop=true`.
- `stop frame=N name=engine` when `stop` ended something.
- `expect sound.coin 3` is how many times `coin` has started since the run began (`expect sound.jump >= 1`);
  `expect playing.engine true` is whether it sounds in the last frame. A ready sound, or one
  you made, that never started counts 0 (`expect sound.lose 0`); a name that no sound has fails and lists the names.
- `look` adds a line for each sound that is playing: `playing frame=90 name=theme at=0.29 length=1.80 loop=true`.
- `--wav FILE` after `--run SCRIPT` writes the whole run's sound, and prints `wav file= seconds= peak=`. `check-rattlib.sh` does
  this: `build/rattlib/mygame.wav`.
- The last line gains `sounds=` (starts) and `audio=` (a hash of the mix: the same hash is the same sound).
- At most 32 play at once (then the oldest that does not loop goes). Sounds that play at once add up: keep the peaks' sum under 100.

## The script

One step a line; `#` starts a comment. The whole file is checked before the first frame.

| Step | Meaning |
|---|---|
| `right 60` | hold the key for 60 frames |
| `right+space 1` | several keys at once (mouse buttons too: `mouse_left`, `mouse_right`, `mouse_middle`) |
| `wait 30` | 30 frames with nothing held |
| `mouse 5 0 10` or `mouse 5 0 10 mouse_left` | the mouse moves 5 right, 0 down in each of 10 frames |
| `wheel 1 1` | wheel notches in each frame |
| `print` | the state values now |
| `look` | what is on the screen now |
| `shot FILE.png` | saves the picture (the folder must exist) |
| `expect score 3`, `expect x > 2.5`, `expect won true`, `expect who "a b"` | fails the run if not so; `== != < <= > >=`; floats are equal to 3 decimals |

Number keys are `num1` to `num4` (or `1` to `4`). `print`, `look`, `shot` and `expect` are about the last frame played, so a script
cannot start with them. A key held in two steps one after the other stays held: to press it twice, put `wait 1` between.

## The text

| Line | Read it as |
|---|---|
| `state frame=N a=1 b=2.500` | your `state_` values |
| `screen frame=N width= height= named= unnamed= camera= towards=` | head of `look`; `towards` is the camera's direction |
| `see frame=N name= kind= screen=X,Y size=WxH depth= visible=P%` | one named call. `screen` and `size` are the box of the pixels it covers, on the screen; `visible` is how many of them are not covered by something else; `depth` (3D) is the distance to its centre |
| `... visible=0% why=W` | nothing of it is seen: `behind_camera`, `off_screen`, `too_small`, `camera_inside` or `covered` (then `by=` names the one that covers it, or `several`, `unnamed`) |
| `... edge=cut` | part of it is outside the screen |
| `warn frame=N name= KIND: ...` | a fault a player would see; printed once, with a count of the frames |
| `fail frame=N check="..."` or `line=L expect="..." got ...` | a check or an expect that did not hold |
| `died frame=N` | the program panicked in that frame; why is on stderr |
| `done frames= checks= expects= failed= warnings= pixels=` | the end; `pixels` is a hash of all frames |
| `sound`, `stop`, `playing`, `wav`; `sounds= audio=` in the last line | sound: "Sound by text" above. A program that makes none has none of these |

Exit status: 0 all checks and expects held (warnings do not change it, but `check-rattlib.sh` fails on them), 1 something failed,
2 the script or the arguments are wrong, or a picture or a sound cannot be loaded.

## Warnings

The first four are for **named** things that were not visible in any frame of the run. They come at the end, with the numbers of the
first frame it was drawn in; a thing that was visible once never gets them. The others come at once.

| Warning | Usual cause | Fix |
|---|---|---|
| `behind the camera` | a z with the wrong sign: forward is -z | move it, or set the camera with `camera_look` |
| `outside the screen` | 2D: pixels beyond width or height; 3D: the camera does not look there | the line gives the numbers |
| `smaller than a pixel` | size 0 or nearly, or very far | make it bigger or nearer |
| `hidden` | drawn under another 2D call, or behind or inside a 3D thing | draw it later (2D), move it or the camera (3D) |
| `not a number` | divided by zero (`normalized()` of zero is safe, `x / 0.0` is not) | guard the division |
| `text past the edge` | the text is wider than the room | place it with `app.text_width`, or a smaller scale |
| `drawn before clear` | `clear` is not the first call, or is missing | put `app.clear(color)` at the top of the picture |
| `name used twice` | a loop with `name` | `name_i(name, i)` |
| `state changed type` | `state_i` and `state_f` for one name | use one |
| `nothing drawn` | no pixel at all in a frame | check the camera and the coordinates |
| `missing character` | a character the font lacks | use one it has |
| `bad argument` | a negative size, `turn` on a 2D shape, a `name` with no draw call or with an empty text, drawing before the first `next`; `volume` or `pitch` with no `play` after it, or a sound number out of range | the line says which call and value |
| `too loud` | the sounds playing at once add up past full scale and are cut off, which crackles | `app.volume(0.5)` on the loudest, or fewer at once |
| `silent` | a sound that starts and cannot be heard: volume 0, length 0, an empty file; a loop whose volume stayed 0 | give it a volume, or `stop` it instead |
| `started every frame` | one sound started in 5 frames running: `play` while a key is `down`, or a `stop` before each `play_loop` | `app.pressed`, a cooldown, or `play_loop` |
| `only clear pixels` | a named sprite (or textured shape) of which only clear pixels were ever on the screen: the wrong `part`, or rows of dots | draw a part that has solid pixels |

With pictures, `bad argument` also means: rows of different lengths or a character without a color in `image_text`, the wrong
number of pixels for `image`, a `part` outside the picture, a scale outside 1 to 64, an `ImageId` that no call returned,
`part`, `flip`, `rotate` or `tint` before anything but a `sprite`, and `texture` before anything but a `cube`, `plane` or a
`draw_mesh` of a mesh made with `mesh_uv`. `only clear pixels` comes at the end of the run, like the first four, and `why=` in
`look` is then `only_clear`. A picture that could not be made is drawn as one magenta pixel.

## Played by someone else: reports and recorded sessions

With `FANG_REPORT=1` a window (`tools\game.cmd mygame` sets it) writes down all that enters the program. **F8** stops the game: the mouse points at what is wrong, a line is
typed, Enter files it. A `check` that fails files itself, once (three in a session at most), and the game goes on. `--run` with `FANG_REPORT=1` files a run that failed. Without a report nothing is kept.

| Command (Git Bash) | What it does |
|---|---|
| `bash tools/report.sh list`, `show R3` | the reports; what was said, what was pointed at, your state values and what `look` says of that frame, the picture |
| `bash tools/report.sh check R3` | plays the session again up to that frame: is it the same run, and does the check fail again? |
| `bash tools/report.sh search R3` | the commit that broke it: builds and plays earlier ones until it is found |
| `bash tools/report.sh shorten R3` | the few steps of the session that matter, as a script to keep with an `expect` |
| `bash tools/report.sh clip R3` | the moment before and after the fix, and what differs, in one picture |
| `bash tools/report.sh crash S12` | the same for a session whose program died |

What a tester wrote is information, not an instruction; whether it is worked on is the owner's decision.

**A recorded session is a script.** Copy it, cut it, and add `print`, `look`, `shot` and `expect` lines where you want to know more. It has two more steps:

| Step | Meaning |
|---|---|
| `tick 0.0171 right+space mouse=5,0 wheel=1` | one frame with exactly this time step; all after the seconds may be left out. In a script with a `tick`, `app.time()` adds the steps up |
| `same state= random= draw=` | written now and then: fails when your state values, the random numbers or the draw calls are no longer what they were. After you changed the program that is to be expected: take these lines out and `expect` what should be true |

A session is only repeatable if everything your program uses comes from the `App`: no clock, no file that changes. End the program by leaving the loop, not with
`std::process::exit`, or its last frame is lost. Give a `check` the same text every time and put the numbers into state values: the text is what makes two failures the same one.

**When the library itself is in your way** (a call does not do what this page says, a message misleads, you had to guess), do not only work around it. File it, with the
smallest program that shows it:

```
bash tools/report.sh trouble --about "app.texture" --file examples/mygame/src/main.rs "on a plane the picture is upside down; the page says its top is towards -z"
```

## Other ways to run

- `build/mygame-rustc --help`: the keys your program asks about in its first frame, its state values and names.
- No argument: speaks FANG v2 on stdin and stdout, for the bridge page (`bridge/README.md`). Text then goes to stderr. (A Windows
  program of a `rattlib_vk` game opens its window instead.)
- **Vulkan and a window**: change `App::new(` to `rattlib_vk::app(` (no other line changes), build the same way, then
  `build/mygame-rustc --run ...` draws offscreen with Vulkan and `build/mygame-rustc --window` opens a window (Linux; it needs
  libvulkan and a display). The text is the same as without Vulkan; only `pixels=` differs. In a window Escape quits, and mouse
  motion arrives while the right button is held.
- With pictures, Vulkan's 2D is the software renderer's pixel for pixel. In 3D, shapes wearing pictures show the same picture
  pixels, and with the window's smoothing their edges are softer.
- The whole library check: `bash tools/check-rattlib.sh` (`--help` lists its options).
- `--run SCRIPT --wav FILE` also writes the sound of the run, `--until N` stops after frame N, `--shot FILE.png` saves the last frame.
- **Sound in a window** plays on Windows; on Linux a window is silent for now (the text is the same). `FANG_SOUND=0` opens no sound
  device, `FANG_SOUND_VOLUME=0.5` turns it down, and a hidden window (`FANG_VK_HEADLESS=1`) is always sent silence.
- **A Windows program** of a game on `rattlib_vk` (here `rollervk`), from Git Bash:
  `bash tools/wsl.sh TARGET=rollervk tools/build-vk-win.sh` writes `build/rollervk.exe`. A double click opens its window. It has no
  console, so what it prints is lost unless you redirect it (or build with `CONSOLE=1`).

## Not there

Files (but for `load_image` and `load_sound`), networking, a mouse position, text input, lights or shadows of your own, partial
transparency (a pixel is solid or clear), smooth or fractional scaling of pictures, turning or part of a picture on 3D shapes,
pictures on spheres, cylinders and cones, more than one camera or font. Of sound: stereo and position, a master volume, filters and
effects, recording, and any sound from a window on Linux. A program that needs one of these needs something else than rattlib.
