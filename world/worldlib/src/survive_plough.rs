// survive_plough - an aircraft that has struck something goes on through it (rules: survival::plough): pieces of the walls of open houses, roofs, trees, lamps
// and fences give way to its body, and to its wings what they can break before they are torn off; what holds stops it. It slides on, lies where it came to
// rest, and falls on when that is gone. When it goes up is flight.rs' business (wreck_to_blow), and what that does the blast's. Ours, not ZombieGame's.

use fang::math::{Quat, Vec3};
use survival::blast;
use survival::breaking;
use survival::building::{self, SIDE};
use survival::plough::{self, Hull};
use survival::timber;

use crate::breakwall::{self, WallHit};
use crate::flight::{Flight, Ploughs, GU};
use crate::housechange;
use crate::housewalk::{to_world, Cut};
use crate::obstacle::{Obstacle, KIND_BLOCK, KIND_CAR, KIND_LOG, KIND_ROCK, KIND_TRUNK};
use crate::roofs::{self, RoofHole};
use crate::survive::{EventKind, Survival};
use crate::survive_harm::{By, Harmed};
use crate::town;
use crate::world::World;

const REACH: f64 = 420.0; // game units round it in which something can be in its way
const ALL: f64 = 1000.0; // of its strength taken off what gives way: all of it
const AGAIN: f64 = 4.0; // metres between two holes in roofs
const STEP: f64 = 28.0; // game units: a floor so little above its belly it comes to lie on
const LOFT: f64 = 6.0; // under the eaves this counts as in the roof

// Where it is: a point of the world (game units) in its own frame, metres.
struct Frame {
    pos: Vec3,
    back: Quat,
    origin: (f64, f64),
}

impl Frame {
    fn inside(&self, p: [f64; 3]) -> [f64; 3] {
        let d = Vec3::new((p[0] / GU - self.origin.0) as f32 - self.pos.x, (p[2] / GU) as f32 - self.pos.y, (p[1] / GU - self.origin.1) as f32 - self.pos.z);
        let q = self.back.rotate(d);
        [q.x as f64, q.y as f64, q.z as f64]
    }
}

fn holds(h: &Hull, p: [f64; 3], grow: f64) -> bool {
    (0..3).all(|k| p[k] > h.lo[k] - grow && p[k] < h.hi[k] + grow)
}

// Which part of it meets something at these points: its body before a wing. (A wing that is gone meets nothing.)
fn meets(rotor: bool, p: &Ploughs, at: &[[f64; 3]], grow: f64) -> Option<Hull> {
    plough::hulls(rotor).iter().find(|h| (h.wing == 0 || p.wings[h.wing - 1] < plough::WING_BEARS) && at.iter().any(|q| holds(h, *q, grow))).copied()
}

impl Survival {
    pub(crate) fn plough_step(&mut self, world: &mut World, f: &mut Flight, dt: f64) {
        for rotor in [false, true] {
            if let Some(mut p) = f.ploughs[rotor as usize] {
                let (plane, origin) = f.craft(rotor);
                if !plane.crashed() {
                    // (there is a new one)
                    f.ploughs[rotor as usize] = None;
                    continue;
                }
                let (mut pos, mut att) = (plane.pos, plane.att);
                self.ploughs(world, rotor, &mut p, &mut pos, &mut att, origin, dt);
                plane.lay(pos, att);
                f.ploughs[rotor as usize] = Some(p);
            }
        }
    }

    fn ploughs(&mut self, world: &mut World, rotor: bool, p: &mut Ploughs, pos: &mut Vec3, att: &mut Quat, origin: (f64, f64), dt: f64) {
        p.age += dt;
        let at = |pos: &Vec3| [(origin.0 + pos.x as f64) * GU, (origin.1 + pos.z as f64) * GU, pos.y as f64 * GU];
        let belly = plough::BELLY[rotor as usize];
        let mut speed = (p.vel[0] * p.vel[0] + p.vel[1] * p.vel[1]).sqrt();
        if !p.lies {
            let way = if speed > 0.01 { (p.vel[0] / speed, p.vel[1] / speed) } else { (0.0, 0.0) };
            let frame = Frame { pos: *pos + Vec3::new(p.vel[0] as f32, p.vel[2] as f32, p.vel[1] as f32) * (dt as f32), back: att.conjugate(), origin: origin };
            let all = (speed * speed + p.vel[2] * p.vel[2]).sqrt();
            let left = self.breaks_through(world, rotor, p, &frame, at(&frame.pos), way, all);
            let k = if all > 0.01 { left / all } else { 0.0 };
            // (what stops it does not hold it up: it falls)
            p.vel[0] *= k;
            p.vel[1] *= k;
            speed *= k;
        }
        p.vel[2] -= plough::GRAVITY * dt;
        *pos = *pos + Vec3::new(p.vel[0] as f32, p.vel[2] as f32, p.vel[1] as f32) * (dt as f32);
        p.went += speed * dt;
        let (floor, indoors) = lies_on(world, at(pos), belly);
        let rest = floor / GU + belly;
        let down = pos.y as f64 <= rest;
        if down {
            pos.y = rest as f32;
            if p.vel[2] < -plough::FALLS && p.hard.is_none() {
                p.hard = Some(p.went - plough::GOES_UP[0]);
            }
            p.vel[2] = p.vel[2].max(0.0);
        }
        let slows = (if down { plough::SLIDES } else { 0.0 }) + if indoors { plough::INDOORS } else { 0.0 };
        let next = (speed - slows * dt).max(0.0);
        let k = if speed > 0.01 { next / speed } else { 0.0 };
        p.vel[0] *= k;
        p.vel[1] *= k;
        if !p.lies {
            let turn = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), -(p.turns * dt) as f32);
            *att = turn.mul(*att).normalized();
            p.turns *= 1.0 - (1.5 * dt).min(1.0);
            if down {
                // it comes to lie flat, a little on its broken wing
                let ahead = att.rotate(Vec3::new(0.0, 0.0, -1.0));
                let flat = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), fang::math::atan2(-ahead.x, -ahead.z)).mul(Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), -0.05));
                *att = att.nlerp(flat, (4.0 * dt).min(1.0) as f32);
            }
            // (what still holds it by a wing or the nose lets go of it in the end)
            p.lies = next < plough::STOPS && (down || p.age > plough::GOES_UP[1]);
        }
        if p.lies {
            p.vel[0] = 0.0;
            p.vel[1] = 0.0;
        }
    }

    // What is in its way there gives way or holds it. The speed that is left.
    fn breaks_through(&mut self, world: &mut World, rotor: bool, p: &mut Ploughs, frame: &Frame, at: [f64; 3], way: (f64, f64), speed: f64) -> f64 {
        let blow = plough::blow(rotor, speed);
        let mut borne = 0.0; // by its body, in rounds
        let mut stops = false;
        let mut into_wall = false;
        let mut goes: Vec<(WallHit, f64)> = Vec::new();
        let mut houses: Vec<(usize, usize)> = Vec::new();
        world.open_houses_near(at[0], at[1], REACH, &mut houses);
        let mut met = |hull: &Hull, bears: f64, p: &mut Ploughs| -> f64 {
            let part = blow * hull.share / bears.max(0.01);
            if hull.wing > 0 {
                p.wings[hull.wing - 1] += if part >= 1.0 { bears } else { plough::WING_BEARS };
                p.turns += (if hull.wing == 1 { -0.10 } else { 0.10 }) * (bears / 45.0).min(1.0);
            } else if part >= 1.0 {
                borne += bears;
            } else {
                stops = true;
            }
            if part >= 1.0 { ALL } else { part }
        };
        for (slot, house) in houses.iter() {
            let h = &world.slots[*slot].open[*house];
            for i in 0..h.walls.len() {
                let stuff = match h.wall_stuff(i) {
                    Some(s) => s,
                    None => continue,
                };
                // (most walls are nowhere near)
                let b = h.walls[i].b;
                let mid = to_world(&h.spec, (b.a0 + b.a1) * 0.5, (b.f0 + b.f1) * 0.5);
                let far = 320.0 + ((b.a1 - b.a0).abs() + (b.f1 - b.f0).abs()) * 0.5;
                if (mid.0 - at[0]).abs() > far || (mid.1 - at[1]).abs() > far || b.z0 > at[2] + 200.0 || b.z1 < at[2] - 200.0 {
                    continue;
                }
                for (cut, window) in h.wall_columns(i).iter().flatten() {
                    let points = corners(cut);
                    let mut own = [[0.0; 3]; 5];
                    for n in 0..5 {
                        let (x, y) = to_world(&h.spec, points[n][0], points[n][1]);
                        own[n] = frame.inside([x, y, points[n][2]]);
                    }
                    if let Some(hull) = meets(rotor, p, &own, 0.15) {
                        let stuff = if *window { breaking::WINDOW } else { stuff };
                        let hit = WallHit { t: 0.0, slot: *slot, house: *house, cut: *cut, stuff: stuff };
                        if !world.wall_gone(&hit) {
                            into_wall = into_wall || hull.wing == 0;
                            goes.push((hit, met(&hull, plough::bears(stuff), p)));
                        }
                    }
                }
            }
        }
        // houses of one's own
        let mut built: Vec<([f64; 3], f64)> = Vec::new();
        for b in world.blocks.list.iter() {
            if !b.framed() || (b.x - at[0]).abs() > REACH || (b.y - at[1]).abs() > REACH {
                continue;
            }
            let half = SIDE * 0.4;
            let (low, high) = (b.z + (b.top() - b.z) * 0.1, b.z + (b.top() - b.z) * 0.9);
            let v = (b.half() - 2.0).max(0.0) * 0.8;
            let mut own = [[0.0; 3]; 9];
            for n in 0..8 {
                let (x, y) = b.world(if n & 1 == 0 { -half } else { half }, if n & 2 == 0 { -v } else { v });
                own[n] = frame.inside([x, y, if n & 4 == 0 { low } else { high }]);
            }
            own[8] = frame.inside([b.x, b.y, (low + high) * 0.5]);
            if let Some(hull) = meets(rotor, p, &own, 0.15) {
                let d = building::def(b.kind);
                into_wall = into_wall || hull.wing == 0 && b.half() < half;
                built.push(([b.x, b.y, b.z], met(&hull, blast::strength(d.stuff) * d.size, p)));
            }
        }
        // roofs, and what cannot be broken of houses
        let mut near: Vec<Obstacle> = Vec::new();
        world.obstacles_near(at[0], at[1], REACH, &mut near);
        let body = plough::hulls(rotor)[0];
        let nose = {
            let q = frame.back.conjugate().rotate(Vec3::new(0.0, 0.0, body.lo[2] as f32 * 0.6));
            [at[0] + q.x as f64 * GU, at[1] + q.z as f64 * GU, at[2] + q.y as f64 * GU]
        };
        let mut roof = None;
        let mut things: Vec<(Obstacle, u8, f64)> = Vec::new();
        let mut trees: Vec<(Obstacle, f64)> = Vec::new();
        for o in near.iter() {
            // (a house whose walls break is seen to above; one that is not open, too far from the player, or cannot be broken holds it)
            let opens = |(slot, house): &(usize, usize)| {
                let s = &world.slots[*slot].open[*house].spec;
                breakwall::outer_stuff(s).is_some() && housechange::over(s, o.x, o.y, 0.0)
            };
            // (what stands of a house of one's own is seen to above, whole)
            if o.kind == KIND_BLOCK && world.blocks.list.iter().any(|b| b.framed() && b.has(o.x, o.y) && o.z0 >= b.box_of().z0 - 0.01 && o.top <= b.top() + 0.01) {
                continue;
            }
            if o.rooftop || (o.house && houses.iter().any(opens)) {
                continue;
            }
            let high = (o.top.max(o.crown_top.min(o.top + 200.0)), o.z0);
            let z = at[2].max(high.1).min(high.0);
            // (its nearest point to the middle, and to the nose)
            let mut own: Vec<[f64; 3]> = Vec::new();
            for q in [at, nose] {
                let (x, y) = nearest(o, q[0], q[1]);
                own.push(frame.inside([x, y, z]));
            }
            own.push(frame.inside([o.x, o.y, z]));
            if o.kind == KIND_LOG || high.0 < at[2] - 1.6 * GU {
                continue;
            }
            let hull = match meets(rotor, p, &own, if o.is_box() { 0.1 } else { o.hu / GU }) {
                Some(h) => h,
                None => continue,
            };
            if o.kind == KIND_CAR {
                self.blasts.cars.push((o.x, o.y, 1.0, 0));
                met(&hull, 60.0, p);
                continue;
            }
            match if o.house { None } else { breakwall::stuff_of(o) } {
                Some((stuff, size)) if o.kind != KIND_ROCK => {
                    let post = stuff == breaking::LAMP;
                    let bears = if o.kind == KIND_TRUNK { 8.0 * size } else { plough::bears(stuff).min(16.0) };
                    if met(&hull, bears, p) >= ALL {
                        if post || o.kind == KIND_TRUNK {
                            let off = (o.x - at[0]) * -way.1 + (o.y - at[1]) * way.0;
                            trees.push((*o, (off / 40.0).max(-1.0).min(1.0)));
                        } else {
                            things.push((*o, stuff, size));
                        }
                    }
                }
                // rock, a hangar, a rail: it ends there
                _ => {
                    met(&hull, 1.0e9, p);
                }
            }
        }
        for (slot, house) in houses.iter() {
            let h = &world.slots[*slot].open[*house];
            if !housechange::over(&h.spec, nose[0], nose[1], 0.0) || nose[2] + 1.2 * GU < h.top() - LOFT {
                continue;
            }
            let tiles = town::house_obstacle(&h.spec).roof_at(nose[0], nose[1]);
            if nose[2] - 1.1 * GU > tiles || p.went - p.holed < AGAIN || world.doors.roof_hole(&h.spec, nose[0], nose[1]).is_some() {
                continue;
            }
            let bears = if h.spec.pitched { timber::ROOF_TILED } else { timber::ROOF_FLAT };
            if !roofs::may_open(&h.spec) || blow < bears {
                stops = true;
            } else {
                borne += bears;
                roof = Some((h.spec, tiles));
            }
        }
        if p.hard.is_none() && (stops || into_wall || roof.is_some()) {
            p.hard = Some(p.went);
        }
        if !goes.is_empty() {
            self.harm(world, Harmed::Walls(goes, way), 1.0, By::Blast);
        }
        for (place, part) in built.iter() {
            // (one may have come down with another)
            if let Some(i) = world.blocks.list.iter().position(|b| b.x == place[0] && b.y == place[1] && b.z == place[2]) {
                self.harm(world, Harmed::Block(i), *part, By::Blast);
            }
        }
        world.begin_edits();
        if !things.is_empty() {
            self.harm(world, Harmed::Things(things, way), ALL, By::Blast);
        }
        for (o, off) in trees.iter() {
            if world.knock_down(o, way, *off, (speed * GU).min(700.0), (at[0], at[1])) {
                self.event(EventKind::Breaks, o.x, o.y, at[2], breaking::TREE as f64);
            }
        }
        world.flush_edits();
        if let Some((spec, z)) = roof {
            p.holed = p.went;
            if world.open_roof(&spec, RoofHole::new(&spec, nose[0], nose[1], way.0, way.1, if rotor { 70.0 } else { 120.0 }, if rotor { 45.0 } else { 62.0 })) {
                self.event(EventKind::Breaks, nose[0], nose[1], z, breaking::JOINERY as f64);
                self.debris.burst([nose[0], nose[1], z], way, 8, 40.0, breaking::JOINERY);
                self.logs_come_down(world, &spec);
            }
        }
        if stops { 0.0 } else { plough::after(rotor, speed, borne) }
    }
}

// The middle of a piece of a wall and four points about it, in the house's frame.
fn corners(c: &Cut) -> [[f64; 3]; 5] {
    let (u, t, z) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5, (c.z0 + c.z1) * 0.5);
    let (hu, hz) = ((c.hi - c.lo) * 0.4, (c.z1 - c.z0) * 0.4);
    let p = |du: f64, dz: f64| if c.along_i { [u + du, t, z + dz] } else { [t, u + du, z + dz] };
    [p(0.0, 0.0), p(-hu, -hz), p(hu, -hz), p(-hu, hz), p(hu, hz)]
}

fn nearest(o: &Obstacle, x: f64, y: f64) -> (f64, f64) {
    if !o.is_box() {
        return (o.x, o.y);
    }
    let (dx, dy) = (x - o.x, y - o.y);
    let u = (dx * o.ux + dy * o.uy).max(-o.hu).min(o.hu);
    let v = (dy * o.ux - dx * o.uy).max(-o.hv).min(o.hv);
    (o.x + u * o.ux - v * o.uy, o.y + u * o.uy + v * o.ux)
}

// The height of what a wreck lies on at `at`, its belly `belly` metres under it: the ground, the water, a floor of a house, or a roof that is whole there.
// And whether it is in a house.
fn lies_on(world: &World, at: [f64; 3], belly: f64) -> (f64, bool) {
    let mut floor = world.footing(at[0], at[1]).max(world.water(at[0], at[1]));
    let under = at[2] - belly * GU + STEP;
    let mut indoors = false;
    let mut houses: Vec<(usize, usize)> = Vec::new();
    world.open_houses_near(at[0], at[1], 10.0, &mut houses);
    for (slot, house) in houses.iter() {
        let h = &world.slots[*slot].open[*house];
        if !housechange::over(&h.spec, at[0], at[1], 0.0) {
            continue;
        }
        let tiles = town::house_obstacle(&h.spec).roof_at(at[0], at[1]);
        if under > tiles && world.doors.roof_hole(&h.spec, at[0], at[1]).is_none() {
            floor = floor.max(tiles);
            continue;
        }
        indoors = at[2] < tiles;
        for k in 0..h.storeys {
            if h.floor_z(k) < under {
                floor = floor.max(h.floor_z(k));
            }
        }
    }
    (floor, indoors)
}
