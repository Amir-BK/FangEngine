// World::sight_blocked against real houses: through their doorways and windows it is free, through their walls and floors it is
// stopped, and a disc pushed by the walker's own collision agrees about where the walls are. Also a closed house and a tree.

use fang::host::Input;
use worldlib::game::Game;
use worldlib::housewalk::{to_world, Cut, HouseWalk};
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_TRUNK};
use worldlib::world::World;

use crate::harness::{Check, DT};

const HOUSES: usize = 24; // at most so many open houses are looked at

// A point of the house's frame, `u` along the wall of a hole and `v` across it, in the world.
fn at(h: &HouseWalk, c: &Cut, u: f64, v: f64, z: f64) -> [f64; 3] {
    let (a, f) = if c.along_i { (u, v) } else { (v, u) };
    let (x, y) = to_world(&h.spec, a, f);
    [x, y, z]
}

// Is there a hole of this wall face at u (with a little to spare)?
fn holed(h: &HouseWalk, c: &Cut, u: f64) -> bool {
    for n in 0..h.cuts.len() {
        let o = h.cuts[n];
        if o.floor == c.floor && o.side == c.side && u > o.lo - 14.0 && u < o.hi + 14.0 {
            return true;
        }
    }
    false
}

pub struct Tally {
    pub doors: u32,
    pub doors_free: u32,
    pub windows: u32,
    pub windows_free: u32,
    pub walls: u32,
    pub walls_blocked: u32,
    pub walls_solid: u32, // and the walker's collision pushes out of the same spot
    pub over: u32,
    pub over_blocked: u32,
    pub floors: u32,
    pub floors_blocked: u32,
}

fn check_house(world: &World, h: &HouseWalk, t: &mut Tally, scratch: &mut Vec<Obstacle>) {
    for n in 0..h.cuts.len() {
        let c = h.cuts[n];
        if c.floor != 0 || c.side < 0 {
            continue;
        }
        // the outer face of its wall, and which way is out
        let (face, out) = if c.side == 0 || c.side == 2 { (c.t0, -1.0) } else { (c.t1, 1.0) };
        let mid = (c.lo + c.hi) * 0.5;
        let z = (c.z0 + c.z1) * 0.5;
        let outside = at(h, &c, mid, face + out * 24.0, z);
        let inside = at(h, &c, mid, face - out * 24.0, z);
        let free = world.sight_blocked(outside, inside, scratch).is_none() && world.sight_blocked(inside, outside, scratch).is_none();
        if c.door {
            t.doors += 1;
            if free {
                t.doors_free += 1;
            }
        } else {
            t.windows += 1;
            if free {
                t.windows_free += 1;
            }
            // over the window and under it: wall
            t.over += 1;
            let high = c.z1 + 2.0;
            let low = c.z0 - 2.0;
            let a = world.sight_blocked(at(h, &c, mid, face + out * 24.0, high), at(h, &c, mid, face - out * 24.0, high), scratch);
            let b = world.sight_blocked(at(h, &c, mid, face + out * 24.0, low), at(h, &c, mid, face - out * 24.0, low), scratch);
            if a.is_some() && b.is_some() {
                t.over_blocked += 1;
            }
        }
        // the same wall where it has no hole
        let beside = if holed(h, &c, c.lo - 30.0) { c.hi + 30.0 } else { c.lo - 30.0 };
        let end = if c.along_i { (h.a0 + 24.0, h.a1 - 24.0) } else { (h.f0 + 24.0, h.f1 - 24.0) };
        if holed(h, &c, beside) || beside < end.0 || beside > end.1 {
            continue;
        }
        let zw = h.floor_z(0) + 45.0;
        let p = at(h, &c, beside, face + out * 24.0, zw);
        let q = at(h, &c, beside, face - out * 24.0, zw);
        t.walls += 1;
        match world.sight_blocked(p, q, scratch) {
            Some(share) => {
                // stopped where the wall's face is: 24 of the 48 units on
                if (share - 0.5).abs() < 0.05 {
                    t.walls_blocked += 1;
                }
            }
            None => {}
        }
        let mid_wall = at(h, &c, beside, face - out * 6.0, h.floor_z(0));
        let (mut x, mut y) = (mid_wall[0], mid_wall[1]);
        if world.collide_circle(&mut x, &mut y, 4.0, h.floor_z(0), scratch) {
            t.walls_solid += 1;
        }
    }
    if h.storeys > 1 {
        // from the ground floor to the one above, through the ceiling, near a corner (not up the stair)
        let (x, y) = to_world(&h.spec, h.a0 + 20.0, h.f0 + 20.0);
        t.floors += 1;
        if world.sight_blocked([x, y, h.floor_z(0) + 30.0], [x, y, h.floor_z(1) + 30.0], scratch).is_some() {
            t.floors_blocked += 1;
        }
    }
}

// A line through a house that cannot be walked into, and one past a trunk and through it.
fn check_outdoors(c: &mut Check, world: &World, scratch: &mut Vec<Obstacle>) {
    let mut closed = false;
    let mut trunk = false;
    let mut tried_closed = 0;
    let mut tried_trunk = 0;
    for i in 0..world.slots.len() {
        let chunk = &world.slots[i];
        if !chunk.live {
            continue;
        }
        for k in 0..chunk.obs.len() {
            let o = chunk.obs[k];
            if o.kind == KIND_BOX && o.house && tried_closed < 1 && !world.opened(&o) {
                tried_closed += 1;
                let z = o.z0 + 40.0;
                let p = [o.x - o.ux * (o.hu + 30.0), o.y - o.uy * (o.hu + 30.0), z];
                let q = [o.x + o.ux * (o.hu + 30.0), o.y + o.uy * (o.hu + 30.0), z];
                let high = o.top + o.rise + 20.0;
                closed = world.sight_blocked(p, q, scratch).is_some() && world.sight_blocked([p[0], p[1], high], [q[0], q[1], high], scratch).is_none();
            }
            if o.kind == KIND_TRUNK && tried_trunk < 1 {
                tried_trunk += 1;
                let z = o.z0 + 30.0;
                let through = world.sight_blocked([o.x - o.hu - 20.0, o.y, z], [o.x + o.hu + 20.0, o.y, z], scratch).is_some();
                let beside = world.sight_blocked([o.x - 5.0, o.y + o.hu + 4.0, z], [o.x + 5.0, o.y + o.hu + 4.0, z], scratch).is_none();
                trunk = through && beside;
            }
        }
    }
    c.line(closed, "a closed house stops a line through it, not one over its roof");
    c.line(trunk, "a trunk stops a line through it, not one beside it");
}

pub fn run(c: &mut Check) {
    let mut g = Game::with_options(6, true, true, false);
    g.enable_houses();
    for _f in 0..900 {
        g.update(&Input::idle(DT));
    }
    let world = &g.world;
    let mut t = Tally { doors: 0, doors_free: 0, windows: 0, windows_free: 0, walls: 0, walls_blocked: 0, walls_solid: 0, over: 0, over_blocked: 0, floors: 0, floors_blocked: 0 };
    let mut scratch: Vec<Obstacle> = Vec::new();
    let mut houses = 0;
    for i in 0..world.slots.len() {
        let chunk = &world.slots[i];
        if !chunk.live {
            continue;
        }
        for k in 0..chunk.open.len() {
            if houses < HOUSES {
                houses += 1;
                check_house(world, &chunk.open[k], &mut t, &mut scratch);
            }
        }
    }
    println!("      {} open houses: doors {}/{} free, windows {}/{} free, walls {}/{} stop ({} solid to a walker), over and under windows {}/{}, floors {}/{}", houses, t.doors_free, t.doors, t.windows_free, t.windows, t.walls_blocked, t.walls, t.walls_solid, t.over_blocked, t.over, t.floors_blocked, t.floors);
    c.line(t.doors > 4 && t.doors_free == t.doors, "through every outer door a line is free");
    c.line(t.windows > 10 && t.windows_free == t.windows, "through every window a line is free");
    c.line(t.walls > 10 && t.walls_blocked == t.walls && t.walls_solid == t.walls, "a wall stops it at its face, where a walker is pushed out");
    c.line(t.over > 10 && t.over_blocked == t.over, "over and under a window the wall stops it");
    c.line(t.floors > 0 && t.floors_blocked == t.floors, "a floor stops it");
    check_outdoors(c, world, &mut scratch);
}
