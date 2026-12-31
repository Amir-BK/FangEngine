# Airlift

The owner's idea (30 December 2026): fly supplies between survivors' colonies, a simple game on the world there is. Fuel is short; a colony offers a few jobs and one picks; on arrival
they may have others. Colonies are walled places or roofs, on several islands. One never fights the dead and only sees them from the air, so there can be a great many of them, swarming in some
towns. A hook picks supplies up and sets them down, and sometimes a distraction is needed.

## What it is

One flies the helicopter and never leaves it. Three things pull against each other:

- **Fuel.** A full tank is some 23 km with nothing on the line and 15 to 20 with a crate, at the 40 m/s the helicopter keeps up without sinking; the colonies are 3 to 8 km apart, and no job needs more than
  56 % of a tank on the way with its crate. Colonies fill it from their own store, in 18 seconds. With an empty one the helicopter comes down gently, whatever one was doing; if there is no fuel to be had there it stays,
  and the next one flies.
- **Noise.** A helicopter is the loudest thing on the island. Where it hovers the dead come, and they stay under it. Setting a crate down slowly over a colony brings them to its walls.
- **The swarm.** A few hundred in a town, and up to 8,000 in one out of three; 10,000 gathered in sight cost some 3 ms of the graphics card and 1 ms of a processor (1280x720, a busy machine). They hold what they stand on: a crate with a crowd round it cannot be hooked. They have to be drawn away first.

## No new places

Nothing of the world changes, so its stamp does not either. The seed already has what is needed:

| Colony | What it is there | Set down |
|---|---|---|
| Airfield | the apron of a town's airfield; the first one is home | land |
| Base | the walled yard of a military base, on the main island and on the smaller ones | land or hook |
| Prison | the open yard behind its wall | land or hook |
| Laboratory | the ground south of the building, inside the wall | land or hook |

Eight are chosen for a run: home, then again and again the nearest that keeps its distance from the others, and an airfield across the water. The pad and the place for a crate are looked for once the chunks
there exist (`settle`), clear and level; the check does so for every colony.

Roofs, still to do: a crate on the hook can be set down on one, as the hook goes by what stands there. The helicopter itself cannot land on a roof yet: every touch of a building is a crash in `flight.rs`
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
It has arrived when it lies inside the walls, or within 45 m of the pad. One that is let go farther off is said to be, with how far it is, and can be hooked again.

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
| `world/worldlib/src/airpilot.rs` | somebody who plays it with nothing but the keys: the check flies whole jobs with him, and `airlift auto` in the console shows him |

## What was found on the way

- The hook swings with the helicopter's own movement, and a real one would for minutes. More than half of the swing is gone in a second here, or nobody could aim with it. Letting the line out switches the hover on, whose
  stick is gentler then.
- The helicopter feels 55 % of the crate's pull. With all of it there was hardly any lift left to fly with.
- With the line out the camera looks down on the hook, but only while one is slow: on the way one has to see where one is going.
- A siege is over once they have been at the wall and are not any more. At first a run counted as won before they had come. Those behind the wall have to go round it, which takes a siren or two (two to five minutes).
- The marks' names keep off the panels, the instruments and each other (`taken` in `airliftdraw.rs`): the job's own mark moves to the edge of what is in its way, another colony's name goes below its mark or is left out.
- One run says little: the check plays another with `DICE=n`, and it was runs 1 to 5 that found a colony nobody could reach, a helicopter left standing in the wild for good, and sieges that did not end.
- Trying it: `FANG_CMD="airlift auto"` with `FANG_SURVIVAL=1` (without it there is no island, and so no colonies); `airlift deliver`, `fetch` or `relieve` begins with such a job. The check: `PARTS=airlift bash tools/wsl.sh
  tools/check-survival.sh`.

## Later

Landing on roofs, the An-2 (its runs would be long ones between airfields, with goods thrown out under parachutes), playing it together.
