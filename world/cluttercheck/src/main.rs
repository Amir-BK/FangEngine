// cluttercheck - does what lies about in the rooms (worldlib's clutter.rs) stay out of the way? Over the homes and the public buildings
// that have it, with doors that work and without:
//   room     a corner of a thing outside its room, in a wall, under the floor or over the ceiling
//   piece    a thing in, on or over a piece of furniture that stands on the floor, or in a piece or a built-in thing
//   doorway  a thing in a doorway, or where one walks through it
//   swing    a thing on the floor where a door's leaf goes round
//   stairs   a thing on a flight or in the hole of one
//   window   a thing before a window, or a curtain that covers more than a third of it
//   loot     a thing within 10 of a place where loot lies, after what `stays` leaves out
//   flicker  two faces of different colour in one plane, or a face in the plane of a wall or the floor
//   cut off  a doorway that cannot be walked to from another once the things count as furniture
//   budget   more triangles than a storey or a house may have
//   again    a second run that differs from the first
//   mat      a triangle that is not lit as inside a house
//   since    after a wall or window is broken or a window boarded: something moved, or what is in the way stayed
//   cluttercheck [SEEDS]        the counts, then ALL PASS or how many faults; SEEDS houses of each size (default 30)
//   cluttercheck list [SEEDS]   every fault, with its place
// Build and run: bash tools/wsl.sh tools/check-clutter.sh
use fang::batch::Batch;
use worldlib::mats::MAT_INDOOR;
use worldgen::furnish::{MIRROR, PICTURE, RUG};
use worldgen::hash::{mix, Seed};
use worldgen::terrain::{Cache, Ctx};
use worldlib::breakwall::WallHole;
use worldlib::clutter::{self, Face, Item, Keep};
use worldlib::doors::Doors;
use worldlib::gfx::Pal;
use worldlib::housewalk::{piece_block, to_local, Block, Cut, HouseWalk, PlanSlot};
use worldlib::samples::{samples, Sample};
use worldlib::shelves::{Shelves, Thing};
use worldlib::survive_fortify::Board;

const WHAT: [&str; 13] = ["room", "piece", "doorway", "swing", "stairs", "window", "loot", "flicker", "cut off", "budget", "again", "mat", "since"];
const ROOM: usize = 0;
const PIECE: usize = 1;
const DOORWAY: usize = 2;
const SWING: usize = 3;
const STAIRS: usize = 4;
const WINDOW: usize = 5;
const LOOT: usize = 6;
const FLICKER: usize = 7;
const CUTOFF: usize = 8;
const BUDGET: usize = 9;
const AGAIN: usize = 10;
const MAT: usize = 11;
const SINCE: usize = 12;

const STEP: f64 = 4.0;
const BODY: f64 = 11.0; // half a walker's width, when it picks its way through
const ROLLS: u32 = 5; // loot laid so often

// Houses with nothing broken in them.
fn unharmed(worked: bool) -> Doors {
    let mut doors = Doors::none();
    doors.worked = worked;
    doors
}

fn meet(b: &Block, o: &Block, give: f64) -> bool {
    b.a0 < o.a1 - give && o.a0 < b.a1 - give && b.f0 < o.f1 - give && o.f0 < b.f1 - give && b.z0 < o.z1 - give && o.z0 < b.z1 - give
}

// The same in the plan alone.
fn over(b: &Block, a0: f64, a1: f64, f0: f64, f1: f64) -> bool {
    b.a0 < a1 - 0.05 && a0 < b.a1 - 0.05 && b.f0 < f1 - 0.05 && f0 < b.f1 - 0.05
}

// Does it hang on a wall or from the ceiling?
fn hung(it: &Item) -> bool {
    clutter::hung(it.kind)
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

// The triangles of a face, each with the unit normal that looks away from the face's inside.
fn tris(q: &Face) -> Vec<([[f64; 3]; 3], [f64; 3])> {
    let mut out = Vec::new();
    for k in 0..q.corners - 2 {
        let p = [q.p[0], q.p[k + 1], q.p[k + 2]];
        let c = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = dot(c, c).sqrt();
        if l < 1.0e-3 {
            continue;
        }
        let way = if dot(c, sub(p[0], q.inside)) < 0.0 { -1.0 / l } else { 1.0 / l };
        out.push((p, [c[0] * way, c[1] * way, c[2] * way]));
    }
    out
}

// The area over which two triangles that look the same way lie within `gap` of one plane.
fn shared(a: &([[f64; 3]; 3], [f64; 3]), b: &([[f64; 3]; 3], [f64; 3]), gap: f64) -> f64 {
    let (n, m) = (a.1, b.1);
    if dot(n, m) < 0.9995 {
        return 0.0;
    }
    let d = dot(m, b.0[0]);
    if a.0.iter().any(|p| (dot(m, *p) - d).abs() > gap) {
        return 0.0;
    }
    let drop = if n[2].abs() > 0.6 { 2 } else if n[0].abs() > 0.6 { 0 } else { 1 };
    let (i, j) = ((drop + 1) % 3, (drop + 2) % 3);
    let mut poly: Vec<[f64; 2]> = a.0.iter().map(|q| [q[i], q[j]]).collect();
    let q: Vec<[f64; 2]> = b.0.iter().map(|q| [q[i], q[j]]).collect();
    let turn = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
    let s = if turn > 0.0 { 1.0 } else { -1.0 };
    for e in 0..3 {
        let (c, d) = (q[e], q[(e + 1) % 3]);
        let side = |p: [f64; 2]| s * ((d[0] - c[0]) * (p[1] - c[1]) - (d[1] - c[1]) * (p[0] - c[0]));
        let mut out: Vec<[f64; 2]> = Vec::new();
        for k in 0..poly.len() {
            let (v, w) = (poly[k], poly[(k + 1) % poly.len()]);
            let (sv, sw) = (side(v), side(w));
            if sv >= 0.0 {
                out.push(v);
            }
            if (sv > 0.0 && sw < 0.0) || (sv < 0.0 && sw > 0.0) {
                let t = sv / (sv - sw);
                out.push([v[0] + (w[0] - v[0]) * t, v[1] + (w[1] - v[1]) * t]);
            }
        }
        poly = out;
        if poly.len() < 3 {
            return 0.0;
        }
    }
    let mut area = 0.0;
    for k in 1..poly.len() - 1 {
        area += 0.5 * ((poly[k][0] - poly[0][0]) * (poly[k + 1][1] - poly[0][1]) - (poly[k][1] - poly[0][1]) * (poly[k + 1][0] - poly[0][0])).abs();
    }
    area / n[drop].abs()
}

// What of the floor a walker can get to from the doorways and stairs of a storey.
struct Grid {
    a0: f64,
    f0: f64,
    nx: usize,
    ny: usize,
}

impl Grid {
    fn at(&self, n: usize) -> (f64, f64) {
        (self.a0 + ((n % self.nx) as f64 + 0.5) * STEP, self.f0 + ((n / self.nx) as f64 + 0.5) * STEP)
    }

    fn shut(&self, free: &mut Vec<bool>, b: &Block, r: f64) {
        let first = |v: f64, o: f64| (((v - r - o) / STEP).floor() - 1.0).max(0.0) as usize;
        for j in first(b.f0, self.f0)..self.ny {
            for i in first(b.a0, self.a0)..self.nx {
                let (a, f) = self.at(j * self.nx + i);
                if a > b.a1 + r {
                    break;
                }
                if f > b.f1 + r {
                    return;
                }
                let (x, y) = (a - a.max(b.a0).min(b.a1), f - f.max(b.f0).min(b.f1));
                if x * x + y * y < r * r {
                    free[j * self.nx + i] = false;
                }
            }
        }
    }

    fn flood(&self, free: &Vec<bool>, from: usize) -> Vec<bool> {
        let mut seen = vec![false; free.len()];
        let mut todo = vec![from];
        while let Some(n) = todo.pop() {
            if seen[n] || !free[n] {
                continue;
            }
            seen[n] = true;
            let i = n % self.nx;
            if i > 0 {
                todo.push(n - 1);
            }
            if i + 1 < self.nx {
                todo.push(n + 1);
            }
            if n >= self.nx {
                todo.push(n - self.nx);
            }
            if n + self.nx < free.len() {
                todo.push(n + self.nx);
            }
        }
        seen
    }
}

struct Fault {
    what: usize,
    text: String,
}

#[derive(Default)]
struct Tally {
    faults: Vec<Fault>,
    houses: usize,
    tris: usize,
    most: usize,
    most_storey: usize,
    rooms: usize,
    in_rooms: [usize; 16], // rooms with so many things
    kinds: [usize; 22],
    things: usize,
    looted: usize, // things left out for the loot, over all rolls
    rolled: usize, // things times rolls
    on_loot: usize, // without `stays`: things within 10 of loot that lies on or in a piece
    changed: (usize, usize), // windows broken and boarded, and things that gave way to it
}

// How far (a, f) is from the plan of a box.
fn away(b: &Block, a: f64, f: f64) -> f64 {
    let (x, y) = (a - a.max(b.a0).min(b.a1), f - f.max(b.f0).min(b.f1));
    (x * x + y * y).sqrt()
}

fn near_loot(it: &Item, keep_of: &Vec<(f64, f64, f64, f64)>) -> bool {
    keep_of.iter().any(|t| it.parts.iter().any(|b| t.2 - b.z1 < 10.0 && b.z0 - t.3 < 10.0 && away(b, t.0, t.1) < 10.0))
}

fn look(ctx: &Ctx, seed: &Seed, pal: &Pal, shelves: &Shelves, s: &Sample, worked: bool, t: &mut Tally) {
    let spec = s.spec;
    let mut slot = PlanSlot::new(seed, &spec, 0, 0);
    while !slot.ready() {
        slot.furnish_next(seed, &spec);
    }
    let doors = unharmed(worked);
    let mut h = HouseWalk::new(ctx, &spec, &slot.plan, spec.base, true, &doors);
    h.add_pieces(&slot.pieces);
    worldlib::samples::fit(&mut h);
    let items = clutter::place(pal, &h, &slot.plan, &slot.pieces);
    let name = format!("{} ({:.0} by {:.0}, lot {:.0}){}", s.name, spec.w, spec.d, spec.lcx, if worked { "" } else { " no doors" });
    let fault = |t: &mut Tally, what: usize, it: Option<&Item>, more: String| {
        let at = match it {
            Some(it) => format!("{} floor {} room {} at {:.0} {:.0} {:.0}", clutter::NAMES[it.kind as usize], it.floor, it.room, it.parts[0].a0 - h.a0, it.parts[0].f0 - h.f0, it.parts[0].z0 - h.floor_z(it.floor)),
            None => String::new(),
        };
        t.faults.push(Fault { what: what, text: format!("{}: {}: {} {}", name, WHAT[what], at, more) });
    };

    let again = clutter::place(pal, &h, &slot.plan, &slot.pieces);
    if again.len() != items.len() || again.iter().zip(items.iter()).any(|(a, b)| a.kind != b.kind || a.faces.len() != b.faces.len() || a.faces.iter().zip(b.faces.iter()).any(|(x, y)| x.p != y.p || x.col.r != y.col.r || x.col.g != y.col.g)) {
        fault(t, AGAIN, None, String::new());
    }
    let mut b = Batch::new();
    clutter::build(&mut b, pal, &h, &slot.plan, &slot.pieces, &Vec::new(), 0.0, 0.0);
    if b.mats.iter().any(|m| m & MAT_INDOOR == 0) {
        fault(t, MAT, None, String::new());
    }
    let total: usize = items.iter().map(|i| i.tris()).sum();
    if b.triangle_count() != total {
        fault(t, MAT, None, format!("{} triangles built of {}", b.triangle_count(), total));
    }
    t.houses += 1;
    t.tris += total;
    t.most = t.most.max(total);
    if total > clutter::HOUSE_TRIS {
        fault(t, BUDGET, None, format!("{} in the house", total));
    }

    for k in 0..h.storeys {
        let (z, top) = (h.floor_z(k), h.ceil_z(k));
        let here: Vec<&Item> = items.iter().filter(|i| i.floor == k).collect();
        let spent: usize = here.iter().map(|i| i.tris()).sum();
        t.most_storey = t.most_storey.max(spent);
        if spent > clutter::STOREY_TRIS {
            fault(t, BUDGET, None, format!("{} on floor {}", spent, k));
        }
        for r in 0..slot.plan.floors[k].rooms.len() {
            let n = here.iter().filter(|i| i.room == r).count();
            t.rooms += 1;
            t.in_rooms[n.min(15)] += 1;
        }
        for it in here.iter() {
            t.things += 1;
            t.kinds[it.kind as usize] += 1;
            // inside its room
            let out = it.faces.iter().any(|q| (0..q.corners).any(|i| {
                let p = q.p[i];
                let room = slot.plan.floors[k].room_at((p[0] - h.a0) * slot.plan.cw as f64 / spec.w, (p[1] - h.f0) * slot.plan.ch as f64 / spec.d, slot.plan.cw, slot.plan.ch);
                !h.inside_footprint(p[0], p[1]) || h.wall_at(k, p[0], p[1]) || room != it.room as i32 || p[2] < z + 0.25 || p[2] > top - 0.1
            }));
            if out {
                fault(t, ROOM, Some(it), String::new());
            }
            for part in it.parts.iter() {
                for p in slot.pieces.iter().filter(|p| p.floor == k) {
                    let q = piece_block(&spec, p);
                    let in_it = meet(part, &q, 0.05);
                    // nothing that is not hung on a wall stands in a piece's place, at any height
                    let on_it = !hung(it) && p.kind != PICTURE && p.kind != MIRROR && over(part, q.a0, q.a1, q.f0, q.f1);
                    if in_it || on_it {
                        fault(t, PIECE, Some(it), format!("{} {}", worldgen::furnish::kind_name(p.kind), if p.kind == RUG { "(a rug)" } else { "" }));
                    }
                }
                if h.pieces.iter().any(|q| meet(part, q, 0.05)) {
                    fault(t, PIECE, Some(it), "built in".to_string());
                }
                let low = part.z0 < z + 20.0;
                for c in h.cuts.iter().filter(|c| c.floor == k) {
                    let (lo, hi) = (c.lo, c.hi);
                    let across = |d: f64| if c.along_i { over(part, lo, hi, c.t0 - d, c.t1 + d) } else { over(part, c.t0 - d, c.t1 + d, lo, hi) };
                    if c.door {
                        if part.z0 < c.z1 && across(if low { 24.0 } else { 0.5 }) {
                            fault(t, DOORWAY, Some(it), String::new());
                        }
                    } else if part.z1 > c.z0 + 0.1 && part.z0 < c.z1 - 0.1 && across(1.0) && it.kind != clutter::CURTAIN {
                        fault(t, WINDOW, Some(it), String::new());
                    }
                }
                if h.stairs.iter().any(|q| (q.floor == k || q.floor + 1 == k) && over(part, q.b.a0, q.b.a1, q.b.f0, q.b.f1)) {
                    fault(t, STAIRS, Some(it), String::new());
                }
                if low {
                    // the leaf of a door on its way, point by point
                    for d in h.doors.iter() {
                        let c = h.cuts[d.cut];
                        if c.floor != k {
                            continue;
                        }
                        let wide = c.hi - c.lo;
                        let (hinge, along) = if d.side < 0.0 { (c.lo, 1.0) } else { (c.hi, -1.0) };
                        let wall = if d.dir > 0.0 { c.t1 } else { c.t0 };
                        let steps = if d.flat { 48 } else { 24 };
                        let mut hit = false;
                        for n in 0..steps + 1 {
                            let turn = n as f64 / 24.0 * 1.5707963;
                            for m in 1..13 {
                                let r = wide * m as f64 / 12.0;
                                let (u, v) = (hinge + along * r * turn.cos(), wall + d.dir * r * turn.sin());
                                let (a, f) = if c.along_i { (u, v) } else { (v, u) };
                                hit = hit || a > part.a0 && a < part.a1 && f > part.f0 && f < part.f1;
                            }
                        }
                        if hit {
                            fault(t, SWING, Some(it), String::new());
                        }
                    }
                }
            }
            if it.kind == clutter::CURTAIN {
                for c in h.cuts.iter().filter(|c| c.floor == k && !c.door) {
                    // the cloth: its faces are narrow along the wall, the rod's run over the whole window
                    let (mut lo, mut hi) = (1.0e9f64, -1.0e9f64);
                    for q in it.faces.iter() {
                        let along: Vec<f64> = (0..q.corners).map(|i| if c.along_i { q.p[i][0] } else { q.p[i][1] }).collect();
                        let (u0, u1) = (along.iter().cloned().fold(f64::MAX, f64::min), along.iter().cloned().fold(f64::MIN, f64::max));
                        let v = if c.along_i { q.p[0][1] } else { q.p[0][0] };
                        if u1 - u0 < 20.0 && (v - c.t0).abs().min((v - c.t1).abs()) < 9.0 && u1 > c.lo && u0 < c.hi {
                            lo = lo.min(u0);
                            hi = hi.max(u1);
                        }
                    }
                    let covered = (hi.min(c.hi) - lo.max(c.lo)).max(0.0);
                    if covered > (c.hi - c.lo) / 3.0 + 0.5 {
                        fault(t, WINDOW, Some(it), format!("curtain over {:.0} of {:.0}", covered, c.hi - c.lo));
                    }
                }
            }
            // no two faces of different colour in one plane, and none in that of a wall or the floor
            let all: Vec<(usize, ([[f64; 3]; 3], [f64; 3]))> = it.faces.iter().enumerate().flat_map(|(n, q)| tris(q).into_iter().map(move |x| (n, x))).collect();
            let mut worst = 0.0f64;
            let mut pair = [[0u8; 3]; 2];
            for i in 0..all.len() {
                for j in i + 1..all.len() {
                    let (p, q) = (it.faces[all[i].0].col, it.faces[all[j].0].col);
                    if all[i].0 != all[j].0 && (p.r != q.r || p.g != q.g || p.b != q.b) {
                        let area = shared(&all[i].1, &all[j].1, 0.1);
                        if area > worst {
                            worst = area;
                            pair = [[p.r, p.g, p.b], [q.r, q.g, q.b]];
                        }
                    }
                }
            }
            if worst > 0.05 {
                fault(t, FLICKER, Some(it), format!("{:.2} square units, colours {:?} and {:?}", worst, pair[0], pair[1]));
            }
            for q in it.faces.iter() {
                for w in h.walls.iter().filter(|w| w.floor == k) {
                    let near = |axis: usize, at: f64| (0..q.corners).all(|i| (q.p[i][axis] - at).abs() < 0.2) && (0..q.corners).any(|i| { let p = q.p[i]; if axis == 0 { p[1] > w.b.f0 && p[1] < w.b.f1 } else { p[0] > w.b.a0 && p[0] < w.b.a1 } });
                    if near(0, w.b.a0) || near(0, w.b.a1) || near(1, w.b.f0) || near(1, w.b.f1) {
                        fault(t, FLICKER, Some(it), "on a wall".to_string());
                    }
                }
                if (0..q.corners).all(|i| (q.p[i][2] - z).abs() < 0.28) {
                    fault(t, FLICKER, Some(it), "on the floor".to_string());
                }
            }
        }
        // from every doorway to every other, as before
        let (a0, a1, f0, f1) = h.foot(k);
        let g = Grid { a0: a0, f0: f0, nx: ((a1 - a0) / STEP).ceil() as usize, ny: ((f1 - f0) / STEP).ceil() as usize };
        let mut free = vec![true; g.nx * g.ny];
        for q in h.solid.iter().chain(h.pieces.iter()) {
            if q.z0 < z + 50.0 && q.z1 > z + 8.0 {
                g.shut(&mut free, q, BODY);
            }
        }
        for fl in h.stairs.iter().filter(|fl| fl.floor == k || fl.floor + 1 == k) {
            g.shut(&mut free, &fl.b, BODY);
        }
        // the ends of the stairs and the doorways
        let mut ways: Vec<usize> = h.stairs.iter().filter(|fl| fl.floor == k || fl.floor + 1 == k).filter_map(|fl| {
            let (a, f) = fl.place(if fl.floor == k { -BODY - 3.0 } else { fl.run() + BODY + 3.0 }, fl.wide() * 0.5);
            let (i, j) = (((a - a0) / STEP).max(0.0) as usize, ((f - f0) / STEP).max(0.0) as usize);
            if i < g.nx && j < g.ny && free[j * g.nx + i] { Some(j * g.nx + i) } else { None }
        }).collect();
        ways.extend(h.cuts.iter().filter(|c| c.floor == k && c.door && c.side < 0).filter_map(|c| {
            let (u, v) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
            let (a, f) = if c.along_i { (u, v) } else { (v, u) };
            let (i, j) = (((a - a0) / STEP) as usize, ((f - f0) / STEP) as usize);
            if free[j * g.nx + i] { Some(j * g.nx + i) } else { None }
        }));
        let mut with = free.clone();
        for it in here.iter().filter(|i| !hung(i)) {
            for part in it.parts.iter().filter(|p| p.z1 > z + 3.0) {
                g.shut(&mut with, part, BODY);
            }
        }
        for &from in ways.iter() {
            let was = g.flood(&free, from);
            let now = g.flood(&with, from);
            if ways.iter().any(|&n| was[n] && !now[n]) {
                fault(t, CUTOFF, None, format!("floor {}", k));
                break;
            }
        }
    }

    changes(ctx, pal, s, &slot, &doors, &h, &items, &name, t);

    // loot, laid as a few games would
    for roll in 0..ROLLS {
        let mut things: Vec<Thing> = Vec::new();
        shelves.laid(mix(roll, 7), &h, &slot.plan, &slot.pieces, &mut things);
        let mut keep: Vec<Keep> = Vec::new();
        shelves.keep_off(&things, &mut keep);
        let spots = |on: bool| -> Vec<(f64, f64, f64, f64)> {
            things.iter().filter(|x| !on || x.piece != worldlib::shelves::NO_KEY).map(|x| {
                let (a, f) = to_local(&spec, x.x, x.y);
                (a, f, x.z, x.z + x.tall)
            }).collect()
        };
        let (every, on_pieces) = (spots(false), spots(true));
        for it in items.iter() {
            t.rolled += 1;
            if near_loot(it, &on_pieces) {
                t.on_loot += 1;
            }
            if !clutter::stays(&h, it, &slot.pieces, &keep) {
                t.looted += 1;
                continue;
            }
            if near_loot(it, &every) {
                fault(t, LOOT, Some(it), format!("roll {}", roll));
            }
        }
    }
}

// Two windows that have something of the clutter by them: one is broken out of its wall, the other boarded. What the house has stays
// the same, what is in the way of either goes, and nothing else does.
fn changes(ctx: &Ctx, pal: &Pal, s: &Sample, slot: &PlanSlot, doors: &Doors, h: &HouseWalk, items: &Vec<Item>, name: &str, t: &mut Tally) {
    let by = |c: &Cut| -> Block {
        let (lo, hi) = (c.lo, c.hi);
        if c.along_i { Block::new(lo, hi, c.t0 - 9.0, c.t1 + 9.0, c.z0, c.z1) } else { Block::new(c.t0 - 9.0, c.t1 + 9.0, lo, hi, c.z0, c.z1) }
    };
    let hung: Vec<Cut> = h.cuts.iter().filter(|c| !c.door && c.side >= 0 && items.iter().any(|it| it.kind == clutter::CURTAIN && it.floor == c.floor && it.parts.iter().any(|p| meet(p, &by(c), 0.0)))).cloned().collect();
    if hung.is_empty() {
        return;
    }
    // (and a piece of a wall inside)
    let mut broken: Vec<Cut> = vec![hung[0]];
    if let Some(w) = h.walls.iter().skip(4).find(|w| w.floor == 0) {
        let (lo, hi) = if w.along_i { (w.b.a0 + 4.0, w.b.a0 + 36.0) } else { (w.b.f0 + 4.0, w.b.f0 + 36.0) };
        let (t0, t1) = if w.along_i { (w.b.f0, w.b.f1) } else { (w.b.a0, w.b.a1) };
        broken.push(Cut { floor: 0, door: false, front: false, along_i: w.along_i, lo: lo, hi: hi, t0: t0, t1: t1, z0: h.floor_z(0), z1: h.floor_z(0) + 40.0, side: -1 });
    }
    let mut after = unharmed(doors.worked);
    for c in broken.iter() {
        let _ = after.push_hole(WallHole { lot_x: s.spec.lcx, lot_y: s.spec.lcy, cut: *c, left: 0.0 });
    }
    let mut g = HouseWalk::new(ctx, &s.spec, &slot.plan, s.spec.base, true, &after);
    g.add_pieces(&slot.pieces);
    worldlib::samples::fit(&mut g);
    let boarded = if hung.len() > 1 { Some(hung[1]) } else { None };
    if let Some(c) = boarded {
        let b = if c.along_i { Block::new(c.lo, c.hi, c.t0 - 2.0, c.t1 + 2.0, c.z0 + 8.0, c.z0 + 16.0) } else { Block::new(c.t0 - 2.0, c.t1 + 2.0, c.lo, c.hi, c.z0 + 8.0, c.z0 + 16.0) };
        g.boards.push(Board { b: b, body: false, sight: true, lens: true, floor: g.floor_z(c.floor) });
    }
    let now = clutter::place(pal, &g, &slot.plan, &slot.pieces);
    if now.len() != items.len() || now.iter().zip(items.iter()).any(|(a, b)| a.kind != b.kind || a.faces.len() != b.faces.len() || a.faces.iter().zip(b.faces.iter()).any(|(x, y)| x.p != y.p)) {
        t.faults.push(Fault { what: SINCE, text: format!("{}: since: what the house has moved", name) });
    }
    t.changed.0 += 1;
    for it in items.iter() {
        let stays = clutter::stays(&g, it, &slot.pieces, &Vec::new());
        let at_broken = broken.iter().any(|c| c.floor == it.floor && it.parts.iter().any(|p| meet(p, &by(c), -6.5)));
        let at_boards = boarded.map_or(false, |c| c.floor == it.floor && it.kind == clutter::CURTAIN && it.parts.iter().any(|p| meet(p, &by(&c), -8.0)));
        let in_boards = boarded.map_or(false, |c| c.floor == it.floor && it.kind == clutter::CURTAIN && it.parts.iter().any(|p| meet(p, &by(&c), 0.0)));
        let in_hole = it.floor == hung[0].floor && it.kind == clutter::CURTAIN && it.parts.iter().any(|p| meet(p, &by(&hung[0]), 0.0));
        if !stays {
            t.changed.1 += 1;
        }
        if !stays && !at_broken && !at_boards || stays && (in_boards || in_hole) {
            t.faults.push(Fault { what: SINCE, text: format!("{}: since: {} floor {} room {} {}", name, clutter::NAMES[it.kind as usize], it.floor, it.room, if stays { "stayed" } else { "went" }) });
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list = args.first().map(|a| a == "list").unwrap_or(false);
    let seeds: u32 = args.get(if list { 1 } else { 0 }).map(|a| a.parse().expect("a number of seeds")).unwrap_or(30);
    let seed = Seed::new("dda");
    let mut cache = Cache::new();
    let ctx = Ctx::new(&seed, &mut cache, 0, 0);
    let mut pal = Pal::new();
    pal.dress(true);
    let all: Vec<Sample> = samples(seeds).into_iter().filter(|s| clutter::wanted(&s.spec)).collect();
    let hands = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    let tallies: Vec<Tally> = std::thread::scope(|sc| {
        let list: Vec<_> = (0..hands).map(|n| {
            let (all, seed, ctx, pal) = (&all, &seed, &ctx, &pal);
            sc.spawn(move || {
                let mut shelves = Shelves::new(0);
                shelves.arms = true;
                let mut t = Tally::default();
                for s in all.iter().skip(n).step_by(hands) {
                    for worked in [true, false] {
                        look(ctx, seed, pal, &shelves, s, worked, &mut t);
                    }
                }
                t
            })
        }).collect();
        list.into_iter().map(|h| h.join().expect("a part")).collect()
    });
    let mut t = Tally::default();
    for q in tallies {
        t.houses += q.houses;
        t.tris += q.tris;
        t.most = t.most.max(q.most);
        t.most_storey = t.most_storey.max(q.most_storey);
        t.rooms += q.rooms;
        for i in 0..16 {
            t.in_rooms[i] += q.in_rooms[i];
        }
        for i in 0..22 {
            t.kinds[i] += q.kinds[i];
        }
        t.things += q.things;
        t.looted += q.looted;
        t.rolled += q.rolled;
        t.on_loot += q.on_loot;
        t.changed.0 += q.changed.0;
        t.changed.1 += q.changed.1;
        t.faults.extend(q.faults);
    }
    println!("{} houses (each with doors that work and without), {} rooms, {} things", t.houses, t.rooms, t.things);
    println!("triangles: {} a house on average, {} at the most; {} at the most on a storey", t.tris / t.houses.max(1), t.most, t.most_storey);
    println!("things in a room: {:.1} on average; rooms with 0..15 and more: {:?}", t.things as f64 / t.rooms.max(1) as f64, t.in_rooms);
    println!("{}", (0..22).map(|i| format!("{} {}", clutter::NAMES[i], t.kinds[i])).collect::<Vec<_>>().join(", "));
    println!("loot: {:.2} percent of the things give way to it; {:.2} percent are within 10 of one on or in a piece", t.looted as f64 * 100.0 / t.rolled.max(1) as f64, t.on_loot as f64 * 100.0 / t.rolled.max(1) as f64);
    println!("broken and boarded: {} houses, {} things gave way", t.changed.0, t.changed.1);
    let mut count = [0usize; 13];
    for f in t.faults.iter() {
        count[f.what] += 1;
    }
    println!("{}", (0..13).map(|i| format!("{} {}", WHAT[i], count[i])).collect::<Vec<_>>().join(", "));
    if list {
        t.faults.sort_by(|a, b| a.text.cmp(&b.text));
        for f in t.faults.iter() {
            println!("  {}", f.text);
        }
    } else {
        for w in 0..13 {
            if let Some(f) = t.faults.iter().find(|f| f.what == w) {
                println!("  {}", f.text);
            }
        }
    }
    if t.faults.is_empty() {
        println!("ALL PASS");
    } else {
        println!("{} faults", t.faults.len());
        std::process::exit(1);
    }
}
