# Inventory: clothes with pockets, and a grid

Written on 25 December 2026, before any of it. The owner wants "something very similar to DayZ Standalone": clothes that are changed in the game, each with its own room, a grid, backpacks. Clothes that soften blows come later and are not in here.

## Decided by the owner

| Question | Decision |
|---|---|
| Which modes | Both. One inventory; it replaces the pockets (10 to 20) and the packs that made them more |
| What is in a garment that is taken off | Stays in it. A full pack can be dropped, opened on the ground, and put on again by anybody. A garment with things in it goes into no other |
| The launcher's clothes | Looks only. Everybody starts in a T-shirt and jeans; hats, jackets, vests and packs are found. Hair, skin and colours stay the player's choice |

## How it plays

- **Worn:** head, top, vest, legs, back. **Carried:** hands, two long guns on the shoulders, a sidearm, a blade or bat (since 26 December; "Places for weapons" below). One thing in each.
- **Pockets:** a garment has a grid of its own or none. Things take cells, and can be turned. What has no room stays where it lies.
- **Hands** are a real place: what is in them is the weapon. A pack can be carried in them with all that is in it.
- **Keys 1 to 9** name a kind of thing, not a pocket: 3 is "bandages", wherever they are. A thing dragged onto a key binds it; every weapon, and the first food, drink and bandage, bind themselves to free keys (weapons leave a key each for the first food, drink and bandage). A weapon's key takes it in hand and puts
  what was there back where it came from; without room for that, nothing happens and the screen says so.
- **In a round** (`Bag::round`, the battle royales, Onslaught and Airlift; since 30 December 2026, after the owner had played: "you can wear multiple backpacks") there is one backpack at a time, on the back or in the hands. A larger one that is picked up changes with it
  (`Bag::change_pack`): what was in the old one goes to the same cells of the new, else wherever there is room, and what finds none stays in the old one on the ground. One as large or smaller stays where it lies, unless it is put on by a drag or a double click. And
  every new kind of weapon, bandages and medkits get the first free key (`bind_all`), also when dragged in. A key that names something one still has is never taken; one whose thing is gone goes to the next of its group.
- **The window** (I): left what lies near (garments with things in them with their grids, "What lies there shows what is in it" below) and the container that is open, in the middle the figure with its places, right the grids of all that is worn, one under another. Drag; R turns while dragging; double click uses, wears or takes in hand; X drops; Ctrl and
  drag splits a stack. All of it also by keys and by gamepad, as the window has now.
- **Changing clothes:** a garment dropped on a place that is taken changes with what is there: the old one goes into free hands, else on the ground, with its things. One that is picked up (E, a click, a double click) changes by itself with a worn one that is empty and has less room, which then lies on the ground: a jacket for the T-shirt (`Bag::change`; single player).

- **Parts for a gun** (with the arms switch, [arms.md](arms.md)): under what the hands hold, a row of the gun's four places (`bag::Cell` place `FITTED`, x = the place; what is there is in no list). A part is dragged there or onto the gun, or used; what is there is clicked, used, dragged off or dropped.

## Sizes

One table, in `gamerules` (`things.rt`). First numbers, in cells wide x high; to be tuned by playing.

| Garment | Place | Its grid | Its own size |
|---|---|---|---|
| T-shirt | top | none | 2x2 |
| Hoodie | top | 4x3 | 3x3 |
| Jacket | top | 6x4 | 4x3 |
| Vest | vest | 5x3 | 3x3 |
| Jeans | legs | 5x2 | 3x2 |
| Cargo pants | legs | 6x3 | 3x3 |
| Cap, beanie, boonie hat | head | none | 2x2, 2x1, 3x2 |
| Daypack | back | 6x5 | 4x4 |
| Field pack | back | 6x7 | 5x5 |
| Hiking pack | back | 7x8 | 6x6 |
| Tactical pack | back | 7x9 | 6x6 |

A can is 2x2, a water bottle 1x3, a bandage 1x1, a medkit 3x3, a pistol 3x2, a bat 1x5, a long gun 7 to 9 x 2 (so it goes on the shoulder, or upright into the two largest packs). **Food and drink no longer stack**; rounds, nails and
bandages do. The stack sizes move from `item.rs` to the same table.

## How it is made

**One flat list.** An inventory is a `Vec<Entry>`: `item, count, place, x, y, turned`. A place 0 to 15 is on the body (`HANDS` 0, `HEAD` 1, `TOP` 2, `VEST` 3, `LEGS` 4, `BACK` 5, `SHOULDER` 6, `SIDE` 7); place 16 + p is the grid of the garment
in p. A thing lies in cell `x, y` (its upper left), and since no two overlap, **place, x and y name an entry**: messages and the window use that, never an index. There is no deeper nesting.

**A garment on the ground** is its entry and a list of what is in it, whose places are 16 (as if the garment were in the hands). Taking it, wearing it and dropping it relabel that one number.

**Written once.** A new crate `world/gamerules` in plain Rattle, proved, and stripped by `tools/strip.sh` to `world/gamerules_rs` for the clients: the crate that `multiplayer.md` plans, begun with this. `survival/bag.rs` and `areas/bag.rt` go.

| Function in `pack.rt` | |
|---|---|
| `size(item)`, `grid(item)`, `slot(item)`, `stack(item)` | the table (`things.rt`) |
| `at(list, place, x, y) -> Option<usize>` | the entry whose upper left cell that is |
| `room(list, item, place, x, y, turned, but) -> bool` | may it lie there: the place takes it, inside the grid, on nothing but `but` |
| `add(list, item, count) -> u16` | onto stacks, then the first free cells of top, vest, legs, back (both ways round), then hands; before all of them the places for weapons; how many went in |
| `shift(list, i, count, place, x, y, turned) -> bool` | moves, splits or merges; false: nothing was done |
| `take(list, i, count) -> u16`, `spend(list, item, n) -> u16`, `count(list, item) -> u64` | |
| `part(list, i) -> Vec<Entry>` | an entry with all that is in it leaves: it first, its things behind |
| `join(list, parted, place, x, y, turned) -> bool` | and comes back; onto the body, or into a grid if nothing is in it |

**Proved:**

1. Each function keeps the count of every item: what is in the list, and in what is handed out, is as many as before. As for the pockets today; this one is not negotiable.
2. No two entries of a place overlap, and all lie inside their grid (`Neat`): kept by every function. If that proof costs more than it is worth, the server checks it after each change and refuses the change; decided after the trial (slice 1).
3. An answer of "no" changes nothing.

**As built (the proof).** All three are proved for `pack.rt` and `things.rt`, with no axiom, nothing left unproved and no `requires` on any function, and so are memory safety and that every loop ends. `room` answering yes means that the place takes the thing, that it lies inside the grid and that it is on nothing but `but`. `Neat` (which also says that no entry is empty and that a place on the body holds only what belongs there) is kept by `add`, `take`, `spend` and `shift`; `part` leaves a neat list and hands out a `Loose` one (a thing and what was in it), and `join` of a `Loose` list into a neat one is neat. So the trial converged. What the proof does not say is that a list read from a save or from the wire is neat, or that a garment's contents read from there are `Loose`: whoever reads one has to see to that, or nothing is promised about it. The proof found one fault: a garment lying in the upper left cell of a grid gave a grid of its own, two deep.

**Looks follow the clothes.** `Outfit` stays as the bytes on the wire, but top, trousers, hat and pack are worked out from the list (`worn(list, chosen) -> Outfit`). On a server the server does that, so nobody looks other than they are dressed.
A vest is drawn over the top, which `people.rs` cannot do yet; bare arms, chest and legs neither.

**Online.** Protocol 7. `Tell::Bag` carries entries (7 bytes each, at most 250: 1.8 kB of the 4 kB a frame may have). `Ask::Move` names cells and a count, `Ask::Drop` a cell; `Ask::Open { id }` asks what is in a garment that lies near, `Tell::Cargo` answers
and says so again to those near when it changes. Save format 4 holds entries, and a thing's cargo; a list that is read has to be `Neat` and a cargo `Loose` (a proved function in `gamerules` says so), else the save is refused as a damaged one; format 3 is still read: whoever had pockets gets the T-shirt, the jeans and a tactical pack, their things are put in, and what has no room lies at their feet.
Sizes and stacks are in the sum `rules` (`walker::rules`), so the marks of staging's houses are dropped once, as with every change of the loot.

**As built: single player.** `survival::bag::Bag { list, hot }` is a thin layer over `gamerules_rs::pack`: the list changes by the rules' functions alone, and a move of several steps is made on a copy, which takes the list's place only if all of it went through. A thing is named by `bag::Cell { place, x, y }`; places `LYING + k` (from 40) are the window's names for the grids of the garments shown where they lie, and are never in a list. `Survival::act` takes `Use`, `Hold`, `Move { from, to, turned, count }`, `Drop`, `Bind`, `Open`, `Take`, `TakeAll`, `TakeLying` and `Close`. A thing on the ground carries what `part` gave (`survive_loot::Ground::cargo`). The figure is dressed as the list says (`worldlib/clothes.rs`): where nothing is worn it has an undershirt or shorts and no vest, hat or pack, and jeans are drawn as the trousers chosen in the launcher (plain jeans if those are cargo trousers). What the design did not say, as built: what the hands let go goes back where it came from, if it can; a first weapon found with empty hands is taken into them; the wheel goes through the carried weapons in the order of their item numbers, then bare hands; the window shows what is in every garment within reach; a key whose thing is used up passes to another of its sort only when one is picked up; a life after a death leaves nothing behind, as before. The kit after a death in arcade fills the jeans' 10 cells exactly once the pistol is put away; `Game` packs it so that the pistol has its 3x2. The window is the next section's. A shared world kept the old pockets until protocol 7 (below).

**As built: the window.** Four parts. `worldlib/invwin.rs` is the window without its drawing: layout, mouse, keys, pad and what they ask for. It is told what there is by a `View` (the list, the hotbar, the container, the shown garments, what lies within reach, the figure's outfit) and answers with `survive::Action`s, so it knows no `Survival` and a shared world can have it too. `worldvk/invdraw.rs` draws it from the same view, `worldvk/invpics.rs` makes the pictures, `worldvk/survhud.rs` connects the two to the game. Asking for a thing of the ground or of a container by the cell is `TakeGround`, `KeyGround`, `TakeFound`, `KeyFound`, and part of one's own onto the ground is `DropPart`; all go through `bag::move_across`. Green, yellow and red under what is carried are what that same function does on copies (`invwin::verdict`), so the window holds no rule of its own.

The pictures are the item meshes (`survive_loot::item_meshes`; a weapon's is the model one holds) projected once on the CPU and drawn as overlay triangles (`Gpu::hud_triangle`): no texture, shader or image, the same on every backend. Clothes are flat shapes, since a folded bundle says nothing. The figure is the player's own rich figure in what he wears, worked out again only when that changes. While the window is open the bars, the clock and the weapon readout give way to it; how one is stands in a line over it. Closed, it costs nothing but the hotbar's pictures.

What the design did not say: a click takes a loose thing that lies near, and makes a section of an empty garment (a double click takes it); the mark goes with the pointer; one click on a thing of a container takes it; a long column scrolls and a narrow frame puts the places over the two columns; the vicinity also lists the things of a house that a hand gets at from where one stands, whichever way one faces (`survive_within.rs`: on the floor, on furniture, behind a front that stands open; not behind a shut one), and a click takes them, clothes too, which are not opened there. Single player: in a shared world the list is the ground alone, and what is on the shelves is taken with **E**.

**As built: online** (protocol 7, save format 4; with the zombies they became 8 and 5, and all this stayed as it was; the messages and the file are in [worldserver/README.md](../../world/worldserver/README.md)). The server's players and the garments on its ground are `gamerules` lists, changed by proved functions of `areas` (`carry.rt`, `ground.rt`, `goods.rt`); the client sends cells and a count and never a list. Proved in `areas`: a request makes and loses no item, "no" changes nothing, and lists stay `neat`; `neat` and `loose` are decided by functions of `gamerules`, proved both ways, for what comes from a file. Not proved: the server's own part (who is within reach, that a list is told when it changed, the looks, the 6 steps).

What the design did not say, as built:
- A change of clothes is a `Move` onto the taken place, or a `Pick` with that place for its cell: the old one goes into free hands, else it lies at the player's feet with its things. When the ground has no room for it (or it would swim), nothing happens. A pick of "anywhere" never changes: it puts on only what has a free place. The hands do not change places that way: a `Move` onto full hands does nothing, where single player swaps.
- Into an exact cell, a pick takes a thing whole or not at all; "anywhere" takes what goes of a stack.
- A look into a garment (`open`, up to 8 at once) is answered at once and repeated when it changes; only things with room inside can be looked into.
- A player's chosen looks are saved, what is seen is worked out from the list. Held things are not shown to others, since the protocol did not show them before.
- A format 3 file: only those who had a record of pockets get the pack; what has no room is owed (saved) and laid at their feet when they are next there, since what is laid for somebody away is gone after 30 min. Ground things of an old file that nobody has touched for 30 min go by the world's own rule when the server starts.

**As built: the window online.** It is single player's (`invwin`, `invdraw`; `onlinebag.rs` gives it what the server said). `worldlib/invshared.rs` turns what is done in it into wishes, and works out on copies what the server will make of each.
- A wish goes out when the one before is seen done in what the server says. Another answer, or none for 2 s, drops the rest. What is shown is always what the server said last; up to 4 things asked meanwhile wait.
- Several wishes: a thing into full hands (what is there goes first, to where single player would put it), take all (one a thing and place), a part to the ground (by a free cell), and a part of a lying stack, or anything from the ground into a lying
  garment, or from one such into another (picked up whole into a free cell, moved on, the rest let fall). Without a free cell it is a no.
- The colours (`View::shared`) are green or yellow where there is something to ask, red where not.
- Eating, drinking, bandaging and fighting do not exist online: a double click, Enter or a number key takes such a thing in hand or puts it away, and puts clothes on. The keys are the client's own, kept while it runs.
- Within reach is the server's own test (`walker::reaches_lying`). A section goes when its garment is out of reach or another takes it. The figure stands while the window is open, so one walks away with the window shut.
- What is in a garment is known only while the server is asked to tell of it (with the window open). One it has not told of may hold things, so the window puts it onto the body or into the hands and into no grid; "pick up" with both taken is asked all the same, and "No room for that" follows if no answer comes.
- Checked: `netwalk window` (in `check-together.sh`) does a few hundred random things through the same code against the real server, and sends what is red all the same; `check-online-window.mjs` (in `check-online.mjs`) drives two browsers by mouse and keys.

## What it touches that is easy to forget

- `tools/golden/survival-needs.mjs` compares the pockets with ZombieGame's, bit by bit. The needs stay compared; the operations of the bag leave the comparison, on purpose.
- `fingerprint.rs` mixes the bag, so tapes from before do not play on; reports are searched with the build they were made with.
- `check-survhud.sh`, `check-map.sh`, `check-tape.sh`, `survivalcheck` (needs, pads, loot, hardcore) and `check-online.mjs` drive the window or count pockets.
- Arcade's life after a death and hardcore's things on the ground ahead have to have room in a T-shirt and jeans: a pistol, 24 rounds, two bandages and a fire bottle do (jeans 10 cells), a bat goes to the side.
- `loot.rs` has rows for bags and clothes from the original; a wardrobe should hold clothes, a police station vests, an outpost packs. The balance check decides the numbers.

## Slices

| | Slice | Files | Done when |
|---|---|---|---|
| 1 | **The rules**, code and proof | `world/gamerules`, `strip.sh`, `build-server.sh` | proved without axioms; the stripped file builds with `rustc`; 100,000 random operations against a plain model |
| 2 | **Single player on them.** Bag, hands, keys, clothes put on and taken off, garments with things on the ground | `survival`, `worldlib/survive*` | `survivalcheck` passes with new checks for clothes; `check-tape.sh` |
| 3 | **The window** | `survhud*`, `padkeys` | `check-survhud.sh` drives it by mouse, keys and pad; pictures at three sizes |
| 4 | **Looks:** vest over a top, bare skin, no pack | `people.rs`, `body.rs` | a picture of every garment, `check-poses.sh` |
| 5 | **Online** | `wire`, `areas`, `worldserver`, `netplay`, `led.rs`, `onlinebag.rs` | two scripted players hand over a full pack: counts add up, also after a restart; a file of format 3 is read |
| 6 | **Loot and balance** | `loot.rs` | the balance check; clothes and packs in houses, with rarity |

1 goes first, but its code without its proof is enough for 2 to start. 2 before 3; 4 beside them; 5 after 1 and 3; 6 after 2.

## Later

Clothes that soften blows, wear and repair, wet and cold, weight, boots and gloves (no meshes yet), magazines as things, attachments, and quick slots on a vest. An entry then gets a field more, and the save a format more.

## As built: looks

`Outfit` has a ninth byte, `vest` (0 or 1), and `TOP_NONE` (a plain undershirt, bare arms) and `PANTS_NONE` (shorts to the knee) at the end of their lists; 8 bytes are still read, as no vest. The launcher, `random` and `step_field` offer neither (`TOP_CHOICES`,
`PANTS_CHOICES`), and a settings file is folded into those as before; the console takes `outfit top none`, `outfit pants none` and `outfit vest on`. On the rich figure the vest is painted on the trunk's own faces, not a second surface, so nothing can
flicker or come through and a pack's straps lie over it; under it the top shows at the sleeves, neck, hood and waist, and the hoodie's pocket and the front's buttons are left out. The clay figure has a shell round the trunk instead. `TOP_VEST` is
still the top it was, and a worn vest over it is painted as over any other. An outfit without the new states gives the mesh it gave before (compared for all 480 combinations of top, trousers, pack and hat). Pictures: `bash tools/pose-sheet.sh looks`.

## As built: loot

On top of the original's rows (left as they are, `tools/golden/survival-loot.mjs`) a room has at most one garment more: in a home by `loot::home_clothes` (bedrooms most, then the hall, washing in the bathroom, a little in the living room, in a wardrobe or dresser if there is one), in a public building or a place by `place_clothes` (`survive_loot.rs`: vests, tactical packs and boonie hats at police and army places; work trousers and jackets in sheds, barns, port and industry; daypacks in schools; hiking packs in ski rooms and watch towers). A home's room with a garment has no twine, tape, batteries or soap of its own, so houses are not much fuller. Both modes share the tables (`mode.rs` scales no loot). A found garment is empty. The house's rooms have no laundry kind.

**What a zombie wears is on its body** (29 December 2026; single player, since nobody searches the dead on a server yet). What is seen on one and is no torn clothing can be taken: cap, beanie or helmet, daypack, vest (the work vest and the plates of police and soldiers too), sunglasses or bandana. One rule decides both, `people::dead_gear`: the bits of the look that `people.vert` draws by, with `planar.rs`'s table `GEAR` of what each figure has. What somebody has taken is not drawn on the body any more (`Figure::taken`), and a pack that the original's rows give is the one on its back, or none. What gives room is rare: of 100 walkers 9 have a pack (it was 25) and 8 a vest; of 100 police and soldiers 80 have a vest. Helmet, bandana and sunglasses (88 to 90) go on the head, are looks only and are found nowhere else. Check: `survivalcheck gear`; picture: `FANG_SKY=dead`, set 5 with the most each figure can wear, set 4 the same without it.

Measured with `survivalcheck clothes` (276 homes, 12 games): homes searched, one after another, until the first of each (median; 9 in 10 by).

| First | Before | After |
|---|---|---|
| more room than the jeans' | 3; 7 | 1; 3 |
| top with pockets | 14; 45 | 3; 7 |
| cargo pants | 16; 55 | 4; 16 |
| pack | 4; 11 | 2; 5 |
| vest | 31; 87 | 7; 27 |
| large pack (hiking or tactical) | none in 276 homes | 11; 42 |

| A home holds | Before | After |
|---|---|---|
| things | 11.16 | 11.85 |
| food and drink | 3.89 (34.9 %) | 3.89 (32.8 %) |
| weapons | 1.37 (12.3 %) | 1.37 (11.6 %) |
| stacks of rounds | 2.69 (24.1 %) | 2.69 (22.7 %) |
| garments | 0.50 (4.5 %) | 1.45 (12.2 %) |

The balance check (`tools/survival-balance.sh`) searches no house and gives the same lines. In the window, garments, hats and packs have the figure's colours (`Pictures::tint`, by what was chosen in the launcher); the lying shapes are as they were.

## Places for weapons (26 December 2026)

The owner could not pick up a long gun with a pistol in hand: there was one place for a long gun, the submachine gun had none, and what has no place needs room in the grids, which starting clothes do not have. Asked for: two long guns and a sidearm in places of their own, outside the grids.

| Place | Number | Takes |
|---|---|---|
| shoulder, shoulder 2 (`SHOULDER`, `SECOND`) | 6, 8 | shotgun, rifles, Winchester, AK-47, service rifle, crossbow, submachine gun |
| sidearm (`HOLSTER`) | 9 | pistol, revolver, sawn-off shotgun |
| melee (`SIDE`) | 7 | what it took: bats, hatchet, spear, machete, crowbar, axe, sledgehammer. A knife is one cell wide and stays in the grids |

- `slot(item)` names one place; `kind(place)` says whose things a place takes, and the second long gun's takes the shoulder's. Every old list is still in order, so saves are read as before (format 5), and a new thing looks for its place in the order 6, 8, 9, 7, the grids, the hands.
- The hands are a place as before. Whoever picks up a third long gun while the first is in the hands can hold it but has nowhere to put it: one has to be dropped.
- The place of a lying garment on the line stays 24 (now `bag::ON_LINE`). A client of before is refused by `survive_loot::rules`, which has every item's place in it, so the protocol keeps its number; page and server go up together.
- The figure carries the two long guns on its back (`worldlib/src/slung.rs`), upright, the first behind the right shoulder and the second behind the left, over the pack if there is one, with what is fitted to them, also in the window. They ride on the upper spine. Not drawn: with a parachute on, in a vehicle that hides the figure, down the sights. The sidearm and the melee weapon are not shown, and a shared world shows no weapons on anybody yet (its line does not carry them). Check and picture: `posecheck slung`, `pose-sheet.sh slung`.
- Checked: `survivalcheck inventory` (every pair of long guns with every sidearm in hand and full pockets, by E; the wheel through four weapons), `check-pack.sh`, `check-survhud.sh` ("armed").

## What lies there shows what is in it (26 December 2026)

The owner wants to see what is in a pack or a garment on the ground without picking it up, as in Project Zomboid. Before this one garment at a time could be open where it lay (the nearest full one with the window, another by a click), which nobody finds, and with it open E took all and the sketches were hidden.

**What is seen.** Every garment within reach that has something in it is a section of its own in the left column, without a click: a head (its picture, its name, cells used / all, "take all" at the right end) and under it its grid with the things. The head is the garment: a click marks it, a double click takes it, it can be dragged. Order: the searched container, the sections (nearest first when they come), then "within reach" with everything else. An empty garment is a tile there with an empty mark; a click makes a section of it, so that things can be put in. A section that is emptied stays until the window shuts or it is out of reach. A garment that is let fall with things in it becomes a section at once.

**Slots.** `bag::LYING` is 40 and `bag::SHOWN` 8: place `LYING + k` is the grid of the garment in slot k (`bag::lies(place) -> Option<usize>`). A garment keeps its slot as long as it is shown, so a cell goes on meaning the same thing while others come and go. With all slots taken the rest stay tiles; a click on one takes the last slot. The wire keeps its 24 (`bag::ON_LINE`), beside the garment's id in the wish: the slot is turned into both where the wish is made, and nowhere else.

**Single player.** `loot.opened` goes; `loot.shown: [u32; SHOWN]` (0: free) is brought up to date in one place, each step and when the window opens or a garment is clicked, while the bag or a container is open; else it is empty. It shuts nothing, hides nothing and is no reason for `ui_open`: a pack that happens to lie there changes neither I nor the sketches nor being struck. `Loot::mix` gives what it gave when nothing is shown.

**E** in the window, and only there: with a container open, it takes all of that as before. Else, with the mark in a section (its head, a cell, its "take all") all of that section; anywhere else it uses what is marked.

**Between them.** A thing goes from any grid to any other: section to section, container to section, loose thing to section, within one. `verdict` does it on copies as before.

**Shared world.** The server lets a player look into up to 8 garments at once. `Ask::Open {id}` adds one, `Open {0}` ends all; `Tell::Cargo` comes for each when it is news, and with `there` 0 for one that is gone or out of reach. The bytes are as they were, the meaning is not: protocol 13. The client asks for every garment within reach while its window is open, and ends all when it shuts; one that is refused is asked for again after half a second at the earliest. What the server has not told yet is not known: such a garment is a tile without a mark, and counts as not looked into in the planner (`known`). From one garment to another is two wishes, by way of a free cell of one's own, as a loose thing goes into a garment now.

**As built** (26 December 2026). What differs from the text above, or was not said:
- Order: the sections stand in the order of their slots. Free slots are filled nearest first, so they are nearest first when they come at once, and one that comes later takes the lowest free slot.
- With more than 8 garments within reach a client asks for 8. A click on another ends all looks (`Open` 0) and asks again with that one among them, so for a moment the other sections are not known.
- The server lets a ninth `Open` be. A garment it will not tell of is refused with `there` 0, as before.
- A cell of a section says by itself which garment it is of; an asking that waits is let be if another garment has that slot by the time its turn comes.
- `check-together.sh --only window` runs the window's lane alone.
