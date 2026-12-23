// walkcheck - walks the figure through houses with synthetic input and checks what happens (docs/design/houses.md, part 2). No
// pictures. Houses of both sizes and several headings are taken from the grid and the organic towns round the spawn; the walker finds
// its way from each house's plan (rooms, doors, the stair), in the front door, into every room, up the stair and out again. What it
// checks against is worked out here from the plan and the lot, not from the game's collision lists.
//   walkcheck            PASS / FAIL lines, "ALL PASS" last, exit status 1 on a failure; the same text every run
//   walkcheck moves      only the strafing keys and the console's teleports
//   walkcheck list       the houses taken
//   walkcheck views K    camera positions for tools/shot.sh looking at house K (of list) and into its rooms
//   walkcheck route K N  a script of input for bridge/snapshot.mjs that walks from the spawn to house K (of list) and stops in its room
//                        N (counted from 1 through the storeys; 0: outside the front door)

use fang::batch::Batch;
use fang::host::{Input, KEY_A, KEY_D, KEY_DOWN, KEY_F, KEY_LEFT, KEY_O, KEY_RIGHT, KEY_THRUST, KEY_UP};
use fang::math::atan2;
use worldgen::houseplan::{HousePlan, OPEN_FRONT, OPEN_WINDOW};
use worldlib::cars::Cars;
use worldlib::character::{wrap_angle, Boom};
use worldlib::game::{Game, HudText, MOUSE_SENS};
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
        w.set_organic(k >= 2);
        w.radius = 6;
        w.stream(0, 0, 3, 0);
        h = mix_world(h, &w);
    }
    for k in 0..2 {
        let mut g = Game::with_options(6, true, true, false);
        if k == 1 {
            g.start_organic();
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


const STOREY: f64 = 90.0;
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
        self.spec.base + GROUND_UP + (k as f64) * STOREY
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

    // The stair's rectangle and the way it climbs, or None for one storey.
    fn stair(&self) -> Option<(Rect, u8)> {
        if self.spec.storeys < 2 || self.plan.floors[0].stairs.len() == 0 {
            return None;
        }
        let s = self.plan.floors[0].stairs[0];
        Some((Rect { a0: self.a(s.rect[0]), a1: self.a(s.rect[2]), f0: self.f(s.rect[1]), f1: self.f(s.rect[3]) }, s.up))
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
        Tally { frames: 0, in_wall: 0, off_floor: 0, steep: 0, cam_wall: 0, cam_line: 0, plans_max: 0, builds_max: 0, dt: DT, outside: 0, tris_max: 0, indoor: 0, hidden: 0, shown_near: 0, reach_sum: 0, jump_max: 0, door_turns: 0, door_frames: 0, last_reach: -1.0, way: 0, first: Vec::new() }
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
    let k = if storeys > 1 && z > geo.floor_z(1) - 30.0 { 1 } else { 0 };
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
            z > geo.floor_z(0) - 1.0 && z < geo.floor_z(1) + 1.0
        } else {
            (z - geo.floor_z(k)).abs() < 0.6
        }
    } else {
        // the ground, or the steps at a door
        // (which may lie above the floor on a slope)
        let ground = g.world.surface(g.ch.x, g.ch.y);
        z < geo.floor_z(0).max(ground) + 0.6 && z > ground - 4.0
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
    let top = geo.spec.base + (storeys as f64) * STOREY;
    let cam_inside = ca > geo.a0 && ca < geo.a1 && cf > geo.f0 && cf < geo.f1 && calt < top;
    let ck = if storeys > 1 && calt > geo.floor_z(1) - 3.0 { 1 } else { 0 };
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
        if cam_inside && storeys > 1 && !in_well && calt > geo.floor_z(1) - 8.0 && calt < geo.floor_z(1) + 2.0 {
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
            let pk = if storeys > 1 && pz > geo.floor_z(1) - 3.0 { 1 } else { 0 };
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
            if storeys > 1 && !in_well && pz > geo.floor_z(1) - 5.0 && pz < geo.floor_z(1) - 1.0 && pa > geo.a0 && pa < geo.a1 && pf > geo.f0 && pf < geo.f1 {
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
    if organic {
        g.start_organic();
    }
    if houses {
        g.enable_houses();
    }
    g
}

// The game a house is checked in: every other one in the richer look, whose towns have fences, hedges and lamps.
fn game_for(p: &Pick) -> Game {
    let mut g = new_game(p.organic, true);
    if rich_for(p) {
        g.world.set_rich(true);
    }
    g
}

fn rich_for(p: &Pick) -> bool {
    p.spec.storeys == 1 || (p.spec.lcy.floor() as i64) % 2 == 0
}

// Houses of the chunks round the spawn: for each kind of town, houses of one and two storeys, each heading once, and every way the
// stairs of their plans climb.
fn pick_houses(out: &mut Vec<Pick>, closed: &mut Vec<Pick>) {
    for town in 0..2 {
        let organic = town == 1;
        let mut g = new_game(organic, true);
        let mut seen: Vec<(i32, u8, u8)> = Vec::new();
        let mut narrow = 0;
        for ring in 0..9 {
            for cy in -ring..ring + 1 {
                for cx in -ring..ring + 1 {
                    let (icx, icy): (i32, i32) = (cx, cy);
                    if icx.abs().max(icy.abs()) != ring || seen.len() >= 12 {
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
                        if new_q || new_up {
                            seen.push((s.storeys, q, up));
                            out.push(Pick { organic: organic, spec: s });
                        }
                    }
                    // and one house that stays closed
                    let obs = &g.world.slots[slot].obs;
                    for n in 0..obs.len() {
                        let o = obs[n];
                        if narrow < 1 && o.house && o.own_cx == icx && o.own_cy == icy && o.top - o.z0 > 250.0 {
                            narrow += 1;
                            // the box's middle and axes, as much of a lot as check_closed reads
                            let spec = HouseSpec { civic: 0, lcx: o.x, lcy: o.y, fx: o.ux, fy: o.uy, w: o.hu * 2.0, d: o.hv * 2.0, front_b: 0.0, shift: 0.0, storeys: 3, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: o.z0 + 10.0 };
                            closed.push(Pick { organic: organic, spec: spec });
                        }
                    }
                }
            }
        }
    }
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
        if k == 1 {
            // up the stair
            let (foot, head) = geo.stair_ends();
            let path = find_way(g, geo, 0, foot, &none, &mut scratch);
            if path.len() == 0 || !walk(g, geo, &path, t, script) {
                res.ok = false;
                res.why = String::from("the foot of the stair is not reached");
                return res;
            }
            let before = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
            let mut up: Vec<(f64, f64)> = Vec::new();
            up.push(foot);
            up.push(head);
            if !walk(g, geo, &up, t, script) || (g.ch.z - geo.floor_z(1)).abs() > 0.6 {
                res.ok = false;
                res.why = String::from("the stair was not climbed");
                return res;
            }
            let after = housewalk::to_local(&geo.spec, g.ch.x, g.ch.y);
            let way = match geo.stair() {
                Some((_r, up)) => up,
                None => 0,
            };
            let moved = if way == 0 { before.1 - after.1 } else if way == 1 { after.0 - before.0 } else if way == 2 { after.1 - before.1 } else { before.0 - after.0 };
            res.climbed = moved > 40.0;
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
    if geo.spec.storeys > 1 {
        let (foot, head) = geo.stair_ends();
        let path = find_way(g, geo, 1, head, &none, &mut scratch);
        let mut down: Vec<(f64, f64)> = Vec::new();
        down.push(head);
        down.push(foot);
        if path.len() == 0 || !walk(g, geo, &path, t, script) || !walk(g, geo, &down, t, script) || (g.ch.z - geo.floor_z(0)).abs() > 0.6 {
            res.ok = false;
            res.why = String::from("no way back down");
            return res;
        }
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
    // the planner's largest houses have about 13500 and 12000 more of furniture; a chunk with rooms takes 0.7 ms to build on average, 1.5 ms at worst (rustc)
    rep.line(tris.unwrap_or(0) < 30000, "triangles of the house's inside are bounded (under 30000)");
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
    rep.line(t.tris_max <= 40000, &format!("at most {} chunks with rooms built in a frame, {} triangles of rooms (40000 at most)", t.builds_max, t.tris_max));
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

fn check_closed(rep: &mut Report, p: &Pick) {
    let mut g = game_for(p);
    let (x, y) = (p.spec.lcx, p.spec.lcy);
    let (fx, fy) = (p.spec.fx, p.spec.fy);
    // the obstacle's middle and its axis across the front: walk at it from the four sides
    println!("-- a closed house of three storeys at {},{}", x.round() as i64, y.round() as i64);
    let mut entered = 0;
    let mut t = Tally::new();
    for side in 0..4 {
        let (ux, uy) = if side == 0 { (fx, fy) } else if side == 1 { (-fx, -fy) } else if side == 2 { (-fy, fx) } else { (fy, -fx) };
        let reach = (p.spec.w + p.spec.d) * 0.5;
        let sx = x + ux * reach;
        let sy = y + uy * reach;
        g.world.stream((sx / 1000.0).floor() as i32, (sy / 1000.0).floor() as i32, 1, 0);
        let yaw = atan2(ux as f32, uy as f32);
        g.ch.place(sx, sy, yaw);
        g.ch.z = g.world.footing(sx, sy);
        g.ch.ground(&g.world);
        g.boom = Boom::new(yaw);
        g.cam.x = sx;
        g.cam.y = sy;
        for _i in 0..240 {
            frame(&mut g, &input(KEY_UP), &mut t);
        }
        // inside the box?
        let dx = g.ch.x - x;
        let dy = g.ch.y - y;
        let u = dx * fx + dy * fy;
        let v = -dx * fy + dy * fx;
        if u.abs() < p.spec.w * 0.5 && v.abs() < p.spec.d * 0.5 {
            entered += 1;
        }
    }
    rep.line(entered == 0, &format!("closed house stays closed (got in from {} sides of 4)", entered));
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
            let k = if geo.spec.storeys > 1 && z > geo.floor_z(1) - 30.0 { 1 } else { 0 };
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

fn run_checks() -> bool {
    let mut rep = Report { fails: 0 };
    println!("digest off {}", off_digest());
    let g = new_game(false, false);
    let mut quiet = g.world.plans_made == 0 && g.world.plans.len() == 0;
    for i in 0..g.world.slots.len() {
        quiet = quiet && g.world.slots[i].lots.len() == 0 && !g.world.slots[i].inner;
    }
    rep.line(quiet, "with the switch off no house is planned or opened");
    let mut picks: Vec<Pick> = Vec::new();
    let mut closed: Vec<Pick> = Vec::new();
    pick_houses(&mut picks, &mut closed);
    let mut one = 0;
    let mut two = 0;
    let mut organic = 0;
    for n in 0..picks.len() {
        if picks[n].spec.storeys == 1 {
            one += 1;
        } else {
            two += 1;
        }
        if picks[n].organic {
            organic += 1;
        }
    }
    rep.line(one >= 4 && two >= 4 && organic >= 4, &format!("{} houses of one storey and {} of two taken, {} of them organic", one, two, organic));
    for n in 0..picks.len() {
        check_house(&mut rep, &picks[n]);
    }
    for n in 0..picks.len() {
        if n == 0 || picks[n].organic != picks[n - 1].organic {
            println!("-- the front door of a {} house", if picks[n].organic { "organic" } else { "grid" });
            check_door(&mut rep, &picks[n]);
        }
    }
    for n in 0..closed.len() {
        check_closed(&mut rep, &closed[n]);
    }
    rep.line(closed.len() > 0, "a house that stays closed was found");
    for storeys in 1..3 {
        for n in 0..picks.len() {
            if picks[n].spec.storeys == storeys {
                check_zombies(&mut rep, &picks[n]);
                break;
            }
        }
    }
    for n in 0..picks.len() {
        if picks[n].spec.storeys == 2 {
            check_blows(&mut rep, &picks[n]);
            break;
        }
    }
    let (cars_off, all_off) = car_boxes(false);
    let (cars_on, all_on) = car_boxes(true);
    rep.line(cars_off == cars_on && all_off == all_on && cars_off > 0, &format!("parked cars are found with houses on as off ({} and {})", cars_on, cars_off));
    if rep.fails == 0 {
        println!("ALL PASS");
    } else {
        println!("{} FAILED", rep.fails);
    }
    rep.fails == 0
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 2 && args[1] == "route" {
        let mut picks: Vec<Pick> = Vec::new();
        let mut closed: Vec<Pick> = Vec::new();
        pick_houses(&mut picks, &mut closed);
        let n: usize = args[2].parse().unwrap_or(0);
        let room: u32 = if args.len() > 3 { args[3].parse().unwrap_or(0) } else { 0 };
        print_route(&picks[n.min(picks.len() - 1)], room);
        return;
    }
    if args.len() > 2 && args[1] == "views" {
        let mut picks: Vec<Pick> = Vec::new();
        let mut closed: Vec<Pick> = Vec::new();
        pick_houses(&mut picks, &mut closed);
        let n: usize = args[2].parse().unwrap_or(0);
        print_views(&picks[n.min(picks.len() - 1)]);
        return;
    }
    if args.len() > 1 && args[1] == "list" {
        let mut picks: Vec<Pick> = Vec::new();
        let mut closed: Vec<Pick> = Vec::new();
        pick_houses(&mut picks, &mut closed);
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
