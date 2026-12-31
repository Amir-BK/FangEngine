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
- A blow of the fists or the knife counts in the step of the click, so there is no wind-up to show (bat and hatchet have one: below): the arm is out two steps later, then follows through (weapons) or snaps back (fists). That is why a blow may turn a bone up to 60 degrees in a step, and everything else up to 40.
- The fists play `JAB` and `CROSS`; bat, hatchet and knife are posed by keys of the whole body (below, "Hands that hold").
- Seen from behind, the body hides the arms, so a weapon's blow reads by its way through: wide of the body, with the trunk and the weight after it. The knife goes out to the right and across to the left by turns.
- Sneaking: the crouched clips as made all but kneel, so the hips are lifted and the feet brought under them; the rules' crouch and the camera are as before.
- In the water and in a boat the clips and poses of `water.md` stand alone: the layers fade out as the figure sinks in (no planted feet, fall or flinch there) and back as it comes out. Drowned, it floats.
- Feet: two-bone IK over the clips from `World::stand` under each foot; a standing figure turns by steps.
- Dying plays `DEATH`; the death screen waits 1.5 s (`survhud_draw.rs`), Enter and the rules do not.
- `EventKind::Opened` is read; nothing sends it until slice 3.
- Checks: `survivalcheck`, part `motion` (largest turn per step, when the hand is farthest, slip of planted feet, lying dead).

### Hands that hold (branch `melee-motion`)

The owner's complaint (24 December 2026): with the bat in hand the arms wrap round the body when one looks about, and blows are weak. The cause: hands were placed from the
**camera's** way, up to 74 degrees off a body that stands still, and the weapon was drawn at a set angle whatever the fists did. As built:

- `world/worldlib/src/rig.rs` has the rules. Hands are placed from the **chest**. Looking about turns chest (at most 24 degrees) and head (49 more), and past 115 degrees the figure gives it up and
  looks ahead again. A grip out of reach brings the whole weapon nearer; one inside the trunk is moved out; elbows bend about their own hinge; the forearm takes two thirds of a palm's roll; a
  palm rolls at most a radian a step; the head is never more than 69 degrees round on the chest. The weapon is drawn where the fists have it. The bat's left hand is now the lower one.
- `strikes.rs` has the poses: a blow is 4 to 9 keys of the weapon **and** the hips, chest, lean and step, with a cubic through them that does not stop at impact. Codex made the keys from drafts, by looking at
  `tools/pose-sheet.sh`'s pictures and passing `posecheck` (the reach of the hatchet and the stab was then adjusted, so that the hand is farthest out as the blow lands); the key format is in that file's header.
- A blow that meets something stops in it for 75 ms, a step before the weapon is straight ahead (there the body does not hide it from the camera), and knocks the drawn camera (`Fight::jolt`; no aim or rule reads it). A miss goes straight through.
- The guns' held and aimed poses go by the same rules (chest, elbows, roll): aiming a long gun used to roll the left hand half a turn on its forearm.
- **The wind-up** (the owner's decision, 24 December 2026): a bat's and a hatchet's blow counts 0.1 s after the click (`weapon::wind_up`), in the step in which the weapon is drawn in what it meets. The
  click still spends the stamina, starts the cooldown (so the rate is as before) and begins the sound of the swing. The blow goes where the camera looks as it lands; changing the weapon, dying, swimming
  or getting into a car before that ends it. The fists and the knife still land with the click. Damage and reach are unchanged.
  In that tenth of a second the zombie the blow is for does not get its bite in (`Fight::warded`): without that the wind-up cost far more than it looks (`survivalcheck balance`).
- **Closed hands** (2026-12-27): whoever holds a weapon has a mesh with closed hands (`bikepose.rs`, `Hands::Weapon`), the fist's middle where the weapon is drawn, the thumb
  under a pistol's slide. The mesh is made anew when a weapon is taken or put away, not in a step between.
- **Pistol and revolver**: in both hands low before the belt, muzzle down; sprinting in the right hand, which goes with the stride, the left one free; aimed with the arms out, the
  gun at chin height near the middle. `posecheck` watches the left arm in all of these but the sprint.
- What that costs, by `tools/survival-balance.sh` (its simple player with a bat, 64 nights each): 45 lived with it, 49 without; as many kills. Too few runs to call that a difference.
- Check: `tools/check-poses.sh` (`world/posecheck`) sweeps every weapon over ways of looking, paces, crouch, aim, loading and blows: arms in the trunk, hands off the haft, wrists, rolls, reach across the chest,
  the head, the weapon in the body, and the largest turn of a joint in a step. With the old rule put back it fails for every gun (arms 11 cm in the trunk, wrists bent 175 degrees).

## Slice 3: things in the world (branch `things-in-place`), in two commits

**First, things on surfaces.** The same things as now (the draws of `roll_room` keep their order), but placed where such a thing would be: on the desk, the table, the counter, the bedside table, the dresser,
the shelf's edge, the sofa, the floor beside the bed. Each is picked up by itself, by looking at it, with its name shown. No search and no window for furniture.

**Then, furniture that opens.** Wardrobe, fridge, kitchen cupboard, sink cabinet, shoe cabinet, dresser, bedside table and TV stand are hollow and have doors or drawers that swing or slide (0.3 s, as doors.rs does it: the leaves drawn
each frame, the state in a book by house and `piece_key` that outlives the chunk). What is inside stands on the shelves and is seen and taken only when it is open. Tables, desks, shelves, sofas, baths and toilets do not open.

- **Beside an open door** (2026-12-30): who stands where the tall door of a wardrobe, a locker or a fridge comes to stand is moved clear of it (17 units, at 70 a second, not where a wall or a thing is in the way; not in
  a shared world, where the server says where one stands), and the camera comes in before the leaf as before a house's door. What is in the hands is drawn in there, over 0.35 s: what one strikes with upright by the shoulder, a long gun
  muzzle up. Aiming, loading and blows are as ever. Before, the arm and the hatchet came through the door. Drawers and low doors are left alone: one leans over them. `leaf.rs`, `survive_leaf.rs`, `survive_held.rs` (`drawn_in`);
  the checks `survivalcheck leaves` and `posecheck` (`tools/pose-sheet.sh WEAPON in` shows it).
- **Shares:** about two things in three lie in the open; the rest, and those that belong there (food in the fridge, clothes in the wardrobe), stand behind a door. Most cupboards are empty, and one sees that at a glance.
- **Cost of looting:** opening makes the noise a search made (220 units, half when sneaking), once.
- **The dead** are still searched, as now: a pocket is not a place where things are seen.
- Without survival nothing changes: furniture is as it was, to the byte.

**As built (slice 3).** `worldlib/src/spots.rs` lays the rolled things out; `furniture.rs` has the carcasses, fronts and shelf numbers; `survive_loot.rs` keeps which
pieces stand open and draws the fronts (not `draw_doors`: both renderers already draw `props`). Over 200 houses of organic towns 2128 things lie out, 1621 on or in
furniture, 593 behind a front; 4091 of 4649 pieces that open hold nothing. A removed or moved piece takes its untaken things with it. The garden sheds' furniture stays
solid. E before a piece that stands open takes what is in it, thing by thing, and shuts it only when it is empty. Fronts are drawn out to 1500 units; a shut piece more than 500 beyond its house's reach is one board.

## All three

- Old tapes and reports of survival no longer replay after these changes. That is accepted.
- With `FANG_SURVIVAL` off and the richer look off every frame is as before (`check-frames.sh`), and the hashes in `check-all.sh` stay.

## As built: slice 1 (zombies)

`worldlib/src/zombie_pose.rs` makes every pose of the richer look from an `Anim` (a few numbers: gait phase, how fast it comes on, the blow's cock and strike, where the head looks, the last hit, the idle clock). No clip for the legs: each foot is put where a gait says (limp, dragged foot, uneven stances) and the leg reaches for it, so a planted foot does not slide; the gait's phase is the distance walked. Three gaits (stroll, shamble, a feral's run), three characters by id (bad leg, hanging arm, head to one side). Standing: sway, weight shift, shuffled step, slow look round, twitch, slump.

- **Near** (survival only): the 24 nearest within 900 units, those in front of the camera first, get bones of their own at the end of each step (`Foes::pose_near`), followed at a limited rate per bone (legs 24, trunk 10, arms 14, a blow and a hit 36 rad/s), which is what stops any snap. One that has bones keeps them 150 units longer. A newcomer eases over from the shared pose it was drawn with, and one that loses them eases back to it (at most 0.6 s) before its slot is free. A lunge (75 units in 0.28 s, faster than any legs) is a leap: both feet off the ground.
- **Far:** 242 shared poses (12 stroll, 20 shamble, 16 run, 24 standing, 12 attack and 1 flinch per character; 3 dead), the same function at set values. The onslaught uses these too.
- **Without the richer look** nothing changed: the old 71 poses, the same pictures. The software renderer draws shared poses only.
- **Water** (merged after): the shore rule is in the simulation and the poses follow what it does; a near one held at the water's edge stands reaching and clawing. A far one there takes an unaware standing pose.
- **On purpose:** `senses.rs` IDLE 1.5 to 4 s, WANDER 3 to 7 s (was 3 to 7, 1.5 to 3).
- **Falls:** bodies are searched, so where one lies is of the rules. A ragdoll starts from, and gets up to, the pose without the richer look (by id, kind, phase and act), whatever the look and the camera. Only the drawing eases: from what was shown to the falling body over 0.18 s, and towards the shown pose while it gets up (`Doll::drawn`; in no fingerprint).
- **Cost** (WSL, 60 zombies close by, 24 of them posed and in view): skinning +0.65 ms a frame, the simulation +0.1 ms (three timings each, against master with the water). Without the richer look the pose buffer is 214 regions as before (`Onslaught::buckets`). With it a zombie is one of 12 finished figures (`people::dead`), near and far, and there are far more poses of them (5,912) than one can keep a region for, so the regions are a cache (`worldlib/src/posecache.rs`): one each for the ragdolls and the near ones with bones of their own (104), 96 for the shared near poses and 768 for the far ones, the least recently drawn replaced. A frame skins only so many new shared poses (8 near, 16 far, three times as many where nothing is close); a zombie that gets none is drawn in a pose of its figure a step or three away. For meshes of 2,400 triangles near and 800 far that is 66 MB a frame slot, 131 MB in a window, as it was. 40 zombies that come close cost 25 million instructions a frame, 14 million more than the one crowd mesh did, most of it the 32 with bones of their own. The pictures: `FANG_SKY=dead` (`skyscene.rs`).
- **Checks** (`survivalcheck`): no bone turns past its limit through stroll, notice, chase, attack, hits and back (most 0.6 rad in a step, the claws); head or hands move at least 5 units in every 2 s of standing; planted feet slide under 0.2 units a second at 18, 72 and 147; the claws are in place when a bite lands, and a foot drags under 10 units along the ground through an attack; a fight with two kills and a car's knock-down has the same fingerprint and resting places with the look on or off and the camera either way, and no drawn bone leaps as a body falls (0 units in that step, under 12 in any step of falling or getting up).
