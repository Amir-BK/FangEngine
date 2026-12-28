# flightlib - an Antonov An-2 for Fang

A procedural low-poly An-2 biplane (`an2`), its flight model (`model`), scripted pilots (`pilot`), the dimensions they share (`geom`)
and the conversions to the world (`units`). Depends on `fang` only (std otherwise), plain worldlib style, written to build with the
Rattle compiler and with `rustc -D warnings`. It does not depend on worldlib or worldgen; a world supplies the ground through a trait.

Programs: `world/flightcheck` (headless checks, `tools/check-flight.sh`), `world/flightview` (FANG-protocol viewer, flyable).

## Units and axes

* The model works in metres, in the renderer's axes: X east (starboard at heading 90), Y up, Z south. Heading 0 = north = -Z, clockwise.
* The plane's own frame: x starboard, y up, nose toward -Z. Origin at the centre of gravity.
* World: 1 metre = 100/3 game units, 1 game unit = 0.01 renderer units, so 1 metre = 1/3 renderer unit. Game x = X, game y = Z, height = Y
  (worldlib `shapes.rs pt`). `units::to_game(p)` gives `(game x, game y, height)`, `units::from_game(x, y, h)` goes back,
  `units::to_render` scales to renderer units, `units::render_matrix(&plane.model_matrix(), origin_m)` is the model matrix that draws
  the mesh (built in metres) in renderer units; `origin_m` is the world position (metres) of the renderer's origin, or `Vec3::ZERO`.
* `units::look_quat(eye, target, up)` is the orientation of a `fang` camera that looks from `eye` to `target`.

## Interface

```rust
use flightlib::an2::An2;
use flightlib::model::{Plane, Controls, Ground, Surface, CameraKind, FlatGround, VirtualStick};
use flightlib::units;

let an2 = An2::new();                                // meshes, built once (2704 triangles with blades, 252 far variant)
let mut plane = Plane::parked(x_m, z_m, heading_rad, ground_height_m);   // on the ground, engine idle, brakes are the caller's
let mut plane = Plane::new(position_m, heading_rad); // in the air at rest speed 0 (use Plane::airborne(pos, heading, speed))
plane.step(dt, &controls, &ground);                  // any dt (fixed 120 Hz substeps inside, max 5 s per call), deterministic
let m = units::render_matrix(&plane.model_matrix(), Vec3::ZERO);
an2.draw(&mut renderer, &m, &plane.pose(), plane.rpm, far);   // pose(): bones of rudder, elevators, ailerons, flaps and the propeller
let rd = plane.readouts();                           // ias_kmh, altitude_msl, altitude_agl, vertical_speed (m/s), heading_deg, rpm, flaps, g_load, stall_warning, on_ground, ...
let (eye, target, up) = plane.camera(CameraKind::Chase);      // metres; Cockpit, FlyBy too
plane.crashed(); plane.crash_reason().name();        // "hard landing", "wing tip", "nose", "belly", "tail", "water", "obstacle"
plane.crash_into(Crash::Obstacle);                   // the host's own crash (a building, a tree): stops the plane, keeps the first reason
plane.snap_cameras();                                // the cameras jump to where they belong (after the plane is placed, so they do not fly in from elsewhere)
for p in an2.parts(&plane.pose(), plane.rpm, far, true) { /* p.mesh: &SkinMesh, p.bones: Vec<Mat4> */ }   // the same meshes and poses as draw, for a host that skins them itself (worldvk)
```

* `Ground` (implemented by the world): `height(x, z) -> f32` metres and `surface(x, z) -> Surface` (`Runway, Grass, Dirt, Sand, Water`).
  `FlatGround::new(level, surface)` is a flat one. The model samples it under each wheel, under the wing and at the crash points.
* `Controls`: elevator (+1 pull, nose up), aileron (+1 roll right), rudder (+1 yaw right), each -1..1; throttle 0..1; flaps 0..1
  (0.5 take-off, 1 landing); brakes 0..1 (both main wheels); `steer_brake` -1..1 (+1 brakes the right main wheel only, so the plane turns right; 0 for an autopilot, and then nothing changes); trim; `assist` (see below); `engine` false cuts the engine.
* Assist (`controls.assist`, only in the air): the elevator then asks for a climb angle (0 = hold the flight path level), the aileron for a
  bank angle (0 = wings level, 1 = about 46 degrees), the rudder is coordinated by itself, and an angle-of-attack limiter keeps it from
  stalling by accident. With it off the plane is a plain stable aeroplane (it still wants trimming). On the ground it does nothing.
* Mouse: `VirtualStick::feed(dx, dy, dt)` moves a virtual stick (`aileron()`, `elevator()`); it creeps back to the centre when the mouse is still.
* `plane.wind` (Vec3, m/s, world axes) is the air's velocity; the model flies in the moving air.
* `pilot::Pilot::takeoff(&plane)` / `landing(&plane)` fly the plane by script (`controls(&plane, dt)`), used by the checks and the viewer's `--demo`.
* `geom`: `PROP_HUB`, `PILOT_EYE`, `MAIN_LEFT/RIGHT`, `TAIL_WHEEL`, `CRASH_POINTS`, `BOUNDS_MIN/MAX`, `BOUNDING_RADIUS`, wheel radii (metres, model frame).
* Worldlib uses it in `worldlib/src/flight.rs` (the plane on the airfields' aprons of the procedural world, flyable in the software `world` and in `worldvk`; see `bridge/README.md`, "Flying"). `Crash::Obstacle` and `crash_into` are for the host's own sweep against buildings, trees and rocks; `An2::parts` gives a host the meshes and bone matrices to skin itself.
* `An2::draw_with(.., prop: false)` leaves the propeller out (the cockpit view). `rpm >= an2::DISC_RPM` swaps the blades for the spinner alone plus a see-through disc: a full ring in 24 segments that looks the same at every angle, so the spin does not show. The disc is not part of `draw_with` or `parts`: draw it after everything opaque, blended with `an2::DISC_ALPHA` (`An2::draw_disc` with `Renderer::draw_skinned_blend`, or `An2::disc_part` and `Gpu::draw_dynamic_blend`). A distant plane at rest (below `DISC_RPM`) keeps its blades.

## Mesh

Flat shaded, per-triangle colours, CCW front faces, a `SkinMesh` with eight bones: body, rudder, two elevators, two ailerons (upper wing),
two flaps (lower wing, inner trailing edge); the propeller is a separate mesh posed by one bone (`pose.prop`). The default livery has cream canvas, a blue cheat
line, matching wing tips and cowl lip, and a grey belly. The mesh uses 2704 triangles (blades), 2800 (spinner and disc), the far variant (`low`, drawn beyond
about 350 m) 252, without the propeller.

## Facts used (Wikipedia, "Antonov An-2", and general knowledge)

Length 12.4 m, upper span 18.2 m, lower 14.2 m, height 4.1 m, wing area 71.5 m2, empty mass 3,300 kg, maximum take-off mass 5,440 kg
(the model flies at 4,500 kg), one ASh-62IR radial of about 750 kW driving a four-blade propeller (3.6 m is from memory), maximum speed
about 258 km/h, cruise 190 km/h, stall about 50 km/h (slats extend by themselves below about 64 km/h), take-off run about 170 m, landing
run about 215 m, rate of climb about 3.5 m/s, TsAGI R-11 14 percent wing section. These are the targets the checks use; the model's
other numbers are tuned by feel (see `model.rs` constants).

## Checks (`bash tools/check-flight.sh`)

a rest 60 s; b take-off; c cruise with assist; d maximum speed; e idle glide; f slow flight and stall; g coordinated turn; h landing;
i crash detection; j energy, NaN, frame-rate independence (30, 60, 144 fps); m mesh counts and box; x cameras. Rustc, Rattle dev and
Rattle -O3 builds must print byte-identical text. The numbers are printed fixed-point by hand (no float formatting).

## Hooks the lead has to add (not done here: no existing file is edited)

`tools/build.sh`, `tools/build-rustc.sh`, `tools/prove.sh`: see the report of the slice; `tools/build-flight.sh` shows the Rattle and
rustc invocations for `fang`, `flightlib`, `flightcheck`, `flightview`.

## The viewer (`world/flightview`)

`bash tools/build-flight.sh` builds it (and flightcheck) as `build/flightview-rustc`, `build/flightview`, `build/flightview-o3`. FANG v2
program, 640x360, software renderer, a runway on a patchwork of fields, a hangar and trees. Keys: W/S or Up/Down pitch (S/Down pull),
A/D or Left/Right roll, Q/E rudder (the whole pedal on the ground), Shift, PageUp or the wheel up / Ctrl, X, PageDown or the wheel down throttle,
Space wheel brakes (held), B parking brake (on at the start; the first touch of the throttle or a tap of Space lets it go), F flaps (0, 1/2, 1),
V camera (chase, cockpit, fly-by), G assist, 1 engine, R or Enter restart; the mouse is a virtual stick
(the square at the bottom right shows it). Arguments for headless captures: `--demo takeoff|landing`, `--cam chase|cockpit|flyby`,
`--orbit YAW PITCH DIST [ELEV AIL RUD FLAPS RPM]` (parked plane seen from outside).

## The player's controls (`flightlib::player`)

`Player::controls(&plane, &base, &keys, dt)` turns the keys of a human into `Controls` and is shared by `flightview` and the world's `Flight`
(an autopilot never uses it): the throttle lever (keys 40%/s, a wheel notch 5%) with a taxi-speed governor on its first 30% (ground speed
0 to 6.5 m/s; blended into plain power between 30% and 40%), the parking brake (on at `board`, released by a throttle-up key, a wheel
notch up or a tap of Space), the wheel brakes while Space is held (capped and eased off with speed so that a stop from taxi speed does not
tip the plane on its tail), the rudder on the ground at full travel with `steer_brake` of the inside wheel (gain 0.4, fading out between 11 and
25 m/s), and the heading hold that captures the heading once the yaw rate has settled after the pedal is released. `flightcheck` checks it
(p1 to p6: taxi speeds, parking brake, 360 degree pivots, a 90 degree turn, full pedal at 40 km/h, a take-off roll by keys alone).
