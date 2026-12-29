// collide - the world's collision queries over the obstacles the chunks keep (obstacle.rs): a walker (character, zombie) pushed out of
// buildings, trunks and rocks so that it slides along them, and a sphere swept along a segment against the obstacles and the terrain
// (for the aeroplane of the next slice). Nothing here allocates per query: the caller passes the scratch vector.

use crate::obstacle::{Obstacle, KIND_BLOCK, KIND_BOX, KIND_CAR, KIND_ROCK, KIND_STAND, KIND_TRUNK, RIDGE_U, RIDGE_V};
use crate::housewalk::STEP_UP;
use crate::world::World;

pub const HIT_TERRAIN: u8 = 255; // `kind` of a hit on the ground or the water; else the obstacle's kind (obstacle::KIND_*)

// Where a swept sphere first touched something: the fraction t of the segment (0 at p0, 1 at p1), the centre there, and the outward
// direction (unit) of the surface it touched.
#[derive(Clone, Copy)]
pub struct Hit {
    pub t: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub nx: f64,
    pub ny: f64,
    pub nz: f64,
    pub kind: u8,
}

// How far below an obstacle's own bottom it still stops a line of sight: on a slope the walls go on into the ground.
const SIGHT_UNDER: f64 = 40.0;
pub const CHASE_MIN: f64 = 0.25;
pub const CHASE_ROOM: f64 = 24.0; // game units beside the camera of a car or a boat, at its full distance
const SIGHT_HOUSE_SPAN: f64 = 1000.0; // as world.rs: nothing of a house is farther than this from the chunk that draws it

// Keeps the part of the stretch [t0, t1] where g0 + t * g1 <= 0; false when nothing is left.
fn clip(t0: &mut f64, t1: &mut f64, g0: f64, g1: f64) -> bool {
    if g1.abs() < 1.0e-12 {
        return g0 <= 0.0;
    }
    let t = -g0 / g1;
    if g1 > 0.0 {
        *t1 = t1.min(t);
    } else {
        *t0 = t0.max(t);
    }
    *t0 < *t1
}

// Where the line from p along d (the whole way: p + d) first is inside a building, a car, a trunk or a rock; 2.0 if it never is.
// `roof_only`: of an open house only what is above its walls counts (the walls are asked of the house itself).
pub(crate) fn sight_enter(o: &Obstacle, p: [f64; 3], d: [f64; 3], roof_only: bool) -> f64 {
    sight_span(o, p, d, roof_only).0
}

// And where it comes out of it again. (2.0, 2.0: it does not meet it.)
fn sight_span(o: &Obstacle, p: [f64; 3], d: [f64; 3], roof_only: bool) -> (f64, f64) {
    const NOT: (f64, f64) = (2.0, 2.0);
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    let dx = p[0] - o.x;
    let dy = p[1] - o.y;
    // (what is only overhead has nothing under it: a station's canopy)
    let bottom = if roof_only { o.top - 1.0 } else if o.rooftop { o.z0 } else { o.z0 - SIGHT_UNDER };
    if !clip(&mut t0, &mut t1, bottom - p[2], -d[2]) {
        return NOT;
    }
    if o.is_box() {
        let lu = dx * o.ux + dy * o.uy;
        let lv = -dx * o.uy + dy * o.ux;
        let du = d[0] * o.ux + d[1] * o.uy;
        let dv = -d[0] * o.uy + d[1] * o.ux;
        let inside = clip(&mut t0, &mut t1, lu - o.hu, du) && clip(&mut t0, &mut t1, -lu - o.hu, -du) && clip(&mut t0, &mut t1, lv - o.hv, dv) && clip(&mut t0, &mut t1, -lv - o.hv, -dv);
        if !inside {
            return NOT;
        }
        // under the roof: a pitched one is two planes falling away from the ridge
        let (k, dk) = if o.ridge == RIDGE_U {
            (o.rise * lv / o.hv.max(1.0), o.rise * dv / o.hv.max(1.0))
        } else if o.ridge == RIDGE_V {
            (o.rise * lu / o.hu.max(1.0), o.rise * du / o.hu.max(1.0))
        } else {
            (0.0, 0.0)
        };
        let over = p[2] - o.top - o.rise;
        if !clip(&mut t0, &mut t1, over + k, d[2] + dk) || !clip(&mut t0, &mut t1, over - k, d[2] - dk) {
            return NOT;
        }
        return (t0, t1);
    }
    // a trunk or a rock: a standing cylinder
    if !clip(&mut t0, &mut t1, p[2] - o.top, d[2]) {
        return NOT;
    }
    let a = d[0] * d[0] + d[1] * d[1];
    let b = dx * d[0] + dy * d[1];
    let c = dx * dx + dy * dy - o.hu * o.hu;
    if a < 1.0e-12 {
        return if c <= 0.0 { (t0, t1) } else { NOT };
    }
    let disc = b * b - a * c;
    if disc <= 0.0 {
        return NOT;
    }
    let root = disc.sqrt();
    t0 = t0.max((-b - root) / a);
    t1 = t1.min((-b + root) / a);
    if t0 < t1 {
        (t0, t1)
    } else {
        NOT
    }
}

impl World {
    // The obstacles of the loaded chunks that can touch a disc of radius r at (x, y) (plus a margin for crowns and big rocks that
    // reach over a chunk border), copied into `out` (which is emptied first).
    pub fn obstacles_near(&self, x: f64, y: f64, r: f64, out: &mut Vec<Obstacle>) {
        self.standing_near(x, y, r, out);
        if self.logs.any() {
            self.logs.obstacles(self, x, y, r, out);
        }
    }

    // The same without the felled trees, which walkers ask themselves (logwalk.rs).
    pub(crate) fn standing_near(&self, x: f64, y: f64, r: f64, out: &mut Vec<Obstacle>) {
        out.clear();
        let m = r + 130.0;
        let cx0 = ((x - m) / 1000.0).floor() as i32;
        let cx1 = ((x + m) / 1000.0).floor() as i32;
        let cy0 = ((y - m) / 1000.0).floor() as i32;
        let cy1 = ((y + m) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                if let Some(i) = self.get(cx, cy) {
                    let list = &self.slots[i].obs;
                    for k in 0..list.len() {
                        let o = &list[k];
                        let dx = o.x - x;
                        let dy = o.y - y;
                        let reach = o.reach() + r;
                        if dx * dx + dy * dy <= reach * reach {
                            out.push(*o);
                        }
                    }
                }
            }
        }
        self.blocks.obstacles(x, y, r, out);
    }

    // Pushes a walker (a disc of radius r at (x, y), feet at height z) out of the buildings, trunks and rocks it overlaps, so that
    // it slides along them. Three passes settle a corner. True if it moved.
    // On an island the sea stops him too, where it gets deep (collide_solid: without that, for who can swim).
    pub fn collide_circle(&self, x: &mut f64, y: &mut f64, r: f64, z: f64, scratch: &mut Vec<Obstacle>) -> bool {
        let mut hit = self.collide_solid(x, y, r, z, scratch);
        if self.seed.island > 0 {
            let over = worldgen::island::sea_depth(&self.seed, *x, *y) + r - worldgen::island::DEEP_STOP;
            // (not who stands on a jetty: deck.rs)
            if over > 0.0 && self.base(*x, *y).1 <= 0.0 && self.raft_surface(*x, *y, z).is_none() {
                let mut left = over;
                for _step in 0..40 {
                    let g = worldgen::island::inland(&self.seed, *x, *y);
                    *x += g.0 * left;
                    *y += g.1 * left;
                    left = worldgen::island::sea_depth(&self.seed, *x, *y) + r - worldgen::island::DEEP_STOP;
                    if left <= 0.0 {
                        break;
                    }
                }
                hit = true;
            }
        }
        hit
    }

    pub fn collide_solid(&self, x: &mut f64, y: &mut f64, r: f64, z: f64, scratch: &mut Vec<Obstacle>) -> bool {
        self.standing_near(*x, *y, r + 6.0, scratch);
        if self.under(*x, *y, z) {
            scratch.clear(); // what stands on the hill over the bunker
        }
        if self.houses {
            // an open house is its walls, not its box; but for who is over them it is its roof, up to a step under him
            let mut keep = 0;
            for k in 0..scratch.len() {
                if !self.opened(&scratch[k]) || z + STEP_UP >= scratch[k].top {
                    scratch[keep] = scratch[k];
                    keep += 1;
                }
            }
            scratch.truncate(keep);
        }
        if self.blocks.any() {
            // (what the player built is stood on too: it says itself whom it stops)
            scratch.retain(|o| o.kind != KIND_BLOCK);
        }
        let mut hit = false;
        for _pass in 0..3 {
            let mut moved = false;
            for k in 0..scratch.len() {
                let o = &scratch[k];
                if !o.blocks_at(z) || (self.houses && z + STEP_UP >= self.roof_top(o, *x, *y) && self.opened(o)) {
                    continue;
                }
                if scratch[k].push_out(x, y, r) {
                    moved = true;
                }
            }
            if self.houses && self.push_houses(x, y, r, z) {
                moved = true;
            }
            if self.blocks.push(x, y, r, z) {
                moved = true;
            }
            if self.logs.any() && !self.under(*x, *y, z) && self.logs.push(self, x, y, r, z) {
                moved = true;
            }
            if !moved {
                break;
            }
            hit = true;
        }
        hit
    }

    // Is the line from a to b (game units: x, y, height) stopped on the way? The answer is how far it gets, as a fraction of the way
    // (0 at a, 1 at b), or None if it is free. Stopped by: closed houses and hangars (walls and roof), the walls, floors and roofs of
    // open houses (their doorways and window holes let it through), tree trunks (not the crowns), the trunks of felled ones, rocks,
    // standing cars and a petrol station's canopy, posts and pumps. Not by
    // the ground, fences and hedges, the windsock pole, furniture, or anything that moves. Only loaded chunks count. `scratch` is
    // working space.
    // The roof of an opened house, which may have holes: a line goes in and out through them.
    fn sight_roof(&self, o: &Obstacle, a: [f64; 3], d: [f64; 3]) -> f64 {
        let (t0, t1) = sight_span(o, a, d, true);
        if t0 > 1.0 || self.holed(o, a[0] + d[0] * t0, a[1] + d[1] * t0).is_none() {
            return t0;
        }
        if t1 >= 1.0 || self.holed(o, a[0] + d[0] * t1, a[1] + d[1] * t1).is_some() { 2.0 } else { t1 }
    }

    pub fn sight_blocked(&self, a: [f64; 3], b: [f64; 3], scratch: &mut Vec<Obstacle>) -> Option<f64> {
        self.line_blocked(a, b, false, scratch)
    }

    // Is there a building's wall, floor or roof, or something built of cubes, on the line from a to b? As sight_blocked, without what stands about.
    pub fn walled(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        let mut scratch: Vec<Obstacle> = Vec::new();
        self.line_blocked(a, b, true, &mut scratch).is_some()
    }

    fn line_blocked(&self, a: [f64; 3], b: [f64; 3], walls: bool, scratch: &mut Vec<Obstacle>) -> Option<f64> {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let x0 = a[0].min(b[0]);
        let x1 = a[0].max(b[0]);
        let y0 = a[1].min(b[1]);
        let y1 = a[1].max(b[1]);
        // what reaches into the line's rectangle
        scratch.clear();
        let m = 130.0;
        let cy0 = ((y0 - m) / 1000.0).floor() as i32;
        let cy1 = ((y1 + m) / 1000.0).floor() as i32;
        let cx0 = ((x0 - m) / 1000.0).floor() as i32;
        let cx1 = ((x1 + m) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                if let Some(i) = self.get(cx, cy) {
                    let list = &self.slots[i].obs;
                    for k in 0..list.len() {
                        let o = &list[k];
                        let kind = o.kind;
                        if kind != KIND_BOX && (walls || (kind != KIND_CAR && kind != KIND_TRUNK && kind != KIND_ROCK && kind != KIND_STAND)) {
                            continue;
                        }
                        let reach = if o.is_box() { o.reach() } else { o.hu };
                        if o.x + reach >= x0 && o.x - reach <= x1 && o.y + reach >= y0 && o.y - reach <= y1 {
                            scratch.push(*o);
                        }
                    }
                }
            }
        }
        if self.under(a[0], a[1], a[2]) && self.under(b[0], b[1], b[2]) {
            scratch.clear();
        }
        let mut best = 2.0f64;
        for k in 0..scratch.len() {
            let roof_only = self.houses && self.opened(&scratch[k]);
            if roof_only && !self.doors.roofs.is_empty() {
                best = best.min(self.sight_roof(&scratch[k], a, d));
                continue;
            }
            best = best.min(sight_enter(&scratch[k], a, d, roof_only));
        }
        if self.houses {
            let hy0 = ((y0 - SIGHT_HOUSE_SPAN) / 1000.0).floor() as i32;
            let hy1 = ((y1 + SIGHT_HOUSE_SPAN) / 1000.0).floor() as i32;
            let hx0 = ((x0 - SIGHT_HOUSE_SPAN) / 1000.0).floor() as i32;
            let hx1 = ((x1 + SIGHT_HOUSE_SPAN) / 1000.0).floor() as i32;
            for cy in hy0..(hy1 + 1) {
                for cx in hx0..(hx1 + 1) {
                    if let Some(i) = self.get(cx, cy) {
                        let open = &self.slots[i].open;
                        for k in 0..open.len() {
                            let t = open[k].sight(a, b);
                            if t < 1.0 {
                                best = best.min(t);
                            }
                        }
                    }
                }
            }
        }
        if self.blocks.any() {
            best = best.min(self.blocks.enter(a, b, 0.0).0);
        }
        if self.logs.any() {
            best = best.min(self.logs.enter(a, b));
        }
        if best <= 1.0 {
            Some(best)
        } else {
            None
        }
    }

    // Is the point inside a building (walls, up to the roof)? For the boom camera.
    pub fn inside_building(&self, x: f64, y: f64, z: f64, scratch: &mut Vec<Obstacle>) -> bool {
        self.obstacles_near(x, y, 4.0, scratch);
        for k in 0..scratch.len() {
            if scratch[k].kind == KIND_BOX && scratch[k].sphere_hit(x, y, z, 4.0).is_some() {
                return true;
            }
        }
        false
    }

    // How far a camera may be from p, 0 to 1 of the way to p + off, for the buildings: before the first that is in the way, with `room`
    // beside it at the full distance, less nearer by. `walls`: those of the open houses too (else they are solid only from the roof up:
    // the figure's camera asks their walls as they are, world.house_enter).
    pub fn clear_way(&self, p: [f64; 3], off: [f64; 3], room: f64, walls: bool, scratch: &mut Vec<Obstacle>) -> f64 {
        const STEPS: i32 = 40;
        let long = (off[0] * off[0] + off[1] * off[1]).sqrt();
        self.obstacles_near(p[0] + off[0] * 0.5, p[1] + off[1] * 0.5, long * 0.5 + room, scratch);
        scratch.retain(|o| o.kind == KIND_BOX);
        if scratch.is_empty() || self.under(p[0], p[1], p[2]) {
            return 1.0;
        }
        let hits = |t: f64| {
            let q = [p[0] + off[0] * t, p[1] + off[1] * t, p[2] + off[2] * t];
            scratch.iter().any(|o| o.sphere_hit(q[0], q[1], q[2], (room * t).max(1.0)).is_some() && (walls || !self.houses || q[2] > o.top + 4.0 || !self.opened(o)))
        };
        let mut out = 0.0f64;
        for i in 1..(STEPS + 1) {
            let t = (i as f64) / (STEPS as f64);
            if hits(t) {
                // the very place, so that the camera does not go by steps
                let mut into = t;
                for _k in 0..6 {
                    let mid = (out + into) * 0.5;
                    if hits(mid) { into = mid } else { out = mid }
                }
                return out;
            }
            out = t;
        }
        1.0
    }

    // Sweeps a sphere of `radius` from p0 to p1 (game units: x, y, height) against the buildings, trees, rocks, the hangar, the pole
    // and the terrain (the mesh with the road and runway surfaces on it, and the water) of the loaded chunks. Returns the first
    // contact. The sphere is sampled every half radius (at least 4, at most 40 units), so nothing thinner than that is missed.
    pub fn obstacle_hit(&self, p0: [f64; 3], p1: [f64; 3], radius: f64) -> Option<Hit> {
        self.sweep(p0, p1, radius, true)
    }

    // The same sweep against the buildings, trees, rocks, the hangar and the pole only: the terrain and the water are not tested (the
    // aeroplane's flight model has its own ground contact), so a point that is under the surface still finds what stands near it.
    pub fn obstacle_sweep(&self, p0: [f64; 3], p1: [f64; 3], radius: f64) -> Option<Hit> {
        self.sweep(p0, p1, radius, false)
    }

    fn sweep(&self, p0: [f64; 3], p1: [f64; 3], radius: f64, terrain: bool) -> Option<Hit> {
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let dz = p1[2] - p0[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        let step = (radius * 0.5).max(4.0).min(40.0);
        let steps = ((len / step).ceil() as i32).max(1).min(4000);
        let mut scratch: Vec<Obstacle> = Vec::new();
        for s in 0..(steps + 1) {
            let t = (s as f64) / (steps as f64);
            let x = p0[0] + dx * t;
            let y = p0[1] + dy * t;
            let z = p0[2] + dz * t;
            let cx = (x / 1000.0).floor() as i32;
            let cy = (y / 1000.0).floor() as i32;
            if terrain && self.has(cx, cy) {
                let g = self.footing(x, y).max(self.water(x, y));
                if z - radius < g {
                    return Some(Hit { t: t, x: x, y: y, z: z, nx: 0.0, ny: 0.0, nz: 1.0, kind: HIT_TERRAIN });
                }
            }
            self.obstacles_near(x, y, radius, &mut scratch);
            for k in 0..scratch.len() {
                if let Some(n) = scratch[k].sphere_hit(x, y, z, radius) {
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1.0e-9);
                    return Some(Hit { t: t, x: x, y: y, z: z, nx: n[0] / l, ny: n[1] / l, nz: n[2] / l, kind: scratch[k].kind });
                }
            }
        }
        None
    }
}
