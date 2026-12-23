# Motion that convinces, and things that lie where they belong

The owner's three complaints (23 December 2026): zombies are stiff and barely move; the player's own animations are weak; loot is found by searching furniture instead of
lying in the world. This is the design of the three slices that answer them. `survival.md` stays the book of the survival game; each slice writes its "As built" there or here.

## What is wrong now

- **Zombies** are drawn in shared still poses: 12 of the walk, 12 of the jog, 4 of the attack, 40 of standing about, stepped and never blended. The attack is the idle clip with the
  arms 0.3 rad up and down, a hit is a tilt of the whole figure, all walk the same healthy walk, a chase plays it at 2.3 times its pace. One that nobody has disturbed
  stands 3 to 7 s for every 1.5 to 3 s that it strolls.
- **The player** has four loops (idle, walk, jog, sprint); everything else is the arms posed on top. A bite, a pick-up, a door and death are not seen at all: bitten to death,
  the figure stands as before. The punch moves the arms only.
- **Things:** five in six are rolled into furniture and found by a search of 2.5 s and a window.

## What there is to work with

- `rigdata.rs` has eighteen clips (CC0): the four loops, crouched standing and walking, and played once (`CLIP_LOOPS` false): `JAB`, `CROSS`, `SWING` (a sword blow, right hand),
  `HIT_CHEST`, `HIT_HEAD`, `DEATH`, `PICK_UP` (from a table), `INTERACT`. The last four loop as well and belong to the water and the boats ([water.md](water.md)): `SWIM_IDLE`, `SWIM`,
  `SIT`, `DRIVE`. More from the same pack are one line in `tools/rig/export-rig.mjs` (append at the end), but only the lead
  generates the file.
- `Clip::sample_once(seconds)`, `Clip::length_once()`, `Pose::layer(other, mask per bone, weight)`.
- `EventKind::Opened` for furniture; `PickedUp` and `Door` say where. The player's slice reads them; the loot slice sends them. Neither needs the other's files.
- `bash tools/motion-sheet.sh NAME SCENE` puts every Nth frame of a scripted run into one picture: the measure of the two motion slices.

## Slice 1: zombies (branch `zombie-motion`)

- **Two tiers, one path.** The nearest zombies get a pose of their own every frame, through the buckets that ragdolls already use (bones of their own, skinned when they change). The others keep
  shared poses, more of them. Same mesh, same instances, same `prepare_figures`. The step from one tier to the other must not be seen.
- **A pose of one's own** = gait or stance, blended over time from what was shown before, plus layers: who it is (a limp, a dragging foot, one arm hanging, the head to one side: from its
  id), what it does (reaching for the player in a chase, winding up and clawing down in an attack, beating a door), what it looks at, and what just hit it (from the side it came from, at once, fading out).
- **Feet do not slide** at any speed the game uses: 18 (stroll), 75 (chase), 145 (feral). Not by playing the walk at 2.3 times its pace: a longer, uneven stride.
- **Nobody is a statue.** Standing about has several things to do (sway, shuffle a step, look round, twitch, slump), each zombie its own order. They also stroll more than they stand.
- Rules (when a blow lands, damage, speed, sight) stay as they are, except the two pairs of times of standing and strolling.

## Slice 2: the player (branch `player-motion`)

- Weight: starting, stopping, leaning into turns and speed, turning on the spot with steps, an idle that shifts from leg to leg and looks round, feet on stairs and slopes.
- Crouching from the clips instead of the folded walk. Blows with the whole body: jab and cross for the fists, `SWING` under the bat's and hatchet's hands; recoil of a shot that goes through the shoulders.
- Reactions: a flinch away from what hurt, staggered by a hard bite; falling and lying dead (`DEATH`) before the screen says so; reaching for what is picked up at its height, for a door and a cupboard;
  eating, drinking, bandaging.
- The rules' times do not change: a blow lands and a shot goes off when they did.

### As built (slice 2)

- `world/worldlib/src/motion.rs` holds the layers over the gait as state in `Character`; drawing only, nothing feeds the simulation. They are on with survival or the richer look; without both, the old path runs.
- A blow counts in the step of the click, so there is no wind-up to show: the arm is out two steps later, then follows through (weapons) or snaps back (fists). That is why a blow may turn a bone up to 60 degrees in a step, and everything else up to 40.
- The fists play `JAB` and `CROSS`; bat, hatchet and knife keep the hand reaches with keyed trunk, hip and step motion, not the `SWING` clip named above.
- Seen from behind, the body hides the arms, so a weapon's blow reads by its way through: wide of the body, with the trunk and the weight after it. The knife goes out to the right and across to the left by turns.
- Sneaking: the crouched clips as made all but kneel, so the hips are lifted and the feet brought under them; the rules' crouch and the camera are as before.
- In the water and in a boat the clips and poses of `water.md` stand alone: the layers fade out as the figure sinks in (no planted feet, fall or flinch there) and back as it comes out. Drowned, it floats.
- Feet: two-bone IK over the clips from `World::stand` under each foot; a standing figure turns by steps.
- Dying plays `DEATH`; the death screen waits 1.5 s (`survhud_draw.rs`), Enter and the rules do not.
- `EventKind::Opened` is read; nothing sends it until slice 3.
- Checks: `survivalcheck`, part `motion` (largest turn per step, when the hand is farthest, slip of planted feet, lying dead).

## Slice 3: things in the world (branch `things-in-place`), in two commits

**First, things on surfaces.** The same things as now (the draws of `roll_room` keep their order), but placed where such a thing would be: on the desk, the table, the counter, the bedside table, the dresser,
the shelf's edge, the sofa, the floor beside the bed. Each is picked up by itself, by looking at it, with its name shown. No search and no window for furniture.

**Then, furniture that opens.** Wardrobe, fridge, kitchen cupboard, sink cabinet, shoe cabinet, dresser, bedside table and TV stand are hollow and have doors or drawers that swing or slide (0.3 s, as doors.rs does it: the leaves drawn
each frame, the state in a book by house and `piece_key` that outlives the chunk). What is inside stands on the shelves and is seen and taken only when it is open. Tables, desks, shelves, sofas, baths and toilets do not open.

- **Shares:** about two things in three lie in the open; the rest, and those that belong there (food in the fridge, clothes in the wardrobe), stand behind a door. Most cupboards are empty, and one sees that at a glance.
- **Cost of looting:** opening makes the noise a search made (220 units, half when sneaking), once.
- **The dead** are still searched, as now: a pocket is not a place where things are seen.
- Without survival nothing changes: furniture is as it was, to the byte.

**As built (slice 3).** `worldlib/src/spots.rs` lays the rolled things out; `furniture.rs` has the carcasses, fronts and shelf numbers; `survive_loot.rs` keeps which
pieces stand open and draws the fronts (not `draw_doors`: both renderers already draw `props`). Over 200 houses of organic towns 2128 things lie out, 1621 on or in
furniture, 593 behind a front; 4091 of 4649 pieces that open hold nothing. A removed or moved piece takes its untaken things with it. The garden sheds' furniture stays
solid. Fronts are drawn out to 1500 units; a shut piece more than 500 beyond its house's reach is one board.

## All three

- Old tapes and reports of survival no longer replay after these changes. That is accepted.
- With `FANG_SURVIVAL` off and the richer look off every frame is as before (`check-frames.sh`), and the hashes in `check-all.sh` stay.
