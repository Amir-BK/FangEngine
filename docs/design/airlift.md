# Airlift

The owner's idea (30 December 2026): fly supplies between survivors' colonies, a simple game on the world there is. Fuel is short; a colony offers a few jobs and one picks; on arrival
they may have others. Colonies are walled places or roofs, on several islands. One never fights the dead and only sees them from the air, so there can be a great many of them, swarming in some
towns. A hook picks supplies up and sets them down, and sometimes a distraction is needed.

## What it is

One flies the helicopter and never leaves it. Three things pull against each other:

- **Fuel.** The tank does not reach everywhere, and a load on the hook burns more. Colonies fill it, for a price in time; one runs dry in the air.
- **Noise.** A helicopter is the loudest thing on the island. Where it hovers the dead come, and they stay under it. Setting a crate down slowly over a colony brings them to its walls.
- **The swarm.** Hundreds in a village, thousands in a town. They hold what they stand on: a crate with a crowd round it cannot be hooked. They have to be drawn away first.

## No new places

Nothing of the world changes, so its stamp does not either. The seed already has what is needed:

| Colony | What it is there | Set down |
|---|---|---|
| Airfield | the apron of a town's airfield; the first one is home | land |
| Base | the walled yard of a military base, on the main island and on the smaller ones | land or hook |
| Prison | the walled yard | land or hook |

Roofs: a crate on the hook can be set down on one, as the hook goes by what stands there. The helicopter itself cannot land on a roof yet: every touch of a building is a crash in `flight.rs`
(`sweep`), and that code is shared with the server. That is a slice of its own.

## Jobs

At a colony the screen offers up to three; 1, 2 or 3 takes one. One job at a time.

| Job | What is to be done |
|---|---|
| Deliver | a crate stands on the pad: hook it, set it down inside another colony's walls |
| Fetch | a crate lies in the street of a town: draw the dead away, hook it, bring it back |
| Relieve | the dead press against a colony's walls: lead them off before the walls give |

Each colony has supplies that run down. One that has none left is lost, and a delivery fills it. The run ends when the helicopter is lost with no spare, or half the colonies are.

## The hook

R lets the line out and takes it in (20 m). A pendulum under the helicopter: it swings when one flies hard, and a crate on it drags. The hook takes a crate that it comes near slowly; Space lets go of it.
Dropped from more than a few metres a crate breaks. A crate with more than a few of the dead round it is held and cannot be taken.

## Drawing them away

- **The helicopter itself.** They follow what they hear: fly low and slowly, and they come along.
- **A siren** (T, two of them, colonies give new ones): dropped, it howls for a minute, louder than the rotor.

## The swarm

`worldlib/src/swarm.rs`, a crowd of its own beside `onslaught.rs` (1,000, which look for the player, beat on walls and are shot at) and survival's zombies (who think). Nobody is ever near one, so one of the
swarm is a place, a heading and a pace. It wanders about its home, and goes towards the loudest thing it hears. Buildings and walls stop it. It is drawn as instances of shared poses.

The mode and the swarm know of each other only this: `Swarm::new(seed, homes, walls)`, `step(world, dt, eye, noises)`, `count(x, y, r)`, `pressing(wall)`.

## Where things are

| File | What |
|---|---|
| `world/survival/src/airlift.rs` | the numbers: fuel, jobs, supplies, what a crate stands. Knows nothing of the world |
| `world/worldlib/src/airlift.rs` | a run: colonies, the keys, landing, the crates, the end |
| `world/worldlib/src/hook.rs` | the line, the hook and what hangs on it |
| `world/worldlib/src/swarm.rs` | the swarm |
| `world/worldvk/src/airliftdraw.rs` | the screen, the line, the crates, the marks |
| `world/worldvk/src/swarmdraw.rs` | the swarm's instances |
| `world/survivalcheck/src/airlift.rs` | the check |
