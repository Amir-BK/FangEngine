# Player Building & Fortification (Diegetic Blueprints)

> **Filename Note:** This document covers **player-built structures and fortifications**. Procedural town buildings (shops, diners, petrol stations, flats, barns) live in [`docs/design/buildings.md`](buildings.md).
>
> **Status (25 December 2026):** Design decided by the owner; nothing built yet. Interactive mockup: [`player-building-mockup.html`](player-building-mockup.html) (open in a browser). Companion multiplayer design: [`docs/design/coop-building.md`](coop-building.md).

## Direction Decided by the Owner

**Option B1 — Project Zomboid-Style Diegetic Blueprint Building**, covering **both**:

1. **Full standalone multi-storey buildings from scratch** anywhere on the island (forest clearing, lakeside, hill, empty town lot): foundation/floor tiles, thin 12 cm walls, interior partitions, doorframes, window-walls, crafted swinging doors, stairs/ladders, 2nd-floor decks, flat or pitched roofs that count as indoors for weather/rain occlusion, and interior utility furniture.
2. **In-place fortification of existing houses** (1–4 plank window barricades, scrap window plates, patching broken `WallHole` openings, reinforced door bar brackets) and **free-placed camp/base utilities** (campfire, rain barrel, spike barricade, storage crate, field workbench, battery work light).

This resolves the Hardcore Survival note in [`docs/design/modes.md`](modes.md) (*"cubes of 1.2 m clash with the look of the game and are not the building that was meant for it, so hardcore is without them. The name leaves room for another build mode later, more in the way of Project Zomboid. Breaking things is in both."*).

### Alignment with C1 Crafting & the Grid Inventory

- **Shared Blueprint Loop (C1 Crafting — merged on `master`):** C1 diegetic world-blueprint crafting (`world/survival/src/craft.rs`, `world/worldlib/src/survive_craft.rs`, `world/worldvk/src/craftdraw.rs`, rebased as `6ffecf1b`) is merged on `master`. It places zero-cost translucent 3D blueprints on `Ground`, `Table`, or `Bench`, feeds components so sub-parts snap from cyan ghost to solid 3D geometry, and holds `E` / clicks `Assemble` with zombie-alerting noise pulses. Player building reuses the exact same interaction vocabulary.
- **Grid Inventory Integration (`bag::Cell` / `gamerules` / `invpics`):** Both C1 crafting and the building slices below feed/drag materials by **`bag::Cell`** through `world/gamerules` (`things.rt` / `pack.rt`), `invwin` / `invdraw`, and `invpics`. Crafting displays a compact `CRAFT (<surface>)` sidebar in the right margin beside the DayZ grid inventory and switches to a focused 3D blueprint overlay with a bottom-docked `invpics` strip while placing/feeding a blueprint.

---

## Core Design Principle: Zero-Cost Diegetic Blueprints

Instead of popping opaque blocks into existence in one click, every buildable structure follows one physical, non-pausing loop:

1. **Plan (0 Materials, 0 Noise):** Place translucent world blueprints (`gpu.draw_dynamic_blend`, `GHOST_ALPHA = 150` as in `world/worldvk/src/pointerdraw.rs`) onto existing house openings, a `40 × 40` unit (`1.2 m × 1.2 m`) floor/wall-line grid, or open ground. Walk an entire clearing or house first, test doorways and sightlines, and adjust layouts before spending a single nail.
2. **Feed (Component Delivery):** Drag or click-feed materials from the inventory (`invwin`/`invdraw`) or loose nearby items onto the blueprint. Every fed stage stays physically in the world so solo or co-op players immediately read what is still missing without UI clutter.
3. **Assemble (Time + Sound):** Hammering nails or riveting scrap takes short work ticks and emits noise through `foes.noise(x, y, z, radius)`, turning construction into a real survival decision—especially near towns or at dusk.
4. **Coexistence with Voxel Build Mode:** Arcade (`mode.voxel_build = true`) may keep `T` cube building intact (`FANG_VOXEL_BUILD=1/0` override stays). Hardcore (`mode.voxel_build = false`) uses diegetic blueprint building exclusively.

---

## Existing Engine Foundations Reused

| Existing Primitive | Exact Location | Role in Player Building |
|---|---|---|
| Unused building materials | `world/survival/src/item.rs` | `WOOD` (23), `NAILS` (24), `CLOTH` (25), `SCRAP` (26), `TWINE` (37), `TAPE` (38), `BATTERIES` (39) |
| Breakable wall cuts (`WallHole` ~40×33 u) | `world/worldlib/src/breakwall.rs` | Exact snap anchors for window barricades and `WallHole` patches |
| Door barring & zombie bash rules | `world/survival/src/door.rs` | `HP = 6.0`, `BARS = 9.0`, `BAR_SECONDS = 2.0`, `MEND = 4.0`, `MENDS = 3`, `THUD = 300.0`, bash cadences |
| Snapping & slope stilts | `world/worldlib/src/blocks.rs` (`Built::foot`, `OVERHEAD = 50.0`, `BIN = 160.0`), `world/worldlib/src/survive_build.rs` (`HOUSE_LINE = 60.0`, `LINE = 140.0`) | `ux/uy` frame, spatial bins, slope stilt foundations, car clearance |
| Translucent ghost rendering | `world/worldvk/src/pointerdraw.rs` (`gpu.draw_dynamic_blend`) | Zero-cost Stage 0 blueprints and ready-to-assemble silhouettes |
| Dynamic night lamp slots | `fangvk/shaders/night.glsl` (`LK_LAMPS = 48`) & `world/worldvk/src/daylight.rs` | Campfires (warm flickering light) and Battery Work Lights (steady lamp) |
| Ladders & roof edges | `docs/design/ladders.md` | Multi-storey climbing, watchtowers, retractable 2nd-story rope ladders |
| Weather & rain occlusion | `docs/design/weather.md` (`worldgen/src/weather.rs`) | Rain Barrels collect water; player Roof Panels shelter interiors from rain/snow |
| Demolition & scavenging drops | `world/worldlib/src/survive_break.rs`, `world/survival/src/breaking.rs` | `KNOCK = 300.0`, `CRASH = 480.0`, `remains` (`WOOD`, `NAILS`, `SCRAP`), `is_metal` audio cue |

---

## Option B1 (Chosen) — Three-Tier Architecture

### Tier 1A — Full Standalone Multi-Storey Buildings (From Scratch)

Players are **not** restricted to patching existing houses. On any flat clearing, lakeside, hill, or empty lot, the same blueprint system builds complete freestanding cabins, compounds, and multi-storey bases:

- **Foundations & Floors (`40 × 40` u / `1.2 m × 1.2 m` tiles):** Lay out any rectangular or L-shaped floorplan as zero-cost ghost tiles. On slopes or shorelines, tiles automatically drop crisp timber **stilt posts** down to the ground (reusing `Built::foot` from `blocks.rs`) so buildings never float.
- **Thin Structural Framing (`12 cm` / `4`-unit walls):** Exterior walls, interior partitions, corner posts, doorframes, and window-walls snap cleanly to any floor tile edge or ground post line (or to an existing house's `ux/uy` frame within `HOUSE_LINE = 60.0`).
  - **Stage 0 — Translucent Blueprint:** Cyan ghost (`draw_dynamic_blend`), zero collision, zero cost.
  - **Stage 1 — Timber Stud Frame:** Open 2×4 studs + top/bottom plates. Stops bodies, **transparent** to sightlines, melee thrusts, and bullets. (`2 WOOD + 4 NAILS`)
  - **Stage 2 — Plank Cladding:** Horizontal weathered siding boards. Blocks zombie line of sight and absorbs bullets (`breaking::bullets(SIDING)` = `16.0`). (`+2 WOOD + 4 NAILS`)
  - **Stage 3 — Scrap-Metal Reinforcement:** Corrugated sheet metal bolted over the exterior face. Rings metallic (`breaking::is_metal`) when struck and shrugs off walkers. (`+2 SCRAP + 2 NAILS + 1 TAPE`)
- **Working Doors & Windows:** Snap a crafted **Swinging Wooden Door** into any built doorframe (reusing `door.rs` open/shut/bar/bash rules). Built window-walls accept the same **1–4 plank barricades or scrap plate** as town houses.
- **Multi-Storey, Stairs, Ladders & Roofs:**
  - Place **Exterior/Interior Stairs** or **Ladders** (`docs/design/ladders.md`) to reach a 2nd-floor deck snapped atop completed walls.
  - Cap any enclosed storey with **Flat or Pitched Roof Panels** that register with the existing roof-box test (`world.indoors` / `weather.md` rain occlusion) so rain/snow stays outside and the cabin reads as truly indoors.
- **Simple Hardcore Connectivity Rule:** Upper floor tiles and roof panels require a supporting wall or corner post within **1–2 tiles** (prevents floating sky-bridges without simulating full structural collapse). Zombies can bash load-bearing ground walls/posts using `door.rs` cadences.
- **Interior Furnishing:** Place Tier 2 utility blueprints (Storage Crate, Field Workbench, Battery Work Light, future stove/bed) directly onto built floor tiles. Rain Barrels and Campfires remain outdoor/open-sky.

### Tier 0 — Snap-to-Opening Fortification (Existing Houses, Barns, Shops, Flats)

Targets geometry that already exists in every open building (`breakwall.rs` and `door.rs`):

- **Window Barricades (Plank-by-Plank, 1–4 Planks or Scrap Plate):** Snap flush across any house window frame. Adding Plank 1 → 4 (`1 WOOD + 2 NAILS` per plank) lays staggered boards (partial sight slivers at 1–2 planks, occluded at 3–4). Scrap sheet (`1 SCRAP + 2 NAILS + 1 TAPE`) seals sight and takes heavy beating. Supports interior and/or exterior faces.
- **`WallHole` Patching:** Snaps flush into the exact `Cut` bounds of any broken ~40×33 u wall hole (`breakwall.rs`): Stage 1 nailers → Stage 2 plank patch → Stage 3 corrugated scrap plate.
- **Reinforced Door Bar Bracket:** Keeps existing quick `B` barring (`door::BARS = 9.0`), adding a persistent bracket/metal-plate blueprint over a shut door with removable crossbeam.

### Tier 2 — Free-Placed Camp & Base Utilities

- **Campfire Ring:** Stone ring + crossed logs; consumes `WOOD`, uses a `night.glsl` warm flickering lamp slot, burns touching walkers, attracts distant zombies on dark nights.
- **Rain Barrel:** Staved wooden barrel lined with `CLOTH`/`TAPE`; collects potable water during `weather.md` `rain`/`storm` spells (blocked under roof boxes).
- **Spike Barricade:** Angled timber stakes tied with `TWINE`; slows and damages walkers stepping across without hard-blocking pathfinding.
- **Wooden Storage Crate:** Persistent ground/indoor container for hauled building supplies and loot (extends naturally into co-op Staging Pallets in `coop-building.md`).
- **Field Workbench:** Unlocks `Bench`-tier C1 crafting recipes anywhere on open ground or inside a player-built cabin.
- **Battery Work Light:** Portable tripod lamp powered by `BATTERIES`; steady directional/warm-white `night.glsl` lamp without flame smoke or flicker.

---

## Alternatives Considered (Not Chosen as Primary)

| Option | Summary | Why B1 Was Chosen Over It |
|---|---|---|
| **B2 — Modular Prefab Blueprint Kits** | Large complete kits (2.4 m palisade, double timber gate, lean-to, watchtower, barricade horse) fed as one bulk unit | Faster to clone from `pointerdraw.rs`, but does **not** patch `WallHole` cuts or board individual windows naturally and lacks granular Zomboid-style framing/building freedom. Can still be added later as macro blueprints composed of B1 pieces. |
| **B3 — Pure House Reclamation** | No standalone walls/cabins; only fortifying existing town houses plus yard traps/utilities | Simplest collision footprint, but blocks players from building freestanding lakeside/forest bases or bridging structures. |

---

## Full Structure Table (`item.rs`, `door.rs`, `breaking.rs`)

> **Zombie Bash Reference (`world/survival/src/door.rs`):**
> Standard door `HP = 6.0`, barred door `+9.0` (`15.0` total).
> **Walker:** `1.0 dmg / 2.0 s` (0.5 DPS) · **Feral:** `1.0 dmg / 3.0 s` (0.33 DPS) · **Brute:** `3.0 dmg / 2.0 s` (1.5 DPS).
> Noise reference: `door::THUD = 300.0`, `breaking::KNOCK = 300.0`, `breaking::CRASH = 480.0`, `building::HEARD = 160.0`.

| Structure | Tier | Materials (`item.rs` IDs & Names) | HP (Zombies) | Hits (W / B) | Build Noise (u) | Visual Stages | Notes / Engine Hook |
|---|---|---|---:|---:|---:|---|---|
| **Window Plank (×1..4)** | T0 / T1A | `1 WOOD` (23), `2 NAILS` (24) | 4.0 each (16.0 at 4) | 4 / 2 (16 / 6) | 210 | 1→4 staggered boards | Partial sight at 1–2 planks; snaps to window `Cut` |
| **Window Scrap Plate** | T0 / T1A | `1 SCRAP` (26), `2 NAILS` (24), `1 TAPE` (38) | 24.0 | 24 / 8 | 280 | Full riveted sheet | Blocks sight; rings metallic (`breaking::is_metal`) |
| **`WallHole` Patch (Plank)** | T0 | `2 WOOD` (23), `4 NAILS` (24) | 14.0 | 14 / 5 | 240 | Ghost → Nailers → Planks | Seals `breakwall.rs` `WallHole` (`~40×33` u) |
| **`WallHole` Patch (Metal)** | T0 | `+2 SCRAP` (26), `2 NAILS` (24) | 32.0 | 32 / 11 | 300 | + Corrugated plate | Matches `building::METAL` HP (`32.0`) |
| **Reinforced Door Bar** | T0 | `1 WOOD` (23), `2 NAILS` (24) *(+`1 SCRAP` upg.)* | 15.0 (+12 metal) | 15 / 5 (27 / 9) | 220 | Ghost → Bracket → Beam | Extends `door::BARS` (`9.0`), removable inside |
| **Foundation / Floor Tile** | T1A | `3 WOOD` (23), `6 NAILS` (24) | 20.0 | 20 / 7 | 230 | Ghost → Joists → Deck | `40×40` u; auto `Built::foot` stilts on slopes/shore |
| **Stud Frame Wall** | T1A | `2 WOOD` (23), `4 NAILS` (24) | 10.0 | 10 / 4 | 220 | Ghost → Open studs | 12 cm thick; sight/bullets/spears pass between studs |
| **Plank Wall (Cladded)** | T1A | `+2 WOOD` (23), `4 NAILS` (24) *(4W, 8N total)* | 18.0 | 18 / 6 | 250 | Studs → Siding planks | Blocks sight & rain; snaps to floor edge / house line |
| **Metal-Plated Wall** | T1A | `+2 SCRAP` (26), `2 NAILS` (24), `1 TAPE` (38) | 36.0 | 36 / 12 | 310 | Planks → Riveted plate | Highest wall HP; sparks & rings when struck |
| **Doorframe / Window-Wall** | T1A | `2 WOOD` (23), `4 NAILS` (24) | 12.0 | 12 / 4 | 230 | Ghost → Framed opening | Accepts Swinging Door or 1–4 window planks |
| **Swinging Wooden Door** | T1A | `2 WOOD` (23), `4 NAILS` (24), `1 SCRAP` (26) | 10.0 (+`B` bar) | 10 / 4 | 220 | Ghost → Hung door | Reuses `door.rs` open/shut/bar/bash mechanics |
| **Interior Airlock Gate** | T0 / T1A | `2 WOOD` (23), `4 NAILS` (24), `1 TWINE` (37) | 14.0 | 14 / 5 | 220 | Ghost → Framed gate | Seals hallways; player-passable swing |
| **Stairs / Ramp** | T1A | `4 WOOD` (23), `8 NAILS` (24) | 16.0 | 16 / 6 | 250 | Ghost → Stringers → Treads | Connects storeys; respects `ladders.md` clearance |
| **Roof Panel (Flat / Pitched)** | T1A | `3 WOOD` (23), `6 NAILS` (24) *(+`2 SCRAP` metal)* | 16.0 | 16 / 6 | 240 | Ghost → Rafters → Roof | Registers indoor/rain occlusion (`weather.md`) |
| **Retractable Rope Ladder** | T1A / T0 | `2 CLOTH` (25), `2 TWINE` (37), `2 WOOD` (23) | 8.0 | 8 / 3 | 120 | Ghost → Deployed rope | Reuses `ladders.md`; pull up from upper floor |
| **Campfire Ring** | T2 | `3 WOOD` (23), `1 CLOTH` (25) | 6.0 | 6 / 2 | 110 | Ghost → Logs → Lit fire | `night.glsl` warm flickering `lamp[]` slot |
| **Rain Barrel** | T2 | `3 WOOD` (23), `2 CLOTH` (25), `1 TAPE` (38) | 8.0 | 8 / 3 | 170 | Ghost → Staves → Barrel | Collects water during `weather.md` rain/storm |
| **Spike Barricade** | T2 | `3 WOOD` (23), `6 NAILS` (24), `1 TWINE` (37) | 12.0 | 12 / 4 | 180 | Ghost → Stakes → Braced | Slows & damages walkers crossing it |
| **Wooden Storage Crate** | T2 | `3 WOOD` (23), `6 NAILS` (24) | 14.0 | 14 / 5 | 210 | Ghost → Frame → Crate | Persistent container; co-op pallet foundation |
| **Field Workbench** | T2 | `4 WOOD` (23), `6 NAILS` (24), `2 SCRAP` (26) | 16.0 | 16 / 6 | 240 | Ghost → Legs → Bench | Unlocks `Bench`-tier C1 crafting anywhere |
| **Battery Work Light** | T2 | `2 SCRAP` (26), `1 TAPE` (38), `2 BATTERIES` (39) | 5.0 | 5 / 2 | 90 | Ghost → Tripod → Lamp | Steady `night.glsl` `lamp[]` (no fire smoke) |
| **Homestead Flag / Base Anchor** | T2 (MP) | `2 WOOD` (23), `2 CLOTH` (25), `1 TWINE` (37) | 12.0 | 12 / 4 | 140 | Ghost → Pole → Flag | MP territory anchor (40–60 m, 7-day rolling presence decay) |

*All material recipes use existing `world/survival/src/item.rs` IDs — zero new item IDs required for v1.*

---

## Collision, Sight, Ballistics & Zombie Pathing

1. **Thin-Wall Collision (`12 cm` / `4` game units):** Half-thickness `2.0` u inside `ux/uy` local frames, with swept segment tests (`housewalk::enter_box`) + inflated walker push radius (`BODY_RADIUS`) so fast Arcade ferals (`172 u/s`) cannot tunnel. Corner posts span `6 × 6` u so orthogonal walls meet with zero seam gaps (`SEAM = 0.01`).
2. **Stage-Aware Sight & Ballistics:**
   - Stage 0 (Blueprint): zero collision, zero sight block, zero bullet stop.
   - Stage 1 (Stud Frame): solid to bodies, **transparent** to sight cones and bullets.
   - Stage 2 (Plank Cladding): solid, blocks `sight_blocked`, absorbs bullets via `breaking::bullets(SIDING)` (`16.0`).
   - Stage 3 (Scrap Plate): solid, blocks sight, absorbs bullets via `breaking::bullets(PLATE)` + metallic ring.
3. **Zombie Pathing & Bashing:** Reuses `building::TRIES = 2.0 s`. Hunting zombies route around walls or through open doorways; blocked for 2 s, they lock onto the nearest obstructing wall/barricade/`WallHole` patch and bash with `door.rs` cadences. Spike barricades intentionally do **not** hard-block pathing so zombies walk across and take damage.
4. **Indoors, Roofs & Weather (`weather.md`):** Player Roof Panels register roof boxes so `world.indoors(x, y, z)` and rain/snow particle occlusion treat enclosed cabins as real interiors; Rain Barrels check the same roof test to require open sky.
5. **Ladders & Clearances (`ladders.md`):** Blueprints overlapping a ladder's foot zone, rail column, or parapet step-over deck are rejected at placement time.
6. **Inventory & Conservation:** Building consumes items solely through `gamerules_rs::pack` (`invwin`/`invdraw`), keeping strict item conservation on feed, interrupt, and refund (`WHOLE = 0.5` refund threshold on damaged dismantles; 100% refund on unfinished blueprints).

---

## Permanence & Decay

- **Single-Player:** Player-built structures and crafted props are **permanent forever** — they never decay over time and only change through zombie damage or explicit player dismantling. (The owner, 27 December 2026: bases may outlast a death, and things are stored in them between lives. Some decay is wanted later; how is open.)
- **Multiplayer:** Uses **Presence + Diegetic Base Anchor decay** (zero daily resource tax), with full timers, soft piece cap, diegetic visual stages, optional rain weathering, and server flags specified in [`docs/design/coop-building.md`](coop-building.md#permanence--multiplayer-decay-decided). Unanchored lone clutter decays after 48–72 h untouched; anchored bases stay fresh for 7 real-world days via passive squad activity before visibly weathering (drooping flag, weathered grey planks) and crumbling outer-first.

---

## Proposed Engine Crate Layout & Phased Rollout

Keep pure rules in `world/survival` (Rattle dialect, zero external crates, no `static mut`) and mirror C1 crafting's separation:

| Crate / File | Responsibility |
|---|---|
| `world/survival/src/structure.rs` *(new, pure)* | Structure defs (`Kind`, `Tier`, `Stage`), `item::*` material lists, HP/DPS/noise tables, connectivity rule helpers |
| `world/survival/src/mode.rs` *(small edit)* | Add `blueprint_build: bool` (`true` in Hardcore, configurable in Arcade; independent from `voxel_build`) |
| `world/worldlib/src/survive_fortify.rs` *(new)* | Snapping (house `WallHole`/windows, `40×40` floor/wall grid, `HOUSE_LINE`/`LINE`, `Built::foot` stilts), connectivity checks, roof registration, feeding via `gamerules_rs::pack`, build ticks emitting `foes.noise` |
| `world/worldlib/src/breakwall.rs` *(small edit)* | Expose `Cut` snap anchors for unpatched `WallHole` and window openings |
| `world/worldvk/src/fortifydraw.rs` *(new)* | Translucent blueprint ghosts via `draw_dynamic_blend`, stage meshes, drop-zone brackets hooking into `invwin`/`invdraw`, and `night.glsl` lamp registration for campfires/work lights |
| `world/survivalcheck/src/fortify.rs` *(new)* | Pure + headless checks: standalone 2-storey cabin (floor → walls → door → stairs → 2nd floor → roof), rain occlusion, opening fortification, connectivity rejection, zombie bashing, and 100% blueprint refund conservation |

### Implementation Slices

1. **Slice F1 — Opening Fortification (Tier 0):** Window barricades (1–4 planks + scrap plate), `WallHole` patching, reinforced door bar brackets. Lowest collision risk, immediate Hardcore impact.
2. **Slice F2 — Camp & Utility Blueprints (Tier 2):** Merge/unify with C1 crafting's Campfire, Spike Barricade, Field Workbench, and Battery Work Light; add Rain Barrel (`weather.md`) and Wooden Storage Crate.
3. **Slice F3 — Standalone Single-Storey Buildings (Tier 1A):** `40×40` stilt foundations/floors, thin stud/plank/metal walls, corner posts, doorframes, window-walls, and swinging wooden doors (`door.rs`).
4. **Slice F4 — Multi-Storey, Roofs & Real Indoors (Tier 1A):** Stairs/ramps, retractable rope ladders (`ladders.md`), 2nd-floor decks with connectivity checks, flat/pitched Roof Panels registering `world.indoors` & rain occlusion.
5. **Slice F5 — Co-op Blueprints & Territory:** Follow [`docs/design/coop-building.md`](coop-building.md) (squads, permissions, Protocol 8 `wire` sync, staging pallets, `resets.rt` exemption, `.rt` concurrency proofs).

---

## As built: slice F1 (25 December 2026)

Rules: `survival/src/structure.rs`. The pieces, the keys, zombies and the drawing: `worldlib/src/survive_fortify.rs`. Zombies in windows: `worldlib/src/survive_sill.rs`. Plans and the list beside the bag: `worldvk/src/fortifydraw.rs`. Saving: `keep.rs`. Check: `survivalcheck fortify`.

| Piece | Stages | Each costs | Bears (a walker's blows; a door: 6) | Hammering |
|---|---|---|---|---|
| Window planks | 4 | 1 wood, 2 nails | 4 each | 1.2 s, heard at 210 |
| Window plate | 1 | 1 scrap, 2 nails, 1 tape | 24 | 2.4 s, 280 |
| Wall patch | nailers, planks, metal | 1 wood 2 nails; the same; 2 scrap 2 nails | 7, 7, 18 | 1.2, 1.4, 2.4 s, 240 to 300 |
| Door bar | beam, metal on it | 1 wood 2 nails; 1 scrap | 15, 12 | 1.8, 1.4 s, 220 |

- **Planning.** T before the opening that is looked at, within 62 units of the wall: planks, at a window T again a plate, then nothing. A plan costs nothing; dropping it gives back all that was brought, onto the floor if the bag is full. With the bag open the rows of
  BUILD (FORTIFY until F3) do the same for one kind, in both modes. The console word is `fort` (`planks`, `plate`, `patch`, `bar`, `list`).
- **Building.** E brings all that is at hand, from the bag first and then from the floor within 85 units; held, it hammers. Letting go, a blow or stepping away stops the work where it is. With the key still down the next plank follows while there is material.
  A new stage mends what is under it.
- **Taking down.** E held at a finished piece, 0.9 s a stage: all of its materials if more than half of that stage is left, else what breaking it leaves.
- **What it stops.** A patch stops bodies from its first stage, and sight and shots from the second. Planks stop sight each over its quarter of the window, a plate over all of it. Nobody climbs out of a window with anything on it.
- **Zombies** beat on a patch or on boards as on a door. In the check a walker is through a whole patch in 74 s (an open hole: 1 s), and through a door with a plated beam in 65 s (without: 11 s). Stages go one by one, the last first, and leave some of their materials.
  The player's own axe breaks pieces too. When a window or a door is broken, what was nailed to it falls to the floor.
- **Zombies climb through windows** that are left as they are, in to the player or out after them, and very slowly: 8 s from the ground to the floor, ferals too, one at a time in a window. One hears their hands on the frame. In the window they bite nobody; a blow
  makes them reel and stay, a shove (V) throws them out again, and boards nailed up before they are over the sill keep them out. Brutes do not fit. They choose by the way: a window counts as 700 units more to walk, and 100 for each point that its boards, or a
  shut door, still bear. So a near door is beaten on as ever, and a barred one sends them to a window. A window with no room to come down behind it (a wardrobe) is none for them, nor is one from which furniture shuts off the way on, nor is one on a police station's ground floor, which has bars.
- **Round the furniture.** Who comes in by a window can come down behind a counter or a table with its chairs, and the way by the doorways of a house, which knows no furniture, held them there for good. One that climbed in, or that a room has held up for 2 s, now
  finds its way through the free squares (8 units) of that storey: `worldlib/src/survive_rooms.rs`.
- **The switch.** `blueprint_build` is on in both modes. "Blueprint building" in the settings (Game) turns it off, also in the middle of a game, and `FANG_BLUEPRINT_BUILD=0` or `1` wins over that. What stands stays.
- **Kept.** Pieces, plans that something was brought to, crafted things and their blueprints are in `fang-base.txt` and outlast a death. Round a piece the house stays as it was, as round a cube; crafted things keep nothing round them (decided so).
  Hardcore has a base of its own there, apart from arcade's.

**Otherwise than planned above**

- Zombies do not wait `TRIES` (2 s) before a patch. The hole stays a way in for their routing, as a shut door does; one that first looked for a way round lost interest before it struck.
- B, not E, does all the work on a door's beam, since E opens the door. The quick bars that B always put up are still there where no beam is planned.
- A doorway whose door was beaten down takes a patch too, with B (what it bears: `destruction.md`, "Sieges").
- A hole that one can walk through is two broken pieces, one over the other, and each takes a patch of its own. One patch already keeps bodies out.
- The plans are drawn see-through on the opening; there are no drop-zone brackets in the bag window.

**Not there**

- The panes: a window has no broken state, so a zombie climbs through and the glass looks as before.
- Pieces and patches on houses that are not open yet (far off) are not drawn.
- Sliding doors (hangars, the barn's front) and doors wider than 70 units take no beam. No sounds of their own: they use those of crafting.
- Slices F4 and F5.

## As built: slice F2 (26 December 2026)

Rules: `survival/src/camp.rs`, and the two new recipes in `craft.rs`. The crate, the barrel, what is solid, taking down and breaking: `worldlib/src/survive_camp.rs`. Saving: `keep.rs`. Check: `survivalcheck camp`.

The campfire, the spikes, the workbench and the work light were there already as crafted things; they are the same ones. New are the rain barrel and the storage crate, made in the same way: planned from the list beside the bag, fed and held together with E.

| Thing | Costs | Bears (a walker's blows) | Solid | Building |
|---|---|---|---|---|
| Rain barrel | 3 wood, 2 cloth, 1 tape | 8 | yes | 2.8 s, heard at 170, outdoors |
| Storage crate | 3 wood, 6 nails | 14 | yes | 3.0 s, 210 |
| Workbench (as it was) | 4 wood, 6 nails, 2 scrap | 16 | yes, new | as it was |
| Campfire, spikes, work light (as they were) | as they were | not beaten on; spikes wear from who walks into them | no | as it was |

- **Where they go.** What is made on the ground stands on the ground before the player, nearer if something is in the way, else "No room for it here". Not over another thing, not before a ladder. It used to snap onto the workbench or table beside one, and into walls.
- **The crate.** E opens it as a window like that of a cupboard, 7 by 9 cells (the largest pack's grid; no new item). E takes all, I closes. It closes when one walks away or is struck. Packs and clothes that lie within reach are shown below it, and things go from the one into the other.
- **The barrel** fills in rain and storm, not in snow and not under a roof: a drink in 50 s of full rain, 10 at most. E drinks one: 20 water, half a bottle. The water in it is seen.
- **Bottles and canteens** (27 December 2026). A bottle that is drunk leaves an empty one, and a canteen holds two bottles' worth and is kept: full, half, empty. While something can be filled and the barrel has two drinks, E fills (a canteen first, one bottle's worth a press); otherwise it drinks. The prompt says which.
  "Clean bandages" gives its bottle back. Which thing becomes which is in `item::leaves` and `item::filled`. Empty bottles lie in kitchens and back rooms, canteens in barracks, watch towers, fire stations, lodges, barns and sheds. Bots throw their empty bottles away.
  Nobody eats or drinks in a shared world yet (there is no message for it). When that comes, the server needs the same two tables, or a canteen is gone after one drink.
- **Taking down.** B held for 1.8 s, where no door is in reach, heard at 160: all of the materials if more than half of its strength is left, else what breaking it leaves. A fire gives 2 pieces of wood, or 1 when it has burnt down by half, and no cloth; a lamp that has given light for a minute keeps its battery.
  A crate has to be empty first.
- **Zombies** go round what is solid. One that is kept from the player by it for 2 s beats on it, and one that throws itself at the player over it hits it instead. In the check a walker is through a crate in 24 s. The player's own axe and bat break them too. What was in a broken crate lies on the ground.
- **A fire at night**, outdoors, is noticed by zombies up to 1200 units (36 m) away, once in 20 s. They come to look.
- **Kept.** Water and what is in a crate are in `fang-base.txt`, in lines under the thing's own (`water`, `in`), and go over to the next life in the same world.

**Otherwise than planned above, or than it was**

- A lamp whose batteries are flat takes one battery, as its recipe does (the table says 2).
- The noises and times of the four older things are as they were, not as in the table.
- Up to 96 crafted things may stand (48 before), on the whole island and over all lives, not in one base; boards, bars and blocks do not count. The game goes over all of them in every step and draws them, so there has to be some end. The list beside the bag says how many stand, and at 96 the game says so and plans nothing more; it used to take the oldest one away without a word. Raising it is a matter of measuring.
- Nobody works or opens things through a wall any more.
- Recipes keep their numbers, which are in kept bases, so the two new ones are 13 and 14, after the suppressor.

**Not there**

- Bottles and canteens are filled at a barrel only, not at a tap, a river or the sea.
- No climbing over things (vaulting), so a crate closes a doorway. The owner lets that stand for now, and the recipes, times and noises are provisional.
- Bullets and sight go through crates and barrels. Cars and other vehicles stop at them and do not break them.
- The way-finding of zombies in houses does not know them; they are found by walking into them.
- Shared worlds (F5).

## As built: slice F3 (27 December 2026)

Rules, costs and shapes: `survival/src/framing.rs`. Planning, building, doors: `worldlib/src/survive_raise.rs`. The pieces stand among the blocks (`blocks.rs`) and are drawn by `worldlib/src/frames.rs`. Zombies' way in: `worldlib/src/cellways.rs`. Saving: `keep.rs`. Check: `survivalcheck cabin`.

| Piece | Stages | Each costs | Bears | Hammering |
|---|---|---|---|---|
| Floor, 40 by 40 | 1 | 3 wood, 6 nails | 20 | 2.4 s, heard at 230 |
| Wall | studs, planks, metal | 2 wood 4 nails; the same; 2 scrap 2 nails 1 tape | 10, 8, 18 | 1.8, 1.8, 2.6 s, 220 to 310 |
| Doorway | frame, door | 2 wood 4 nails; the same and 1 scrap | 12, 10 (its bars: 9 more, free) | 1.8, 2.4 s, 230 and 220 |
| Window wall | frame, then 1 to 4 boards or a plate | 2 wood 4 nails; boards and plate as in F1 | 12, then as in F1 | 1.8 s, 230, then as in F1 |

- **Planning.** T, where no opening and no piece is looked at, begins it; a click on a row beside the open bag does so in both modes. A see-through piece shows where the next one goes, and says why when it cannot. The wheel or R changes the piece, the left button plans it, for nothing, and T ends it.
  The right button drops the plan that is looked at. Up to 200 plans may be there at once; those nothing was brought to are not kept.
- **Where they go.** The first floor tile is in line with a house if one is within 60 units, 5 above the ground; the next ones go against it, and a step of up to 22 is taken where the ground rises. Under a tile are posts down to the ground, 160 at most, and in no more than 60 of water. Walls go on the edges of tiles, or on the ground
  (which may slope by 26 under one). Where walls end or meet there is a post, which costs nothing.
- **Building** is as in F1: E brings what is at hand, held it hammers. With the key still down planks follow on the studs and a door in its frame, then the nearest plan in reach that there is material for, floors first. T at a piece that stands plans its next stage. Metal is never planned by itself. One works within 62 units of a piece, which is less far than one plans; from farther off E says to step closer.
- **Taking down.** While planning, the right button held, 0.9 s a stage: all of its materials if more than half of the stage is left, else what breaking it leaves. (E is taken: it opens doors.)
- **What it stops.** Studs stop bodies, not sight, shots or a spear; planks stop all three. Bullets wear planks down and do metal no harm. An axe takes a wall apart stage by stage.
- **The door.** E opens it away from oneself and shuts it, unless somebody stands in it. B puts bars on, in 2 s, on the side one stands on, and only from there does E take them off. Bars do not mend a door that is worn.
  In a new life, and when the game is started again, the bars are off and the door is shut (`keep.rs`): one begins outside, and nobody is in there who could open. The beam behind a town house's door (F1) is lifted then too, as strong as it was, and leans beside it.
- **Zombies** come in by an open door, also when that is on the far side. Where all is shut they go to whatever takes least to get through and what lies on the way there, and beat on that. In the check a walker is in through a shut door in 21 s, a barred one in 40 s, and a bare window wall in 27 s.
  They do not climb in at built windows.
- **Blasts, fire, aircraft, trees.** A blast takes of a piece what its distance to it says, with all of its stages. What is planks or studs outside burns, in 35 s and with all of its stages, and sets alight what is beside it; a metal wall does not catch, but lit from inside such a house loses its floor, its door and its windows. An aeroplane or a helicopter breaks through walls as through a town house's. A falling tree
  comes to lie on a wall and wears it. A car at speed goes through studs and planks, not through metal.
- **Kept.** Pieces are `block` lines in `fang-base.txt`, as cubes are, and plans that something was brought to are `frame` lines.

**Otherwise than planned above**

- Right button, not E, takes pieces down. What they give back and the pack has no room for lies at one's feet, and the screen says so.
- A wall is one tile long and stands on a tile's edge; there are no corner posts to build.
- Zombies do not wait 2 s before a built wall when it is the way in that they chose.

**Not there**

- Roofs, stairs, upper floors and being indoors: they came with F4, below.
- Zombies do not climb through a built window. The player does since 2026-12-30, below.
- Bots do not use built doors.
- Grass grows through a low floor.
- Shared worlds (F5).

## As built: slice F4 (27 December 2026)

Rules, costs and shapes: `survival/src/framing.rs`. What holds what up, rooms, roofs and where the next piece goes: `worldlib/src/storeys.rs`. Zombies' ways over several floors: `worldlib/src/cellways.rs`. Check: `survivalcheck storeys`.

| Piece | Stages | Each costs | Bears | Hammering |
|---|---|---|---|---|
| Stairs, two tiles long | 1, in two halves | 2 wood, 4 nails a half | 12 a half | 1.6 s a half, heard at 240 |
| Upper floor, flat roof | 1 | 3 wood, 6 nails, as any floor | 20 | 2.4 s, heard at 230 |
| Pitched roof | shingles, metal | 3 wood 6 nails; 2 scrap 2 nails | 16, 16 | 2.6 s, 240 and 310 |

- **Upper floors** lie on the tops of walls, 96 above the floor below. A tile may be two tiles from one that lies on a wall, no more. Three storeys may stand on the first floor. Walls upstairs stand on a floor, or go on from the wall under them, as beside the stairs. A flat roof is a floor that nobody has built on.
- **Planning them.** One cannot look up far, so whoever looks up at all means the tops of the walls: the higher the look, the nearer the tile, down to over one's head. Upstairs the next tile and the next wall go where one looks, as below.
- **Stairs** go up the way one looks. They are planned, brought to and dropped as one piece, and need four tiles in a row: one before them, two under them, and one where they come up. No floor may lie over them, and no wall may stand before or behind them, but a doorway may. The tile that one comes up on is planned with them, and hammered from their foot once they stand: two testers walked off the end of stairs that had none. Where nothing lies under that place, they are refused. Taken down, the upper half goes first.
- **A pitched roof** takes its shape from the panels beside it: each corner is as high as it is far in from the roof's edge, 24 a tile and three tiles at most. So it slopes to all sides.
- **What comes down.** A piece that nothing holds up any more falls, with what it carried, and leaves what a broken piece leaves. That goes for what is taken down by hand too, without a word before (Yoav, 2026-12-28; until then it was refused): the piece itself comes back whole, what rested on it is broken.
- **Indoors** is what lies under a roof or floor with walls all round: planks, doorways and window walls close a room, bare studs do not. Rooms joined by a stairwell are one. It is what `world.indoors` answers, so the torch, the camera and the rest take it as they do a town house. Rain stops at any roof, and a barrel under one does not fill.
- **Zombies** come up the stairs and go down them. Where no way leads up to somebody, they beat down the walls and doorways that hold up the floor under them. In the check a walker is with somebody upstairs in 3 to 9 s through an open door, and in 25 s through a shut one; one brute needs 138 s to bring down a house without stairs.
- **Fire and blasts** (`destruction.md`) meet a piece as thin and as high as it is. Wood burns, metal on a wall does not catch. In the check a house of 77 pieces lit at one wall is gone in 43 s, both floors and the roof, and nothing hangs in the air while it burns. A falling tree comes to lie on the slope of a roof or of stairs, and an aeroplane goes on through the stairs as through a wall.
- **Sieges** (`destruction.md`, "Sieges"; Yoav, 2026-12-28) come to a house of one's own as to a town house, in arcade: they gather, try it, assault up to three times with lulls between. `worldlib/src/survive_ownsiege.rs`, check: `survivalcheck ownsiege`.
  - One is at home in what was a room when the siege began: a wall that is broken does not end it, a floor and roof that are gone do.
  - Who tries it goes to a door, window or wall that none has tried. An assault goes for the 2 to 4 cheapest places, at least a tile and a half apart, and for whatever stands open.
  - In the check 14 assault a house of planks with its door shut at three places, and are in after 9 s. With somebody upstairs the first is up there after 11 s.
  - Unlike at a town house those behind do not press, so the blows of a crowd count no more than one by one.
- **Kept** as `block` lines, like the rest. Houses saved with F3 load as they were.

**From play-testers who held a house at night** (these are faults of F3)

- Bullets no longer reach who presses against the far side of a door or planks.
- A blow that misses a zombie does not wear one's own house, nor the floor under one.
- The screen says where the wall is that is being beaten: "the plank wall behind you".
- A new wall goes into the gap one looks through, before an edge between two tiles.
- With the camera close against one's back the guns go with the figure.
- The camera no longer slips out through a built window behind one: it takes the hole for glass.
- What cannot be done is now also said while one is planning, for instance "What holds it up has to stand first".

**Otherwise than planned above**

- Stairs bear 24 in all, not 16, as they are two pieces.
- What has lost its support falls at once, without a warning or a delay (Yoav, 2026-12-28). The plan asks for no full simulation of collapse: this is the two-tile rule, asked again whenever a piece goes.

**Not there**

- The retractable rope ladder.
- Railings: one can fall down a stairwell.
- T at a window or wall plans boards or metal for that one, as in F3. Who wants to begin a new piece looks elsewhere first. A tester was confused by it.
- Bots do not go upstairs in built houses.
- Shared worlds (F5).

### As built: gables (after F4)

A pitched roof over a rectangular house ends in a gable, a triangle of wall, at its two short ends, by itself (Yoav, 2026-12-28). There is no key, no new piece, no new cost and no new item. The shape is `worldlib/src/gables.rs`, the check `survivalcheck gables`.

**Which roofs**

- The panels of one height that touch are one roof. If they fill a rectangle, its ridge runs the long way through to both ends. All others slope to all sides as in F4: L-shaped ones, and any with a gap or a piece that sticks out.
- On a square the gables look the way the door does, at the time the roof is complete. With no door, or doors to both ways, they always look the same way.
- No wider than 7 tiles (8.4 m) across the ridge: beyond that it would be flat on top.
- While one builds, the roof changes with each panel, as in F4. It has its gables whenever what is there is a rectangle.

**Its shape**

- It is as steep as before: `PITCH`, 24 for a tile. It is as high as it is far in from the nearer long side.
- Over an odd number of tiles the ridge runs through the middle of a panel, 12 over its corners. So huts three tiles wide have a real ridge; in F4 they were flat on top.
- Each end panel has its own slice of the gable, in upright boards. It falls, burns and breaks with that panel, and has no strength of its own. The roof stands out 6 over it, to look at only.

**It keeps its shape**

- Each panel remembers its place in the roof. So one that is shot or burnt away leaves a hole, and the rest does not change round it. One put back into the hole takes the shape that was there. One added outside makes it slope to all sides, until it is a rectangle again.
- This is in `turn`, which roof panels did not use and which is saved already. No change to `fang-base.txt`: a base from F4 gets its gables when it is loaded.

**What it stops**

- Sight, shots, blows, blasts and the camera meet the slope and the gable that one sees. In F4 they met a flat slab at the foot of the roof, so a shot went through the slope. This is so for all pitched roofs now.
- Bodies still meet the slab, and stand on the slope. Rain, warmth and being indoors go by the tile, as before.

**What it costs:** a roof of nine panels is 928 triangles near by and 208 from afar. To work out a roof after a change takes as long as in F4.

**Not in it:** choosing the ends, windows in a gable, two ridges that meet.

### From the play-tests of these houses (2026-12-28)

Six testers built, wrecked and defended them. What changed:

- **A panel of the roof goes over the house first**, not beside it, while there is a tile free within two of where one looks. One beyond the walls can still be planned, and the screen says so: "it stands out beyond the walls". The check: `survivalcheck storeys`.
- **What is against a plan** stands on a line of its own over it.
- **A door of one's own** is worked from as far as any other when one looks at it. Whoever stands in it is told so.
- **No daylight between the boards** of a wall or a door, and none at the corner of the eaves under a gable.
- **The flames of a piece that comes down** fall with it and burn out on the ground within 5 s.

### As built: mending in arcade (2026-12-28)

In arcade T is for the cubes, so a house of one's own could be mended only by way of the list beside the bag. A tester in a siege did not find that. Now T mends there as well (Yoav, 2026-12-28). `worldlib/src/survive_mend.rs`, the check: `survivalcheck mend`.

- **T at a piece that has lost something** plans its next stage, and T again drops the plan, as in hardcore. The hint says what it would do.
- **T at the hole that a piece left** plans that piece again: a wall, a doorway, a window wall, a tile, a panel of the roof, or the stairs, whole. E brings and hammers as ever, and with E held the planks follow on the studs.
- **Overhead** one cannot look straight at a hole in the roof or the floor above. Looking up, T takes the nearest one ahead: the higher the look, the nearer, as in planning a roof.
- **From as far off as cubes are put** (3.9 m), not only from where one works at it: to plan costs nothing, and to build it one steps closer. The screen says so at a plan that is too far off, since E may be for something that lies nearer (play-test, 2026-12-28). A cube that stands before the hole keeps T for the cubes.
- **As it was:** what has been broken off is remembered, whoever did it, fire and one's own blows included. So a wall that had metal gets its metal back, with one more T.
- **Everywhere else T is for the cubes,** also at a piece that is whole and at a hole with a cube in it. So T does not put metal on a plank wall that never had any.
- **For how long:** until it is mended. It is kept with the base, one line `broken` for each piece in `fang-base.txt` (`keep.rs`), so T mends it after the game was closed and in the next life too. A build that does not know the line passes over it. At most 240 pieces, the last ones. A house of which nothing is left at all, as after a fire, is remembered too, and can be put back on the bare ground, floor first (play-test, 2026-12-28; before, it was forgotten with its last piece). In hardcore nothing is written.
- **Not remembered:** what one took down by hand, and what was broken before the line was there. At such places T still goes on with studs that have no planks, and with a doorway that has no door.
- A piece that is only worn, with all its stages still on it, cannot be mended, as in hardcore.
- Hardcore is as it was, and so are town houses in arcade: their boards and patches are still in the list beside the bag.

### As built: a floor about to come down (2026-12-28)

An upper floor falls at once when the last wall that holds it is gone. Whoever is in the house is now told before (Yoav, 2026-12-28). `worldlib/src/survive_warn.rs`, the check: `survivalcheck warn`.

- **When:** zombies beat on, or fire burns, walls without which a floor, the stairs or a roof would come down. It is said from the first blow, or once enough of the walls have caught. A burning wall goes all at once at its end, so the fire itself counts, not the harm.
- **All walls in danger are taken together:** of two walls that hold the same tile either may go, but not both. As long as other walls hold it nothing is said, so in a whole house one wall under attack gives no warning.
- **What it says:** "They are breaking what holds up your floor", or "the floor above", or "the roof"; and for fire "What holds up your floor is burning" and so on. Which wall it is stands on the line below, as before. Not more often than every 20 s.
- **To whom:** only to who is in that house, on its floor or under its roof.
- **Not of the player's own blows and shots, nor when he takes a wall down by hand:** who breaks his own walls has to know what rests on them. Nor of blasts, cars and falling trees, which leave no time.
- In arcade and in hardcore alike. It changes nothing but what the screen says.

### As built: windows of one's own (2026-12-30)

One can climb through the window of a house one has built, out and in (Yoav, 2026-12-30). `own_window` in `worldlib/src/survive_window.rs`, the check: `survivalcheck sills`.

- **The jump key** (Space) at a window wall that has no boards and no plate, from either side. E never climbs, at any window, also in town houses, where it did when held: E nails the boards up, and one key for both is easy to mix up (Yoav, 2026-12-30). On a gamepad the right stick, pressed, is the jump key. The screen says "Space climb out of the window" or "Space climb in at the window". It takes a second, and is quiet: there is no glass.
- **Boards shut it,** from the first one on.
- **From above:** more than 2 m down costs health, as out of a town house, never the last of it. From the ground one gets in on the ground floor only.
- **Town houses the same,** in as well as out (Yoav, 2026-12-30; `window_in`, by the rules the dead go by in `survive_sill.rs`): the ground floor only, not a police station's, not with boards on it, and not where furniture stands right behind the window, which is so at about one in three. The glass is heard 19 m off, and by the player: with the jump key that sound used to be lost.
- **Not in it:** zombies do not climb in at built windows.
- **Walls hold against a jump.** Who jumped under a roof or floor of their own came out through any wall of the house: at the top of the jump the head was over the wall's upper edge, and that counted as over the wall. Where something lies overhead the wall now stands up to it.
