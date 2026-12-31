# Aiming: down the sights, a scope that works, and bullets that fly

Survival has guns that are aimed over the shoulder (right button held). This adds a view down the sights, makes the hunting rifle's scope work, and adds
*advanced ballistics*: bullets that take time, drop, lose speed and drift. Ballistics is on by default in hardcore survival only.

## Decisions

- **Control: a tap.** Right button (pad: left trigger) **held**: over the shoulder, as before, from the first frame. **Tapped** (let go within 0.2 s): down the
  sights, and they stay up without a button. Another press of it leaves them. So do running, another weapon, any window, water, a ladder, building with cubes, a car, a wardrobe and death. A reload
  lowers the view and it comes back by itself, and so does a wall too near for the gun ([arms.md](arms.md), "No room for the gun"). Ctrl sneaks and the middle button is hard to hold on many mice; a tap also works on a pad's trigger.
- **The scoped rifle is the hunting rifle.** Its model and its picture in the bag always had a scope that did nothing. No new item, no change to the loot.
- **A tape keeps its game.** A quick right click meant something else in recorded sessions. The sights are a switch of the full game, `FANG_SIGHTS` (settings.rs, `FULL`): a
  tape that does not have it is played without them, and without ballistics, also in hardcore (`settings::ballistics_told`): it is of the time before both.
- **Off is exactly as before.** Without ballistics a shot is the old one, to the last random draw: `weapon::def`, `BULLET_SPEED`, `flight` and `AIM_RANGE` stay.
- **Ballistics is stretched three times.** Zombies are in the world only to about 100 m, where a real rifle bullet has dropped 6 cm: nobody would notice. So a bullet flies at a third
  of its real speed and loses speed three times as fast over the way (`STRETCH`). A shot at 100 m then drops, drifts and has to be led as one at 300 m does. Gravity and wind are the world's own.

## Pieces

| Piece | Where | What |
|---|---|---|
| Rules of flight | `survival/src/ballistics.rs`, checks in `survivalcheck/src/ballistics.rs` | pure: loads, a round's step, zeroing, what it meets, sway |
| The view | `character.rs` (Boom), `game.rs`, `survive.rs` (Gait), `survive_sights.rs` (new), `survhud_draw.rs`, both binaries | tap, camera at the eye, field of view, the gun and hands before it, the scope |
| The join | `survive_fight.rs`, `settings.rs`, `menu.rs`, `tape.rs`, `survival/src/mode.rs` | rounds in flight, wind, sway, breath, zero, recoil, the switch |

A game unit is 3 cm; `METRE` = 1 / 0.03 units.

## Rules of flight: `survival/src/ballistics.rs`

```rust
pub const STRETCH: f64 = 3.0;
pub const METRE: f64 = 1.0 / 0.03;
pub const GRAVITY: f64 = 330.0;

pub struct Load { pub speed: f64, pub drag: f64, pub pellets: u8, pub damage: f64, pub pattern: f64, pub scatter: f64 }
pub fn load(w: u8) -> Load;               // units/s here; dv/ds = -drag * v; damage of one pellet at the muzzle; half angles in radians
pub fn zeros(w: u8) -> &'static [f64];    // the distances in metres its sights can be set to, `usual(w)` is the one it is found with
pub fn lift(w: u8, zero: f64) -> f64;     // how far above the line of sight the barrel points, radians, so that the round crosses it at `zero` metres

pub struct Round { pub weapon: u8, pub at: [f64; 3], pub v: [f64; 3], pub age: f64, pub muzzle: f64 }  // z is up
pub fn fire(w: u8, from: [f64; 3], yaw: f64, pitch: f64, zero: f64, rolls: (f64, f64), cone: f64) -> Round;
pub fn step(r: &mut Round, dt: f64, wind: [f64; 2]) -> ([f64; 3], [f64; 3]);  // the way of this step
pub fn spent(r: &Round) -> bool;          // too slow or too old to count
pub fn damage(r: &Round) -> f64;          // of a body hit now
pub fn met(targets: &[Target], a: [f64; 3], b: [f64; 3]) -> Option<(usize, u8, f64)>;  // the first on the way: index, weapon::ZONE_HEAD or ZONE_BODY, share of the way

pub struct Hold { pub crouch: f64, pub moving: bool, pub stamina: f64, pub breath: f64, pub heavy: bool }  // breath: 0 breathing .. 1 held
pub fn sway(t: f64, h: Hold) -> (f64, f64);  // yaw and pitch the muzzle wanders, radians
```

Real numbers the loads are made from (speed m/s, share of speed lost a metre): 9 mm pistol 360, 0.0022; submachine gun 400, 0.0022; hunting rifle 840, 0.00087; Mosin 860, 0.00087; Garand
853, 0.00087; Winchester 680, 0.0017; shotgun 400, 0.009. Here: speed / 0.03 / STRETCH and share * 0.03 * STRETCH.

Damage at the muzzle is `weapon::def(w).damage`; a round has all of it while it has 0.92 of its speed (a pistol's for 12 m, a rifle's for 32 m), then it
falls with the share of that speed left to the power 1.3, never under 0.35. The shotgun has 9 pellets of 0.62 in a round pattern of
0.05 rad instead of the flat fan of 5. The drag acts on the speed through the air (velocity less wind), which is what makes a round drift.

## The view

- `Game.sights_on` (default false; `FANG_SIGHTS`) allows it. `Survival.sights: Sights { up: bool, pressed: f64, zoom: usize }` is the state; `Gait.sights` carries it to the camera.
- `Boom.sights` 0..1 eases in 0.18 s. It is a third pose of the boom: the camera goes from where the boom has it to the eye, `(ch.x, ch.y, ch.z + 54 - 11 * crouch)`, kept out of walls by the same
  `stand_off`. When the sights go up, yaw and tilt are set so that the cross-hair stays on what it was on. In them one may look up to 60 degrees, and as far without them: the boom stops at 17, then the view goes on up by itself and the camera closes in to 40 units, so that a shot still starts on the cross-hair's ray. In cars and boats and on bicycles it is the same 60 degrees (`character::SIGHT_UP`): their camera stops at 10, at its usual distance, and the view goes on up. A driver's shots go by the heading of the view alone.
- `Game::fov()`: 60 degrees, exactly as before without sights; 46 down iron sights; the scope 4, 6 and 8 times (wheel). Both renderers set `camera.fov_y` from it, `survhud_draw.rs` uses it, and
  the mouse and the pad turn slower by the ratio of the tangents.
- The figure is not drawn in them. The gun is, placed so that its line of sight is the view's middle, with two hands and sleeves in the outfit's colours. `Fight::held` is that gun, so the
  muzzle, the flash and the tracer follow. Rear and front sight are extra pieces drawn only in this view. Through the scope there is no gun: a black ring round a clear circle, and a reticle.
- Trees, grass and small plants are drawn as finely as they look through the scope, the trees for a budget of triangles ([forest.md](forest.md), "Through a rifle scope").
- The cross-hair is not drawn in the sights.
- **Fitted sights** ([arms.md](arms.md), "How fitted parts look"). A scope: the hunting rifle's view, wheel, distances and reticle, on any gun that takes one (on the crossbow the distances stay the bolt's: 10 to 50 m). A red dot:
  50 degrees (both eyes open), the eye looks through the ring of its window, the iron sights are folded away, and the dot is the screen's: red, 3 pixels at 720 lines and larger in a larger
  window, with a faint glow, in the middle of the frame, which is where the shot goes at the set distance. Fitting or taking off a sight lowers the view; a scope's
  magnification does not outlive it.
- One walks in them, not runs. The aim is as steady as over the shoulder; the bloom of a burst counts half as much again less.

## The join

- `Survival.ballistics: bool`. `FANG_BALLISTICS=0|1` wins, then the setting `ballistics=mode|on|off` (menu row "Advanced ballistics", on the page Game), then the mode.
- `pellet()` branches: off, the old way. On, `shoot` puts rounds into `Fight.rounds`, each stepped once a step from the step it is fired in: walls (`sight_blocked`), ground, zombies. A round draws the
  tracer of its last step. Out of a car window as well. It flies along the cross-hair's line, but is drawn from the gun's muzzle on, and comes over to its true line by what was
  aimed at, or by 40 m (`Flying::seen`): only the picture knows of that.
- Wind comes from `Skies` as `senses` does: full strength is 18 m/s.
- `Z` sets the sights to the next distance; the screen says "sights 50 m". Shift held while standing in the sights holds the breath, for 4 s at most, and it costs stamina.
  (With `FANG_ARMS` it is Page Up and Page Down that set it, and a gun wanders whether there is ballistics or not, over the shoulder too: [arms.md](arms.md).)
- The muzzle climbs with a shot: the camera goes up and a little aside, and two thirds of it come back.

## Leaning

In Battle Royale and Zombie Royale (`Mode::leans`; not in survival, Onslaught, Airlift or online) Q and E held lean out to the left and the right. `peek.rs` is the lean, `survive_peek.rs` the keys. The owner asked for it on 30 December 2026.

- **How far.** The feet stay; the eye, the camera's pivot, the chest that shots start from and the place that others see and shoot at all go 16 units (48 cm) aside, crouched too. They go equally far, so whoever can shoot from there can be shot there. A wall lets
  one lean only as far as there is room (9 units are kept free). The camera goes to the shoulder of that side while it lasts. The view does not roll.
- **The keys do other things too.** Aiming, over the shoulder or down the sights, both only lean, and the screen offers nothing for E. Not aiming, E does what the screen offers and leans where it offers nothing; Q leans at once while it is held, and let go within 0.2 s it was the torch.
- **Who leans walks.** Running, jumping, lying, swimming, climbing, building or with the bag open one does not, nor on the way down from the aeroplane, where the keys are what they are elsewhere.
- **Gamepad.** LB and RB lean while one aims, and A rests; through a scope they still magnify.
- **Upright nothing changes**, to the bit. `survivalcheck peek` looks for corners in the world: the wall stops the shot of one who stands upright, leaning it goes past, on both sides, in the sights and over the shoulder, and a bot's round finds him only there. A picture: `tools/pose-sheet.sh ak lean`.
- **Bots do not lean.**

## As built

The view (ballistics and the join are not part of this). Where it differs from the plan above:

- `Sights` holds more than the three fields: the switch `allowed`, `blocked` (console or map open), the eye and the look, the field of view it opens to and the
  colours of the hands. `Boom` has `raise`, `sights` and the turn still owed.
- The camera is not turned at once when the sights go up, which would be a jump: the turn that keeps the middle on its point is paid out over the way in. Over
  the 0.18 s the camera still moves up to about 20 units a frame, the way being some 140 units long. The same is done again when the view comes back from a reload.
- The point under the cross-hair is found more finely than `Aim::target` gives it on the ground (bisection), or the sights would look past a near one.
- The view changes (gun before the eye, field of view, figure gone) half way in. In it, near zombies are not dropped for being behind the figure, and the look
  shader's thinning of what stands before the player is off.
- The iron sights are sized by how wide they look, not in the gun's units (`survive_sights.rs`, `LINE`): in a frame of 720 lines a post is 4 wide, a bead 6, an ear of the
  notch 4 with 13 free on each side of the middle, an aperture 48 across and its ring 3.5 thick. A body at 60 m is 6 wide, so it shows on both sides of the post. Ears and wings
  end under the post's top. In the guns' own models (`survive_held.rs`) the lump of the front sight was made as thin as the post, the sawn-off's hammers were lowered under
  the line of sight, and the Garand's rear block was narrowed above the receiver. No check looks at this: take a picture after changing a gun's shape.
- Looking up reaches 60 degrees and down 80. The tilt goes back within the boom's limits on the way out.
- The mouse, and the arrow keys' turning, are slower by the ratio of the tangents.
- The scope's black is a ring of triangles that both renderers draw, out to six half-heights; its soft edge and reticle are HUD panels, so the software
  renderer, which has no survival HUD, shows the ring without them.
- One frame counts for at most 0.05 s of a tap: on a machine that stutters a click is still one.
- The multiplayer walk has no weapons and no sights.

The join (`survive_rounds.rs`: rounds in the world; `survive_steady.rs`: what it asks of the shooter):

- Rounds are stepped at the end of the step they were fired in, after the zombies have moved. Each looks for walls and the ground along its way of that step, then for the first zombie before
  them. One that is pressed against the shooter gets a round at once, as without ballistics: the round starts abreast of the figure and would pass it.
- Without ballistics nothing of it runs: the old ray, no more random numbers than before, nothing in the fingerprint. (`FANG_ARMS` brings the wander and
  the breath without it; the shot is still the old one.)
- Aimed over the shoulder, standing, a shot was exact, so the sights would have been the worse way to aim. With ballistics it strays by 0.010 there (8 units at 25 m), which the cross-hair
  shows; down the sights only the wander, the load and a burst's bloom count.
- The view itself wanders (`Boom::sway`), so that a shot always goes where the sights are: at 50 m 3.8 units to each side standing, half that crouched, 12 walking, 0.5 with the breath held, up to
  2.2 times as much without stamina, 1.4 times with a pistol or submachine gun.
- The breath costs 7 stamina a second, lasts 4 s, and needs as long to come back. When it runs out the key has to be let go first.
- A shot throws the view up by the gun's `climb` (0.008 for a round of the submachine gun, 0.055 for the shotgun); a third of that stays.
- Near by it takes as many hits as without ballistics. The shotgun is better at 12 m (one shell, not two): more of its round pattern gets there than of the flat fan.
- Shift held since one stood is the breath's: a step aside with it does not run and leaves the sights up.
- A round that a wall or a tree stops wears it as a plain bullet does (`survive_break.rs`), by the damage it still has there.
- Out of a car window the sights count as set to the distance of whoever is aimed at: nobody can hold over while driving.
- The keys of aiming are shown the first three times one aims: over the shoulder that a tap looks down the sights, there what else can be done.
- Not there: rounds that go through things or off them, a fuller sound for the scope, a zero for the pad (its sprint button holds the breath).
