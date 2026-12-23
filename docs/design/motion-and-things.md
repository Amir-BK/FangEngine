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

## Slice 3: things in the world (branch `things-in-place`), in two commits

**First, things on surfaces.** The same things as now (the draws of `roll_room` keep their order), but placed where such a thing would be: on the desk, the table, the counter, the bedside table, the dresser,
the shelf's edge, the sofa, the floor beside the bed. Each is picked up by itself, by looking at it, with its name shown. No search and no window for furniture.

**Then, furniture that opens.** Wardrobe, fridge, kitchen cupboard, sink cabinet, shoe cabinet, dresser, bedside table and TV stand are hollow and have doors or drawers that swing or slide (0.3 s, as doors.rs does it: the leaves drawn
each frame, the state in a book by house and `piece_key` that outlives the chunk). What is inside stands on the shelves and is seen and taken only when it is open. Tables, desks, shelves, sofas, baths and toilets do not open.

- **Shares:** about two things in three lie in the open; the rest, and those that belong there (food in the fridge, clothes in the wardrobe), stand behind a door. Most cupboards are empty, and one sees that at a glance.
- **Cost of looting:** opening makes the noise a search made (220 units, half when sneaking), once.
- **The dead** are still searched, as now: a pocket is not a place where things are seen.
- Without survival nothing changes: furniture is as it was, to the byte.

## All three

- Old tapes and reports of survival no longer replay after these changes. That is accepted.
- With `FANG_SURVIVAL` off and the richer look off every frame is as before (`check-frames.sh`), and the hashes in `check-all.sh` stay.

## As built: slice 1 (zombies)

`worldlib/src/zombie_pose.rs` makes every pose of the richer look from an `Anim` (a few numbers: gait phase, how fast it comes on, the blow's cock and strike, where the head looks, the last hit, the idle clock). No clip for the legs: each foot is put where a gait says (limp, dragged foot, uneven stances) and the leg reaches for it, so a planted foot does not slide; the gait's phase is the distance walked. Three gaits (stroll, shamble, a feral's run), three characters by id (bad leg, hanging arm, head to one side). Standing: sway, weight shift, shuffled step, slow look round, twitch, slump.

- **Near** (survival only): the 24 nearest within 900 units, those in front of the camera first, get bones of their own at the end of each step (`Foes::pose_near`), followed at a limited rate per bone (legs 24, trunk 10, arms 14, a blow and a hit 36 rad/s), which is what stops any snap; a ragdoll starts from them and gets up to them. One that has bones keeps them 150 units longer. A newcomer eases over from the shared pose it was drawn with, and one that loses them eases back to it (at most 0.6 s) before its slot is free. A lunge (75 units in 0.28 s, faster than any legs) is a leap: both feet off the ground.
- **Far:** 242 shared poses (12 stroll, 20 shamble, 16 run, 24 standing, 12 attack and 1 flinch per character; 3 dead), the same function at set values. The onslaught uses these too.
- **Without the richer look** nothing changed: the old 71 poses, the same pictures. The software renderer draws shared poses only.
- **Water** (merged after): the shore rule is in the simulation and the poses follow what it does; a near one held at the water's edge stands reaching and clawing. A far one there takes an unaware standing pose.
- **On purpose:** `senses.rs` IDLE 1.5 to 4 s, WANDER 3 to 7 s (was 3 to 7, 1.5 to 3).
- **The look now reaches the simulation in one place:** a ragdoll starts from what was shown, and where a body lies is in the fingerprint, so a life with the look on and one with it off can differ once somebody has fallen. (Before, ragdolls started from the same bones either way.) A tape replays with the look it was recorded with.
- **Cost** (WSL, 60 zombies close by, 24 of them posed and in view): skinning +0.65 ms a frame, the simulation +0.1 ms (three timings each, against master with the water). The pose buffer grew from 214 to 588 regions of 110 KB: 24 to 65 MB.
- **Checks** (`survivalcheck`): no bone turns past its limit through stroll, notice, chase, attack, hits and back (most 0.6 rad in a step, the claws); head or hands move at least 5 units in every 2 s of standing; planted feet slide under 0.2 units a second at 18, 81 and 147; the claws are in place when a bite lands, and a foot drags under 10 units along the ground through an attack.
