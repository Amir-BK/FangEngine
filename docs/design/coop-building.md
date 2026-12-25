# Co-op Blueprint Building & Missing Multiplayer Systems

> **Scope:** How diegetic blueprint-based building ([`docs/design/player-building.md`](player-building.md)) and C1 crafting unlock multiplayer co-op base planning, logistics, and parallel construction — explicitly separating what **exists today** from every **prerequisite system that does NOT exist yet**.
>
> **Status (25 December 2026):** Design doc for handoff; nothing built yet. Interactive mockup: [`coop-building-mockup.html`](coop-building-mockup.html) (open in a browser).

---

## Current Online Baseline in Fangworld

As of **`master` (`1aef6533`, Protocol 7, Save Format 4)** — see [`docs/design/multiplayer.md`](multiplayer.md), [`docs/design/inventory.md`](inventory.md), and [`world/worldserver/README.md`](../../world/worldserver/README.md):

| What **EXISTS** today | Exact location |
|---|---|
| Proved plain `.rt` WebSocket server (walking, clothes, doors, saves, loot, ground drops, timed resets) | `world/worldserver/`, `world/gate/`, `world/wire/`, `world/areas/` |
| Proved plain `.rt` DayZ-style grid inventory (`Entry` lists, garment cargo, `Neat`/`Loose` checks) | `world/gamerules/src/pack.rt`, `things.rt` (stripped to `world/gamerules_rs` via `tools/strip.sh`) |
| Proved conservation across player lists, house marks, and ground drops | `world/areas/src/carry.rt`, `goods.rt`, `ground.rt` |
| Proved reset gate (`NEAR = 5` chunks / 150 m; houses 45 min, doors 2 h, ground 30 min) | `world/areas/src/resets.rt` (`is_due`, `HOUSES_AFTER`, `DOORS_AFTER`, `THINGS_AFTER`) |
| Existing unused building/crafting materials | `world/survival/src/item.rs` — `WOOD` (23), `NAILS` (24), `CLOTH` (25), `SCRAP` (26), `DIRTY_CLOTHES` (27), `TWINE` (37), `TAPE` (38), `BATTERIES` (39), `SOAP` (40) |
| Sound-based zombie alerting (cleared each `foes_step`) | `world/worldlib/src/survive_foes.rs` (`foes.noise`); furniture open radius `NOISE_RADIUS = 220.0` in `world/survival/src/loot.rs` (called from `survive_loot.rs`) |
| Translucent 3D ghost rendering | `fangvk` (`gpu.draw_dynamic_blend`) |
| World map UI | `world/worldvk/src/map.rs`, `world/worldlib/src/worldmap.rs` — `docs/design/survival.md` notes: *"Not there: marks of one's own."* |
| Server promises in `multiplayer.md` | *"A reset never touches an area with a player near, nor what a player built"* and *"Things that move between bag, ground, cupboard and body are as many after as before: no duplication"* |

| What **DOES NOT EXIST YET** (required for co-op building) | Section |
|---|---|
| 1. Squads / Groups & Roster | [Missing System #1](#1-squads--groups--roster) |
| 2. Ownership, Permissions & Locks | [Missing System #2](#2-ownership-permissions--locks) |
| 3. Shared Blueprint Visibility & World-State Sync | [Missing System #3](#3-shared-blueprint-visibility--world-state-sync) |
| 4. Non-Verbal Diegetic Pings & Shared Map Pins | [Missing System #4](#4-non-verbal-diegetic-communication--shared-map-pins) |
| 5. Shared Supply Drop-Offs / Log Hauling | [Missing System #5](#5-shared-supply-drop-offs--log-hauling) |
| 6. Base Territory & `areas` Reset Exemption | [Missing System #6](#6-base-territory--areas-reset-exemption) |
| 7. Plain `.rt` Conservation & Concurrency Proofs for Blueprints | [Missing System #7](#7-plain-rt-conservation--concurrency-proofs) |

> **Dependency Note:** Multiplayer does **not** yet have zombies (Slice 4), fights/needs/death (Slice 5), barricades/breaking/building (Slice 6), or vehicles online (Slice 7). Co-op blueprint building sits atop Slice 6. Protocol numbers in this doc are **proposed Protocol 8 / Save Format 5** (since Protocol 7 / Format 4 shipped with `inventory.md`).

### Relevant Material Items (`world/survival/src/item.rs`)

| Const | ID | Display name | Stack | Pickup | Co-op building role |
|---|---:|---|---:|---:|---|
| `WOOD` | 23 | `Wood` | 10 | 1 | Frames, walls, floors, roofs, gates, window barricades, campfires, crates, staging pallets |
| `NAILS` | 24 | `Nails` | 50 | 10 | Fastening structural joints (primary high-volume feeding bottleneck & last-nail race test) |
| `SCRAP` | 26 | `Scrap metal` | 10 | 2 | Gate hinges, reinforced plates, fire rings, watchtower bracing |
| `TWINE` | 37 | `Twine` | 10 | 1 | Lashing staging pallets, spike barricades, rope ladders |
| `TAPE` | 38 | `Duct tape` | 10 | 1 | Field patches, work light mounts, barricade wraps |
| `CLOTH` | 25 | `Cloth` | 10 | 2 | Tenting, rain barrel lining, rope ladders, bandages |
| `BATTERIES` | 39 | `Batteries` | 10 | 2 | Powered base lighting / future beacon |

---

## 1. Collaborative Blueprint Workflow

Separating **planning** from **hauling** from **assembling** turns base building into a natural multiplayer loop where every squadmate has a visible role at the same time:

### 1.1 Planning Phase — Zero-Cost Architectural Chalk

- **Zero upfront cost:** Placing a blueprint costs **0 items**. Squadmates walk a clearing or house yard together projecting translucent architectural ghosts (`gpu.draw_dynamic_blend`) — including entire standalone multi-storey cabin layouts (floors, walls, doors, windows, stairs, roofs).
- **Shared spatial editing:** Any squadmate with `Plan` permission can place, move, rotate (`90°`), **approve (`+1`)**, or **flag (`!`)** a `Draft` before scarce `Nails` or `Scrap metal` are spent.
- **Live Squad Bill of Materials (BOM):** Aggregated across all active `Draft` and `Committed` blueprints (`Remaining`, `In Staging Pallet`, `Shortfall`), e.g.: `Base Plan needs: 24 Wood, 40 Nails, 8 Scrap metal, 4 Twine`.

### 1.2 Supply Logistics & Material Feeding

- **Decoupled hauling:** Scavengers loot town houses/barns and dump bundles into a physical **Staging Pallet** (exempt from `THINGS_AFTER = 1800` ground despawn) in one `E` press, then head back out. (Later, car trunks from Slice 7 and log sleds plug into the same `PlanFeed` source enum.)
- **Parallel feeding:** Any squadmate within reach feeds materials from **their `gamerules` grid inventory** or **a nearby Staging Pallet** directly into any blueprint via drag-and-drop (`invwin`/`invdraw`) or click/`E` fallback. Fed parts snap solid immediately so the whole squad sees what is left at a glance.

### 1.3 Parallel Construction & Noise Tension

| Active hammerers on same blueprint | Build speed multiplier | Approx. `foes.noise` radius | Reference vs existing game |
|---:|---:|---:|---|
| 0 (feeding/waiting) | `0.0x` | `110` (clink on feed, half sneaking) | Quieter than opening a cupboard (`220`) |
| 1 player hammering | `1.0x` | `260` | Slightly louder than opening a cupboard (`220`) |
| 2 players hammering | `1.7x` | `390` | Draws nearby street walkers |
| 3+ players hammering | `2.2x` (cap at 3 effective) | `490` | Loud work-site din; pulls whole block at dusk |

*Formula:* `speed = 1.0 + 0.7 * min(n-1, 1) + 0.5 * max(0, min(n-1, 2) - 1)`, `noise = 260 * sqrt(n)` (capped at `600`). Louder parallel hammering naturally motivates a third squadmate to stand lookout, ping zombies, and cover the builders.

### 1.4 Blueprint Lifecycle & Anti-Grief

```mermaid
stateDiagram-v2
    [*] --> Draft : Squadmate places (0 items)
    Draft --> Draft : Move / Rotate / Vote / Ping
    Draft --> Expired : Idle TTL reached (e.g. 15 min) or cancelled
    Draft --> Committed : >= 1 item fed (atomic server tx)
    Committed --> Committed : Parallel Feed / Hammer / Interrupt
    Committed --> Refunded : Squad Cancel (100% fed -> Pallet/Ground)
    Committed --> Built : Materials complete AND Hammer = 100%
    Built --> Damaged : Zombie attack / Breach
    Damaged --> Built : Repair (materials + hammer)
    Built --> Dismantled : Owner/Officer dismantle (mode refund %)
    Built --> Abandoned : No squad activity > decay window (default 7 days)
    Expired --> [*]
    Refunded --> [*]
    Dismantled --> [*]
    Abandoned --> [*]
```

| State | Who sees it | Collision | Items inside | Timed Reset (`areas::resets`) | Expiry / Cancel |
|---|---|---|---|---|---|
| **Draft** | **Squad only** | None (`0`) | `0` | Does **not** block resets | Auto-expires after idle TTL (e.g. `15 min`); instant free cancel |
| **Committed** | **All players** in chunk range | Soft frame (no surprise wall-trapping) | `>= 1` | Exempts own record | Abandoned after `24 h` untouched (salvage pile -> `THINGS_AFTER`); squad cancel refunds **100%** to Pallet (overflow -> Ground `ground.rt`) |
| **Built** | **All players** in chunk range | **Solid** (blocks walkers/sight per stage) | Locked into structure | Marks enclosing chunk/claim **exempt** from `HOUSES_AFTER`/`DOORS_AFTER` while anchor is active | Dismantle by permitted rank; refund % by mode (`Arcade` 100%, `Hardcore` 50%) |

**Anti-grief guardrails:** Squad-only Draft visibility; per-squad (`24`) and per-chunk (`12`) Draft caps; auto-expiry of empty Drafts; no trapping a player inside a solid wall on `Committed -> Built` (mirrors Slice 3a's door rule); fail-closed refunds when Pallet + Ground are full (zero silent item deletion).

---

## 2. Highlighted Prerequisite / Missing Systems Matrix

> [!IMPORTANT]
> **None of the 7 systems below exist in Fangworld today.** Protocol 7 (`world/worldserver`) has players, keys, doors, house loot marks, `gamerules` grid bags/cargo, ground drops, and timed resets — nothing squad-aware, permissioned, or blueprint-synced.

| # | Prerequisite System | Status Today | Why Co-op Building Needs It | Minimal v1 Design | `.rt` Server Impact |
|---:|---|---|---|---|---|
| **1** | **Squads / Groups & Roster** | **MISSING** | Draft visibility, shared BOM, voting, friendly cues, pallet access | `squad_id: u16` (0 = solo), invite/accept/leave, max `8` players, cloth armband cue, leader fallback | New `world/areas/src/squads.rt` + Save Format 5; `Tell::Squad` |
| **2** | **Ownership, Permissions & Locks** | **MISSING** | Stop outsiders/recruits from canceling, emptying pallets, or dismantling walls | Per-structure `owner_squad: u16`, 3 ranks (`Leader`, `Builder`, `Member`), `locked` bit on doors/gates/crates; Arcade vs Hardcore breach rules | Pure `perm_allow(...) -> bool` gate in `areas`/rules |
| **3** | **Shared Blueprint Visibility & Sync (`wire`)** | **MISSING** | Squadmates see identical Drafts; everyone near sees Committed/Built | Protocol 8 `wire` messages (`PlanPlace`, `PlanEdit`, `PlanVote`, `PlanFeed`, `PlanHammer`, `PlanCancel`, `Tell::Plan`, `Tell::PlanGone`); delta sync on chunk enter (`<= 8` chunks) | New `wire` variants (+ `tools/strip.sh` -> `wire_rs`) + `plans` table in `areas` |
| **4** | **Non-Verbal Diegetic Pings & Shared Map Pins** | **MISSING** | Signal *"Need Wood Here"* / *"Zombie Sighting"* without voice chat (`survival.md` notes map marks are absent) | Ephemeral 3D world pings (TTL 20 s, max 3/player) + persistent squad marks (`<= 16`) in `worldmap.rs` / `map.rs` | Ephemeral `Ask::Ping`/`Tell::Ping` relay (rate-limited by `gate/src/pace.rt`); optional marks in `squads.rt` |
| **5** | **Shared Supply Drop-Offs / Log Hauling** | **MISSING** | Dropping loose stacks hits `ground.rt` cap (`64`/chunk) & despawns after `30 min` (`THINGS_AFTER`) | Physical `Staging Pallet` container (`16` slots, bulk stacks, exempt from 30 min decay). Future: Log Sled & Car Trunk (Slice 7) | New `Pallet` record in `areas` reusing proved `gamerules`/`ground.rt` conservation |
| **6** | **Base Territory & `areas` Reset Exemption** | **MISSING** | `multiplayer.md` promises resets skip player builds, but `resets.rt` currently checks only `NEAR = 5` eyes & time | `protected: bool` flag driven by `Built` cluster (`>= 3` pieces) or `Claim` anchor; `last_squad_visit` upkeep (`3 days` real time) | Extend `world/areas/src/resets.rt` `is_due` with `protected: bool` + proved theorem |
| **7** | **Plain `.rt` Conservation & Concurrency Proofs** | **MISSING** | Two players racing the last `Nail` or `Feed` vs `Cancel` on one tick must never dupe or vanish items | Single deterministic tick order (`Walk -> Doors -> Pallets -> Plans -> Ground -> Resets`) + proved `world/areas/src/plans.rt` theorem | Extend `areas` proofs + deterministic race tests in `tools/check-together.sh` |

### Global `.rt` Conservation Invariant (`world/areas/src/plans.rt`)

Because `master` already uses proved `world/gamerules` `Entry` lists (`carry.rt`, `ground.rt`, `goods.rt`), extend the exact same item-count invariant across pallets and blueprints:

$$\sum_{p \in \text{bags}} \text{count}(p, item) + \text{lying}(\text{ground}, item) + \sum_{s \in \text{pallets}} \text{stored}(s, item) + \sum_{b \in \text{plans}} \text{fed}(b, item) + \text{built\_ledger}(item) = \text{const}$$

*(Only explicit Hardcore dismantle loss or zombie destruction subtracts from `built_ledger`; `Draft`, `Committed`, `Feed`, `Cancel`, and `Pallet` transfers must always preserve `Δ = 0`.)*

**Deterministic same-tick order (extending Slice 3a's order):**
1. Walk all players (`Character::step`)
2. Work doors & gates (`Ask::Door`)
3. Work staging pallet transfers (`Ask::Pallet`)
4. Work plan edits, votes, feeds, cancels in ascending `player_slot` order (`Ask::Plan*`)
5. Advance hammer progress + emit combined `foes.noise` pulse
6. Ground picks/drops & timed resets (`resets.rt` checking `protected`)
7. Emit state deltas (`Tell::Now`, `Tell::Door`, `Tell::Plan`, `Tell::Pallet`, `Tell::Bag`, `Tell::Lies`)

---

## Permanence & Multiplayer Decay (Decided)

- **Single-player:** Constructions are **permanent forever** — they never decay over time and only degrade from zombie attacks or player dismantling.
- **Multiplayer:** Uses **Presence + Diegetic Base Anchor ("Homestead Flag / Claim Bench", DayZ-style)** with **zero daily resource tax**. Routine presence refreshes the whole claim automatically, respecting players who take a busy week off while keeping abandoned bases and stray clutter from filling the island.

### Decay Timers & Caps

| Structure / State | Untouched TTL | Refresh / Anchor Rule |
|---|---|---|
| Empty **`Draft`** blueprint | **15 min** | Idle auto-expiry; instant free cancel |
| Abandoned **`Committed`** (half-built) blueprint | **24 h** | Auto-dismantles; drops salvage pile (`THINGS_AFTER = 30 min`) or clears if unanchored |
| **Unanchored lone clutter** (campfire, spikes, stray wall, loose crate outside an anchor) | **48–72 h** | Refreshed if used/opened; otherwise decays and drops exposed contents |
| **Anchored base** (Homestead Flag / Claim Bench: **1 per squad or solo**, **40–60 m** radius, soft cap **~120–150 pieces/anchor**) | **7 real-world days** *(default)* | Passively refreshed whenever any squadmate opens a base door, uses the workbench, transfers from a pallet/crate, or hoists the flag |

### Diegetic Decay Stages (No Floating HUD Timers)

| Elapsed Time (Unvisited) | Visual & World State | `areas::resets` Exemption |
|---|---|---|
| **Days 0–5 — Active** | Clean wood/metal, flag raised at full mast | `protected = true` (structures, doors, pallets, and enclosed house loot exempt) |
| **Days 5–7 — Abandoned / Weathered** | Flag droops to half-mast, planks tint weathered grey | `protected = false` (town loot resumes spawning; outsiders may claim or dismantle) |
| **Days 7–9 — Crumbling** | Roofs and outer cladding peel away first, exposing pallets/crates to scavengers before disappearing completely at Day 9 | `protected = false` |

- **Optional Weathering Flavor (D3):** Unroofed exterior wooden pieces can weather slightly faster during rain (`weather.rs`), rewarding real roofs visually and mechanically without punishing offline hours unfairly.
- **Server Integration (`world/areas/src/resets.rt`):** Reuses `resets.rt`'s existing proved wall-clock `touched: u64` pattern (`now - anchor.touched >= DECAY_AFTER`), fully testable with `--sooner`.
- **Server CLI Flags:** `--decay-days N` (default `7`) and `--no-decay` (for private friends-only servers where bases should stay forever).

---

## 3. Recommended Rollout

| Milestone | Crate / Files | `.rt` vs `.rs` | Depends on |
|---|---|---|---|
| **A. Single-player building rules & BOM** | `world/survival/src/structure.rs` (`player-building.md`) | `.rs` dialect | Rebase `crafting` onto `inventory` |
| **B. Squads & Permissions** | `world/areas/src/squads.rt`, Save Format 5 | Plain `.rt` (proved) | Protocol 7 / Format 4 |
| **C. Pallets & Plans + Conservation Proofs** | `world/areas/src/plans.rt`, `pallets.rt`, extend `resets.rt` | Plain `.rt` (proved) | B |
| **D. Protocol 8 Sync & Pings** | `world/wire/src/*`, regenerate `world/wire_rs` via `tools/strip.sh` | Plain `.rt` -> stripped `.rs` | B, C |
| **E. Client Ghost Drawing & Map Marks** | `world/worldvk/src/fortifydraw.rs`, `world/worldlib/src/worldmap.rs`, `world/worldvk/src/map.rs` | `.rs` dialect | A, D |
| **F. Hauling Upgrades** | Car trunk & Log Sled plugging into `PlanFeed.source` | Both | Slice 7 (`cars` online) |

---

## 4. Verification Checklist (When Implemented)

- [ ] **Prover (`build-server.sh`):** `plans.rt`, `pallets.rt`, `squads.rt`, and updated `resets.rt` pass with zero axioms; verify a planted double-feed bug is rejected.
- [ ] **Last-Nail Concurrency Test (`check-together.sh`):** 2–8 scripted clients race `PlanFeed` for the last remaining `Nail` and race `Feed` vs `Cancel` on the exact same tick; assert total item count stays invariant on every tick.
- [ ] **Outsider Visibility & Lock Test:** Non-squad client stands inside the yard during `Draft`; verify no `Tell::Plan` arrives until `Committed`, and outsiders cannot edit/cancel/steal from squad pallets.
- [ ] **Reset Exemption Test (`--sooner 540`):** Leave a `Built` base empty past `HOUSES_AFTER` and `DOORS_AFTER`; verify base structures, doors, pallets, and house loot stay untouched while distant unbuilt chunks reset normally.
- [ ] **Decay Progression & `--no-decay` Test (`--sooner`):** Advance clock across Active (Days 0–5) → Abandoned / Weathered (Days 5–7, `protected = false`) → Crumbling (Days 7–9, outer pieces peel first, salvage exposed), and verify `--no-decay` keeps anchored bases permanently active.
- [ ] **SIGKILL Save Test (`check-saves.sh`):** Kill server 100 times mid-save with active `Draft`, `Committed`, `Built`, and `Pallet` records; verify zero torn state and exact conservation after reload.
- [ ] **Noise Tension Check:** Measure `foes.noise` radius with 1, 2, and 3 hammerers and verify Slice 4 zombies respond to the escalated radius.
