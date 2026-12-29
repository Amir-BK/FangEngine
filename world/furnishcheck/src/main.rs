// furnishcheck - checks worldgen's furniture placer (furnish.rs) and worldlib's meshes (furniture.rs): one PASS or FAIL line per
// property over 1000 seeds of each house kind at three sizes, then ALL PASS (or the count of failures, exit status 1).
// The walls, doors, windows and walking test here are worked out from the plan again, not taken from the placer, and the walking
// grid is twice as fine as the placer's.
//   furnishcheck [SEEDS [KIND SIZE]]   (KIND 0..3 and SIZE 0..2: only that one)
//   furnishcheck forms                 (the richer look's shelves, lamps and television sets: a chunk's form and the near one together are the whole, forms.rs)
// All of it, the twelve parts side by side: tools/check-furnish.sh

use std::time::Instant;

use fang::batch::Batch;
use worldgen::furnish::{furnish, kind_name, stands_on, Piece, BED, COUNTER, FRIDGE, MIRROR, NIGHTSTAND, PICTURE, RUG, SOFA, TABLE_LAMP, TOILET};
use worldgen::houseplan::{HousePlan, OPEN_WINDOW, ROOM_BATHROOM, ROOM_BEDROOM, ROOM_KITCHEN, ROOM_LIVING};
use worldgen::houseplanner::house_plan;
use worldgen::terrain::HOME_STOREY;
use worldlib::furniture::{add_piece, piece_box, Place};
use worldlib::gfx::Pal;

mod forms;

const SEEDS: u32 = 1000;
const SCALE: f64 = 0.01;
const GRID: f64 = 2.0;
const BODY: f64 = 14.0;

// name, modules, storeys, and three sizes (the narrowest that opens, a middle one, the widest): the widths town.rs draws and the
// planner's size for them (housewalk.rs, modules_for and may_open).
const KINDS: [(&str, i32, i32, [(f64, f64); 3]); 4] = [
    ("bungalow 2x2", 2, 1, [(520.0, 320.0), (570.0, 478.0), (619.0, 620.0)]),
    ("bungalow 3x2", 3, 1, [(620.0, 320.0), (710.0, 478.0), (800.0, 620.0)]),
    ("family 3x2", 3, 2, [(520.0, 320.0), (660.0, 478.0), (800.0, 620.0)]),
    ("three storeys", 3, 3, [(520.0, 320.0), (660.0, 478.0), (800.0, 620.0)]),
];

const PROPS: [&str; 11] = [
    "walls: every piece inside the house and clear of every wall",
    "doors: nothing within 45 in front of a door, on either side",
    "windows: only pieces lower than 26 under a window",
    "stair: nothing on a stair or within 45 of its foot and head",
    "apart: no two pieces in each other (a rug lies under others)",
    "walk: a body of radius 14 gets from every door of a room to every other door and the stair",
    "height: nothing reaches above 68 (a top storey is 71 clear)",
    "seed: the same arguments give the same pieces",
    "mesh: every vertex inside the piece's box, 10 to 250 triangles a piece",
    "required: bed, sofa, counter, fridge and toilet in at least 95 percent of their rooms (each size)",
    "lamp: every table lamp on a nightstand, and one in every room with a nightstand that is not under a window",
];

#[derive(Clone, Copy)]
struct R {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

fn r(x0: f64, y0: f64, x1: f64, y1: f64) -> R {
    R { x0: x0, y0: y0, x1: x1, y1: y1 }
}

fn hit(a: &R, b: &R) -> bool {
    a.x0 < b.x1 - 0.01 && b.x0 < a.x1 - 0.01 && a.y0 < b.y1 - 0.01 && b.y0 < a.y1 - 0.01
}

fn dist2(b: &R, x: f64, y: f64) -> f64 {
    let dx = x - x.max(b.x0).min(b.x1);
    let dy = y - y.max(b.y0).min(b.y1);
    dx * dx + dy * dy
}

struct Door {
    along_x: bool,
    lo: f64,
    hi: f64,
    t0: f64,
    t1: f64,
    a: i32,
    b: i32,
    window: bool,
}

struct Geo {
    walls: Vec<(bool, R)>,
    holes: Vec<Door>,
    stairs: Vec<(R, R, R, bool)>, // footprint, foot, head, starts here
    cells: Vec<i32>,
}

fn geometry(plan: &HousePlan, w: f64, d: f64, k: usize) -> Geo {
    let (cx, cy) = (w / plan.cw as f64, d / plan.ch as f64);
    let f = &plan.floors[k];
    let mut walls: Vec<(bool, R)> = vec![(true, r(0.0, 0.0, w, 12.0)), (true, r(0.0, d - 12.0, w, d)), (false, r(0.0, 12.0, 12.0, d - 12.0)), (false, r(w - 12.0, 12.0, w, d - 12.0))];
    for q in f.walls.iter() {
        if q.outer {
            continue;
        }
        if q.along_i {
            walls.push((true, r((q.from * cx - 3.0).max(12.0), q.at * cy - 3.0, (q.to * cx + 3.0).min(w - 12.0), q.at * cy + 3.0)));
        } else {
            walls.push((false, r(q.at * cx - 3.0, (q.from * cy - 3.0).max(12.0), q.at * cx + 3.0, (q.to * cy + 3.0).min(d - 12.0))));
        }
    }
    let mut holes: Vec<Door> = Vec::new();
    for o in f.openings.iter() {
        let (along, across, end, len) = if o.along_i { (cx, cy, plan.ch as f64, w) } else { (cy, cx, plan.cw as f64, d) };
        let outer = o.at <= 0.01 || o.at >= end - 0.01;
        let window = o.kind == OPEN_WINDOW || (outer && k > 0);
        let line = o.at * across;
        let (t0, t1) = if o.at <= 0.01 {
            (line, line + 12.0)
        } else if outer {
            (line - 12.0, line)
        } else {
            (line - 3.0, line + 3.0)
        };
        let (mut lo, mut hi) = (o.from * along, o.to * along);
        let mid = (lo + hi) * 0.5;
        if !window && hi - lo < 40.0 {
            lo = mid - 20.0;
            hi = mid + 20.0;
        }
        let (mut left, mut right) = (12.0f64, len - 12.0);
        for (along_x, c) in walls.iter() {
            if *along_x == o.along_i {
                continue;
            }
            let (u0, u1, v0, v1) = if o.along_i { (c.x0, c.x1, c.y0, c.y1) } else { (c.y0, c.y1, c.x0, c.x1) };
            if v1 < t0 - 0.01 || v0 > t1 + 0.01 {
                continue;
            }
            if (u0 + u1) * 0.5 < mid {
                left = left.max(u1);
            } else {
                right = right.min(u0);
            }
        }
        if lo < left {
            hi += left - lo;
            lo = left;
        }
        if hi > right {
            lo -= hi - right;
            hi = right;
        }
        lo = lo.max(left);
        if hi - lo >= 4.0 {
            holes.push(Door { along_x: o.along_i, lo: lo, hi: hi, t0: t0, t1: t1, a: o.a, b: o.b, window: window });
        }
    }
    let mut stairs: Vec<(R, R, R, bool)> = Vec::new();
    for (from, floor) in plan.floors.iter().enumerate() {
        if from != k && from + 1 != k {
            continue;
        }
        for s in floor.stairs.iter() {
            let q = r(s.rect[0] * cx, s.rect[1] * cy, s.rect[2] * cx, s.rect[3] * cy);
            let ends = [r(q.x0, q.y0 - 45.0, q.x1, q.y0), r(q.x1, q.y0, q.x1 + 45.0, q.y1), r(q.x0, q.y1, q.x1, q.y1 + 45.0), r(q.x0 - 45.0, q.y0, q.x0, q.y1)];
            stairs.push((q, ends[((s.up + 2) % 4) as usize], ends[s.up as usize], from == k));
        }
    }
    let mut cells: Vec<i32> = vec![-1; (plan.cw * plan.ch) as usize];
    for (n, room) in f.rooms.iter().enumerate() {
        for q in room.rects.iter() {
            for j in (q[1] as i32)..(q[3] as i32) {
                for i in (q[0] as i32)..(q[2] as i32) {
                    cells[(j * plan.cw + i) as usize] = n as i32;
                }
            }
        }
    }
    Geo { walls: walls, holes: holes, stairs: stairs, cells: cells }
}

// Whose a point is: the inner walls stand half a cell beyond the room rectangles.
fn room_of(geo: &Geo, plan: &HousePlan, w: f64, d: f64, x: f64, y: f64) -> i32 {
    let i = ((x * plan.cw as f64 / w - 0.5).floor() as i32).max(0).min(plan.cw - 1);
    let j = ((y * plan.ch as f64 / d - 0.5).floor() as i32).max(0).min(plan.ch - 1);
    geo.cells[(j * plan.cw + i) as usize]
}

// Which goals (doors, stair) of a room are connected with each other, with these obstacles.
fn reach(geo: &Geo, plan: &HousePlan, w: f64, d: f64, room: i32, boxes: &Vec<R>) -> Vec<usize> {
    let nx = (w / GRID) as usize + 1;
    let ny = (d / GRID) as usize + 1;
    let mut open: Vec<bool> = vec![false; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            open[j * nx + i] = room_of(geo, plan, w, d, i as f64 * GRID, j as f64 * GRID) == room;
        }
    }
    let mut block = |q: &R| {
        let i0 = ((q.x0 - BODY) / GRID).floor().max(0.0) as usize;
        let j0 = ((q.y0 - BODY) / GRID).floor().max(0.0) as usize;
        for j in j0..ny.min(((q.y1 + BODY) / GRID) as usize + 2) {
            for i in i0..nx.min(((q.x1 + BODY) / GRID) as usize + 2) {
                if dist2(q, i as f64 * GRID, j as f64 * GRID) < BODY * BODY {
                    open[j * nx + i] = false;
                }
            }
        }
    };
    for (_, q) in geo.walls.iter() {
        block(q);
    }
    for s in geo.stairs.iter() {
        block(&s.0);
    }
    for q in boxes.iter() {
        block(q);
    }
    let mut goals: Vec<R> = Vec::new();
    for h in geo.holes.iter() {
        if h.window || (h.a != room && h.b != room) {
            continue;
        }
        let u = (h.lo + h.hi) * 0.5;
        for v in [h.t0 - 18.0, h.t1 + 18.0] {
            let (x, y) = if h.along_x { (u, v) } else { (v, u) };
            // (beyond an outer door is outside: room_of would clamp it back into the room)
            if x > 0.0 && y > 0.0 && x < w && y < d && room_of(geo, plan, w, d, x, y) == room {
                // anywhere across the door's width will do
                goals.push(if h.along_x { r(h.lo, y - 4.0, h.hi, y + 4.0) } else { r(x - 4.0, h.lo, x + 4.0, h.hi) });
            }
        }
    }
    let stair_goals = goals.len();
    for s in geo.stairs.iter() {
        goals.push(if s.3 { s.1 } else { s.2 });
    }
    let points = |q: &R| {
        let mut out: Vec<usize> = Vec::new();
        for j in (q.y0 / GRID).ceil().max(0.0) as usize..ny.min((q.y1 / GRID) as usize + 1) {
            for i in (q.x0 / GRID).ceil().max(0.0) as usize..nx.min((q.x1 / GRID) as usize + 1) {
                out.push(j * nx + i);
            }
        }
        out
    };
    // a stair counts for a room only where the room has floor in front of it (the same before and after furnishing)
    let floor_at = |p: usize| {
        let (x, y) = ((p % nx) as f64 * GRID, (p / nx) as f64 * GRID);
        room_of(geo, plan, w, d, x, y) == room && geo.walls.iter().all(|(_, q)| dist2(q, x, y) >= BODY * BODY)
    };
    let counted: Vec<R> = goals.iter().enumerate().filter(|&(n, g)| n < stair_goals || points(g).iter().any(|&p| floor_at(p))).map(|(_, g)| *g).collect();
    // for each goal the first one it is connected with (its own number if with none before; counted.len() if it has no free point)
    let mut label: Vec<usize> = vec![counted.len(); counted.len()];
    let mut seen: Vec<bool> = vec![false; nx * ny];
    for first in 0..counted.len() {
        if label[first] < counted.len() {
            continue;
        }
        let mut queue: Vec<usize> = Vec::new();
        for p in points(&counted[first]) {
            if open[p] && !seen[p] {
                seen[p] = true;
                queue.push(p);
            }
        }
        if queue.len() == 0 {
            // no free point of its own, or all of them already reached from an earlier goal (which then has labelled it)
            continue;
        }
        while let Some(p) = queue.pop() {
            let (i, j) = (p % nx, p / nx);
            let mut next = |q: usize| {
                if open[q] && !seen[q] {
                    seen[q] = true;
                    queue.push(q);
                }
            };
            if i > 0 {
                next(p - 1);
            }
            if i + 1 < nx {
                next(p + 1);
            }
            if j > 0 {
                next(p - nx);
            }
            if j + 1 < ny {
                next(p + nx);
            }
        }
        for g in first..counted.len() {
            if label[g] == counted.len() && points(&counted[g]).iter().any(|&p| seen[p]) {
                label[g] = first;
            }
        }
    }
    label
}

struct Tally {
    fails: Vec<u32>,
    first: Vec<String>,
}

impl Tally {
    fn fail(&mut self, prop: usize, text: String) {
        if self.fails[prop] == 0 {
            self.first[prop] = text;
        }
        self.fails[prop] += 1;
    }
}

fn check_floor(t: &mut Tally, plan: &HousePlan, w: f64, d: f64, k: usize, all: &Vec<Piece>, who: &str, cut: &mut u32) {
    let geo = geometry(plan, w, d, k);
    let pieces: Vec<Piece> = all.iter().filter(|p| p.floor == k).cloned().collect();
    for (n, p) in pieces.iter().enumerate() {
        let b = piece_box(p, HOME_STOREY);
        let q = r(b.x0, b.y0, b.x1, b.y1);
        let name = format!("{} floor {} {} at {:.0},{:.0}", who, k, kind_name(p.kind), p.x, p.y);
        if q.x0 < 12.0 - 0.01 || q.y0 < 12.0 - 0.01 || q.x1 > w - 12.0 + 0.01 || q.y1 > d - 12.0 + 0.01 || geo.walls.iter().any(|(_, v)| hit(v, &q)) {
            t.fail(0, name.clone());
        }
        for h in geo.holes.iter() {
            let depth = if h.window { 12.0 } else { 45.0 };
            let zone = if h.along_x { r(h.lo, h.t0 - depth, h.hi, h.t1 + depth) } else { r(h.t0 - depth, h.lo, h.t1 + depth, h.hi) };
            if hit(&zone, &q) {
                if !h.window {
                    t.fail(1, name.clone());
                } else if p.base + p.height >= 26.0 {
                    t.fail(2, name.clone());
                }
            }
        }
        if geo.stairs.iter().any(|s| hit(&s.0, &q) || hit(&s.1, &q) || hit(&s.2, &q)) {
            t.fail(3, name.clone());
        }
        for o in pieces.iter().skip(n + 1) {
            let c = piece_box(o, HOME_STOREY);
            if (p.kind == RUG) == (o.kind == RUG) && hit(&q, &r(c.x0, c.y0, c.x1, c.y1)) && b.z0 < c.z1 - 0.01 && c.z0 < b.z1 - 0.01 {
                t.fail(4, format!("{} and {}", name, kind_name(o.kind)));
            }
        }
        if p.base + p.height > 68.0 {
            t.fail(6, name.clone());
        }
        // what is walked through can only be what lies flat, hangs or stands on another piece
        if !p.blocks && !(p.kind == RUG || p.kind == PICTURE || p.kind == MIRROR || p.base > 0.0) {
            t.fail(5, format!("{} does not block", name));
        }
    }
    for n in 0..plan.floors[k].rooms.len() {
        let stands: Vec<&Piece> = pieces.iter().filter(|p| p.room == n && p.kind == NIGHTSTAND).collect();
        let lamps: Vec<&Piece> = pieces.iter().filter(|p| p.room == n && p.kind == TABLE_LAMP).collect();
        // (the placer keeps what is high 14 from a window)
        let free = stands.iter().any(|p| {
            let q = r(p.x - 5.0, p.y - 5.0, p.x + 5.0, p.y + 5.0);
            !geo.holes.iter().any(|h| h.window && hit(&q, &if h.along_x { r(h.lo, h.t0 - 14.0, h.hi, h.t1 + 14.0) } else { r(h.t0 - 14.0, h.lo, h.t1 + 14.0, h.hi) }))
        });
        if lamps.iter().any(|l| !stands.iter().any(|p| stands_on(l, p))) || (free && lamps.len() == 0) {
            t.fail(10, format!("{} floor {} room {}: {} stands, {} lamps", who, k, n, stands.len(), lamps.len()));
        }
        let empty = reach(&geo, plan, w, d, n as i32, &Vec::new());
        let boxes: Vec<R> = pieces
            .iter()
            .filter(|p| p.blocks && p.room == n)
            .map(|p| {
                let b = piece_box(p, HOME_STOREY);
                r(b.x0, b.y0, b.x1, b.y1)
            })
            .collect();
        let full = reach(&geo, plan, w, d, n as i32, &boxes);
        let n_goals = empty.len();
        if (0..n_goals).any(|g| empty[g] != 0) {
            *cut += 1;
        }
        let broken = (0..n_goals).any(|g| empty[g] < n_goals && (full[g] == n_goals || (0..g).any(|o| empty[o] == empty[g] && full[o] != full[g])));
        if broken {
            t.fail(5, format!("{} floor {} room {} (kind {}): {:?} empty, {:?} furnished", who, k, n, plan.floors[k].rooms[n].kind, empty, full));
        }
    }
}

fn same(a: &Vec<Piece>, b: &Vec<Piece>) -> bool {
    a.len() == b.len()
        && a.iter().zip(b.iter()).all(|(p, q)| p.kind == q.kind && p.floor == q.floor && p.room == q.room && p.x == q.x && p.y == q.y && p.hx == q.hx && p.hy == q.hy && p.base == q.base && p.height == q.height && p.turn == q.turn && p.house == q.house && p.tint == q.tint)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "forms" {
        if !forms::run() {
            std::process::exit(1);
        }
        println!("ALL PASS");
        return;
    }
    let seeds: u32 = if args.len() > 1 { args[1].parse().expect("a number of seeds") } else { SEEDS };
    let pal = Pal::new();
    let mut t = Tally { fails: vec![0; PROPS.len()], first: vec![String::new(); PROPS.len()] };
    let wanted: [(&str, u8, u8); 5] = [("bed", ROOM_BEDROOM, BED), ("sofa", ROOM_LIVING, SOFA), ("counter", ROOM_KITCHEN, COUNTER), ("fridge", ROOM_KITCHEN, FRIDGE), ("toilet", ROOM_BATHROOM, TOILET)];
    let plans_of = |mw: i32, st: i32| (0..seeds).map(|s| house_plan(s, mw, st)).collect::<Vec<HousePlan>>();
    let only: Option<(usize, usize)> = if args.len() > 3 { Some((args[2].parse().expect("a kind"), args[3].parse().expect("a size"))) } else { None };
    for (kind_at, &(name, mw, storeys, sizes)) in KINDS.iter().enumerate() {
        if only.map_or(false, |o| o.0 != kind_at) {
            continue;
        }
        let plans = plans_of(mw, storeys);
        for (size, &(w, d)) in sizes.iter().enumerate() {
            if only.map_or(false, |o| o.1 != size) {
                continue;
            }
            let mut have = [0u32; 5];
            let mut rooms = [0u32; 5];
            let (mut tris, mut worst_tris, mut count, mut worst_count) = (0u64, 0usize, 0u64, 0usize);
            let (mut ms, mut worst_ms) = (0.0f64, 0.0f64);
            let mut cut = 0u32;
            for seed in 0..seeds {
                let plan = &plans[seed as usize];
                let who = format!("{} size {} seed {}", name, size, seed);
                let start = Instant::now();
                let pieces = furnish(plan, w, d, seed);
                let took = start.elapsed().as_secs_f64() * 1000.0;
                ms += took;
                worst_ms = worst_ms.max(took);
                if !same(&pieces, &furnish(plan, w, d, seed)) {
                    t.fail(7, who.clone());
                }
                for k in 0..plan.floors.len() {
                    check_floor(&mut t, plan, w, d, k, &pieces, &who, &mut cut);
                    for (n, room) in plan.floors[k].rooms.iter().enumerate() {
                        for (q, &(_, kind, what)) in wanted.iter().enumerate() {
                            if room.kind == kind {
                                rooms[q] += 1;
                                if pieces.iter().any(|p| p.floor == k && p.room == n && p.kind == what) {
                                    have[q] += 1;
                                }
                            }
                        }
                    }
                }
                let mut house_tris = 0;
                for p in pieces.iter() {
                    let mut batch = Batch::new();
                    add_piece(&mut batch, p, &Place::flat(), &pal);
                    let n = batch.triangle_count();
                    house_tris += n;
                    let b = piece_box(p, HOME_STOREY);
                    let out = batch.positions.iter().any(|v| {
                        let (x, h, y) = (v.x as f64 / SCALE, v.y as f64 / SCALE, v.z as f64 / SCALE);
                        x < b.x0 - 0.05 || x > b.x1 + 0.05 || y < b.y0 - 0.05 || y > b.y1 + 0.05 || h < b.z0 - 0.05 || h > b.z1 + 0.05
                    });
                    if out || n < 10 || n > 250 {
                        t.fail(8, format!("{}: {} with {} triangles{}", who, kind_name(p.kind), n, if out { ", outside its box" } else { "" }));
                    }
                }
                tris += house_tris as u64;
                worst_tris = worst_tris.max(house_tris);
                count += pieces.len() as u64;
                worst_count = worst_count.max(pieces.len());
            }
            let mut line = format!("{:<13} {}x{}:", name, w, d);
            for q in 0..5 {
                let percent = 100.0 * have[q] as f64 / rooms[q].max(1) as f64;
                line.push_str(&format!(" {} {:.1}%", wanted[q].0, percent));
                if percent < 95.0 {
                    t.fail(9, format!("{} {}x{}: {} in {:.1}% of {} rooms", name, w, d, wanted[q].0, percent, rooms[q]));
                }
            }
            println!("{}", line);
            println!(
                "    per house: {:.0} pieces (worst {}), {:.0} triangles (worst {}), furnish {:.2} ms (worst {:.1}); rooms whose doors the walls alone do not connect: {}",
                count as f64 / seeds as f64, worst_count, tris as f64 / seeds as f64, worst_tris, ms / seeds as f64, worst_ms, cut
            );
        }
    }
    let mut bad = 0;
    for (n, name) in PROPS.iter().enumerate() {
        if t.fails[n] == 0 {
            println!("PASS {}", name);
        } else {
            println!("FAIL {} ({} cases, first: {})", name, t.fails[n], t.first[n]);
            bad += 1;
        }
    }
    if bad == 0 {
        println!("ALL PASS");
    } else {
        println!("{} failures", bad);
        std::process::exit(1);
    }
}
