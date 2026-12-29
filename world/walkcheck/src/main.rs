// walkcheck - walks the figure through houses with synthetic input and checks what happens (docs/design/houses.md, part 2). No
// pictures. Houses of one, two and three storeys and several headings are taken from the grid and the organic towns round the spawn; the walker finds
// its way from each house's plan (rooms, doors, the stairs), in the front door, into every room, up every stair and out again. What it
// checks against is worked out here from the plan and the lot, not from the game's collision lists.
//   walkcheck            PASS / FAIL lines, "ALL PASS" last, exit status 1 on a failure; the same text every run
//   walkcheck part K     only one of its parts, which are all of it but the strafing keys; `part` alone: how many there are
//   walkcheck moves      only the strafing keys and the console's teleports
//   walkcheck sites      only the control tower, the hangar and the sheds (sites.rs); `sites list` where they stand
//   walkcheck lodge      only the ski lodge and the dead cable car behind it (skilift.rs)
//   walkcheck ladders    only the ladders (climb.rs); `ladders K` only the Kth kind of building with one
//   walkcheck church     only the church: its door, nave, sacristy, loft and belfry (church.rs)
//   walkcheck list       the houses taken
//   walkcheck time       how long the frames take in which rooms are made
//   walkcheck map K      the storeys of house K (of list) as text: walls, furniture, stairs, and where a walker does not get
//   walkcheck views K    camera positions for tools/shot.sh looking at house K (of list) and into its rooms
//   walkcheck route K N  a script of input for bridge/snapshot.mjs that walks from the spawn to house K (of list) and stops in its room
//                        N (counted from 1 through the storeys; 0: outside the front door)

mod church;
mod climb;
mod sites;
mod large;
mod skilift;

use fang::batch::Batch;
use fang::host::{Input, KEY_A, KEY_D, KEY_DOWN, KEY_F, KEY_LEFT, KEY_O, KEY_RIGHT, KEY_THRUST, KEY_UP};
use fang::math::atan2;
use worldgen::civic::{BLOCK, DINER, FLATS, FUEL, LODGE, SHOP, TOWER};
use worldgen::houseplan::{HousePlan, OPEN_FRONT, OPEN_WINDOW};
use worldlib::cars::Cars;
use worldlib::character::{wrap_angle, Boom};
use worldlib::closeups::{self, Closeups};
use worldlib::game::{Game, HudText, MOUSE_SENS};
use worldlib::flats;
use worldlib::premises;
use worldlib::housewalk::{self, DOOR_MIN, GROUND_UP, INNER_T, OUTER_T};
use worldlib::obstacle::KIND_CAR;
use worldlib::onslaught;
use worldlib::town::HouseSpec;
use worldlib::world::World;

const DT: f32 = 1.0 / 60.0;
const SHOT_DT: f32 = 0.016; // bridge/snapshot.mjs's frame, so that a route replays there as it was walked here

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1099511628211)
}

fn mix_f(h: u64, v: f64) -> u64 {
    mix(h, v.to_bits())
}

fn mix_batch(mut h: u64, b: &Batch) -> u64 {
    h = mix(h, b.positions.len() as u64);
    for p in b.positions.iter() {
        h = mix(h, p.x.to_bits() as u64);
        h = mix(h, p.y.to_bits() as u64);
        h = mix(h, p.z.to_bits() as u64);
    }
    for i in b.indices.iter() {
        h = mix(h, *i as u64);
    }
    for i in 0..b.colors.len() {
        let c = b.colors[i];
        h = mix(h, (c.r as u64) * 65536 + (c.g as u64) * 256 + (c.b as u64));
        h = mix(h, b.mats[i] as u64);
    }
    h
}

fn mix_world(mut h: u64, w: &World) -> u64 {
    for s in w.slots.iter() {
        if !s.live {
            continue;
        }
        h = mix(h, s.cx as u64);
        h = mix(h, s.cy as u64);
        h = mix_batch(h, &s.land);
        h = mix(h, s.obs.len() as u64);
        for o in s.obs.iter() {
            h = mix(h, o.kind as u64);
            h = mix_f(h, o.x);
            h = mix_f(h, o.y);
            h = mix_f(h, o.ux);
            h = mix_f(h, o.uy);
            h = mix_f(h, o.hu);
            h = mix_f(h, o.hv);
            h = mix_f(h, o.z0);
            h = mix_f(h, o.top);
            h = mix_f(h, o.rise);
        }
    }
    h
}

fn input(keys: u64) -> Input {
    Input { keys: keys, dt: DT, buttons: 0, dx: 0, dy: 0, wheel: 0 }
}

// Everything a run with the switch off shows: the chunks' meshes and obstacles in both looks and both town layouts, then a scripted walk
// (with the onslaught) with the figure, the camera and the HUD's text.
fn off_digest() -> u64 {
    let mut h = 1469598103934665603u64;
    for k in 0..4 {
        let mut w = World::with_max("dead-signal", 6);
        w.set_rich(k % 2 == 1);
        if k >= 2 { w.set_small_towns() } else { w.set_organic(false) }
        w.radius = 6;
        w.stream(0, 0, 3, 0);
        h = mix_world(h, &w);
    }
    for k in 0..2 {
        let mut g = Game::with_options(6, true, true, false);
        g.start_grid_towns();
        if k == 1 {
            g.start_small_towns();
        }
        let script: [(u32, u64); 7] = [(60, 0), (200, KEY_UP), (40, KEY_LEFT), (200, KEY_UP), (2, KEY_O), (200, KEY_UP), (120, KEY_RIGHT)];
        let mut items: Vec<HudText> = Vec::new();
        for seg in 0..script.len() {
            for _i in 0..script[seg].0 {
                let i = input(script[seg].1);
                g.update(&i);
                g.update_horde(&i);
                h = mix_f(h, g.ch.x);
                h = mix_f(h, g.ch.y);
                h = mix_f(h, g.ch.z);
                h = mix_f(h, g.cam.x);
                h = mix_f(h, g.cam.y);
                h = mix_f(h, g.cam.alt);
                h = mix(h, g.cam.pitch.to_bits() as u64);
                h = mix(h, if g.character_visible() { 1 } else { 0 });
            }
            items.clear();
            g.hud_items(640, 360, 1, 0, &mut items);
            for t in items.iter() {
                for c in t.text.bytes() {
                    h = mix(h, c as u64);
                }
            }
        }
    }
    h
}


const RADIUS: f64 = 12.0; // the figure's
const PLAN_R: f64 = 13.0; // the walker's way keeps this far from what stops it
const CELL: f64 = 6.0; // the grid the walker finds its way on

// A rectangle of a house's plan in its own frame (a across the front, f forward).
#[derive(Clone, Copy)]
struct Rect {
    a0: f64,
    a1: f64,
    f0: f64,
    f1: f64,
}

impl Rect {
    fn has(&self, a: f64, f: f64, grow: f64) -> bool {
        a > self.a0 - grow && a < self.a1 + grow && f > self.f0 - grow && f < self.f1 + grow
    }
}

#[derive(Clone, Copy)]
struct Door {
    floor: usize,
    along_i: bool,
    mid: f64,  // along the wall
    half: f64, // half its width, at least half the least a door may be
    line: f64, // where the wall is, across it
}

// What the check knows of a house: the lot and the plan, stretched as the design says.
struct Geo {
    spec: HouseSpec,
    plan: HousePlan,
    a0: f64,
    a1: f64,
    f0: f64,
    f1: f64,
    walls: Vec<(usize, bool, Rect)>, // floor, outer, the wall
    doors: Vec<Door>,
}

impl Geo {
    fn a(&self, i: f64) -> f64 {
        self.a0 + i * self.spec.w / (self.plan.cw as f64)
    }

    fn f(&self, j: f64) -> f64 {
        self.f0 + j * self.spec.d / (self.plan.ch as f64)
    }

    fn floor_z(&self, k: usize) -> f64 {
        self.spec.level(k as i32) + GROUND_UP
    }

    fn new(spec: &HouseSpec, plan: HousePlan) -> Geo {
        let a0 = spec.shift - spec.w * 0.5;
        let a1 = spec.shift + spec.w * 0.5;
        let f0 = spec.front_b - spec.d;
        let f1 = spec.front_b;
        let mut g = Geo { spec: *spec, plan: plan, a0: a0, a1: a1, f0: f0, f1: f1, walls: Vec::new(), doors: Vec::new() };
        for k in 0..spec.storeys as usize {
            g.walls.push((k, true, Rect { a0: a0, a1: a1, f0: f0, f1: f0 + OUTER_T }));
            g.walls.push((k, true, Rect { a0: a0, a1: a1, f0: f1 - OUTER_T, f1: f1 }));
            g.walls.push((k, true, Rect { a0: a0, a1: a0 + OUTER_T, f0: f0, f1: f1 }));
            g.walls.push((k, true, Rect { a0: a1 - OUTER_T, a1: a1, f0: f0, f1: f1 }));
            let h = INNER_T * 0.5;
            for n in 0..g.plan.floors[k].walls.len() {
                let w = g.plan.floors[k].walls[n];
                if w.outer {
                    continue;
                }
                let r = if w.along_i {
                    Rect { a0: g.a(w.from), a1: g.a(w.to), f0: g.f(w.at) - h, f1: g.f(w.at) + h }
                } else {
                    Rect { a0: g.a(w.at) - h, a1: g.a(w.at) + h, f0: g.f(w.from), f1: g.f(w.to) }
                };
                g.walls.push((k, false, r));
            }
            for n in 0..g.plan.floors[k].openings.len() {
                let o = g.plan.floors[k].openings[n];
                let outer = if o.along_i { o.at <= 0.01 || o.at >= g.plan.ch as f64 - 0.01 } else { o.at <= 0.01 || o.at >= g.plan.cw as f64 - 0.01 };
                if o.kind == OPEN_WINDOW || (outer && k > 0) {
                    continue;
                }
                let (lo, hi) = if o.along_i { (g.a(o.from), g.a(o.to)) } else { (g.f(o.from), g.f(o.to)) };
                let mut line = if o.along_i { g.f(o.at) } else { g.a(o.at) };
                if outer {
                    line += if o.at <= 0.01 { OUTER_T * 0.5 } else { -OUTER_T * 0.5 };
                }
                // widened about its middle, but not into a wall that crosses this one
                let mid = (lo + hi) * 0.5;
                let half = (hi - lo).max(DOOR_MIN) * 0.5;
                let mut left = if o.along_i { a0 } else { f0 } + OUTER_T;
                let mut right = if o.along_i { a1 } else { f1 } - OUTER_T;
                for m in 0..g.walls.len() {
                    let (wk, _outer, r) = g.walls[m];
                    let (u0, u1, v0, v1) = if o.along_i { (r.a0, r.a1, r.f0, r.f1) } else { (r.f0, r.f1, r.a0, r.a1) };
                    // a crossing wall: longer across this wall's line than along it, and reaching it
                    if wk != k || v1 - v0 <= u1 - u0 || line < v0 - 7.0 || line > v1 + 7.0 {
                        continue;
                    }
                    if (u0 + u1) * 0.5 < mid {
                        left = left.max(u1);
                    } else {
                        right = right.min(u0);
                    }
                }
                let lo = (mid - half).max(left).min(right - 2.0 * half).max(left);
                let hi = (lo + 2.0 * half).min(right);
                g.doors.push(Door { floor: k, along_i: o.along_i, mid: (lo + hi) * 0.5, half: (hi - lo) * 0.5, line: line });
            }
        }
        g
    }

    // Is (a, f) in a doorway of floor k (by `slack` more than its width)?
    fn in_door(&self, k: usize, a: f64, f: f64, slack: f64) -> bool {
        for n in 0..self.doors.len() {
            let d = self.doors[n];
            let (along, across) = if d.along_i { (a, f) } else { (f, a) };
            if d.floor == k && (along - d.mid).abs() <= d.half + slack && (across - d.line).abs() <= 24.0 {
                return true;
            }
        }
        false
    }

    // Is (a, f) within `grow` of a wall of floor k, outside its doorways?
    fn in_wall(&self, k: usize, a: f64, f: f64, grow: f64) -> bool {
        if self.in_door(k, a, f, 4.0) {
            return false;
        }
        for n in 0..self.walls.len() {
            if self.walls[n].0 == k && self.walls[n].2.has(a, f, grow) {
                return true;
            }
        }
        false
    }

    // The storey of something at height z, that is taken to be on a floor from `under` below it.
    fn level(&self, z: f64, under: f64) -> usize {
        let mut k = 0;
        while k + 1 < self.spec.storeys as usize && z > self.floor_z(k + 1) - under {
            k += 1;
        }
        k
    }

    // Is z between `under` below and `over` above the floor of a storey that has another below it?
    fn in_slab(&self, z: f64, under: f64, over: f64) -> bool {
        for k in 1..self.spec.storeys as usize {
            if z > self.floor_z(k) - under && z < self.floor_z(k) + over {
                return true;
            }
        }
        false
    }

    // The stair's rectangle and the way it climbs, or None for one storey. The flights stand one above the other.
    fn stair(&self) -> Option<(Rect, u8)> {
        if self.spec.storeys < 2 || self.plan.floors[0].stairs.len() == 0 {
            return None;
        }
        let s = self.plan.floors[0].stairs[0];
        Some((Rect { a0: self.a(s.rect[0]), a1: self.a(s.rect[2]), f0: self.f(s.rect[1]), f1: self.f(s.rect[3]) }, s.up))
    }

    // Is (a, f) before the foot of the stair, where a home's lowest steps may stand out into the room (three at most)?
    fn before_foot(&self, a: f64, f: f64) -> bool {
        match self.stair() {
            Some((r, up)) => {
                let g = 52.0;
                let (a0, a1, f0, f1) = match up {
                    0 => (r.a0, r.a1, r.f1, r.f1 + g),
                    1 => (r.a0 - g, r.a0, r.f0, r.f1),
                    2 => (r.a0, r.a1, r.f0 - g, r.f0),
                    _ => (r.a1, r.a1 + g, r.f0, r.f1),
                };
                Rect { a0: a0, a1: a1, f0: f0, f1: f1 }.has(a, f, 6.0)
            }
            None => false,
        }
    }

    // Where one steps onto the stair and where off it: before the middle of its foot, and beyond the middle of its head.
    fn stair_ends(&self) -> ((f64, f64), (f64, f64)) {
        let (r, up) = self.stair().unwrap_or((Rect { a0: 0.0, a1: 0.0, f0: 0.0, f1: 0.0 }, 0));
        let am = (r.a0 + r.a1) * 0.5;
        let fm = (r.f0 + r.f1) * 0.5;
        if up == 0 {
            ((am, r.f1 + 22.0), (am, r.f0 - 26.0))
        } else if up == 1 {
            ((r.a0 - 22.0, fm), (r.a1 + 26.0, fm))
        } else if up == 2 {
            ((am, r.f0 - 22.0), (am, r.f1 + 26.0))
        } else {
            ((r.a1 + 22.0, fm), (r.a0 - 26.0, fm))
        }
    }
}

// What a walk has found wrong: counts, and where the first one was.
struct Tally {
    frames: u32,
    in_wall: u32,
    off_floor: u32,
    steep: u32,
    cam_wall: u32,
    cam_line: u32,
    plans_max: u32,
    builds_max: u32,
    dt: f32,      // the frame's length for walk and wait
    outside: u32, // frames in a row with the camera out of doors and the figure well inside
    tris_max: u32,
    near: Closeups, // the goods near the camera, as the host has them made
    near_max: u32,  // and the most triangles of them in a frame
    near_most: usize, // the most pieces that had theirs at once
    near_wait: u32, // frames in a row with one within half their reach that lacks its own, and the most of those
    near_late: u32,
    // the camera over the frames with the figure indoors
    indoor: u32,
    hidden: u32,    // of those, the figure not drawn
    shown_near: u32, // drawn although the camera is in it
    reach_sum: u64, // camera to figure, summed
    jump_max: u32,  // the largest change of that in one frame
    door_turns: u32, // times it changed from coming in to going out or back, with the figure in a doorway
    door_frames: u32,
    last_reach: f64,
    way: i32,
    first: Vec<String>,
}

impl Tally {
    fn new() -> Tally {
        Tally { frames: 0, in_wall: 0, off_floor: 0, steep: 0, cam_wall: 0, cam_line: 0, plans_max: 0, builds_max: 0, dt: DT, outside: 0, tris_max: 0, near: Closeups::new(), near_max: 0, near_most: 0, near_wait: 0, near_late: 0, indoor: 0, hidden: 0, shown_near: 0, reach_sum: 0, jump_max: 0, door_turns: 0, door_frames: 0, last_reach: -1.0, way: 0, first: Vec::new() }
    }

    fn note(&mut self, what: &str, a: f64, f: f64, z: f64) {
        if self.first.len() < 6 {
            self.first.push(format!("    first {}: a {} f {} z {} at frame {}", what, a.round() as i64, f.round() as i64, z.round() as i64, self.frames));
        }
    }
}

// The figure's feet and the camera, checked against the plan.
fn check_frame(g: &Game, geo: &Geo, t: &mut Tally, last_z: f64) {
    let (a, f) = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
    let z = g.ch.z;
    let inside = a > geo.a0 && a < geo.a1 && f > geo.f0 && f < geo.f1;
    let storeys = geo.spec.storeys as usize;
    let k = geo.level(z, 30.0);
    let near = a > geo.a0 - 40.0 && a < geo.a1 + 40.0 && f > geo.f0 - 40.0 && f < geo.f1 + 40.0;
    if near && geo.in_wall(k, a, f, RADIUS - 3.0) {
        t.in_wall += 1;
        t.note("figure in a wall", a, f, z - geo.floor_z(0));
    }
    let on_stair = match geo.stair() {
        Some((r, _up)) => r.has(a, f, 6.0),
        None => false,
    };
    let ok = if inside {
        if on_stair {
            z > geo.floor_z(0) - 1.0 && z < geo.floor_z(storeys - 1) + 1.0
        } else {
            (z - geo.floor_z(k)).abs() < 0.6 || k + 1 < storeys && z > geo.floor_z(k) && z < geo.floor_z(k) + 27.0 && geo.before_foot(a, f)
        }
    } else {
        // the ground, or the steps at a door
        // (which may lie above the floor on a slope)
        let (ground, asphalt) = g.world.base(g.ch.x, g.ch.y);
        let settles = if near { 0.6 } else { 4.0 }; // (off a road or onto one the feet follow over some frames: Character::ground)
        z < geo.floor_z(0).max(ground + asphalt.max(0.0)) + settles && z > ground - 4.0
    };
    if !ok {
        t.off_floor += 1;
        t.note("height off the floors", a, f, z - geo.floor_z(0));
    }
    if inside && (z - last_z).abs() > 16.0 {
        t.steep += 1;
        t.note("jump in height", a, f, z - geo.floor_z(0));
    }

    let (ca, cf) = housewalk::to_local(&geo.spec, g.cam.x, g.cam.y);
    let calt = g.cam.alt;
    let top = geo.spec.top();
    let cam_inside = ca > geo.a0 && ca < geo.a1 && cf > geo.f0 && cf < geo.f1 && calt < top;
    let ck = geo.level(calt, 3.0);
    // a camera in a wall: within 3 of one (a doorway is clear up to its head)
    let low_door = calt - geo.floor_z(ck) < 68.0 && geo.in_door(ck, ca, cf, -3.0);
    let mut bad = calt < top && !low_door && {
        let mut hit = false;
        for n in 0..geo.walls.len() {
            if geo.walls[n].0 == ck && geo.walls[n].2.has(ca, cf, 3.0) {
                hit = true;
            }
        }
        hit
    };
    // and inside the house never in a floor or ceiling, nor outside it while the figure is in it
    if inside {
        let in_well = match geo.stair() {
            Some((r, _up)) => r.has(ca, cf, 8.0),
            None => false,
        };
        if cam_inside && !in_well && geo.in_slab(calt, 8.0, 2.0) {
            bad = true;
        }
        if cam_inside && calt > top - 2.0 {
            bad = true;
        }
    }
    // the camera may follow the figure in through the door, but not stay out once the figure is well inside
    let depth = (a - geo.a0).min(geo.a1 - a).min(f - geo.f0).min(geo.f1 - f) - OUTER_T;
    if !cam_inside && depth > 48.0 {
        t.outside += 1;
        if t.outside > 45 {
            bad = true;
        }
    } else {
        t.outside = 0;
    }
    if bad {
        t.cam_wall += 1;
        t.note("camera in or beyond a wall", ca, cf, calt - geo.floor_z(0));
    }
    // how the camera stands to the figure indoors
    if inside {
        let dx = g.cam.x - g.ch.x;
        let dy = g.cam.y - g.ch.y;
        let dz = calt - (z + 44.0);
        let reach = (dx * dx + dy * dy + dz * dz).sqrt();
        t.indoor += 1;
        t.reach_sum += reach as u64;
        if !g.character_visible() {
            t.hidden += 1;
        } else if (dx * dx + dy * dy).sqrt() < 14.0 && calt < z + 62.0 {
            t.shown_near += 1;
            t.note("figure drawn with the camera in it", a, f, z - geo.floor_z(0));
        }
        if t.last_reach >= 0.0 {
            let d = reach - t.last_reach;
            if d.abs() as u32 > t.jump_max {
                t.jump_max = d.abs() as u32;
            }
            let now = if d > 1.5 { 1 } else if d < -1.5 { -1 } else { 0 };
            if geo.in_door(k, a, f, 6.0) {
                t.door_frames += 1;
                if now != 0 && t.way != 0 && now != t.way {
                    t.door_turns += 1;
                }
            }
            if now != 0 {
                t.way = now;
            }
        }
        t.last_reach = reach;
    } else {
        t.last_reach = -1.0;
        t.way = 0;
    }
    // a clear line from the camera to the figure's head
    if inside && g.character_visible() {
        let (ha, hf, hz) = (a, f, z + 52.0);
        let len = ((ha - ca) * (ha - ca) + (hf - cf) * (hf - cf) + (hz - calt) * (hz - calt)).sqrt();
        let n = (len / 2.0) as i32 + 1;
        for s in 0..n {
            let q = (s as f64) / (n as f64);
            let pa = ca + (ha - ca) * q;
            let pf = cf + (hf - cf) * q;
            let pz = calt + (hz - calt) * q;
            let pk = geo.level(pz, 3.0);
            let door = pz - geo.floor_z(pk) < 70.0 && geo.in_door(pk, pa, pf, 0.0);
            let mut hit = false;
            if !door && pz < top {
                for m in 0..geo.walls.len() {
                    if geo.walls[m].0 == pk && geo.walls[m].2.has(pa, pf, -0.5) {
                        hit = true;
                    }
                }
            }
            let in_well = match geo.stair() {
                Some((r, _up)) => r.has(pa, pf, 6.0),
                None => false,
            };
            if !in_well && geo.in_slab(pz, 5.0, -1.0) && pa > geo.a0 && pa < geo.a1 && pf > geo.f0 && pf < geo.f1 {
                hit = true;
            }
            if hit {
                t.cam_line += 1;
                t.note("line to the head blocked", pa, pf, pz - geo.floor_z(0));
                break;
            }
        }
    }
}

// One frame of the game with `i`, counting the frame's work.
fn frame(g: &mut Game, i: &Input, t: &mut Tally) {
    let plans = g.world.plans_made;
    let builds = g.world.interiors_built;
    let tris = g.world.house_tris_built;
    g.update(i);
    g.update_horde(i);
    t.frames += 1;
    let p = g.world.plans_made - plans;
    let b = g.world.interiors_built - builds;
    if p > t.plans_max {
        t.plans_max = p;
    }
    if b > t.builds_max {
        t.builds_max = b;
    }
    let n = g.world.house_tris_built - tris;
    if n > t.tris_max {
        t.tris_max = n;
    }
    t.near.step(&g.world, g.cam.x, g.cam.y, g.cam.alt, 1.0, &|_, _, _| true, false);
    t.near_max = t.near_max.max(t.near.built);
    t.near_most = t.near_most.max(t.near.list.len());
    t.near_wait = if t.near.lacks < closeups::REACH * 0.5 { t.near_wait + 1 } else { 0 };
    t.near_late = t.near_late.max(t.near_wait);
}

// Is (x, y) free for a walker of radius r with its feet at z?
fn free(g: &Game, x: f64, y: f64, z: f64, r: f64, scratch: &mut Vec<worldlib::obstacle::Obstacle>) -> bool {
    let mut px = x;
    let mut py = y;
    g.world.collide_circle(&mut px, &mut py, r, z, scratch);
    (px - x).abs() + (py - y).abs() < 0.01
}

fn reverse(v: &mut Vec<(f64, f64)>) {
    let n = v.len();
    for i in 0..n / 2 {
        let t = v[i];
        v[i] = v[n - 1 - i];
        v[n - 1 - i] = t;
    }
}

// The grid the way is found on: a house's plan and some street round it, for one floor.
struct Way {
    a0: f64,
    f0: f64,
    nx: usize,
    ny: usize,
}

impl Way {
    fn centre(&self, i: usize, j: usize) -> (f64, f64) {
        (self.a0 + (i as f64) * CELL, self.f0 + (j as f64) * CELL)
    }
}

fn line_free(g: &Game, geo: &Geo, k: usize, p: (f64, f64), q: (f64, f64), scratch: &mut Vec<worldlib::obstacle::Obstacle>) -> bool {
    let len = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
    let n = (len / 3.0) as i32 + 1;
    for s in 1..n + 1 {
        let t = (s as f64) / (n as f64);
        let a = p.0 + (q.0 - p.0) * t;
        let f = p.1 + (q.1 - p.1) * t;
        let (x, y) = housewalk::to_world(&geo.spec, a, f);
        if !free(g, x, y, geo.floor_z(k), PLAN_R, scratch) {
            return false;
        }
        if let Some((r, _up)) = geo.stair() {
            if r.has(a, f, PLAN_R) {
                return false;
            }
        }
    }
    true
}

// A way on floor k from the figure to the free point nearest `goal` within `within` (a rectangle it must end in, or anywhere), as
// points to walk to in turn (in the house's frame). Empty: there is none.
fn find_way(g: &Game, geo: &Geo, k: usize, goal: (f64, f64), within: &Vec<Rect>, scratch: &mut Vec<worldlib::obstacle::Obstacle>) -> Vec<(f64, f64)> {
    let start = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
    let margin = if k == 0 { 190.0 } else { 0.0 };
    let w = Way { a0: geo.a0 - margin, f0: geo.f0 - margin, nx: ((geo.a1 - geo.a0 + 2.0 * margin) / CELL) as usize + 1, ny: ((geo.f1 - geo.f0 + 2.0 * margin) / CELL) as usize + 1 };
    let n = w.nx * w.ny;
    let mut from: Vec<i32> = vec![-1; n];
    let mut queue: Vec<usize> = Vec::new();
    // the start: the free cells round the figure that are straight ahead of it
    let si = (((start.0 - w.a0) / CELL).round() as i32).max(1).min(w.nx as i32 - 2);
    let sj = (((start.1 - w.f0) / CELL).round() as i32).max(1).min(w.ny as i32 - 2);
    for dj in -1..2 {
        for di in -1..2 {
            let i = (si + di) as usize;
            let j = (sj + dj) as usize;
            let c = w.centre(i, j);
            let (x, y) = housewalk::to_world(&geo.spec, c.0, c.1);
            if free(g, x, y, geo.floor_z(k), RADIUS, scratch) {
                from[j * w.nx + i] = (j * w.nx + i) as i32;
                queue.push(j * w.nx + i);
            }
        }
    }
    let mut head = 0;
    let mut best: i32 = -1;
    let mut best_d = 1.0e12;
    while head < queue.len() {
        let at = queue[head];
        head += 1;
        let i = at % w.nx;
        let j = at / w.nx;
        let c = w.centre(i, j);
        let mut ok = within.len() == 0;
        for r in 0..within.len() {
            if within[r].has(c.0, c.1, -4.0) {
                ok = true;
            }
        }
        let d = (c.0 - goal.0) * (c.0 - goal.0) + (c.1 - goal.1) * (c.1 - goal.1);
        if ok && d < best_d {
            best_d = d;
            best = at as i32;
        }
        for e in 0..4 {
            let ni = i as i32 + if e == 0 { 1 } else if e == 1 { -1 } else { 0 };
            let nj = j as i32 + if e == 2 { 1 } else if e == 3 { -1 } else { 0 };
            if ni < 0 || nj < 0 || ni >= w.nx as i32 || nj >= w.ny as i32 {
                continue;
            }
            let next = (nj as usize) * w.nx + ni as usize;
            if from[next] >= 0 {
                continue;
            }
            let q = w.centre(ni as usize, nj as usize);
            let (x, y) = housewalk::to_world(&geo.spec, q.0, q.1);
            let mut ok = free(g, x, y, geo.floor_z(k), PLAN_R, scratch);
            if let Some((r, _up)) = geo.stair() {
                ok = ok && !r.has(q.0, q.1, PLAN_R);
            }
            if ok {
                from[next] = at as i32;
                queue.push(next);
            }
        }
    }
    let mut path: Vec<(f64, f64)> = Vec::new();
    if best < 0 || (within.len() == 0 && best_d > 30.0 * 30.0) {
        return path;
    }
    let mut cells: Vec<(f64, f64)> = Vec::new();
    let mut at = best as usize;
    loop {
        cells.push(w.centre(at % w.nx, at / w.nx));
        if from[at] as usize == at {
            break;
        }
        at = from[at] as usize;
    }
    reverse(&mut cells);
    // string it taut: from each point on to the farthest that is in a straight line
    let mut i = 0;
    path.push(cells[0]);
    while i + 1 < cells.len() {
        let mut j = i + 1;
        let mut m = cells.len() - 1;
        while m > i + 1 {
            if line_free(g, geo, k, cells[i], cells[m], scratch) {
                j = m;
                break;
            }
            m -= 1;
        }
        path.push(cells[j]);
        i = j;
    }
    path
}

// Walks to the points in turn, turning the camera with the mouse and holding forward. False if it gets stuck. `script` collects the
// keys and mouse motion of every frame.
fn walk(g: &mut Game, geo: &Geo, path: &Vec<(f64, f64)>, t: &mut Tally, script: &mut Vec<(u64, i32)>) -> bool {
    for p in 0..path.len() {
        let (x, y) = housewalk::to_world(&geo.spec, path[p].0, path[p].1);
        let last = p + 1 == path.len();
        let mut best = 1.0e12;
        let mut since = 0;
        loop {
            let dx = x - g.ch.x;
            let dy = y - g.ch.y;
            let d = (dx * dx + dy * dy).sqrt();
            if d < if last { 7.0 } else { 9.0 } {
                break;
            }
            if d < best - 1.0 {
                best = d;
                since = 0;
            }
            since += 1;
            if since > 150 {
                return false;
            }
            let want = atan2(-dx as f32, -dy as f32);
            let turn = wrap_angle(want - g.boom.yaw);
            let mdx = (-turn / MOUSE_SENS).round() as i32;
            let off = wrap_angle(want - g.ch.yaw).abs();
            let mut keys = KEY_UP;
            if d < 60.0 || off > 0.5 {
                keys |= KEY_THRUST; // walk
            }
            let mut i = input(keys);
            i.dt = t.dt;
            i.dx = mdx;
            let last_z = g.ch.z;
            frame(g, &i, t);
            check_frame(g, geo, t, last_z);
            script.push((keys, mdx));
        }
    }
    true
}

// Stands still for n frames.
fn wait(g: &mut Game, n: u32, t: &mut Tally, script: &mut Vec<(u64, i32)>) {
    for _i in 0..n {
        let mut i = input(0);
        i.dt = t.dt;
        frame(g, &i, t);
        script.push((0, 0));
    }
}

struct Pick {
    organic: bool,
    spec: HouseSpec,
}

// The quadrant a house faces.
fn quadrant(s: &HouseSpec) -> u8 {
    if s.fx.abs() > s.fy.abs() {
        if s.fx > 0.0 {
            0
        } else {
            2
        }
    } else if s.fy > 0.0 {
        1
    } else {
        3
    }
}

fn new_game(organic: bool, houses: bool) -> Game {
    let mut g = Game::with_options(6, true, true, false);
    if !organic {
        g.start_grid_towns();
    }
    if houses {
        g.enable_houses();
    }
    g
}

// A game of towns with their public buildings, for the shop, the diner and the petrol station.
fn civic_game(organic: bool) -> Game {
    let mut g = new_game(organic, false);
    g.world.seed.civic = true;
    g.enable_houses();
    g
}

// The first shop, diner, petrol station and block of flats of the chunks round the spawn, grid towns and then organic ones.
fn pick_premises(out: &mut Vec<Pick>) {
    for organic in [false, true] {
        let mut g = civic_game(organic);
        let mut had = [false; 4];
        for ring in 0..16 {
            for cy in -ring..ring + 1 {
                for cx in -ring..ring + 1 {
                    let (icx, icy): (i32, i32) = (cx, cy);
                    if icx.abs().max(icy.abs()) != ring || (had[0] && had[1] && had[2] && had[3]) {
                        continue;
                    }
                    g.world.stream(icx, icy, 0, 0);
                    let slot = match g.world.get(icx, icy) {
                        Some(i) => i,
                        None => continue,
                    };
                    for n in 0..g.world.slots[slot].lots.len() {
                        let s = g.world.slots[slot].lots[n];
                        for k in 0..4 {
                            if !had[k] && s.civic == [SHOP, DINER, FUEL, FLATS][k] {
                                had[k] = true;
                                out.push(Pick { organic: organic, spec: s });
                            }
                        }
                    }
                }
            }
        }
    }
}

// The balconies of a block of flats hang over somebody's head: one walks, and a zombie stands, under them; a shot does not go through.
fn check_balconies(rep: &mut Report, p: &Pick) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let s = p.spec;
    let at = |a: f64, f: f64| (s.shift + a, s.front_b + f);
    let end = s.w * 0.5 - 30.0;
    let lanes = [[(-end, 18.0), (-80.0, 18.0)], [(80.0, 18.0), (end, 18.0)]];
    let balconies = flats::balconies(&s);
    let mut t = Tally::new();
    let mut script: Vec<(u64, i32)> = Vec::new();
    let start = at(-end, 90.0);
    put(&mut g, &geo, start.0, start.1);
    wait(&mut g, 90, &mut t, &mut script);
    let mut arrived = true;
    let mut under = [0u32; 2];
    for side in 0..2 {
        let from = lanes[side][0];
        let to = lanes[side][1];
        arrived = arrived && walk(&mut g, &geo, &vec![at(from.0, 90.0), at(from.0, from.1)], &mut t, &mut script);
        for k in 1..21 {
            let q = k as f64 / 20.0;
            arrived = arrived && walk(&mut g, &geo, &vec![at(from.0 + (to.0 - from.0) * q, to.1)], &mut t, &mut script);
            let (a, f) = housewalk::to_local(&s, g.ch.x, g.ch.y);
            under[side] += (f < s.front_b + 24.0 && balconies.iter().any(|b| b.1 == side && (a - b.2).abs() < 40.0)) as u32;
        }
        arrived = arrived && walk(&mut g, &geo, &vec![at(to.0, 90.0)], &mut t, &mut script);
    }
    rep.line(arrived && under[0] > 0 && under[1] > 0, &format!("walks along the front wall under the balconies of both sides ({} and {} places under one)", under[0], under[1]));
    rep.line(t.off_floor == 0 && t.cam_wall == 0 && t.cam_line == 0, &format!("on the ground, the camera in no wall ({} off, {} and {} frames)", t.off_floor, t.cam_wall, t.cam_line));
    let mut scratch = Vec::new();
    let point = |a: f64, f: f64, z: f64| {
        let q = at(a, f);
        let (x, y) = housewalk::to_world(&s, q.0, q.1);
        [x, y, z]
    };
    let (mut free_under, mut stops, mut beside, mut stands) = (true, true, true, true);
    for b in balconies.iter() {
        let a = b.2 - s.shift;
        let floor = s.level(b.0 as i32) + GROUND_UP;
        stops = stops && g.world.sight_blocked(point(a, 12.0, floor + 60.0), point(a, 12.0, floor - 30.0), &mut scratch).is_some();
        beside = beside && g.world.sight_blocked(point(a + 60.0, 12.0, floor + 60.0), point(a + 60.0, 12.0, floor - 30.0), &mut scratch).is_none();
        if b.0 == 1 {
            free_under = free_under && g.world.sight_blocked(point(a - 60.0, 12.0, floor - 30.0), point(a + 60.0, 12.0, floor - 30.0), &mut scratch).is_none();
            let q = point(a, 21.0, s.base);
            stands = stands && free(&g, q[0], q[1], s.base, 19.0, &mut scratch);
        }
    }
    rep.line(stops && beside && free_under && stands, &format!("each of the {} balconies stops a shot, one beside it or under it passes, and a zombie stands under it (stops {}, beside {}, under {}, stands {})", balconies.len(), stops, beside, free_under, stands));
}

// The game a house is checked in: every other one in the richer look, whose towns have fences, hedges and lamps.
fn game_for(p: &Pick) -> Game {
    if p.spec.civic == LODGE {
        return skilift::game(rich_for(p));
    }
    if p.spec.civic == BLOCK || p.spec.civic == TOWER {
        return large::game(rich_for(p));
    }
    let mut g = if p.spec.civic != 0 { civic_game(p.organic) } else { new_game(p.organic, true) };
    if rich_for(p) {
        g.world.set_rich(true);
    }
    g
}

fn rich_for(p: &Pick) -> bool {
    p.spec.storeys == 1 || (p.spec.lcy.floor() as i64) % 2 == 0
}

// Houses of the chunks round the spawn: for each kind of town, houses of one, two and three storeys, each heading once, every way the
// stairs of their plans climb, and one as shallow as they come (organic towns: 320 deep). Answers how many houses the chunks have
// that may not be opened.
fn pick_houses(out: &mut Vec<Pick>) -> usize {
    let mut shut = 0;
    for town in 0..2 {
        let organic = town == 1;
        let mut g = new_game(organic, true);
        let mut seen: Vec<(i32, u8, u8)> = Vec::new();
        let mut shallow = !organic;
        let mut enough = false;
        for ring in 0..9 {
            for cy in -ring..ring + 1 {
                for cx in -ring..ring + 1 {
                    let (icx, icy): (i32, i32) = (cx, cy);
                    if icx.abs().max(icy.abs()) != ring || enough {
                        continue;
                    }
                    g.world.stream(icx, icy, 0, 0);
                    let slot = match g.world.get(icx, icy) {
                        Some(i) => i,
                        None => continue,
                    };
                    for n in 0..g.world.slots[slot].lots.len() {
                        let s = g.world.slots[slot].lots[n];
                        let plan = housewalk::make_plan(&g.world.seed, &s);
                        let up = if s.storeys > 1 && plan.floors[0].stairs.len() > 0 { plan.floors[0].stairs[0].up } else { 9 };
                        let q = quadrant(&s);
                        let mut new_q = true;
                        let mut new_up = s.storeys > 1;
                        for m in 0..seen.len() {
                            if seen[m].0 == s.storeys && seen[m].1 == q {
                                new_q = false;
                            }
                            if seen[m].2 == up {
                                new_up = false;
                            }
                        }
                        let new_d = !shallow && s.d < 336.0;
                        if seen.len() >= 18 && !new_d {
                            continue;
                        }
                        if new_q || new_up || new_d {
                            shallow = shallow || new_d;
                            seen.push((s.storeys, q, up));
                            out.push(Pick { organic: organic, spec: s });
                        }
                    }
                    let obs = &g.world.slots[slot].obs;
                    let mut houses = 0;
                    for n in 0..obs.len() {
                        if obs[n].house && obs[n].own_cx == icx && obs[n].own_cy == icy {
                            houses += 1;
                        }
                    }
                    shut += houses - g.world.slots[slot].lots.len();
                    // every heading of every height, or as near as nine rings come
                    enough = shallow && seen.len() >= 12 + if organic { 1 } else { 0 };
                }
            }
        }
    }
    shut
}

// The open house of the lot, once its chunk has been built with rooms.
fn is_open(g: &Game, s: &HouseSpec) -> Option<u32> {
    for i in 0..g.world.slots.len() {
        let c = &g.world.slots[i];
        if !c.live {
            continue;
        }
        for k in 0..c.open.len() {
            if c.open[k].spec.lcx == s.lcx && c.open[k].spec.lcy == s.lcy {
                return Some(c.open[k].tris);
            }
        }
    }
    None
}

// The way up the flight from storey k: before its foot, round its landing where it has one, and beyond its head.
fn stair_way(g: &Game, geo: &Geo, k: usize) -> Vec<(f64, f64)> {
    for c in g.world.slots.iter().filter(|c| c.live) {
        for h in c.open.iter().filter(|h| h.spec.lcx == geo.spec.lcx && h.spec.lcy == geo.spec.lcy) {
            if let Some(s) = h.stairs.iter().find(|s| s.floor == k) {
                return s.way(22.0);
            }
        }
    }
    let (foot, head) = geo.stair_ends();
    vec![foot, head]
}

// Puts the figure at a point of the house's frame, on foot, the camera behind it looking towards the house.
fn put(g: &mut Game, geo: &Geo, a: f64, f: f64) {
    let (x, y) = housewalk::to_world(&geo.spec, a, f);
    let yaw = atan2(geo.spec.fx as f32, geo.spec.fy as f32);
    g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
    g.ch.place(x, y, yaw);
    g.ch.z = g.world.footing(x, y);
    g.ch.ground(&g.world);
    g.boom = Boom::new(yaw);
    g.cam.x = x;
    g.cam.y = y;
}

fn front_door(geo: &Geo) -> Door {
    for n in 0..geo.plan.floors[0].openings.len() {
        let o = geo.plan.floors[0].openings[n];
        if o.kind == OPEN_FRONT {
            let mid = if o.along_i { (geo.a(o.from) + geo.a(o.to)) * 0.5 } else { (geo.f(o.from) + geo.f(o.to)) * 0.5 };
            // the door on the same line of the same outer wall (a door shifted off a crossing wall is near the plan's middle, not on it)
            let line = if o.along_i { geo.f(o.at) } else { geo.a(o.at) };
            for m in 0..geo.doors.len() {
                let d = geo.doors[m];
                if d.floor == 0 && d.along_i == o.along_i && (d.line - line).abs() <= OUTER_T * 0.5 + 0.1 && (d.mid - mid).abs() < DOOR_MIN {
                    return d;
                }
            }
        }
    }
    geo.doors[0]
}

// The point `out` units out from an outer door (negative: in).
fn door_point(geo: &Geo, d: &Door, out: f64) -> (f64, f64) {
    let sign = if d.along_i {
        if d.line > (geo.f0 + geo.f1) * 0.5 { 1.0 } else { -1.0 }
    } else if d.line > (geo.a0 + geo.a1) * 0.5 {
        1.0
    } else {
        -1.0
    };
    let across = d.line + sign * (OUTER_T * 0.5 + out);
    if d.along_i {
        (d.mid, across)
    } else {
        (across, d.mid)
    }
}

// The rectangles of a room, in the house's frame, and the middle of the largest.
fn room_rects(geo: &Geo, k: usize, r: usize) -> (Vec<Rect>, (f64, f64)) {
    let mut out: Vec<Rect> = Vec::new();
    let mut mid = (0.0, 0.0);
    let mut size = 0.0;
    let room = &geo.plan.floors[k].rooms[r];
    for q in 0..room.rects.len() {
        let x = room.rects[q];
        let rect = Rect { a0: geo.a(x[0]), a1: geo.a(x[2]), f0: geo.f(x[1]), f1: geo.f(x[3]) };
        let s = (rect.a1 - rect.a0) * (rect.f1 - rect.f0);
        if s > size {
            size = s;
            mid = ((rect.a0 + rect.a1) * 0.5, (rect.f0 + rect.f1) * 0.5);
        }
        out.push(rect);
    }
    (out, mid)
}

struct Walked {
    ok: bool,
    rooms: u32,
    reached: u32,
    why: String,
    climbed: bool, // the stair took the figure the way the plan says, and back
}

// In at the front door, into every room, up the stair and into every room there, down and out. `stop` > 0: stop in that room, counted
// from 1 through the storeys (for pictures).
fn tour(g: &mut Game, geo: &Geo, t: &mut Tally, script: &mut Vec<(u64, i32)>, stop: u32) -> Walked {
    let mut scratch = Vec::new();
    let mut res = Walked { ok: true, rooms: 0, reached: 0, why: String::new(), climbed: true };
    let door = front_door(geo);
    let street = door_point(geo, &door, 150.0);
    let none: Vec<Rect> = Vec::new();
    let inside = door_point(geo, &door, -(OUTER_T + 34.0));
    let path = find_way(g, geo, 0, inside, &none, &mut scratch);
    if path.len() == 0 || !walk(g, geo, &path, t, script) {
        res.ok = false;
        res.why = String::from("no way in at the front door");
        return res;
    }
    for k in 0..geo.spec.storeys as usize {
        if k > 0 {
            // up the stair
            let steps = stair_way(g, geo, k - 1);
            let foot = steps[0];
            let path = find_way(g, geo, k - 1, foot, &none, &mut scratch);
            if path.len() == 0 || !walk(g, geo, &path, t, script) {
                res.ok = false;
                res.why = String::from("the foot of the stair is not reached");
                return res;
            }
            let before = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
            if !walk(g, geo, &steps, t, script) || (g.ch.z - geo.floor_z(k)).abs() > 0.6 {
                res.ok = false;
                res.why = format!("the stair to floor {} was not climbed", k);
                return res;
            }
            let after = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
            let way = match geo.stair() {
                Some((_r, up)) => up,
                None => 0,
            };
            let moved = if way == 0 { before.1 - after.1 } else if way == 1 { after.0 - before.0 } else if way == 2 { after.1 - before.1 } else { before.0 - after.0 };
            // (one with two lanes comes back to where it began)
            let back = geo.plan.floors[k - 1].stairs[0].comes_back();
            res.climbed = res.climbed && if back { moved.abs() < 40.0 } else { moved > 40.0 };
        }
        for r in 0..geo.plan.floors[k].rooms.len() {
            res.rooms += 1;
            let (rects, mid) = room_rects(geo, k, r);
            let path = find_way(g, geo, k, mid, &rects, &mut scratch);
            if path.len() == 0 {
                res.why = format!("floor {} room {} has no way to it", k, r);
                res.ok = false;
                continue;
            }
            if !walk(g, geo, &path, t, script) {
                res.why = format!("stuck on the way to floor {} room {}", k, r);
                res.ok = false;
                continue;
            }
            let (a, f) = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
            let mut there = false;
            for q in 0..rects.len() {
                if rects[q].has(a, f, 8.0) {
                    there = true;
                }
            }
            if there && (g.ch.z - geo.floor_z(k)).abs() < 0.6 {
                res.reached += 1;
            }
            wait(g, 20, t, script);
            if res.rooms == stop {
                // turn to where the room is widest open: the corner of it farthest from here
                let mut far = (a, f);
                let mut fd = 0.0;
                for q in 0..rects.len() {
                    for c in 0..4 {
                        let p = (if c % 2 == 0 { rects[q].a0 } else { rects[q].a1 }, if c < 2 { rects[q].f0 } else { rects[q].f1 });
                        let d = (p.0 - a) * (p.0 - a) + (p.1 - f) * (p.1 - f);
                        if d > fd {
                            fd = d;
                            far = p;
                        }
                    }
                }
                let (x, y) = housewalk::to_world(&geo.spec, far.0, far.1);
                let want = atan2(-(x - g.ch.x) as f32, -(y - g.ch.y) as f32);
                let mdx = (-wrap_angle(want - g.boom.yaw) / MOUSE_SENS).round() as i32;
                let mut i = input(0);
                i.dt = t.dt;
                i.dx = mdx;
                frame(g, &i, t);
                script.push((0, mdx));
                wait(g, 60, t, script);
                return res;
            }
        }
    }
    let mut k = geo.spec.storeys as usize - 1;
    while k > 0 {
        let mut down = stair_way(g, geo, k - 1);
        down.reverse();
        let path = find_way(g, geo, k, down[0], &none, &mut scratch);
        if path.len() == 0 || !walk(g, geo, &path, t, script) || !walk(g, geo, &down, t, script) || (g.ch.z - geo.floor_z(k - 1)).abs() > 0.6 {
            res.ok = false;
            res.why = format!("no way down from floor {}", k);
            return res;
        }
        k -= 1;
    }
    let path = find_way(g, geo, 0, street, &none, &mut scratch);
    if path.len() == 0 || !walk(g, geo, &path, t, script) {
        res.ok = false;
        res.why = String::from("no way out to the street");
    }
    res
}

struct Report {
    fails: u32,
}

impl Report {
    fn line(&mut self, ok: bool, what: &str) {
        if !ok {
            self.fails += 1;
        }
        println!("{} {}", if ok { "PASS" } else { "FAIL" }, what);
    }
}

fn label(p: &Pick, up: u8) -> String {
    format!("{} house at {},{} heading {} storeys {} size {}x{} stair {}", if p.organic { "organic" } else { "grid" }, p.spec.lcx.round() as i64, p.spec.lcy.round() as i64, quadrant(&p.spec), p.spec.storeys, p.spec.w.round() as i64, p.spec.d.round() as i64, up)
}

fn geo_of(g: &Game, s: &HouseSpec) -> Geo {
    Geo::new(s, housewalk::make_plan(&g.world.seed, s))
}

fn check_house(rep: &mut Report, p: &Pick) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let up = match geo.stair() {
        Some((_r, u)) => u,
        None => 9,
    };
    println!("-- {}", label(p, up));
    let mut t = Tally::new();
    let mut script: Vec<(u64, i32)> = Vec::new();
    let door = front_door(&geo);
    let street = door_point(&geo, &door, 150.0);
    put(&mut g, &geo, street.0, street.1);
    let mut waited = 0;
    while is_open(&g, &p.spec).is_none() && waited < 300 {
        frame(&mut g, &input(0), &mut t);
        waited += 1;
    }
    let tris = is_open(&g, &p.spec);
    rep.line(tris.is_some(), &format!("rooms are built (after {} frames, {} triangles)", waited, tris.unwrap_or(0)));
    if tris.is_none() {
        return;
    }
    // The fullest house has 47380, about 20000 of them furniture (docs/design/props.md, "Dear furniture"). The limit was 40000, and passed over: a house had up to
    // 46946 before the redrawn props. The frame that makes such a chunk does less work now than then (344 million instructions for 374, the count below), and
    // takes no longer: 6.9 to 9.2 ms in the middle for three storeys in runs of walkcheck time (rustc, 2026-12-29, a busy machine), 8.5 before the props, 10.9 to 12.8 with them.
    // (a block of flats has four storeys and eight flats: it has 50000)
    let most = if p.spec.civic == FLATS { 50000 } else if worldgen::civic::flats(p.spec.civic) { 12500 * p.spec.storeys as u32 } else { 48000 };
    rep.line(tris.unwrap_or(0) < most, &format!("triangles of the house's inside are bounded (under {})", most));
    wait(&mut g, 10, &mut t, &mut script);
    let res = tour(&mut g, &geo, &mut t, &mut script, 0);
    rep.line(res.ok, &format!("in at the front door, round and out again{}{}", if res.ok { "" } else { ": " }, res.why));
    rep.line(res.reached == res.rooms && res.rooms > 0, &format!("every room reached ({} of {})", res.reached, res.rooms));
    if geo.spec.storeys > 1 {
        rep.line(res.climbed, "climbing moves the figure the way the plan's stair goes");
    }
    rep.line(t.in_wall == 0, &format!("never inside a wall ({} frames of {})", t.in_wall, t.frames));
    rep.line(t.off_floor == 0 && t.steep == 0, &format!("height always on a floor, stair, step or ground ({} off, {} jumps)", t.off_floor, t.steep));
    rep.line(t.cam_wall == 0, &format!("camera never in or beyond a wall ({} frames)", t.cam_wall));
    rep.line(t.cam_line == 0, &format!("camera always has a clear line to the head ({} frames without)", t.cam_line));
    rep.line(t.plans_max <= 1, &format!("at most {} house plan a frame", t.plans_max));
    // The fullest chunk of homes, two houses in it, has 78768; it had 73714 before the redrawn props (with 65000 allowed), and 249504 with all of theirs. The one
    // that has 71470 takes 344 million instructions to make (callgrind, World::stream), against 374 before the redrawn props and 774 with all of theirs.
    // (in the centre of a large town two blocks can stand in one chunk: 8 to 15 ms for the frame that makes it, to be brought down before large towns are the rule)
    let fullest = if p.spec.civic == BLOCK || p.spec.civic == TOWER { 110000 } else { 80000 };
    rep.line(t.tris_max <= fullest, &format!("at most {} chunks with rooms built in a frame, {} triangles of rooms ({} at most)", t.builds_max, t.tris_max, fullest));
    let near = closeups::A_FRAME + closeups::MOST_IN_ONE;
    rep.line(t.near_max <= near && (t.near_max > 0 || !rich_for(p)), &format!("goods near the camera are made a few a frame: {} triangles ({} at most)", t.near_max, near));
    rep.line(t.near_late <= 10, &format!("what is within 10 m has its goods soon: after {} frames (10 at most), {} pieces at once", t.near_late, t.near_most));
    let indoor = t.indoor.max(1);
    rep.line(t.shown_near == 0, &format!("the figure is not drawn when the camera is in it ({} frames)", t.shown_near));
    println!("     camera indoors: figure hidden {} percent of {} frames, mean reach {}, largest step {}, {} turns in {} doorway frames", t.hidden * 100 / indoor, t.indoor, t.reach_sum / (indoor as u64), t.jump_max, t.door_turns, t.door_frames);
    for n in 0..t.first.len() {
        println!("{}", t.first[n]);
    }
}

// Straight in and out through the front door: the camera must not jump in and out.
fn check_door(rep: &mut Report, p: &Pick) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let door = front_door(&geo);
    let street = door_point(&geo, &door, 110.0);
    put(&mut g, &geo, street.0, street.1);
    let mut t = Tally::new();
    let mut waited = 0;
    while is_open(&g, &p.spec).is_none() && waited < 300 {
        frame(&mut g, &input(0), &mut t);
        waited += 1;
    }
    let mut turns = 0;
    let mut way = 0;
    let mut last = g.boom.t;
    for _i in 0..150 {
        let (_a, f) = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
        let keys = if f > geo.f1 - 50.0 { KEY_UP | KEY_THRUST } else { 0 };
        frame(&mut g, &input(keys), &mut t);
        let d = g.boom.t - last;
        last = g.boom.t;
        let now = if d > 0.02 { 1 } else if d < -0.02 { -1 } else { 0 };
        if now != 0 && way != 0 && now != way {
            turns += 1;
        }
        if now != 0 {
            way = now;
        }
    }
    rep.line(turns <= 3, &format!("walking in at the door the camera changes its mind {} times (3 at most)", turns));
}

// A horde round a figure standing in a house: none in a wall, none off the floors.
fn check_zombies(rep: &mut Report, p: &Pick) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let door = front_door(&geo);
    let inside = door_point(&geo, &door, -(OUTER_T + 34.0));
    let street = door_point(&geo, &door, 150.0);
    put(&mut g, &geo, street.0, street.1);
    let mut t = Tally::new();
    let mut waited = 0;
    while is_open(&g, &p.spec).is_none() && waited < 300 {
        frame(&mut g, &input(0), &mut t);
        waited += 1;
    }
    let mut scratch = Vec::new();
    let mut script: Vec<(u64, i32)> = Vec::new();
    let path = find_way(&g, &geo, 0, inside, &Vec::new(), &mut scratch);
    let ok = path.len() > 0 && walk(&mut g, &geo, &path, &mut t, &mut script);
    g.onslaught.stress = 120;
    frame(&mut g, &input(KEY_O), &mut t);
    println!("-- a horde round the figure in a house of {} storeys{}", geo.spec.storeys, if ok { "" } else { " (the walk in failed)" });
    let mut at: Vec<(f64, f64, f64, u8)> = Vec::new();
    let mut in_wall = 0;
    let mut floating = 0;
    let mut most = 0;
    let mut seen = 0;
    for _i in 0..900 {
        frame(&mut g, &input(0), &mut t);
        g.onslaught.positions(&mut at);
        let mut now = 0;
        for n in 0..at.len() {
            let (a, f) = housewalk::to_local(&geo.spec, at[n].0, at[n].1);
            if a < geo.a0 - 40.0 || a > geo.a1 + 40.0 || f < geo.f0 - 40.0 || f > geo.f1 + 40.0 {
                continue;
            }
            seen += 1;
            let z = at[n].2;
            let k = geo.level(z, 30.0);
            if geo.in_wall(k, a, f, 3.0) {
                in_wall += 1;
            }
            if a > geo.a0 && a < geo.a1 && f > geo.f0 && f < geo.f1 {
                now += 1;
                // easing onto a floor takes a few frames; well above the storey it is on, and not on the stair, would be floating
                let on_stair = match geo.stair() {
                    Some((r, _up)) => r.has(a, f, 8.0),
                    None => false,
                };
                if z > geo.floor_z(k) + 20.0 && !on_stair {
                    floating += 1;
                }
            }
        }
        if now > most {
            most = now;
        }
    }
    // a crowd may pin one between a piece of furniture and a corner for a frame: at most one look in 20000
    rep.line(ok && in_wall * 20000 <= seen, &format!("no zombie inside a wall ({} of {} looks, {} in the house at once)", in_wall, seen, most));
    rep.line(floating == 0, &format!("no zombie floating ({})", floating));
}

// What a brute with its feet at `zombie` takes off a player whose feet are at `player`, in a second and a half. None: it could
// not be put there.
fn blows(g: &mut Game, zombie: (f64, f64, f64), player: (f64, f64, f64)) -> Option<f32> {
    g.onslaught.stop();
    g.onslaught.horde_cap = 0; // none but ours
    g.onslaught.update(DT, true, &g.world, player.0, player.1, player.2);
    if !g.onslaught.put_zombie(&g.world, onslaught::BRUTE, zombie.0, zombie.1, zombie.2) {
        return None;
    }
    for _i in 0..90 {
        g.onslaught.update(DT, false, &g.world, player.0, player.1, player.2);
    }
    Some(100.0 - g.onslaught.hp)
}

// The same through the game, for a player who sits in something: the zombie `off` units from it, on the ground.
fn blows_seated(g: &mut Game, off: (f64, f64)) -> Option<f32> {
    g.onslaught.stop();
    g.onslaught.horde_cap = 0;
    g.update_horde(&input(KEY_O));
    let (x, y) = (g.ch.x + off.0, g.ch.y + off.1);
    let z = g.world.footing(x, y);
    if !g.onslaught.put_zombie(&g.world, onslaught::BRUTE, x, y, z) {
        return None;
    }
    for _i in 0..90 {
        g.update_horde(&input(0));
    }
    Some(100.0 - g.onslaught.hp)
}

// What the automatic weapon does in a second to walkers with their feet at `zombies`, the player's feet at `player`: the kills, and
// where its shots ended. None: they could not be put there.
fn shots(g: &mut Game, weapon: usize, zombies: &[(f64, f64, f64)], player: (f64, f64, f64)) -> Option<(i32, Vec<(f64, f64)>)> {
    g.onslaught.stop();
    g.onslaught.horde_cap = 0;
    g.onslaught.update(DT, true, &g.world, player.0, player.1, player.2);
    g.onslaught.weapon = weapon;
    for i in 0..zombies.len() {
        if !g.onslaught.put_zombie(&g.world, onslaught::WALKER, zombies[i].0, zombies[i].1, zombies[i].2) {
            return None;
        }
    }
    let mut ends = Vec::new();
    for _i in 0..60 {
        g.onslaught.tracers.clear();
        g.onslaught.update(DT, false, &g.world, player.0, player.1, player.2);
        for k in 0..g.onslaught.tracers.len() {
            ends.push((g.onslaught.tracers[k].bx, g.onslaught.tracers[k].by));
        }
    }
    Some((g.onslaught.kills, ends))
}

// The same through the game, for a player who sits in something: the kills.
fn shots_seated(g: &mut Game, off: (f64, f64)) -> Option<i32> {
    g.onslaught.stop();
    g.onslaught.horde_cap = 0;
    g.update_horde(&input(KEY_O));
    let (x, y) = (g.ch.x + off.0, g.ch.y + off.1);
    let z = g.world.footing(x, y);
    if !g.onslaught.put_zombie(&g.world, onslaught::WALKER, x, y, z) {
        return None;
    }
    for _i in 0..60 {
        g.update_horde(&input(0));
    }
    Some(g.onslaught.kills)
}

// (kills, shots) of a run of shots(); (-1, 0) if there was none.
fn tally_shots(s: &Option<(i32, Vec<(f64, f64)>)>) -> (i32, usize) {
    match s {
        Some((kills, ends)) => (*kills, ends.len()),
        None => (-1, 0),
    }
}

fn hurts(d: Option<f32>) -> bool {
    match d {
        Some(v) => v > 0.0,
        None => false,
    }
}

fn harmless(d: Option<f32>) -> bool {
    match d {
        Some(v) => v == 0.0,
        None => false,
    }
}

// A place along the outer wall at a0 of the ground floor with no window or door near it.
fn blind_spot(geo: &Geo) -> Option<f64> {
    let mut f = geo.f0 + 30.0;
    while f < geo.f1 - 30.0 {
        let mut clear = true;
        for n in 0..geo.plan.floors[0].openings.len() {
            let o = geo.plan.floors[0].openings[n];
            if !o.along_i && o.at <= 0.01 && f > geo.f(o.from) - 30.0 && f < geo.f(o.to) + 30.0 {
                clear = false;
            }
        }
        if clear {
            return Some(f);
        }
        f += 4.0;
    }
    None
}

// A place of the ground floor, away from the stair, where a brute stands without being pushed aside.
fn free_spot(g: &Game, geo: &Geo) -> Option<(f64, f64)> {
    let mut scratch = Vec::new();
    let mut a = geo.a0 + 30.0;
    while a < geo.a1 - 30.0 {
        let mut f = geo.f0 + 30.0;
        while f < geo.f1 - 30.0 {
            let by_stair = match geo.stair() {
                Some((r, _up)) => r.has(a, f, 50.0),
                None => false,
            };
            let (mut x, mut y) = housewalk::to_world(&geo.spec, a, f);
            if !by_stair && !g.world.collide_circle(&mut x, &mut y, 15.0, geo.floor_z(0), &mut scratch) {
                return Some((a, f));
            }
            f += 4.0;
        }
        a += 4.0;
    }
    None
}

// A zombie's blow needs the same level and nothing in between; a shot of the automatic weapon needs nothing in between.
fn check_blows(rep: &mut Report, p: &Pick) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let door = front_door(&geo);
    let street = door_point(&geo, &door, 150.0);
    put(&mut g, &geo, street.0, street.1);
    let mut t = Tally::new();
    let mut waited = 0;
    while is_open(&g, &p.spec).is_none() && waited < 300 {
        frame(&mut g, &input(0), &mut t);
        waited += 1;
    }
    println!("-- blows round a house of {} storeys", geo.spec.storeys);
    let f = match blind_spot(&geo) {
        Some(v) => v,
        None => {
            rep.line(false, "a stretch of outer wall without an opening");
            return;
        }
    };
    let at = |a: f64, f: f64, z: f64| {
        let (x, y) = housewalk::to_world(&geo.spec, a, f);
        (x, y, z)
    };
    let inside = at(geo.a0 + OUTER_T + 12.0, f, geo.floor_z(0));
    let mut outside = at(geo.a0 - 17.0, f, 0.0);
    outside.2 = g.world.footing(outside.0, outside.1);
    let through = blows(&mut g, outside, inside);
    rep.line(harmless(through), &format!("none through an outer wall ({:?})", through));
    let (sa, sf) = match free_spot(&g, &geo) {
        Some(v) => v,
        None => {
            rep.line(false, "a free place on the ground floor");
            return;
        }
    };
    let above = at(sa + 6.0, sf, geo.floor_z(1));
    let below = at(sa, sf, geo.floor_z(0));
    let under = blows(&mut g, below, above);
    rep.line(harmless(under), &format!("none from the floor below ({:?})", under));
    let mut open = at(street.0, street.1, 0.0);
    open.2 = g.world.footing(open.0, open.1);
    let mut near = at(street.0 - (OUTER_T + 29.0), street.1, 0.0);
    near.2 = g.world.footing(near.0, near.1);
    let beside = blows(&mut g, near, open);
    rep.line(hurts(beside), &format!("the same zombie beside the player in the open hurts ({:?})", beside));
    let within = door_point(&geo, &door, -14.0);
    let without = door_point(&geo, &door, 22.0);
    let player = at(within.0, within.1, geo.floor_z(0));
    let mut zombie = at(without.0, without.1, 0.0);
    zombie.2 = g.world.footing(zombie.0, zombie.1);
    let doorway = blows(&mut g, zombie, player);
    rep.line(hurts(doorway), &format!("through the open front door it hurts ({:?})", doorway));
    // the shots
    let s = tally_shots(&shots(&mut g, 0, &[inside], outside));
    rep.line(s == (0, 0), &format!("no shot through an outer wall (kills, shots: {:?})", s));
    let s = tally_shots(&shots(&mut g, 0, &[below], above));
    rep.line(s == (0, 0), &format!("no shot through a floor ({:?})", s));
    let s = tally_shots(&shots(&mut g, 0, &[near], open));
    rep.line(s.0 == 1, &format!("a zombie in the open is shot ({:?})", s));
    let step = door_point(&geo, &door, 100.0);
    let mut caller = at(step.0, step.1, 0.0);
    caller.2 = g.world.footing(caller.0, caller.1);
    let s = tally_shots(&shots(&mut g, 0, &[caller], player));
    rep.line(s.0 == 1, &format!("a zombie is shot through the open front door ({:?})", s));
    // the player outside the wall, a zombie behind it, and one in the open that is farther away
    let mut stand = at(geo.a0 - 60.0, f, 0.0);
    stand.2 = g.world.footing(stand.0, stand.1);
    let ways: [(f64, f64); 8] = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7), (-0.7, -0.7), (0.7, -0.7)];
    let mut found = None;
    let mut scratch = Vec::new();
    for k in 0..ways.len() {
        let (x, y) = (stand.0 + 150.0 * ways[k].0, stand.1 + 150.0 * ways[k].1);
        let z = g.world.footing(x, y);
        if found.is_none() && g.world.sight_blocked([stand.0, stand.1, stand.2 + 42.0], [x, y, z + 42.0], &mut scratch).is_none() {
            found = Some((k, (x, y, z)));
        }
    }
    let (way, seen) = match found {
        Some(v) => v,
        None => {
            rep.line(false, "a place in the open beside the house");
            return;
        }
    };
    let r = shots(&mut g, 0, &[inside, seen], stand);
    let mut astray = 0;
    if let Some((_kills, ends)) = &r {
        for k in 0..ends.len() {
            let (dx, dy) = (ends[k].0 - seen.0, ends[k].1 - seen.1);
            if dx * dx + dy * dy > 90.0 * 90.0 {
                astray += 1;
            }
        }
    }
    let s = tally_shots(&r);
    rep.line(s.0 == 1 && astray == 0, &format!("the one in sight is shot, not a nearer one behind the wall ({:?}, {} astray)", s, astray));
    // the rifle goes through two
    let mut front = at(geo.a0 - 25.0, f, 0.0);
    front.2 = g.world.footing(front.0, front.1);
    let s = tally_shots(&shots(&mut g, 2, &[front, inside], stand));
    rep.line(s.0 == 1, &format!("the rifle does not go on through the wall ({:?})", s));
    let mut first = (stand.0 + 90.0 * ways[way].0, stand.1 + 90.0 * ways[way].1, 0.0);
    first.2 = g.world.footing(first.0, first.1);
    let s = tally_shots(&shots(&mut g, 2, &[first, seen], stand));
    rep.line(s == (2, 2), &format!("in the open two shots of it kill both ({:?})", s));
    // in a car, which is no cover to its driver
    g.enable_cars();
    for _i in 0..200 {
        frame(&mut g, &input(0), &mut t);
    }
    let by = Cars::nearest_door(&mut g.world, g.ch.x, g.ch.y, 2);
    if let Some((x, y, yaw)) = by {
        g.world.stream((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32, 1, 0);
        g.ch.place(x, y, yaw);
        g.ch.z = g.world.footing(x, y);
        g.boom = Boom::new(yaw);
        for _i in 0..200 {
            frame(&mut g, &input(0), &mut t);
        }
        g.update(&input(KEY_F));
        g.update(&input(0));
    }
    let seated = if g.driving() {
        // on the side of the door the figure got in by
        let (dx, dy) = match by {
            Some((x, y, _yaw)) => (x - g.ch.x, y - g.ch.y),
            None => (0.0, 0.0),
        };
        let d = (dx * dx + dy * dy).sqrt().max(1.0);
        let hurt = blows_seated(&mut g, (dx / d * 45.0, dy / d * 45.0));
        (hurt, shots_seated(&mut g, (dx / d * 100.0, dy / d * 100.0)))
    } else {
        (None, None)
    };
    rep.line(hurts(seated.0), &format!("a driver is still hurt ({:?})", seated.0));
    rep.line(seated.1 == Some(1), &format!("a driver still shoots ({:?})", seated.1));
    // and in the aeroplane that stands, whose middle is well above the ground
    let mut g = new_game(false, true);
    g.go_to_airfield();
    for _i in 0..300 {
        g.update(&input(0));
    }
    g.update(&input(KEY_F));
    g.update(&input(0));
    let aboard = g.aboard();
    let pilot = if aboard { blows_seated(&mut g, (45.0, 0.0)) } else { None };
    let kills = if aboard { shots_seated(&mut g, (100.0, 0.0)) } else { None };
    rep.line(kills == Some(1), &format!("a pilot on the ground still shoots ({:?})", kills));
    rep.line(hurts(pilot), &format!("a pilot on the ground is still hurt ({:?})", pilot));
}

// The parked cars in the collision round the spawn, and all obstacles there.
fn car_boxes(houses: bool) -> (usize, usize) {
    let mut g = new_game(false, houses);
    g.enable_cars();
    for _i in 0..400 {
        g.update(&input(0));
    }
    let mut cars = 0;
    let mut all = 0;
    for dy in -2..3 {
        for dx in -2..3 {
            if let Some(i) = g.world.get(dx, dy) {
                let obs = &g.world.slots[i].obs;
                for n in 0..obs.len() {
                    if obs[n].kind == KIND_CAR {
                        cars += 1;
                    }
                    all += 1;
                }
            }
        }
    }
    (cars, all)
}

fn kind_name(civic: u8) -> &'static str {
    if civic == SHOP {
        "shop"
    } else if civic == DINER {
        "diner"
    } else if civic == FLATS {
        "block of flats"
    } else if civic == BLOCK {
        "block of a large town"
    } else if civic == TOWER {
        "tower"
    } else {
        "petrol station"
    }
}

// Walks about under a station's canopy, in both lanes and between the pumps: nothing stops the figure there but the pumps and posts,
// and the camera stays as far behind it as in the open (but for the kiosk's own wall), under the canopy and never in it.
fn check_forecourt(rep: &mut Report, p: &Pick) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let s = p.spec;
    let half = premises::canopy_half(&s);
    let at = |a: f64, f: f64| (s.shift + a, s.front_b + f);
    let start = at(0.0, 330.0);
    put(&mut g, &geo, start.0, start.1);
    let mut t = Tally::new();
    let mut script: Vec<(u64, i32)> = Vec::new();
    wait(&mut g, 90, &mut t, &mut script);
    let reach = |g: &Game| {
        let (dx, dy, dz) = (g.cam.x - g.ch.x, g.cam.y - g.ch.y, g.cam.alt - (g.ch.z + 44.0));
        (dx * dx + dy * dy + dz * dz).sqrt()
    };
    let open = reach(&g);
    let way = [(half - 10.0, 250.0), (-half + 10.0, 250.0), (-half + 10.0, 120.0), (half - 10.0, 120.0), (0.0, 130.0), (0.0, 250.0), (0.0, 330.0)];
    let (mut from, mut arrived, mut least, mut high, mut hidden, mut under) = ((0.0, 330.0), true, open, 0.0f64, 0, 0);
    for to in way {
        // in short steps, so that the camera is looked at all the way
        let dx: f64 = to.0 - from.0;
        let dy: f64 = to.1 - from.1;
        let n = ((dx * dx + dy * dy).sqrt() / 16.0).ceil().max(1.0);
        for k in 1..n as i32 + 1 {
            let q = k as f64 / n;
            arrived = arrived && walk(&mut g, &geo, &vec![at(from.0 + dx * q, from.1 + dy * q)], &mut t, &mut script);
            // (only the kiosk's own front, with its frames and sills, may bring the camera in, when the figure walks away from it)
            let (ca, cf) = housewalk::to_local(&s, g.cam.x, g.cam.y);
            if !((ca - s.shift).abs() < s.w * 0.5 + 20.0 && cf - s.front_b < 30.0) {
                least = least.min(reach(&g));
            }
            high = high.max(g.cam.alt - s.base);
            hidden += !g.character_visible() as u32;
            let f = from.1 + dy * q;
            under += (f > premises::CANOPY_BACK && f < premises::CANOPY_FRONT) as u32;
        }
        from = to;
    }
    rep.line(arrived && under > 40, &format!("walks across under the canopy, both lanes and between the pumps ({} places under it)", under));
    rep.line(least > open * 0.9 && hidden == 0 && high < premises::CANOPY_UNDER - 8.0, &format!("the camera has no trouble there: {:.0} behind in the open, {:.0} at least away from the kiosk, at most {:.0} high, figure hidden {} times", open, least, high, hidden));
    rep.line(t.off_floor == 0 && t.cam_wall == 0 && t.cam_line == 0, &format!("on the ground, the camera in no wall ({} off, {} and {} frames)", t.off_floor, t.cam_wall, t.cam_line));
    // shots pass under the canopy at any height there is, and stop at a pump, a post and the canopy itself
    let mut scratch = Vec::new();
    let point = |a: f64, f: f64, h: f64| {
        let q = at(a, f);
        let (x, y) = housewalk::to_world(&s, q.0, q.1);
        [x, y, s.base + h]
    };
    let mut free_of = |p: [f64; 3], q: [f64; 3]| g.world.sight_blocked(p, q, &mut scratch).is_none();
    let top = premises::CANOPY_UNDER;
    let mut clear = true;
    for h in [30.0, 64.0, top - 30.0, top - 4.0] {
        clear = clear && free_of(point(half - 4.0, 250.0, h), point(4.0 - half, 250.0, h)) && free_of(point(0.0, 330.0, h), point(0.0, 120.0, h));
    }
    let pump = free_of(point(premises::PUMP_A, 250.0, 40.0), point(premises::PUMP_A, 110.0, 40.0));
    let post = free_of(point(premises::POST_A, 250.0, 100.0), point(premises::POST_A, 110.0, 100.0));
    let roof = free_of(point(0.0, 250.0, top + 80.0), point(0.0, 250.0, top - 40.0));
    rep.line(clear && !pump && !post && !roof, &format!("shots pass under the canopy and stop at a pump, a post and the canopy (clear {}, through a pump {}, a post {}, the canopy {})", clear, pump, post, roof));
    // and a zombie walks there as the figure does (both are stopped by `collide_circle`)
    let r = 19.0; // a walker zombie's (survival's foe.rs)
    let mut walks = true;
    for (a, f) in [(half - 10.0, 250.0), (10.0 - half, 250.0), (10.0 - half, 120.0), (half - 10.0, 120.0), (0.0, 130.0), (0.0, 250.0)] {
        let p = point(a, f, 0.0);
        walks = walks && free(&g, p[0], p[1], s.base, r, &mut scratch);
    }
    let p = point(premises::PUMP_A, premises::ISLAND_F, 0.0);
    rep.line(walks && !free(&g, p[0], p[1], s.base, r, &mut scratch), "a zombie walks freely under the canopy, and not into a pump");
    // a pump is in the way
    let beside = at(premises::PUMP_A, 250.0);
    let mut ok = walk(&mut g, &geo, &vec![at(0.0, 250.0), beside], &mut t, &mut script);
    ok = ok && !walk(&mut g, &geo, &vec![at(premises::PUMP_A, 110.0)], &mut t, &mut script);
    let (_a, f) = housewalk::to_local(&s, g.ch.x, g.ch.y);
    rep.line(ok && f > s.front_b + premises::ISLAND_F + 15.0, &format!("a pump stops the figure {:.0} short of its middle", f - s.front_b - premises::ISLAND_F));
}

// The parts of the whole check, which do not depend on each other: `walkcheck part K` runs one by itself (tools/check-walk.sh all, side by side).
const HOUSE_PARTS: usize = 8;
const PARTS: usize = HOUSE_PARTS + 6 + climb::PARTS;

fn run_part(k: usize) -> bool {
    let mut rep = Report { fails: 0 };
    if k < HOUSE_PARTS {
        check_houses(&mut rep, k);
    } else if k == HOUSE_PARTS {
        check_crowds(&mut rep);
    } else if k == HOUSE_PARTS + 1 {
        check_premises(&mut rep);
    } else if k == HOUSE_PARTS + 2 {
        let (cars_off, all_off) = car_boxes(false);
        let (cars_on, all_on) = car_boxes(true);
        rep.line(cars_off == cars_on && all_off == all_on && cars_off > 0, &format!("parked cars are found with houses on as off ({} and {})", cars_on, cars_off));
    } else if k == HOUSE_PARTS + 3 {
        sites::run(&mut rep);
    } else if k == HOUSE_PARTS + 4 {
        skilift::run(&mut rep);
    } else if k == HOUSE_PARTS + 5 {
        church::run(&mut rep);
    } else {
        climb::run(&mut rep, Some(k - HOUSE_PARTS - 6));
    }
    rep.fails == 0
}

fn run_checks() -> bool {
    let mut fails = 0;
    for k in 0..PARTS {
        fails += !run_part(k) as u32;
    }
    if fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} parts FAILED", fails);
    }
    fails == 0
}

// Every HOUSE_PARTS-th of the houses, from the k-th; the first part also looks at all that were taken.
fn check_houses(rep: &mut Report, k: usize) {
    let mut picks: Vec<Pick> = Vec::new();
    let shut = pick_houses(&mut picks);
    if k == 0 {
        println!("digest off {}", off_digest());
        let g = new_game(false, false);
        let mut quiet = g.world.plans_made == 0 && g.world.plans.len() == 0;
        for i in 0..g.world.slots.len() {
            quiet = quiet && g.world.slots[i].lots.len() == 0 && !g.world.slots[i].inner;
        }
        rep.line(quiet, "with the switch off no house is planned or opened");
        let mut one = 0;
        let mut two = 0;
        let mut three = 0;
        let mut shallow = 0;
        let mut organic = 0;
        for n in 0..picks.len() {
            if picks[n].spec.storeys == 1 {
                one += 1;
            } else if picks[n].spec.storeys == 2 {
                two += 1;
            } else {
                three += 1;
            }
            if picks[n].spec.d < 336.0 {
                shallow += 1;
            }
            if picks[n].organic {
                organic += 1;
            }
        }
        rep.line(one >= 4 && two >= 4 && three >= 4 && organic >= 4 && shallow >= 1, &format!("{} houses of one storey, {} of two and {} of three taken, {} of them organic, {} shallower than 336", one, two, three, organic, shallow));
        rep.line(shut == 0, &format!("every house of the towns can be opened ({} cannot)", shut));
    }
    for n in 0..picks.len() {
        if n % HOUSE_PARTS == k {
            check_house(rep, &picks[n]);
            if n == 0 || picks[n].organic != picks[n - 1].organic {
                println!("-- the front door of a {} house", if picks[n].organic { "organic" } else { "grid" });
                check_door(rep, &picks[n]);
            }
        }
    }
}

fn check_crowds(rep: &mut Report) {
    let mut picks: Vec<Pick> = Vec::new();
    pick_houses(&mut picks);
    for storeys in 1..4 {
        for n in 0..picks.len() {
            if picks[n].spec.storeys == storeys {
                check_zombies(rep, &picks[n]);
                break;
            }
        }
    }
    for n in 0..picks.len() {
        if picks[n].spec.storeys == 2 {
            check_blows(rep, &picks[n]);
            break;
        }
    }
}

fn check_premises(rep: &mut Report) {
    let mut premises: Vec<Pick> = Vec::new();
    pick_premises(&mut premises);
    rep.line(premises.len() == 8, &format!("a shop, a diner, a petrol station and a block of flats found in grid and in organic towns ({} of 8)", premises.len()));
    for p in premises.iter() {
        println!("-- the {} below", kind_name(p.spec.civic));
        check_house(rep, p);
        check_door(rep, p);
        if p.spec.civic == FUEL {
            check_forecourt(rep, p);
        }
        if flats::is(p.spec.civic) {
            check_balconies(rep, p);
        }
    }
}

// A view of the house from (a, f) towards (b, g), for tools/shot.sh: X Y ALT HEADING PITCH.
fn view(geo: &Geo, name: &str, from: (f64, f64), to: (f64, f64), alt: f64, pitch: i32) {
    let (x, y) = housewalk::to_world(&geo.spec, from.0, from.1);
    let (u, v) = housewalk::to_world(&geo.spec, to.0, to.1);
    let mut h = (atan2((u - x) as f32, -(v - y) as f32) * 57.29578).round() as i32;
    if h < 0 {
        h += 360;
    }
    println!("{} {} {} {} {} {}", name, x.round() as i64, y.round() as i64, alt.round() as i64, h, pitch);
}

// Views of house n of the list: the front door from the street, every room from a corner of it, the stair from below and above.
fn print_views(p: &Pick) {
    let g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let door = front_door(&geo);
    let street = door_point(&geo, &door, 230.0);
    let aside = if door.along_i { (street.0 + 90.0, street.1) } else { (street.0, street.1 + 90.0) };
    view(&geo, "street", aside, door_point(&geo, &door, 0.0), geo.floor_z(0) + 80.0, -6);
    for k in 0..geo.spec.storeys as usize {
        for r in 0..geo.plan.floors[k].rooms.len() {
            let (rects, mid) = room_rects(&geo, k, r);
            let q = rects[0];
            let corner = (q.a0 + 22.0, q.f0 + 22.0);
            let other = (q.a1 - 22.0, q.f1 - 22.0);
            let kind = geo.plan.floors[k].rooms[r].kind;
            view(&geo, &format!("floor{}-room{}-kind{}-a", k, r, kind), corner, mid, geo.floor_z(k) + 62.0, -16);
            view(&geo, &format!("floor{}-room{}-kind{}-b", k, r, kind), other, mid, geo.floor_z(k) + 62.0, -16);
        }
    }
    if geo.spec.storeys > 1 {
        let (foot, head) = geo.stair_ends();
        view(&geo, "stair-below", foot, head, geo.floor_z(0) + 55.0, 14);
        view(&geo, "stair-above", head, foot, geo.floor_z(1) + 66.0, -34);
        if geo.spec.storeys > 2 {
            view(&geo, "stair2-below", foot, head, geo.floor_z(1) + 55.0, 14);
            view(&geo, "stair2-above", head, foot, geo.floor_z(2) + 66.0, -34);
        }
    }
}

// A way from the spawn over open ground to a point of the world, on a coarse grid.
fn overland(g: &Game, to: (f64, f64)) -> Vec<(f64, f64)> {
    let step = 16.0;
    let x0 = g.ch.x.min(to.0) - 600.0;
    let y0 = g.ch.y.min(to.1) - 600.0;
    let nx = (((g.ch.x - to.0).abs() + 1200.0) / step) as usize + 1;
    let ny = (((g.ch.y - to.1).abs() + 1200.0) / step) as usize + 1;
    let mut scratch = Vec::new();
    let mut from: Vec<i32> = vec![-1; nx * ny];
    let mut queue: Vec<usize> = Vec::new();
    let si = ((g.ch.x - x0) / step).round() as usize;
    let sj = ((g.ch.y - y0) / step).round() as usize;
    let gi = ((to.0 - x0) / step).round() as usize;
    let gj = ((to.1 - y0) / step).round() as usize;
    from[sj * nx + si] = (sj * nx + si) as i32;
    queue.push(sj * nx + si);
    let mut head = 0;
    while head < queue.len() && from[gj * nx + gi] < 0 {
        let at = queue[head];
        head += 1;
        for e in 0..4 {
            let i = (at % nx) as i32 + if e == 0 { 1 } else if e == 1 { -1 } else { 0 };
            let j = (at / nx) as i32 + if e == 2 { 1 } else if e == 3 { -1 } else { 0 };
            if i < 0 || j < 0 || i >= nx as i32 || j >= ny as i32 {
                continue;
            }
            let next = (j as usize) * nx + i as usize;
            if from[next] >= 0 {
                continue;
            }
            let x = x0 + (i as f64) * step;
            let y = y0 + (j as f64) * step;
            if free(g, x, y, g.world.footing(x, y), 20.0, &mut scratch) {
                from[next] = at as i32;
                queue.push(next);
            }
        }
    }
    let mut path: Vec<(f64, f64)> = Vec::new();
    let mut at = gj * nx + gi;
    if from[at] < 0 {
        return path;
    }
    while from[at] as usize != at {
        path.push((x0 + ((at % nx) as f64) * step, y0 + ((at / nx) as f64) * step));
        at = from[at] as usize;
    }
    reverse(&mut path);
    path
}

// The input that takes the figure from the spawn into house n, to stop in its room number `room`: [[frames,keys,dx,dy,buttons,wheel]].
fn print_route(p: &Pick, room: u32) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let door = front_door(&geo);
    let street = door_point(&geo, &door, 150.0);
    let (x, y) = housewalk::to_world(&geo.spec, street.0, street.1);
    let mut t = Tally::new();
    t.dt = SHOT_DT;
    let mut script: Vec<(u64, i32)> = Vec::new();
    wait(&mut g, 30, &mut t, &mut script);
    let way = overland(&g, (x, y));
    let mut local: Vec<(f64, f64)> = Vec::new();
    for n in 0..way.len() {
        if n % 6 == 5 || n + 1 == way.len() {
            local.push(housewalk::to_local(&geo.spec, way[n].0, way[n].1));
        }
    }
    let there = local.len() > 0 && walk(&mut g, &geo, &local, &mut t, &mut script);
    wait(&mut g, 60, &mut t, &mut script);
    if there && room > 0 {
        tour(&mut g, &geo, &mut t, &mut script, room);
    }
    eprintln!("route ends at {},{} height {}", g.ch.x.round() as i64, g.ch.y.round() as i64, g.ch.z.round() as i64);
    let mut out = String::from("[");
    let mut n = 0;
    while n < script.len() {
        let mut m = n + 1;
        while m < script.len() && script[m] == script[n] {
            m += 1;
        }
        if n > 0 {
            out.push(',');
        }
        out.push_str(&format!("[{},{},{},0,0,0]", m - n, script[n].0, script[n].1));
        n = m;
    }
    out.push(']');
    println!("{}", out);
}

// A and D go sideways with the view held, on foot and flying, and the arrows still turn it; the console's teleports put the figure on its
// feet where it can stand, also out of a car and out of a plane in the air.
fn check_moves() -> bool {
    let mut ok = true;
    let mut g = Game::with_options(6, true, true, true);
    g.enable_cars();
    for k in 0..4 {
        let flying = k >= 2;
        let left = k % 2 == 0;
        if !g.teleport(0.0, 0.0, 0.0) {
            println!("FAIL moves: no place at the spawn");
            return false;
        }
        g.char_mode = !flying;
        g.update(&input(0));
        let a = g.at();
        for _i in 0..60 {
            g.update(&input(if left { KEY_LEFT | KEY_A } else { KEY_RIGHT | KEY_D }));
        }
        let b = g.at();
        // the view is to the north: left is west
        let gone = if left { a.0 - b.0 } else { b.0 - a.0 };
        if gone < 60.0 || (b.1 - a.1).abs() > 0.5 * gone || (b.2 - a.2).abs() > 0.001 {
            println!("FAIL moves: strafing {} {}: {} aside, {} along, turned {}", if left { "A" } else { "D" }, if flying { "flying" } else { "on foot" }, gone, b.1 - a.1, b.2 - a.2);
            ok = false;
        }
        if !flying && (wrap_angle(g.ch.yaw - g.boom.yaw).abs() > 0.05 || (g.ch.aside - if left { 1.5708 } else { -1.5708 }).abs() > 0.05) {
            println!("FAIL moves: strafing, the figure faces {} from the view and goes {} from its heading", wrap_angle(g.ch.yaw - g.boom.yaw), g.ch.aside);
            ok = false;
        }
        for _i in 0..30 {
            g.update(&input(if left { KEY_LEFT } else { KEY_RIGHT }));
        }
        if (g.at().2 - b.2).abs() < 0.2 {
            println!("FAIL moves: the arrows do not turn the view");
            ok = false;
        }
    }
    // back: south, still facing north; then ahead again, where nothing of it may be left
    g.teleport(0.0, 0.0, 0.0);
    g.update(&input(0));
    let a = g.at();
    for _i in 0..60 {
        g.update(&input(KEY_DOWN));
    }
    let b = g.at();
    let faced = wrap_angle(g.ch.yaw - g.boom.yaw).abs();
    for _i in 0..60 {
        g.update(&input(KEY_UP));
    }
    let c = g.at();
    if b.1 - a.1 < 60.0 || faced > 0.05 || b.1 - c.1 < 60.0 || g.ch.aside != 0.0 {
        println!("FAIL moves: back {}, faced {} from the view, ahead {}, aside {}", b.1 - a.1, faced, b.1 - c.1, g.ch.aside);
        ok = false;
    }
    let towns = g.towns_near();
    for n in 0..towns.len().min(6) {
        let t = towns[n];
        let went = g.teleport(t.1, t.2, 0.0);
        let p = g.at();
        let off = ((p.0 - t.1) * (p.0 - t.1) + (p.1 - t.2) * (p.1 - t.2)).sqrt();
        for _i in 0..5 {
            g.update(&input(0));
        }
        let q = g.at();
        if !went || off > 1500.0 || (q.0 - p.0).abs() + (q.1 - p.1).abs() > 0.5 {
            println!("FAIL moves: town {} at {} {}: went {}, {} off, pushed {} {}", n + 1, t.1, t.2, went, off, q.0 - p.0, q.1 - p.1);
            ok = false;
        }
    }
    if towns.len() < 6 || !g.teleport_airfield() {
        println!("FAIL moves: {} towns, or no airfield", towns.len());
        return false;
    }
    g.update(&input(0));
    if !g.plane_in_reach() {
        println!("FAIL moves: no plane at the airfield nearest town 6");
        ok = false;
    }
    // from the plane in the air: out of it, and a plane stands on the apron again
    g.set_autopilot("takeoff");
    for _i in 0..4000 {
        g.update(&input(0));
    }
    let up = g.aboard();
    let went = g.teleport(0.0, 0.0, 0.0);
    g.update(&input(0));
    if !up || !went || g.aboard() || !g.char_mode || g.at().0.abs() > 1500.0 {
        println!("FAIL moves: out of the plane: aboard {}, went {}, aboard after {}", up, went, g.aboard());
        ok = false;
    }
    let back = g.teleport_airfield();
    g.update(&input(0));
    if !back || !g.plane_in_reach() {
        println!("FAIL moves: no plane on the apron afterwards");
        ok = false;
    }
    if ok {
        println!("PASS moves: A and D strafe and S steps back facing ahead, the arrows turn, teleports to 6 towns, the spawn and the airfield");
    }
    ok
}

// The frames in which a chunk with rooms is made, by the storeys of its tallest house: how many, how long they take (the whole update).
fn print_times(picks: &Vec<Pick>) {
    let mut ms: Vec<Vec<f64>> = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()]; // (a block of flats has four storeys)
    let mut tris = [0u32; 5];
    let mut goods: Vec<(u32, f64)> = Vec::new(); // the frames that make goods near the camera (closeups.rs), and never a chunk with rooms
    for p in picks.iter() {
        let mut g = game_for(p);
        g.world.set_rich(true);
        let geo = geo_of(&g, &p.spec);
        put(&mut g, &geo, 0.0, geo.f1 + 150.0);
        let mut had: Vec<bool> = g.world.slots.iter().map(|s| s.live && s.open.len() > 0).collect();
        let mut near = Closeups::new();
        for _n in 0..300 {
            let (built, before) = (g.world.interiors_built, g.world.house_tris_built);
            let start = std::time::Instant::now();
            g.update(&input(0));
            near.step(&g.world, g.cam.x, g.cam.y, g.cam.alt, 1.0, &|_, _, _| true, false);
            let took = start.elapsed().as_secs_f64() * 1000.0;
            if near.built > 0 {
                goods.push((near.built, took));
            }
            let mut tall = 0;
            for i in 0..g.world.slots.len() {
                let s = &g.world.slots[i];
                let has = s.live && s.open.len() > 0;
                if has && !had[i] {
                    tall = s.open.iter().map(|h| h.storeys).max().unwrap_or(0).max(tall);
                }
                had[i] = has;
            }
            if g.world.interiors_built > built {
                ms[tall].push(took);
                tris[tall] = tris[tall].max(g.world.house_tris_built - before);
            }
        }
    }
    for k in 0..5 {
        ms[k].sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = ms[k].len();
        if n > 0 {
            println!("tallest {}: {} frames, middle {:.2} ms, 95 percent under {:.2}, worst {:.2}, {} triangles at most", k, n, ms[k][n / 2], ms[k][n * 95 / 100], ms[k][n - 1], tris[k]);
        }
    }
    goods.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    let n = goods.len();
    if n > 0 {
        println!("goods near the camera: {} frames, middle {:.2} ms, 95 percent under {:.2}, worst {:.2}, {} triangles at most", n, goods[n / 2].1, goods[n * 95 / 100].1, goods[n - 1].1, goods.iter().map(|q| q.0).max().unwrap_or(0));
    }
}

// The frame that makes the chunk with a shop or a diner (the whole update), five times each, and the triangles of its inside.
fn print_premises_times() {
    let mut picks: Vec<Pick> = Vec::new();
    pick_premises(&mut picks);
    print_times_of(&picks);
}

fn print_times_of(picks: &Vec<Pick>) {
    for p in picks.iter() {
        let mut ms: Vec<f64> = Vec::new();
        let mut tris = 0;
        for _k in 0..5 {
            let mut g = game_for(p);
            g.world.set_rich(true);
            let geo = geo_of(&g, &p.spec);
            put(&mut g, &geo, 0.0, geo.f1 + 150.0);
            for _n in 0..300 {
                let start = std::time::Instant::now();
                g.update(&input(0));
                let took = start.elapsed().as_secs_f64() * 1000.0;
                if let Some(t) = is_open(&g, &p.spec) {
                    ms.push(took);
                    tris = t;
                    break;
                }
            }
        }
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if ms.len() > 0 {
            println!("{} {}x{} ({}): {} triangles inside, the frame that makes its chunk {:.2} ms in the middle, {:.2} at worst", kind_name(p.spec.civic), p.spec.w.round() as i64, p.spec.d.round() as i64, if p.organic { "organic" } else { "grid" }, tris, ms[ms.len() / 2], ms[ms.len() - 1]);
        }
    }
}

// The storeys of a house from above, the front at the bottom, one letter for 12 by 12 units: # a wall or something else in a walker's way,
// / a stair, a digit the room, . where a walker who came in at the front door (or off the stair) does not get.
fn print_map(p: &Pick) {
    let mut g = game_for(p);
    let geo = geo_of(&g, &p.spec);
    let door = front_door(&geo);
    let street = door_point(&geo, &door, 150.0);
    put(&mut g, &geo, street.0, street.1);
    let mut t = Tally::new();
    let mut waited = 0;
    while is_open(&g, &p.spec).is_none() && waited < 300 {
        frame(&mut g, &input(0), &mut t);
        waited += 1;
    }
    let mut scratch = Vec::new();
    let step = 6.0;
    let nx = ((geo.a1 - geo.a0) / step) as usize;
    let ny = ((geo.f1 - geo.f0) / step) as usize;
    let spot = |i: usize, j: usize| (geo.a0 + (i as f64 + 0.5) * step, geo.f0 + (j as f64 + 0.5) * step);
    for k in 0..geo.spec.storeys as usize {
        let mut open: Vec<bool> = Vec::new();
        for j in 0..ny {
            for i in 0..nx {
                let c = spot(i, j);
                let (x, y) = housewalk::to_world(&geo.spec, c.0, c.1);
                let on_stair = match geo.stair() {
                    Some((r, _up)) => r.has(c.0, c.1, RADIUS),
                    None => false,
                };
                open.push(!on_stair && free(&g, x, y, geo.floor_z(k), RADIUS, &mut scratch));
            }
        }
        let start = if k == 0 { door_point(&geo, &door, -(OUTER_T + 20.0)) } else { geo.stair_ends().1 };
        let si = ((start.0 - geo.a0) / step) as usize;
        let sj = ((start.1 - geo.f0) / step) as usize;
        let mut seen: Vec<bool> = vec![false; nx * ny];
        let mut queue: Vec<usize> = vec![sj * nx + si];
        seen[sj * nx + si] = true;
        let mut head = 0;
        while head < queue.len() {
            let at = queue[head];
            head += 1;
            for next in [at + 1, at.wrapping_sub(1), at + nx, at.wrapping_sub(nx)] {
                if next < nx * ny && open[next] && !seen[next] {
                    seen[next] = true;
                    queue.push(next);
                }
            }
        }
        println!("floor {}", k);
        for n in 0..geo.plan.floors[k].openings.len() {
            let o = geo.plan.floors[k].openings[n];
            if o.kind != OPEN_WINDOW {
                let (at, lo, hi) = if o.along_i { (geo.f(o.at) - geo.f0, geo.a(o.from) - geo.a0, geo.a(o.to) - geo.a0) } else { (geo.a(o.at) - geo.a0, geo.f(o.from) - geo.f0, geo.f(o.to) - geo.f0) };
                println!("  door of rooms {} and {}: in the wall at {} {}, {} to {}", o.a, o.b, if o.along_i { "row" } else { "column" }, (at / 12.0).round() as i32, (lo / 12.0).round() as i32, (hi / 12.0).round() as i32);
            }
        }
        for j in (0..ny).step_by(2) {
            let mut line = String::new();
            for i in (0..nx).step_by(2) {
                let c = spot(i, j);
                let stair = match geo.stair() {
                    Some((r, _up)) => r.has(c.0, c.1, 0.0),
                    None => false,
                };
                let ci = (c.0 - geo.a0) / geo.spec.w * geo.plan.cw as f64;
                let cj = (c.1 - geo.f0) / geo.spec.d * geo.plan.ch as f64;
                let at = j * nx + i;
                line.push(if stair { '/' } else if !open[at] { '#' } else if !seen[at] { '.' } else { ((geo.plan.floors[k].room_at(ci, cj, geo.plan.cw, geo.plan.ch) + 48) as u8) as char });
            }
            println!("{}", line);
        }
    }
}

fn main() {
    worldlib::reuse::on(); // it makes the same islands over and over
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "time" {
        let mut picks: Vec<Pick> = Vec::new();
        pick_houses(&mut picks);
        print_times(&picks);
        print_premises_times();
        return;
    }
    if args.len() > 2 && args[1] == "map" {
        let mut picks: Vec<Pick> = Vec::new();
        pick_houses(&mut picks);
        let n: usize = args[2].parse().unwrap_or(0);
        print_map(&picks[n.min(picks.len() - 1)]);
        return;
    }
    if args.len() > 2 && args[1] == "route" {
        let mut picks: Vec<Pick> = Vec::new();
        pick_houses(&mut picks);
        let n: usize = args[2].parse().unwrap_or(0);
        let room: u32 = if args.len() > 3 { args[3].parse().unwrap_or(0) } else { 0 };
        print_route(&picks[n.min(picks.len() - 1)], room);
        return;
    }
    if args.len() > 2 && args[1] == "views" {
        let mut picks: Vec<Pick> = Vec::new();
        pick_houses(&mut picks);
        let n: usize = args[2].parse().unwrap_or(0);
        print_views(&picks[n.min(picks.len() - 1)]);
        return;
    }
    if args.len() > 1 && args[1] == "list" {
        let mut picks: Vec<Pick> = Vec::new();
        pick_houses(&mut picks);
        for n in 0..picks.len() {
            let g = new_game(picks[n].organic, true);
            let geo = geo_of(&g, &picks[n].spec);
            let door = front_door(&geo);
            let p = door_point(&geo, &door, 150.0);
            let (x, y) = housewalk::to_world(&geo.spec, p.0, p.1);
            let up = match geo.stair() {
                Some((_r, u)) => u,
                None => 9,
            };
            println!("{} {} front {},{} base {} heading {},{}", n, label(&picks[n], up), x.round() as i64, y.round() as i64, geo.spec.base.round() as i64, (geo.spec.fx * 1000.0).round() as i64, (geo.spec.fy * 1000.0).round() as i64);
        }
        return;
    }
    if args.len() > 1 && args[1] == "sites" {
        if args.len() > 2 {
            sites::list();
            return;
        }
        let mut rep = Report { fails: 0 };
        sites::run(&mut rep);
        if rep.fails > 0 {
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "large" {
        let mut rep = Report { fails: 0 };
        if args.len() > 2 && args[2] == "time" {
            large::times();
            return;
        }
        large::run(&mut rep);
        if rep.fails > 0 {
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "lodge" {
        let mut rep = Report { fails: 0 };
        skilift::run(&mut rep);
        if rep.fails > 0 {
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "church" {
        let mut rep = Report { fails: 0 };
        church::run(&mut rep);
        if rep.fails > 0 {
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 2 && args[1] == "ladders" && args[2] == "views" {
        climb::views();
        return;
    }
    if args.len() > 1 && args[1] == "ladders" {
        let mut rep = Report { fails: 0 };
        climb::run(&mut rep, if args.len() > 2 { args[2].parse().ok() } else { None });
        if rep.fails > 0 {
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "part" {
        let k: usize = if args.len() > 2 { args[2].parse().unwrap_or(PARTS) } else { PARTS };
        if k >= PARTS {
            println!("{}", PARTS);
        } else if !run_part(k) {
            std::process::exit(1);
        }
        return;
    }
    if args.len() > 1 && args[1] == "moves" {
        if !check_moves() {
            std::process::exit(1);
        }
        return;
    }
    if !check_moves() | !run_checks() {
        std::process::exit(1);
    }
}
