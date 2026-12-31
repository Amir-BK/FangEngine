# Arms: lying down, a gun that wanders, more weapons, and what is fitted to them

The owner asked for four things on 25 December 2026: more weapons, things to fit to them, guns that sway (Shift holds the breath), and lying prone with Z. The sights'
distance moves from Z to Page Up and Page Down. This page says how each works and which file has it. It builds on [aiming.md](aiming.md) and [inventory.md](inventory.md).

## Decisions

- **One switch, `FANG_ARMS`** (settings.rs, `FULL`; `Game.arms_on`, `Survival.arms`), for all of it. Off is exactly as before, to the last random draw: a tape without the switch is played without
  it, and there Z still sets the sights. `fingerprint.rs` mixes the new state only with it on.
- **In both ways to play.** The owner asked for these, so none is arcade's alone. Only how much a gun sways differs (`Mode.sway`: hardcore 1.0, arcade 0.6).
- **Swaying no longer needs Advanced Ballistics.** Until now a gun wandered only with it, and only down the sights. Now it does whenever a gun is aimed.
- **What is fitted belongs to the kind of gun, not to one gun**, as its loaded rounds and the distance of its sights do. An inventory has no room inside a thing that lies in a
  grid, and pistols always lie in one, so a gun could not keep its parts in a pack. A part that is fitted has left the bag: it is on the gun and takes no cells.
- **Not in a shared world yet.** There are no fights there. The new things can lie in an inventory there; Z, aiming and fitting do nothing.

## Keys

| Key | What |
|---|---|
| Z | lie down; again: get up. C while lying: up to a crouch. Space while lying: stand up |
| Shift, aiming and standing still (or lying still) | hold the breath |
| Page Up, Page Down | the sights to the next farther, the next nearer distance; at the last one nothing happens. Only with Advanced Ballistics: without it a shot goes where it is aimed |
| pad: B held for half a second | lie down (a tap stays C) |

## Lying down

- **State.** `Character.prone` 0 to 1, eased; `Survival.lying` is what the player wants. Down takes 0.7 s, up 0.9 s. In between one neither shoots nor starts a reload, the view down the sights is lowered
  and comes back by itself as after a reload, and one hardly moves.
- **The figure** lies on its belly along `yaw`, legs straight and a little apart, on its elbows. With a long gun both hands hold it before the face, a pistol is held out with both hands, with nothing
  the forearms lie on the ground. Crawling, elbow and knee go forward crosswise. There is no recorded clip of it: the pose is made in code, like `pose_seated` and `hang_pose`.
- **It follows the ground**: the body tips with the slope under chest and feet. On more than about 35 degrees one cannot lie down.
- **It is long.** About 28 units before and behind the middle have to be free of walls and furniture. Without room one stays up and the screen says so; crawling or turning is stopped, or
  the body pushed out, before head or feet go into a wall.
- **Moving:** 24 units a second ahead, two thirds of that aside and back. No sprint. The body turns to where one looks at 3 radians a second when aiming, else to where one crawls. A shot goes where the view
  points, not the body.
- **View:** the eye is 14 over the ground; the boom's pivot comes down with the body and the boom is a little shorter. The camera stays over the ground.
- **What gets one up:** a click with something that is no gun (then nothing else happens), being grabbed, water deeper than 8, a ladder, a vehicle, a wardrobe, a window, a fall, building, death. Who has just come off a bicycle lies down only once up again. Picking up, opening doors
  and searching work lying down.
- **Zombies** see somebody lying at 120 by day (sneaking 210, standing 420), less by night in the same proportion, and hear a crawl at 10 (sneaking 25). Game animals the same way. One that has seen the player stays on them.
- **Screen:** where it says that one sneaks it says that one lies; the list of keys has Z.

## A gun that wanders

- `ballistics::sway` stays what it is: slow waves of yaw and pitch, smaller crouched, larger walking, tired or with a light gun, an eighth with the breath held. New: `Hold.prone` (a quarter, lying) and a factor for all of it.
- **Where:** down the sights as now, and over the shoulder with a gun aimed, 2.5 times as much, so that it matters at 30 m (6 units there, a head is 9 high). The view itself wanders, so a shot goes where the cross-hair is.
- **How much:** times `Mode.sway`, times what is fitted.
- **Breath:** Shift pressed while aiming and standing or lying still. As with the sights now, a step with the key held since then does not run. 4 s at most, 7 stamina a second, as long again to get back.
- The random spread over the shoulder (`UNSIGHTED`), the climb of a shot, wind and drop stay Advanced Ballistics' alone.

## The weapons

Numbers of a shot and a blow are in `weapon.rs`. AK and service rifle are ZombieGame's; the others are ours.

| Weapon | What it is for | Rounds | Real speed m/s, share lost a metre, scatter | Climb | Sights, m |
|---|---|---|---|---|---|
| AK-47 | hits harder, kicks and wanders more | 7.62 mm | 715, 0.0014, 0.0011 | 0.013 | 25 50 75 100 |
| service rifle | faster, steadier | 5.56 mm | 880, 0.0013, 0.0006 | 0.009 | 25 50 75 100 |
| revolver | one round, one walker; six of them, loaded one by one | .44 | 430, 0.0024, 0.0025 | 0.040 | 15 25 50 |
| sawn-off shotgun | fits in a pack; two shells, useless past a room's length | shells | as the shotgun: 380, 0.009; pattern 0.10 | 0.065 | 15 |
| crossbow | nobody hears it; one bolt, then slow | bolts | 110, 0.0012, 0.0012 | 0.012 | 10 20 30 50 |
| machete | the knife's quickness, more reach | | | | |
| fire axe | one blow, one walker; slow; best on wood | | | | |
| crowbar | an even weapon; best on doors, sheds and windows | | | | |
| sledgehammer | throws them back, breaks walls; very slow and tiring | | | | |

- One pull is one shot with the Mosin, Garand, Winchester, revolver, sawn-off and crossbow. AK and service rifle go on while the button is held.
- The barrel's `bloom` grows with a burst as with the submachine gun; the service rifle's 0.7 times as fast (as in the original).
- Bolts: one that hit a zombie or the ground lies there again in 6 of 10 cases. (Without Advanced Ballistics too.)
- Blows against things (`breaking.rs`): the machete as the hatchet on leaves, far worse on all that is hard; the fire axe needs a third fewer blows than the hatchet; the crowbar is the best on planks, sheds, windows and posts;
  the sledgehammer on every wall (partition 3, siding 4, render 4, brick 9, plate 9).
- **Everywhere a weapon is listed it needs its own line.** Many `match`es end in an arm for "anything else" (the rifle's numbers, the scope's distances, a grey slab, the rifle's sound), which hides one that was forgotten.
  `survivalcheck` walks all weapon ids and fails on one that falls through.

### Where they are found

Each by a draw of its own (`mix(seed, n)` with an `n` nobody uses), after everything else, so that no thing that is found today moves. Never more than one of these in a room; a gun comes with one pile of its rounds.

| Thing | Where, and in how many of 1000 rooms |
|---|---|
| AK-47 | the base 40, a bedroom 2 |
| service rifle | the base 60, a gatehouse 30 |
| revolver | a bedroom 8, a barn 10, the ski lodge 10, the police 40 |
| sawn-off shotgun | a barn 12, a shed 8, a shed with a bench 10 |
| crossbow | a barn 12, a shed 10, the ski lodge 20, a watch post 25 |
| machete | a shed 25, a barn 20, a warehouse of the port 20 |
| fire axe | the fire station 150, a ship's hold 40, a school 15 |
| crowbar | a shed 30, a shed with a bench 40, a filling station's back room 40, a warehouse 40 |
| sledgehammer | a barn 20, a hangar 30, a warehouse 20 |
| suppressor | the base 40, the police 20 |
| red dot sight | the police 40, the base 40 |
| rifle scope | the base 30, the ski lodge 20, a watch post 40 |
| foregrip, bipod | the base 30 each |
| extended magazine | the police 30, the base 40 |

Rounds of these guns alone: 7.62 and 5.56 in the base 60 each, .44 in a bedroom 6, bolts in a shed and a barn 10. Bodies: a soldier's 5.56 in 40 of 100 and a policeman's 7.62 in 10 of 100, as in the original (`body_row` has both; they gave nothing until now).

## What is fitted

`survival/src/fit.rs`, pure. Four places on a gun; a place holds one part.

| | muzzle | sight | rail | magazine |
|---|---|---|---|---|
| pistol | suppressor, scrap one | red dot | | extended |
| submachine gun | suppressor, scrap one | red dot | foregrip | extended |
| AK-47, service rifle | suppressor, scrap one | red dot, scope | foregrip, bipod | extended |
| hunting rifle | suppressor | (has its scope) | bipod | |
| Mosin | suppressor | scope | bipod | |
| Garand | | red dot | bipod | |
| shotgun | | red dot | | |
| crossbow | | red dot, scope | | |

| Part | What it does |
|---|---|
| suppressor | a shot is heard 0.35 times as far (rifles 0.5); no flash; a duller sound |
| scrap suppressor | 0.6 times as far; no flash; strays by 0.004 more. Made at a bench from 2 scrap and 1 tape |
| red dot sight | the dot instead of the irons down the sights; sways 0.8 times as much, over the shoulder as well |
| rifle scope | the hunting rifle's view, wheel and distances (on the crossbow the bolt's: 10 to 50 m) |
| foregrip | climbs 0.7 times as much, bloom grows 0.7 times as fast, sways 0.9 times as much |
| bipod | lying down: sways 0.35 times as much and climbs 0.4 times as much; else nothing |
| extended magazine | half as many rounds again; a reload takes 1.15 times as long |

- **Rules.** `Fitted` holds what is on each kind of gun. A part goes on when the gun is in the hands and has such a place; what was there comes off into the bag. A part comes off into the bag, and stays on if there is no room for it. With
  the extended magazine come the rounds that the short one does not hold: no room for them, and it stays on.
- **The last gun of a kind leaves the bag** (dropped, put in a cupboard): its parts go into the bag, those without room to the ground at the player's feet. Nothing is ever made or lost.
- **In the window:** under the gun in the hands is a row of its four places with their names. A part is dragged there or used (as food is eaten); one that is dragged off, or clicked, comes off. A part that does not go on the gun in the hands says so.
- **It is seen** on the gun, in the hands and down the sights ("As built: how fitted parts look"). The screen's count of rounds and "takes" lines follow the magazine.
- Everything asks `tuned(weapon)` for the numbers and nobody asks for a part by name, except what draws it.

## As built: what is fitted

Rules in `survival/src/fit.rs` (`Fitted`, `Tuned`, `put_on`, `take_off`, `let_go`; each move is made on copies), the game's side in `worldlib/src/survive_fit.rs`, the window in `invwin.rs` and `invdraw.rs`. Where it differs from the plan above or adds to it:

- "Rifles 0.5" are the hunting rifle, the Mosin, the Garand, the AK and the service rifle.
- What a gun does by itself is `fit::plain`: the service rifle's bloom of 0.7 and the crossbow's missing flash are there, and a part multiplies them. Only a part on the muzzle makes a shot sound suppressed.
- A part goes on only from one's own things, not straight from the ground, a container or an opened garment. Dragged to a place, it must be that part's place. The hotbar key of a part fits it (not aboard a vehicle).
- A part that comes off never goes into the hands. The extended magazine's surplus rounds go into the bag also when the magazine is dragged to the ground; with no room for them it stays on.
- A fitting or a removal breaks off a reload of that gun.
- The scrap suppressor is the 13th recipe; without the arms switch the list has the 12 it had.
- The suppressed shot is the preset `hushed` in `sounds/gun.presets`, for a gun with a part on its muzzle.
- A part is drawn in one cell on the gun, whatever its size in the bag. A small frame gives the row part of the hands' height; where the name of an empty place has no room, the part that goes there is drawn faintly (`fit::usual`).
- Parts seen on the gun and down the sights: "As built: how fitted parts look", below.
- Checked: `survivalcheck fit` (in `check-survival.sh`).

## As built: how fitted parts look

Shapes in `worldlib/src/survive_held.rs` (`parts`, drawn after the gun's own shape; `sight_place`, `grip_place`, `bipod_place` say where on which gun), the views in
`survive_sights.rs` (`gun_fitted`), the dot in `worldvk/src/survhud_draw.rs`. Only the gun in the hands has them: on the ground, in the bag and in other people's hands a gun is bare.
With nothing fitted every picture is as before.

- **Muzzle.** A black can 6 units long and 0.65 thick (4.5 and 0.55 on the pistol), the scrap one an uneven taped tin. The shot, the tracer and the flash's place are at its end (`InHand::muzzle`).
- **Sight.** The dot in a low ring on the receiver, the scope a tube with bell, two rings and turret. The irons that would stand in the way are gone (the service rifle's handle: a flat top) and none
  are drawn down a fitted sight. The Mosin's bolt turns only 0.6 rad up under a scope, so that knob and hand pass beside the tube, and its clip goes in a little from the left.
- **Rail.** The foregrip takes the left hand, standing; lying the hands stay as before. The service rifle's own grip gives way to it. The bipod lies folded forward; its legs go
  down when the figure is flat, and are shorter when the gun points down.
- **Magazine.** The short one and a piece more; a reload takes hold 0.8 units lower.
- **Lying** with a bipod or an extended magazine the gun is not drawn (and the hands do not point) below level: it rests on them. The shot still goes where one looks.
- **Down a red dot** the eye is 1.5 units farther back than over the irons, or the wider view would cut the stock.
- A part stands where the figure's stock or cheek allows: the eyepieces end short of the hunting rifle's.
- Checked: `posecheck` (every part, alone and together, held, aimed, loaded, lying), `survivalcheck sights` (the views, the window, the axis, shots) and `arms` (a place for every part).

## Pieces

| Piece | Where |
|---|---|
| Lying down, swaying, the keys | `character.rs`, `motion.rs`, `survive.rs`, `survive_steady.rs`, `survive_sights.rs`, `survive_fight.rs` (what one cannot do lying), `padkeys.rs`; rules: `senses.rs`, `ballistics.rs`, `mode.rs` |
| The weapons | `weapon.rs`, `ballistics.rs`, `breaking.rs`, `loot.rs`; `survive_held.rs` (their shapes, how they are held and loaded), `survive_sights.rs`, `survive_sounds.rs`, `survive_loot.rs`, `strikes.rs`, `invpics.rs` |
| What is fitted | `survival/src/fit.rs`, `worldlib/src/survive_fit.rs` (what happens to it in the game), `invwin.rs`, `invdraw.rs`, `craft.rs` |

Items 60 to 79 and weapons 13 to 21 have their ids, sizes, stacks and places on the body in `world/gamerules` (`things.rt`), proved.

## Not there

Lying down and fitted parts in a shared world; parts that wear out; a gun found with parts on it; a bow; a sights' distance on the pad.

## As built: lying down and swaying

Lying down: `worldlib/src/survive_lying.rs` (the keys, what gets one up, why not), `lying.rs` (the figure: the way down, the crawl, walls, slopes, the pose).
Swaying: `survive_steady.rs`. Checks: the parts `steady`, `lying`, `foes` and `pads` of `survivalcheck`, and the "lying" rows of `posecheck`
(`bash tools/pose-sheet.sh rifle lie|lieup|crawl|flat` draws it).

What differs from the plan above, or was not said there:

- **The heights.** Lying, the chest (where shots and sight lines count from, and what a zombie sees and bites) is 11 over the ground, the eye 14. On a slope
  both go up with the ground under the head.
- **Hidden only once flat.** The 120 and the quiet crawl count from when one lies flat until one begins to get up; on the way down and up one is seen and heard as before.
- **The view's place** stays at the middle of the figure, not at its head: nothing is seen or shot from past what the figure has room for.
- **Aside and back** at two thirds is while aiming (the body then faces the view), and backwards. Not aiming, a crawl to the side turns the body that way.
- **The hands** follow the view 29 degrees to each side, 8 down and 31 up. Farther off the gun is not drawn where the view looks; the shot still goes there.
- **Who dies lying stays lying:** the recorded fall begins on the feet. Who dies on the way down or up falls flat, and the hands let go in 0.4 s.
- **A blow** is a zombie's or a fire's; hunger, thirst, bleeding and cold do not get one up.
- **Not while lying:** the shove (V) and the fire bottle (G).
- **A zombie that is already chasing or hunting** keeps the eyes it has for one who stands.
- **Walls.** The room is that of the body. A long gun's muzzle reaches farther ahead than 28 units and can be drawn into a wall ("No room for the gun" below is for who
  stands, walks or crouches).
- **The wander over the shoulder** comes and goes with the aim in a quarter of a second, so that the view does not jump.
- **On the pad** B tapped is C on letting go, not on pressing, so that a hold can be told from it.

## No room for the gun

A gun held out went through walls, doors, furniture and cars, and shot from behind them. What the player holds now makes way, in the steps the makers of Arma Reforger describe for
theirs: `worldlib/src/survive_room.rs` (how much room there is, and what follows), `survive_held.rs` (the poses). Checks: `room`, `atwindow` and `poke` of `survivalcheck`, "aimed without room" and
"loaded" of `posecheck` (`bash tools/pose-sheet.sh mosin room|loadin` draws them).

1. **A little short:** the chest leans back, then the hands bring the gun back to the hip (a short one to the breast). It shoots as before, over the shoulder.
2. **Too short for the sights:** they are not to be had, or lower themselves and come back when there is room, as with a reload. The screen says "No room to look down the sights".
3. **None even at the hip:** the gun goes upright. If the round's own way is free, from the body past the end of the gun, the trigger brings the gun down to the hip for 0.4 s and
   it shoots: at a window, past a door post or a lamp, only the gun has no room.
4. **Nor for the round:** it does not shoot. The round stays in it, the cross-hair is faint, and the trigger says "No room to shoot" and shoves off whoever is close, at the
   price of a shove (V).

At rest, running and loading the gun goes upright, or to the belt, as far as it has to. Loading is never refused.

From the middle of the body to a wall of one's own house, in centimetres:

| | shoots from | at the shoulder from | sights from |
|---|---|---|---|
| Pistol | 42 or nearer (the body stops at 36) | 72 | 65 |
| Submachine gun | 57 | 65 | 95 |
| AK | 72 | 80 | 117 |
| Shotgun | 80 | 95 | 125 |
| Mosin | 95 | 117 | 147 |

- **What is asked** is the line the gun would have with room enough, never the one it has just now; otherwise it would go to and fro. Three lines side by side, from the chest over the fist to before the
  muzzle, and a little farther for who walks that way. Down the sights it is the line before the eye.
- **Windows are open.** The camera goes through no window (`World::house_way`, `Blocks::view`), so the gun does not ask the camera's rules but those of sight, and `World::things_way` for what sight looks
  past: furniture, frames, treads, open door leaves. From before a window every gun shoots out of it: also from its corner, and with the body at the sill (step 3; until 31 December 2026 a long gun
  was refused at 1 of 9 places there where the way to the zombie was free, and 6 of 10 with the body at the wall).
- **How it was measured.** `poke` puts the player before things at 227 places (houses in and out, cars, fences, trunks, a hut of one's own), each with one of eight weapons, so 28 for a gun,
  and turns eight ways. A gun is in something in at most 4 of 100 looks, or the check fails (the arms, which are only counted, in up to 7); most of what is left is where the body itself touches an open cupboard or door.
- **Running up to a wall** the body still leans ahead for some steps where it stops, and a long gun held upright leans with it: up to 12 cm into the wall, for a moment.
- **Not there:** lying down; survivors, the squad, bots and other players, whose guns are held as before; a wall of bare
  studs, which one shoots through as before.

## A swing meets a wall

A bat went through the wall one stood before and came out of it on the other side. What the player strikes with now stops there and bounces back, as in Dark Souls III and Mordhau:
`worldlib/src/survive_swing.rs`, with the poses in `strikes.rs`. Checks: `swing` and `poke` of `survivalcheck`, "swung without room" of `posecheck` (`bash tools/pose-sheet.sh bat stop`
draws it).

1. **At rest** it is drawn in towards the shoulder, as far as it has to be.
2. **While a blow comes round** it is drawn in the same way, only quicker.
3. **Once the blow has landed**, what is still in something solid stops there as long as a blow that hit somebody does, goes back the way it came, and home. It is heard, by what the thing is made of,
   also where the rules had the blow meet nothing (a wall to the side, or just out of reach).

- **Drawing only.** Whom and what a blow hits, how hard, and how soon the next one comes is as before: `Survival::strike` and `hack` decide it, by reach and by what is between. A zombie before a wall
  loses as much as one in the open. The knock of a blow that by the rules met nothing is for the player's ears; no zombie comes for it.
  It waits for the rules' word within the same step (`swing_heard`), so that one blow never knocks twice.
- **What is asked** is the very pose that would be drawn, tried with the weapon drawn in by none to five sixths and taking the least that is free, by the same three lines as a gun's.
- **How well.** Of the looks `poke` takes, what one holds was in something at rest in 3 to 14 of 100 and in a blow in 28 to 43, depending on the weapon. Now it is at most 1 at rest and 3 in a blow.
  As it lands a blow is quicker than it can be drawn in: straight at a wall its end is in there by up to 17 cm (the fire axe) for a step.
- **Not there:** fists and shoves; lying down; survivors, the squad, bots and other players, who swing as before.

## As built: the weapons

What differs from the plan above, and what was settled on the way.

- **Found:** one draw for a room (`mix(seed, 1200)`, the piece `mix(seed, 1201)`) over the room's whole list, not one for each thing: the only way both "never more than one in a room" and every
  share of 1000 hold. A room without a piece that holds things has it on the floor. The ski lodge's are in its hall (not on the landing or among the skis), the police's in a station's rooms. A piece
  that an edit file placed gets none.
- **Bodies:** the rounds of the two rifles do not count against the pocket (`loot::in_pocket`), so that a body carries all it did before.
- **Revolver farther off:** its 2.2 falls under a walker's 2.1 from about 16 m on with Advanced Ballistics, so that it then takes two.
- **Crossbow:** a bolt flies at its true 110 m/s, not at a third of it as bullets do: it is slow enough to be led and to drop without that. Set to 20 m it is about 20 units low at 50 m; its sights go to 10, 20, 30 and 50 m. Its noise is 0.06 of a rifle's, about 2 m.
- **Sawn-off:** its load is the table's (380 m/s, 0.009, pattern 0.10) with a shell's 9 pellets as in the shotgun, whose own speed is 400. `weapon.rs` gives it 7 pellets and a fan of 0.42 without Advanced Ballistics.
- **Blows:** the heavy ones are the bat's swing, the fire axe's 1.3 times and the sledgehammer's 1.6 times as long (`strikes::pace`); the crowbar chops with the hatchet's, the machete only cuts. Wind-up: crowbar 0.1,
  fire axe 0.18, sledgehammer 0.25 s. The sledgehammer is not carried as far round as the bat (keys of its own): with the bat's an arm lay across the chest. Against things the fire axe needs about a third fewer blows than the hatchet, rounded up where the sledgehammer would else be no better on a wall
  (`breaking.rs`). On furniture, doors, rocks, cars and concrete too: the sledgehammer is the best on what is hard, fire axe, crowbar and sledgehammer take a door in 3 blows, and the machete does nothing to metal, stone and pottery.
- **Held:** the revolver as the pistol is; it and the sawn-off sway as short guns do. The carbine has a carrying handle, the AK and the carbine change magazines, the revolver swings its cylinder out, the
  sawn-off breaks open, the crossbow is drawn and a bolt laid in (a sound of its own, `cock`).
- **Whole from every side.** Outdoors the look thins out what stands between the camera and the player, and a sledgehammer's head over the shoulder counted as that. What one holds is left out of it
  (`survive_held::keep_whole`), the older weapons too, with the switch off as well.
- **A shared world** has them in its houses, on the server and the clients alike (`rules()` rolls them).
- **For the fitted parts:** where each gun's parts sit is its `muzzle`, its sights' line (`survive_sights::gun`) and its well (`survive_held::magazine_of`); the carbine's sight has to go over or in place of the handle.
  The parts have only their shapes on the ground and in the bag, and their places in the table.
