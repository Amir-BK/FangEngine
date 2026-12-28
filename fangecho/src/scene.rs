// scene - the walls round an ear as upright boxes.

// What a wall is made of: how much of a sound it swallows, and what comes through it.
pub const PLASTER: u8 = 0; // the inner walls and ceilings of a furnished house
pub const BRICK: u8 = 1; // an outer wall
pub const WOOD: u8 = 2; // a shut door, a floor, a shed
pub const STONE: u8 = 3; // concrete, asphalt, rock
pub const METAL: u8 = 4; // a hangar, a container, a car
pub const GRASS: u8 = 5; // the ground out of doors
pub const GLASS: u8 = 6; // a window that is whole
pub const SOFT: u8 = 7; // furniture, bedding, curtains: rays lose much of their sound to it, but it is no wall: a way goes past it
pub const STUFFS: usize = 8;

// An upright box: its middle (x, y), the unit direction (ux, uy) of its length, half its length and half its depth across it, its foot and its top.
#[derive(Clone, Copy)]
pub struct Wall {
    pub x: f32,
    pub y: f32,
    pub ux: f32,
    pub uy: f32,
    pub hu: f32,
    pub hv: f32,
    pub z0: f32,
    pub z1: f32,
    pub stuff: u8,
}

// A point through which sound gets from one side of the walls to the other: the middle of an open doorway or window, or a place just off a building's corner.
#[derive(Clone, Copy)]
pub struct Opening {
    pub at: [f32; 3],
}

// What a ray met first: how far along it, the face's normal (out of the box, towards where the ray came from) and what it is made of.
#[derive(Clone, Copy)]
pub struct Hit {
    pub far: f32,
    pub n: [f32; 3],
    pub stuff: u8,
}

// What comes straight through a wall of each stuff: the share of its strength, and the highest pitch that is left, in Hz.
const PASS_GAIN: [f32; STUFFS] = [0.3, 0.12, 0.4, 0.06, 0.15, 0.3, 0.5, 1.0];
const PASS_HZ: [f32; STUFFS] = [900.0, 500.0, 1500.0, 300.0, 700.0, 900.0, 2500.0, 18000.0];

// A wall or a way in it that is farther than this from the origin, or larger than this, is left out: a mistake, or nothing an ear could tell.
const FAR_OUT: f32 = 2000.0;
const HUGE: f32 = 500.0;

const CELL: f32 = 4.0;
const CELLS: usize = 160; // along one side at most; wider places get wider cells
const INSIDE: f32 = 0.003; // a ray that starts this little inside a box still meets it (a bounce in a corner); one that starts deeper does not
const NEAR: f32 = 0.0001;

pub struct Scene {
    pub walls: Vec<Wall>,
    pub openings: Vec<Opening>,
    pub ground: f32,
    pub floor: u8,
    // A flat grid over the walls: the walls of cell i are items[start[i]..start[i + 1]].
    solids: Vec<Wall>, // those of `walls` that can be met: checked, their direction of length 1
    start: Vec<u32>,
    items: Vec<u32>,
    x0: f32,
    y0: f32,
    cell: f32,
    nx: usize,
    ny: usize,
    low: f32,  // the lowest foot
    high: f32, // and the highest top of all walls
}

pub(crate) fn stuff_of(s: u8) -> usize {
    if (s as usize) < STUFFS {
        s as usize
    } else {
        PLASTER as usize
    }
}

pub(crate) fn finite(p: [f32; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite() && p[0].abs() < 1.0e6 && p[1].abs() < 1.0e6 && p[2].abs() < 1.0e6
}

// The wall with a direction of length 1, or nothing if it has no size or is no number.
fn ready(w: &Wall) -> Option<Wall> {
    let len = (w.ux * w.ux + w.uy * w.uy).sqrt();
    let sized = w.hu > 0.0 && w.hv > 0.0 && w.hu <= HUGE && w.hv <= HUGE && w.z1 > w.z0 && w.z0.abs() <= FAR_OUT && w.z1.abs() <= FAR_OUT;
    if !(sized && w.x.abs() <= FAR_OUT && w.y.abs() <= FAR_OUT && len > 0.001 && len < 1000.0) {
        return None;
    }
    let mut r = *w;
    r.ux = w.ux / len;
    r.uy = w.uy / len;
    Some(r)
}

// Where the ray is inside one slab: from and to, along the ray. None if it never is.
fn slab(o: f32, d: f32, lo: f32, hi: f32) -> Option<(f32, f32)> {
    if d.abs() < 1.0e-9 {
        if o < lo || o > hi {
            return None;
        }
        return Some((-1.0e30, 1.0e30));
    }
    let k = 1.0 / d;
    let a = (lo - o) * k;
    let b = (hi - o) * k;
    if a < b {
        Some((a, b))
    } else {
        Some((b, a))
    }
}

// The stretch of the ray inside the box, and the normal of the face it comes in by.
fn cross(w: &Wall, o: [f32; 3], d: [f32; 3]) -> Option<(f32, f32, [f32; 3])> {
    let (za, zb) = slab(o[2], d[2], w.z0, w.z1)?;
    let px = o[0] - w.x;
    let py = o[1] - w.y;
    let ou = px * w.ux + py * w.uy;
    let du = d[0] * w.ux + d[1] * w.uy;
    let (ua, ub) = slab(ou, du, -w.hu, w.hu)?;
    let ov = py * w.ux - px * w.uy;
    let dv = d[1] * w.ux - d[0] * w.uy;
    let (va, vb) = slab(ov, dv, -w.hv, w.hv)?;
    let near = za.max(ua).max(va);
    let far = zb.min(ub).min(vb);
    if !(near <= far) {
        return None;
    }
    let n = if near == za {
        [0.0, 0.0, if d[2] > 0.0 { -1.0 } else { 1.0 }]
    } else if near == ua {
        let s = if du > 0.0 { -1.0 } else { 1.0 };
        [s * w.ux, s * w.uy, 0.0]
    } else {
        let s = if dv > 0.0 { -1.0 } else { 1.0 };
        [-s * w.uy, s * w.ux, 0.0]
    };
    Some((near, far, n))
}

// The nearest wall a ray meets before `far`: how far, the normal and which solid.
#[derive(Clone, Copy)]
pub(crate) struct Met {
    pub far: f32,
    pub n: [f32; 3],
    pub solid: usize,
}

impl Scene {
    pub fn new(walls: Vec<Wall>, openings: Vec<Opening>, ground: f32, floor: u8) -> Scene {
        let mut solids: Vec<Wall> = Vec::new();
        // The reach of each wall along x and y.
        let mut reach: Vec<[f32; 4]> = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (1.0e9f32, 1.0e9f32, -1.0e9f32, -1.0e9f32);
        let (mut low, mut high) = (1.0e9f32, -1.0e9f32);
        for i in 0..walls.len() {
            if let Some(w) = ready(&walls[i]) {
                let rx = w.ux.abs() * w.hu + w.uy.abs() * w.hv + 0.01;
                let ry = w.uy.abs() * w.hu + w.ux.abs() * w.hv + 0.01;
                reach.push([w.x - rx, w.y - ry, w.x + rx, w.y + ry]);
                x0 = x0.min(w.x - rx);
                y0 = y0.min(w.y - ry);
                x1 = x1.max(w.x + rx);
                y1 = y1.max(w.y + ry);
                low = low.min(w.z0);
                high = high.max(w.z1);
                solids.push(w);
            }
        }
        if solids.is_empty() {
            x0 = 0.0;
            y0 = 0.0;
            x1 = 0.0;
            y1 = 0.0;
        }
        let cell = CELL.max((x1 - x0) / (CELLS as f32 - 1.0)).max((y1 - y0) / (CELLS as f32 - 1.0));
        let nx = (((x1 - x0) / cell) as usize + 1).min(CELLS);
        let ny = (((y1 - y0) / cell) as usize + 1).min(CELLS);
        let mut start: Vec<u32> = vec![0u32; nx * ny + 1];
        let mut items: Vec<u32> = Vec::new();
        // Counted in a first pass, filled in a second.
        let mut fill: Vec<u32> = vec![0u32; nx * ny];
        for pass in 0..2 {
            for s in 0..solids.len() {
                let w = solids[s];
                let r = reach[s];
                let ix0 = (((r[0] - x0) / cell) as usize).min(nx - 1);
                let ix1 = (((r[2] - x0) / cell) as usize).min(nx - 1);
                let iy0 = (((r[1] - y0) / cell) as usize).min(ny - 1);
                let iy1 = (((r[3] - y0) / cell) as usize).min(ny - 1);
                for iy in iy0..=iy1 {
                    for ix in ix0..=ix1 {
                        // A slanted wall reaches fewer cells than the box round it: leave out those whose middle is too far off it.
                        let px = x0 + (ix as f32 + 0.5) * cell - w.x;
                        let py = y0 + (iy as f32 + 0.5) * cell - w.y;
                        let slack = cell * 0.7072 + 0.01;
                        if (px * w.ux + py * w.uy).abs() > w.hu + slack || (py * w.ux - px * w.uy).abs() > w.hv + slack {
                            continue;
                        }
                        let c = iy * nx + ix;
                        if pass == 0 {
                            start[c + 1] += 1;
                        } else {
                            let at = (start[c] + fill[c]) as usize;
                            items[at] = s as u32;
                            fill[c] += 1;
                        }
                    }
                }
            }
            if pass == 0 {
                for c in 0..nx * ny {
                    start[c + 1] += start[c];
                }
                items = vec![0u32; start[nx * ny] as usize];
            }
        }
        let ground = if ground.is_finite() { ground } else { -1.0e9 };
        Scene { walls, openings, ground, floor, solids, start, items, x0, y0, cell, nx, ny, low, high }
    }

    // Walks the grid's cells along the ray. It finds the nearest box; with `any` it ends at the first wall found, and soft things are none.
    pub(crate) fn meet(&self, o: [f32; 3], d: [f32; 3], far: f32, any: bool) -> Option<Met> {
        if self.solids.is_empty() || (d[2] >= 0.0 && o[2] > self.high) || (d[2] <= 0.0 && o[2] < self.low) {
            return None;
        }
        let (nx, ny, cell) = (self.nx, self.ny, self.cell);
        let (ax, bx) = slab(o[0], d[0], self.x0, self.x0 + nx as f32 * cell)?;
        let (ay, by) = slab(o[1], d[1], self.y0, self.y0 + ny as f32 * cell)?;
        let enter = ax.max(ay).max(0.0);
        let leave = bx.min(by).min(far);
        if !(enter <= leave) {
            return None;
        }
        let ix = (((o[0] + d[0] * enter - self.x0) / cell) as usize).min(nx - 1);
        let iy = (((o[1] + d[1] * enter - self.y0) / cell) as usize).min(ny - 1);
        let (mut ix, mut iy) = (ix as isize, iy as isize);
        // How far along the ray the next cell border is, on each axis, and how far apart borders are.
        let step = |o: f32, d: f32, at: isize, from: f32| -> (isize, f32, f32) {
            if d > 1.0e-9 {
                (1, (from + (at + 1) as f32 * cell - o) / d, cell / d)
            } else if d < -1.0e-9 {
                (-1, (from + at as f32 * cell - o) / d, -cell / d)
            } else {
                (0, 1.0e30, 1.0e30)
            }
        };
        let (sx, mut tx, wx) = step(o[0], d[0], ix, self.x0);
        let (sy, mut ty, wy) = step(o[1], d[1], iy, self.y0);
        let mut best = far;
        let mut found: Option<Met> = None;
        for _ in 0..nx + ny + 2 {
            let c = iy as usize * nx + ix as usize;
            for k in self.start[c] as usize..self.start[c + 1] as usize {
                let s = self.items[k] as usize;
                if any && self.solids[s].stuff == SOFT {
                    continue;
                }
                if let Some((near, out, n)) = cross(&self.solids[s], o, d) {
                    if out > NEAR && near > -INSIDE {
                        let t = near.max(0.0);
                        if t < best {
                            best = t;
                            found = Some(Met { far: t, n, solid: s });
                            if any {
                                return found;
                            }
                        }
                    }
                }
            }
            let border = tx.min(ty);
            if best <= border || border > leave {
                break;
            }
            if tx < ty {
                ix += sx;
                tx += wx;
                if ix < 0 || ix >= nx as isize {
                    break;
                }
            } else {
                iy += sy;
                ty += wy;
                if iy < 0 || iy >= ny as isize {
                    break;
                }
            }
        }
        found
    }

    // How many walls can be met.
    pub(crate) fn count(&self) -> usize {
        self.solids.len()
    }

    // Which face of a wall has this normal: 0 top, 1 bottom, 2 and 3 the ends, 4 and 5 the sides.
    pub(crate) fn face_of(&self, solid: usize, n: [f32; 3]) -> u8 {
        let w = &self.solids[solid];
        if n[2] > 0.5 {
            return 0;
        }
        if n[2] < -0.5 {
            return 1;
        }
        let u = n[0] * w.ux + n[1] * w.uy;
        if u > 0.5 {
            return 2;
        }
        if u < -0.5 {
            return 3;
        }
        if n[1] * w.ux - n[0] * w.uy > 0.0 {
            4
        } else {
            5
        }
    }

    // Where the line from a point meets a face squarely: the place, the face's normal, how far, and the stuff. Nothing if it passes the face by.
    pub(crate) fn square_on(&self, solid: usize, face: u8, p: [f32; 3]) -> Option<([f32; 3], [f32; 3], f32, u8)> {
        if solid >= self.solids.len() {
            return None;
        }
        let w = &self.solids[solid];
        let px = p[0] - w.x;
        let py = p[1] - w.y;
        let mid = 0.5 * (w.z0 + w.z1);
        let half = [w.hu, w.hv, 0.5 * (w.z1 - w.z0)];
        // In the wall's own measure: along it, across it, up.
        let at = [px * w.ux + py * w.uy, py * w.ux - px * w.uy, p[2] - mid];
        let (axis, s) = match face {
            0 => (2, 1.0),
            1 => (2, -1.0),
            2 => (0, 1.0),
            3 => (0, -1.0),
            4 => (1, 1.0),
            _ => (1, -1.0),
        };
        let away = s * at[axis] - half[axis];
        if !(away > 0.0) {
            return None;
        }
        for k in 0..3 {
            if k != axis && !(at[k].abs() <= half[k]) {
                return None;
            }
        }
        let n = match axis {
            0 => [s * w.ux, s * w.uy, 0.0],
            1 => [-s * w.uy, s * w.ux, 0.0],
            _ => [0.0, 0.0, s],
        };
        let foot = [p[0] - n[0] * away, p[1] - n[1] * away, p[2] - n[2] * away];
        Some((foot, n, away, w.stuff))
    }

    // As `hit`, with which solid it was (usize::MAX: the ground).
    pub(crate) fn first(&self, from: [f32; 3], dir: [f32; 3], far: f32) -> Option<Met> {
        if !(finite(from) && finite(dir) && far > 0.0) {
            return None;
        }
        let mut under = far;
        let mut ground = false;
        if dir[2] < -1.0e-9 && from[2] > self.ground {
            let t = (self.ground - from[2]) / dir[2];
            // A floor laid level with the ground is the floor, so the ground has to be nearer by a little.
            if t < under {
                under = t;
                ground = true;
            }
        }
        match self.meet(from, dir, if ground { (under + 0.001).min(far) } else { under }, false) {
            Some(m) => Some(m),
            None => {
                if ground {
                    Some(Met { far: under, n: [0.0, 0.0, 1.0], solid: usize::MAX })
                } else {
                    None
                }
            }
        }
    }

    pub(crate) fn stuff_met(&self, m: &Met) -> u8 {
        if m.solid == usize::MAX {
            self.floor
        } else {
            self.solids[m.solid].stuff
        }
    }

    // The nearest wall or the ground along a unit direction, within `far`. A box the ray starts inside is not there for it.
    pub fn hit(&self, from: [f32; 3], dir: [f32; 3], far: f32) -> Option<Hit> {
        let m = self.first(from, dir, far)?;
        Some(Hit { far: m.far, n: m.n, stuff: self.stuff_met(&m) })
    }

    // Whether a wall stands between two points. The ground does not count, nor do soft things.
    pub fn blocked(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        match between(a, b) {
            Some((d, len)) => self.meet(a, d, len, true).is_some(),
            None => false,
        }
    }

    // What comes straight from a to b through every wall on the way: the share of its strength, and the highest pitch left in Hz.
    pub fn through(&self, a: [f32; 3], b: [f32; 3]) -> (f32, f32) {
        let mut gain = 1.0f32;
        let mut hz = 18000.0f32;
        if let Some((d, len)) = between(a, b) {
            // Every wall is looked at: this is asked a few times a look, not for every ray.
            for i in 0..self.solids.len() {
                let w = &self.solids[i];
                if w.stuff == SOFT {
                    continue;
                }
                if let Some((near, out, _)) = cross(w, a, d) {
                    if out > NEAR && near > -INSIDE && near < len {
                        gain *= PASS_GAIN[stuff_of(w.stuff)];
                        hz = hz.min(PASS_HZ[stuff_of(w.stuff)]);
                    }
                }
            }
        }
        (gain, hz)
    }

    // Whether a point is inside a wall (a soft thing is none).
    pub(crate) fn buried(&self, p: [f32; 3]) -> bool {
        for i in 0..self.solids.len() {
            let w = &self.solids[i];
            let px = p[0] - w.x;
            let py = p[1] - w.y;
            if w.stuff != SOFT && p[2] > w.z0 && p[2] < w.z1 && (px * w.ux + py * w.uy).abs() < w.hu && (py * w.ux - px * w.uy).abs() < w.hv {
                return true;
            }
        }
        false
    }
}

// The unit direction from a to b and the distance, if both are numbers and apart.
pub(crate) fn between(a: [f32; 3], b: [f32; 3]) -> Option<([f32; 3], f32)> {
    if !(finite(a) && finite(b)) {
        return None;
    }
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if !(len > 0.0001) {
        return None;
    }
    Some(([v[0] / len, v[1] / len, v[2] / len], len))
}
