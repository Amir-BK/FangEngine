// fleetboat - what fleet.rs asks about boats, in a world that several play in (docs/design/vehicles.md, "Boats"). Server and clients call the same
// code. The step is ride.rs's (sail); where the boats lie, what of them is solid and how one gets in and out go by the rules of the game for one (boats.rs).
//
// The seed's boats are not worked out chunk by chunk: `survey` goes once round the whole coast (0.2 s) and names some 160 berths, and a
// berth's boats are found when somebody first asks about a chunk that they could lie in (3 ms). Which there are does not depend on who asked when.
//
// A ferry's deck is something to stand on while she lies (World::rafts), and nothing while she is under way.

use crate::boatmodel::{self, hull, FERRY, MOTOR, ROW};
use crate::boats::{self, Berth, Boat, BoatState, Pose};
use crate::character::{SWIM_DEPTH, SWIM_IN};
use crate::fleet::{figure, standing, Home};
use crate::obstacle::Obstacle;
use crate::ride::{self, BoatRide};
use crate::walker::{self, Feet, Press};
use crate::world::World;

pub const BOAT: u8 = 2; // a Stand's style says which: boatmodel::ROW, MOTOR or FERRY

const ASKED: f64 = 1000.0; // a boat is drawn up no farther than this from its berth's spot (boats::settle tries 900 out)
const LET_GO: f64 = 3.0; // a boat with nobody at the wheel that is slower than this lies still
const HARD: f64 = 100.0; // what is lost in one step of at least this speed was a bump
const QUARTER: f64 = 1.5707963267948966;

// Every berth of the island, and the boats of those that have been asked about.
pub(crate) struct Harbour {
    berths: Vec<Berth>,
    boats: Vec<Option<Vec<Boat>>>,
}

fn chunk_at(x: f64, y: f64) -> [i32; 2] {
    [(x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32]
}

// The seed's boats that lie in a chunk, by their numbers in Home.
pub fn boats_in(world: &mut World, cx: i32, cy: i32) -> Vec<Boat> {
    let mut out: Vec<Boat> = Vec::new();
    if !world.sea || world.seed.island == 0 {
        return out;
    }
    let mut h = match world.fleet.harbour.take() {
        Some(h) => h,
        None => {
            // (a shared world has no place where its player starts: the berth nearest to that is the one nearest to the island's middle)
            let berths = boats::survey(world, (0.0, 0.0));
            let boats = berths.iter().map(|_| None).collect();
            Harbour { berths: berths, boats: boats }
        }
    };
    let (mx, my) = ((cx as f64) * 1000.0 + 500.0, (cy as f64) * 1000.0 + 500.0);
    for i in 0..h.berths.len() {
        if !h.berths[i].spots.iter().any(|s| (s.x - mx).abs() < 500.0 + ASKED && (s.y - my).abs() < 500.0 + ASKED) {
            continue;
        }
        if h.boats[i].is_none() {
            h.boats[i] = Some(boats::boats_at(world, &h.berths[i]));
        }
        if let Some(there) = &h.boats[i] {
            for b in there.iter() {
                if chunk_at(b.x, b.y) == [cx, cy] {
                    out.push(*b);
                }
            }
        }
    }
    world.fleet.harbour = Some(h);
    out
}

// For the picture from afar: the nearest berth within `small` of (x, y), the ferry's within `large`, that is not one of `asked`, and the boats
// there. It is settled for it, which may take some milliseconds: one a frame.
pub(crate) fn berth_near(world: &mut World, asked: &Vec<usize>, x: f64, y: f64, small: f64, large: f64) -> Option<(usize, Vec<(Home, Boat)>)> {
    if world.fleet.harbour.is_none() {
        boats_in(world, chunk_at(x, y)[0], chunk_at(x, y)[1]);
    }
    let mut best: Option<(f64, usize)> = None;
    if let Some(h) = &world.fleet.harbour {
        for i in 0..h.berths.len() {
            let b = &h.berths[i];
            let d = ((b.x - x) * (b.x - x) + (b.y - y) * (b.y - y)).sqrt();
            if d < if b.what == boats::AT_FERRY { large } else { small } && best.map_or(true, |o| d < o.0) && !asked.contains(&i) {
                best = Some((d, i));
            }
        }
    }
    let i = best?.1;
    let mut h = world.fleet.harbour.take()?;
    if h.boats[i].is_none() {
        h.boats[i] = Some(boats::boats_at(world, &h.berths[i]));
    }
    let there: Vec<Boat> = h.boats[i].clone().unwrap_or(Vec::new());
    world.fleet.harbour = Some(h);
    let mut out: Vec<(Home, Boat)> = Vec::new();
    for b in there.iter() {
        let c = chunk_at(b.x, b.y);
        if let Some(n) = boats_in(world, c[0], c[1]).iter().position(|o| o.x == b.x && o.y == b.y) {
            out.push((Home { kind: BOAT, cx: c[0], cy: c[1], n: n as u16 }, *b));
        }
    }
    Some((i, out))
}

// The seed's boats that are solid somewhere in a chunk, with the chunk each lies in and its number there: its own, and a ferry of the next one.
pub(crate) fn touching(world: &mut World, cx: i32, cy: i32) -> Vec<([i32; 2], u16, Boat)> {
    let mut out: Vec<([i32; 2], u16, Boat)> = Vec::new();
    for dy in -1..2 {
        for dx in -1..2 {
            let c = [cx + dx, cy + dy];
            let there = boats_in(world, c[0], c[1]);
            for n in 0..there.len() {
                if c == [cx, cy] || there[n].kind == FERRY && solid(&there[n]).iter().any(|o| o.0 == [cx, cy]) {
                    out.push((c, n as u16, there[n]));
                }
            }
        }
    }
    out
}

// Where the seed has a ferry, with the chunk she lies in and her number there.
pub(crate) fn ferry(world: &mut World) -> Option<([i32; 2], u16, Boat)> {
    let c = {
        let q = boats::ferry_berth(world)?;
        chunk_at(q.x, q.y)
    };
    let there = boats_in(world, c[0], c[1]);
    let n = there.iter().position(|b| b.kind == FERRY)?;
    Some((c, n as u16, there[n]))
}

// What is solid of a boat that lies, and the chunk whose list has it.
pub(crate) fn solid(b: &Boat) -> Vec<([i32; 2], Obstacle)> {
    boats::boxes(b).iter().map(|o| {
        let c = boats::box_chunk(b, o);
        ([c.0, c.1], *o)
    }).collect()
}

// A boat that lies at a place, by the ground and the water of the chunks there.
pub(crate) fn lying(world: &World, kind: u8, paint: u8, x: f64, y: f64, angle: f64) -> Boat {
    Boat { kind: kind, paint: paint, x: x, y: y, angle: angle, pose: boats::resting(world, kind, x, y, angle) }
}

// The same for who asks only where its boxes are: at height 0.
pub(crate) fn bare(kind: u8, paint: u8, x: f64, y: f64, angle: f64) -> Boat {
    Boat { kind: kind, paint: paint, x: x, y: y, angle: angle, pose: Pose { z: 0.0, pitch: 0.0, roll: 0.0 } }
}

// Is a place near enough to a boat to get in?
pub(crate) fn reaches(kind: u8, x: f64, y: f64, angle: f64, px: f64, py: f64) -> bool {
    boats::outline_distance(kind, x, y, angle, px, py) <= if kind == FERRY { boats::FERRY_REACH } else { boats::ENTER_RANGE }
}

pub fn places(kind: u8) -> u8 {
    if kind == ROW {
        2
    } else if kind == MOTOR {
        4
    } else {
        8
    }
}

// Where a place of a boat is: x ahead, y to starboard and the height of the seat (of the feet, for who stands) over the water, how far round from
// the way of the bow one looks, and whether one stands. The first is at the oars or the wheel (boatmodel::seat); a rower's passenger sits on the stern
// bench and faces him, a motor boat's sit beside the helm and on the bench behind; the ferry's stand at her rail and look out over it.
pub fn place_of(kind: u8, place: u8) -> ([f64; 3], f64, bool) {
    if place == 0 {
        let (at, aft) = boatmodel::seat(kind);
        return ([at[0] as f64, at[1] as f64, at[2] as f64], if aft { 2.0 * QUARTER } else { 0.0 }, false);
    }
    if kind == ROW {
        return ([-50.0, 0.0, 10.0], 0.0, false);
    }
    if kind == MOTOR {
        let at = match place {
            1 => [9.0, -13.0, 18.0],
            2 => [-75.0, 11.0, 17.0],
            _ => [-75.0, -11.0, 17.0],
        };
        return (at, 0.0, false);
    }
    const RAIL: [(f64, f64); 7] = [(200.0, 1.0), (200.0, -1.0), (90.0, 1.0), (-20.0, 1.0), (-130.0, 1.0), (-230.0, 1.0), (-230.0, -1.0)];
    let (x, side) = RAIL[(place as usize - 1).min(RAIL.len() - 1)];
    ([x, side * 86.0, hull(FERRY).floor as f64], side * QUARTER, true)
}

// Where the figure of a place is, for all that asks where a player is.
pub(crate) fn seat(world: &World, r: &BoatRide, place: u8) -> Feet {
    let s = state_of(r);
    let (at, turn, _) = place_of(r.kind, place);
    let p = boats::hull_point(s.x, s.y, s.angle, at[0], at[1]);
    let z = boats::level_at(world, r.kind, s.x, s.y, s.angle) + hull(r.kind).floor as f64;
    figure(p.0, p.1, z, s.angle + turn)
}

pub(crate) fn state_of(r: &BoatRide) -> BoatState {
    let mut b = ride::Boat::at(0.0, 0.0, 0.0, ROW);
    b.sit_as(r);
    b.state
}

pub(crate) fn begins(kind: u8, x: f64, y: f64, angle: f64) -> BoatRide {
    ride::Boat::at(x, y, angle, kind).ride()
}

// One step: the speed it ran into something at (0: nothing), and whether it lies still with nobody at the wheel. None: a state that is not sound.
pub(crate) fn sail(world: &World, r: &mut BoatRide, press: Option<&Press>, near: &mut Vec<Obstacle>) -> Option<(f64, bool)> {
    let was = state_of(r).speed();
    let mut body = ride::Boat::at(0.0, 0.0, 0.0, ROW);
    let p = match press {
        Some(p) => *p,
        None => Press { ahead: 128, aside: 128, held: 0, yaw: 0, pitch: 0 },
    };
    if !ride::sail(world, &mut body, r, &p, near) {
        return None;
    }
    let now = body.state.speed();
    let bump = if was >= HARD && now < 0.5 * was { was } else { 0.0 };
    if press.is_some() || now >= LET_GO {
        return Some((bump, false));
    }
    lets_go(r);
    Some((bump, true))
}

// It lies still.
fn lets_go(r: &mut BoatRide) {
    let none = 0.0f64.to_bits();
    r.vx = none;
    r.vy = none;
    r.rate = none;
    r.wheel = none;
    r.engine = none;
    r.stuck = none;
}

pub(crate) fn slow(r: &BoatRide) -> bool {
    state_of(r).speed() < boats::EXIT_SPEED
}

// Where one stands or swims who gets out: ashore if that is within a few steps, else on the ferry's deck while she lies, else in the water beside. None:
// too fast and not `forced` to, or there is no room anywhere.
pub(crate) fn beside(world: &World, r: &BoatRide, forced: bool, near: &mut Vec<Obstacle>) -> Option<Feet> {
    if !forced && !slow(r) {
        return None;
    }
    let s = state_of(r);
    if let Some(p) = boats::ashore(world, r.kind, &s, near) {
        return Some(stands_or_swims(world, p.0, p.1, s.angle));
    }
    if r.kind == FERRY {
        let p = boats::on_deck(&s);
        let deck = boats::level_at(world, FERRY, s.x, s.y, s.angle) + hull(FERRY).floor as f64;
        if let Some(z) = world.raft_surface(p.0, p.1, deck) {
            return Some(figure(p.0, p.1, z, s.angle));
        }
    }
    boats::overboard(world, r.kind, &s, near).map(|p| stands_or_swims(world, p.0, p.1, s.angle))
}

// A figure at (x, y) on the ground or in the water, as Character::ground would have it.
pub(crate) fn stands_or_swims(world: &World, x: f64, y: f64, angle: f64) -> Feet {
    let mut f = standing(world, x, y, angle);
    let depth = f64::from_bits(f.depth);
    if world.sea && depth > SWIM_IN {
        f.state |= walker::SWIMS;
        f.z = f64::from_bits(f.z).max(world.water(x, y) - SWIM_DEPTH).to_bits();
    } else if world.sea && depth > 2.0 {
        f.state |= walker::WADES;
    }
    f
}

// What others are told of a boat's parts, in the places of Rolled that a car has for its nose and its lean: where in the stroke the oars are and
// how hard the engine or the hands work, -1 to 1 for a quarter turn either way. (How it lies on the water everybody works out for himself.)
pub(crate) fn told(r: &BoatRide) -> (f64, f64, f64) {
    let s = state_of(r);
    (s.stroke, s.engine.max(-1.0).min(1.0) * QUARTER, s.wheel)
}

// The oars' place in the stroke and the engine again, of the angles `told` gave.
pub fn parts(stroke: f32, engine: f32) -> (f32, f64) {
    let turn = 4.0 * QUARTER as f32;
    (if stroke < 0.0 { stroke + turn } else { stroke }, engine as f64 / QUARTER)
}
