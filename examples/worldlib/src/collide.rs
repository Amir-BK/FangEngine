// collide - the world's collision queries over the obstacles the chunks keep (obstacle.rs): a walker (character, zombie) pushed out of
// buildings, trunks and rocks so that it slides along them, and a sphere swept along a segment against the obstacles and the terrain
// (for the aeroplane of the next slice). Nothing here allocates per query: the caller passes the scratch vector.

use crate::chunk::WATER_Y;
use crate::obstacle::{Obstacle, KIND_BOX};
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

impl World {
    // The obstacles of the loaded chunks that can touch a disc of radius r at (x, y) (plus a margin for crowns and big rocks that
    // reach over a chunk border), copied into `out` (which is emptied first).
    pub fn obstacles_near(&self, x: f64, y: f64, r: f64, out: &mut Vec<Obstacle>) {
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
    }

    // Pushes a walker (a disc of radius r at (x, y), feet at height z) out of the buildings, trunks and rocks it overlaps, so that
    // it slides along them. Three passes settle a corner. True if it moved.
    pub fn collide_circle(&self, x: &mut f64, y: &mut f64, r: f64, z: f64, scratch: &mut Vec<Obstacle>) -> bool {
        self.obstacles_near(*x, *y, r + 6.0, scratch);
        if self.houses {
            // an open house is its walls, not its box
            let mut keep = 0;
            for k in 0..scratch.len() {
                if !self.opened(&scratch[k]) {
                    scratch[keep] = scratch[k];
                    keep += 1;
                }
            }
            scratch.truncate(keep);
        }
        let mut hit = false;
        for _pass in 0..3 {
            let mut moved = false;
            for k in 0..scratch.len() {
                if !scratch[k].blocks_at(z) {
                    continue;
                }
                if scratch[k].push_out(x, y, r) {
                    moved = true;
                }
            }
            if self.houses && self.push_houses(x, y, r, z) {
                moved = true;
            }
            if !moved {
                break;
            }
            hit = true;
        }
        hit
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

    // inside_building for the figure's boom camera: an open house is solid only from its roof up (its walls, floors and ceilings are
    // tested as they are, world.house_enter).
    pub fn boom_blocked(&self, x: f64, y: f64, z: f64, scratch: &mut Vec<Obstacle>) -> bool {
        self.obstacles_near(x, y, 4.0, scratch);
        for k in 0..scratch.len() {
            if scratch[k].kind == KIND_BOX && scratch[k].sphere_hit(x, y, z, 4.0).is_some() {
                if self.houses && self.opened(&scratch[k]) && z <= scratch[k].top + 4.0 {
                    continue;
                }
                return true;
            }
        }
        false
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
                let g = self.footing(x, y).max(WATER_Y);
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
