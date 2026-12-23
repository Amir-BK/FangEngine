// airbasecheck - the airfields' compounds (worldgen::airbase) on an island with its own roads, headless: the chunks round each airfield are
// built as the game builds them (rich, with the tall forest) and their obstacles are read. tools/check-airbase.sh runs it. For every airfield:
//   fence    no walker gets in from outside with the gate stopped up (water counts as closed), and one does with it open,
//   car      a car's width goes straight through the gate and on to the plane's place on the apron,
//   surfaces nothing on the runway, the aircraft's places or the way from the plane to the strip, nothing above `headroom`,
//   room     no building or piece of gear in another, in a road or in a parking bay; the parked cars are there,
//   roads    no road crosses the fence, no roadside house inside it,
//   plants   no trunk or rock on the fence or in a building,
//   far      a stand-in (farhouses.rs) for the gatehouse, the store and the barracks wherever the chunks have one, and for none they leave out.
// `airbasecheck SEED` checks; `airbasecheck where SEED` prints places for tools/shot-road.sh.

use worldgen::airbase as plan;
use worldgen::airfield::{Airfield, HALF_LEN, HALF_WID};
use worldgen::island::DEFAULT_RADIUS;
use worldgen::terrain::Ctx;
use worldlib::farforest::TILE_GU;
use worldlib::farhouses::{build_tile, MARGIN_GU, POS_STEP};
use worldlib::farmap::FarBaker;
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_FENCE, KIND_POLE};
use worldlib::parkedcars::{self, Parked};
use worldlib::world::World;

const CELL: f64 = 20.0;
const WALKER: f64 = 14.0;
const CAR: f64 = 60.0; // half a car's width is 45

// An oriented rectangle: centre, axis, half sizes.
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
    hu: f64,
    hv: f64,
}

fn rect_of(o: &Obstacle) -> Rect {
    Rect { x: o.x, y: o.y, ux: o.ux, uy: o.uy, hu: o.hu, hv: o.hv }
}

// Do two rectangles come within `gap` of each other? (The separating axes.)
fn meet(a: &Rect, b: &Rect, gap: f64) -> bool {
    let axes = [(a.ux, a.uy), (-a.uy, a.ux), (b.ux, b.uy), (-b.uy, b.ux)];
    for k in 0..axes.len() {
        let (nx, ny) = axes[k];
        let ra = a.hu * (a.ux * nx + a.uy * ny).abs() + a.hv * (-a.uy * nx + a.ux * ny).abs();
        let rb = b.hu * (b.ux * nx + b.uy * ny).abs() + b.hv * (-b.uy * nx + b.ux * ny).abs();
        if ((a.x - b.x) * nx + (a.y - b.y) * ny).abs() > ra + rb + gap {
            return false;
        }
    }
    true
}

fn corners_of(r: &Rect) -> [(f64, f64); 5] {
    let p = |u: f64, v: f64| (r.x + r.ux * u - r.uy * v, r.y + r.uy * u + r.ux * v);
    [p(-r.hu, -r.hv), p(r.hu, -r.hv), p(r.hu, r.hv), p(-r.hu, r.hv), p(0.0, 0.0)]
}

// The grid over a compound, in its own (a, b).
struct Grid {
    a0: f64,
    b0: f64,
    na: usize,
    nb: usize,
}

impl Grid {
    // (with `others`, whose compounds run into this one: its fence may go round them too)
    fn new(af: &Airfield, others: &Vec<Airfield>) -> Grid {
        let c = plan::corners(af);
        let mut a0 = c[0][0] - 500.0;
        let mut b0 = c[0][1] - 500.0;
        let mut a1 = c[1][0] + 500.0;
        let mut b1 = c[4][1] + 900.0;
        for k in 0..others.len() {
            let q = plan::corners(&others[k]);
            for i in 0..q.len() {
                let (x, y) = plan::at(&others[k], q[i][0], q[i][1]);
                let (a, b) = plan::ab(af, x, y);
                a0 = a0.min(a - 500.0);
                b0 = b0.min(b - 500.0);
                a1 = a1.max(a + 500.0);
                b1 = b1.max(b + 500.0);
            }
        }
        Grid { a0: a0, b0: b0, na: ((a1 - a0) / CELL) as usize + 1, nb: ((b1 - b0) / CELL) as usize + 1 }
    }

    fn cell(&self, a: f64, b: f64) -> usize {
        let i = (((a - self.a0) / CELL).max(0.0) as usize).min(self.na - 1);
        let j = (((b - self.b0) / CELL).max(0.0) as usize).min(self.nb - 1);
        j * self.na + i
    }

    fn mid(&self, k: usize) -> (f64, f64) {
        (self.a0 + ((k % self.na) as f64 + 0.5) * CELL, self.b0 + ((k / self.na) as f64 + 0.5) * CELL)
    }

    // Marks the cells whose middle a disc of radius r cannot have because of `o`.
    fn block(&self, map: &mut Vec<bool>, af: &Airfield, o: &Obstacle, r: f64) {
        let reach = o.reach() + r + CELL;
        let (a, b) = plan::ab(af, o.x, o.y);
        let mut q = b - reach;
        while q < b + reach + CELL {
            let mut p = a - reach;
            while p < a + reach + CELL {
                let k = self.cell(p, q);
                let m = self.mid(k);
                let (mut x, mut y) = plan::at(af, m.0, m.1);
                if o.push_out(&mut x, &mut y, r) {
                    map[k] = true;
                }
                p += CELL;
            }
            q += CELL;
        }
    }

    // The cells reached from `start` through free ones.
    fn flood(&self, map: &Vec<bool>, start: usize) -> Vec<bool> {
        let mut seen = vec![false; map.len()];
        if map[start] {
            return seen;
        }
        seen[start] = true;
        let mut todo = vec![start];
        while let Some(k) = todo.pop() {
            let (i, j) = (k % self.na, k / self.na);
            let near = [(i > 0, k.wrapping_sub(1)), (i + 1 < self.na, k + 1), (j > 0, k.wrapping_sub(self.na)), (j + 1 < self.nb, k + self.na)];
            for n in 0..near.len() {
                let (there, q) = near[n];
                if there && !map[q] && !seen[q] {
                    seen[q] = true;
                    todo.push(q);
                }
            }
        }
        seen
    }
}

// Is (a, b) inside the fence, at least `by` from it?
fn inside(af: &Airfield, a: f64, b: f64, by: f64) -> bool {
    let c = plan::corners(af);
    let strip = a > c[0][0] + by && a < c[1][0] - by && b > c[0][1] + by && b < c[2][1] - by;
    let yard = a > c[5][0] + by && a < c[4][0] - by && b > c[0][1] + by && b < c[4][1] - by;
    strip || yard
}

fn seg_distance(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let t = (((px - x0) * dx + (py - y0) * dy) / (dx * dx + dy * dy).max(1.0e-9)).max(0.0).min(1.0);
    ((px - x0 - dx * t).powi(2) + (py - y0 - dy * t).powi(2)).sqrt()
}

fn cross(p: (f64, f64), q: (f64, f64), r: (f64, f64), s: (f64, f64)) -> bool {
    let side = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0
}

struct Report {
    fails: u32,
}

impl Report {
    fn check(&mut self, ok: bool, what: &str, detail: &str) {
        if !ok {
            self.fails += 1;
        }
        println!("{} {}: {}", if ok { "PASS" } else { "FAIL" }, what, detail);
    }
}

// The world of a seed as a host with FANG_ISLAND=1 FANG_ROADS=1 has it.
fn world_of(seed: &str) -> World {
    let mut w = World::with_max(seed, 32);
    w.set_relief(true);
    w.set_island(DEFAULT_RADIUS);
    w.set_roads(true);
    w.set_rich(true);
    w.set_forest(true);
    w
}

// The airfields that have a compound, each once.
fn compounds(w: &World) -> Vec<Airfield> {
    let mut out = Vec::new();
    for i in 0..w.cache.air.fixed.len() {
        if w.cache.air.fixed[i].fenced {
            out.push(w.cache.air.fixed[i]);
        }
    }
    out
}

fn check(seed: &str) -> u32 {
    let mut r = Report { fails: 0 };
    let mut w = world_of(seed);
    let fields = compounds(&w);
    r.check(fields.len() >= 3, seed, &format!("{} airfields with compounds", fields.len()));
    for n in 0..fields.len() {
        let mut others = Vec::new();
        for k in 0..fields.len() {
            let far = (fields[k].cx - fields[n].cx).powi(2) + (fields[k].cy - fields[n].cy).powi(2);
            if k != n && far < 16000.0 * 16000.0 {
                others.push(fields[k]);
            }
        }
        check_field(&mut r, &mut w, &fields[n], &others, &format!("{} airfield {}", seed, n));
    }
    r.fails
}

fn check_field(r: &mut Report, w: &mut World, af: &Airfield, others: &Vec<Airfield>, id: &str) {
    let g = Grid::new(af, others);
    // the chunks the compound lies in
    let mut chunks: Vec<(i32, i32)> = Vec::new();
    let mut a = g.a0;
    while a <= g.a0 + (g.na as f64) * CELL + 500.0 {
        let mut b = g.b0;
        while b <= g.b0 + (g.nb as f64) * CELL + 500.0 {
            let (x, y) = plan::at(af, a, b);
            let c = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
            // (the flight does not need the rest of the apron's chunks far from the fence)
            if !chunks.contains(&c) {
                chunks.push(c);
            }
            b += 500.0;
        }
        a += 500.0;
    }
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut ctxs: Vec<Ctx> = Vec::new();
    let mut cars: Vec<Parked> = Vec::new();
    let bays = plan::park_bays(af);
    let mut parked = 0;
    for i in 0..chunks.len() {
        let (cx, cy) = chunks[i];
        w.stream(cx, cy, 0, 0);
        if let Some(s) = w.get(cx, cy) {
            obs.extend_from_slice(&w.slots[s].obs);
        }
        let seed = w.seed;
        let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
        parkedcars::parked_cars(&ctx, &mut cars);
        for k in 0..cars.len() {
            for q in 0..bays.len() {
                if (cars[k].x - bays[q].0).abs() + (cars[k].y - bays[q].1).abs() < 1.0 {
                    parked += 1;
                }
            }
        }
        ctxs.push(ctx);
    }
    // only what is at or near the compound
    let near: Vec<Obstacle> = obs.iter().copied().filter(|o| {
        let (a, b) = plan::ab(af, o.x, o.y);
        a > g.a0 && a < g.a0 + (g.na as f64) * CELL && b > g.b0 && b < g.b0 + (g.nb as f64) * CELL
    }).collect();
    let built = |o: &Obstacle| o.kind == KIND_BOX || o.kind == KIND_FENCE || o.kind == KIND_POLE;

    // ---- the fence
    let mut fence_map = vec![false; g.na * g.nb];
    let mut walk_map = vec![false; g.na * g.nb];
    let mut car_map = vec![false; g.na * g.nb];
    for i in 0..near.len() {
        if near[i].kind == KIND_FENCE {
            g.block(&mut fence_map, af, &near[i], WALKER);
        }
        g.block(&mut walk_map, af, &near[i], WALKER);
        g.block(&mut car_map, af, &near[i], CAR);
    }
    let mut wet = 0;
    for k in 0..fence_map.len() {
        let m = g.mid(k);
        // water closes the line: only cells near it need asking
        let c = plan::corners(af);
        if inside(af, m.0, m.1, 60.0) || m.0 < c[0][0] - 120.0 || m.0 > c[1][0] + 120.0 {
            continue;
        }
        let (x, y) = plan::at(af, m.0, m.1);
        let at = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
        for i in 0..chunks.len() {
            if chunks[i] == at && ctxs[i].depth(x, y) > -40.0 {
                fence_map[k] = true;
                wet += 1;
            }
        }
    }
    let gate = plan::gate(af);
    let mut shut = fence_map.clone();
    let mut gates = others.clone();
    gates.push(*af);
    for k in 0..gates.len() {
        let there = plan::gate(&gates[k]);
        let mut q = there.0 - plan::GATE_HALF - 40.0;
        while q <= there.0 + plan::GATE_HALF + 40.0 {
            let mut b = there.1 - 30.0;
            while b <= there.1 + 30.0 {
                let (x, y) = plan::at(&gates[k], q, b);
                let (a, bb) = plan::ab(af, x, y);
                shut[g.cell(a, bb)] = true;
                b += CELL * 0.5;
            }
            q += CELL * 0.5;
        }
    }
    let seen = g.flood(&shut, 0);
    let mut leaked = 0;
    for k in 0..seen.len() {
        let m = g.mid(k);
        if seen[k] && inside(af, m.0, m.1, 60.0) {
            leaked += 1;
        }
    }
    let open = g.flood(&walk_map, 0);
    let apron = g.cell(0.0, 950.0);
    r.check(leaked == 0 && open[apron], id, &format!("fence closed but for the gate ({} cells got in; open gate reaches the apron: {}; {} cells of water on the line)", leaked, open[apron], wet));

    // ---- a car
    let drive = g.flood(&car_map, g.cell(gate.0, gate.1 + 600.0));
    let mut straight = true;
    let mut b = gate.1 + 500.0;
    while b >= gate.1 - 250.0 {
        let (x, y) = plan::at(af, gate.0, b);
        for i in 0..near.len() {
            let (mut px, mut py) = (x, y);
            if built(&near[i]) && near[i].push_out(&mut px, &mut py, CAR) {
                straight = false;
            }
        }
        b -= 20.0;
    }
    r.check(straight && drive[apron], id, &format!("a car's width straight through the gate: {}, on to the apron: {}", straight, drive[apron]));

    // ---- the surfaces
    let mut zones: Vec<(f64, f64, f64)> = vec![(0.0, 700.0, 350.0), (800.0, 433.0, 250.0), (-800.0, 433.0, 250.0), (2000.0, 700.0, 350.0)];
    let mut t = -60.0;
    while t <= 700.0 {
        zones.push((0.0, t, 350.0));
        t += 100.0;
    }
    let mut on = 0;
    let mut high = 0;
    // The fence as it is drawn: straight from end to end of each panel.
    let mut panels = Vec::new();
    plan::panels(af, &mut panels);
    for i in 0..panels.len() {
        let p = panels[i];
        let ends = [(p.x0, p.y0), (p.x1, p.y1)];
        let mut ground = [0.0; 2];
        let mut top = [0.0; 2];
        let mut there = true;
        for e in 0..2 {
            let (x, y) = ends[e];
            let at = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
            there = false;
            for k in 0..chunks.len() {
                if chunks[k] == at {
                    ground[e] = ctxs[k].ground(x, y) + ctxs[k].bed(x, y);
                    there = plan::stands(&ctxs[k], af, x, y);
                }
            }
            if !there {
                break;
            }
            top[e] = ground[e] + plan::fence_height(&ctxs[0].air, x, y, ground[e]);
        }
        if !there {
            continue;
        }
        for k in 0..5 {
            let t = (k as f64) * 0.25;
            let (x, y) = (p.x0 + (p.x1 - p.x0) * t, p.y0 + (p.y1 - p.y0) * t);
            let over = top[0] + (top[1] - top[0]) * t - af.alt - af.headroom(x, y);
            if over > 1.0 {
                high += 1;
            }
        }
    }
    // The compounds' own things: an airfield's hangar and tower stand where airfield.rs has them, run into each other or not.
    let mut own = others.clone();
    own.push(*af);
    let ours = |o: &Obstacle| o.kind != KIND_BOX || own.iter().any(|a| [plan::barracks(a), plan::gatehouse(a), plan::store(a)].iter().any(|p| (o.x - p.x).abs() + (o.y - p.y).abs() < 40.0));
    for i in 0..near.len() {
        let o = &near[i];
        if !built(o) || !ours(o) {
            continue;
        }
        let pts = corners_of(&rect_of(o));
        for k in 0..pts.len() {
            let (u, v) = af.local(pts[k].0, pts[k].1);
            if u.abs() <= HALF_LEN && v.abs() <= HALF_WID + 20.0 {
                on += 1;
            }
            // (the panels of the fence are above)
            let panel = o.kind == KIND_FENCE && o.hv <= 4.5 && o.hu > 40.0;
            if !panel && o.top + o.rise > af.alt + af.headroom(pts[k].0, pts[k].1) + 1.0 {
                high += 1;
            }
        }
        for k in 0..zones.len() {
            let (mut x, mut y) = plan::at(af, zones[k].0, zones[k].1);
            if o.push_out(&mut x, &mut y, zones[k].2) {
                on += 1;
            }
        }
    }
    r.check(on == 0 && high == 0, id, &format!("surfaces clear ({} on them, {} above headroom; the fence {:.0} and {:.0} past the ends)", on, high, af.fence_out[0], af.fence_out[1]));

    // ---- room
    let mut houses: Vec<Rect> = Vec::new();
    let mut gear: Vec<Rect> = Vec::new();
    for i in 0..near.len() {
        let o = &near[i];
        let (a, b) = plan::ab(af, o.x, o.y);
        if !built(o) || !inside(af, a, b, -300.0) {
            continue;
        }
        let mut q = rect_of(o);
        if o.kind == KIND_POLE {
            q.hv = q.hu;
        }
        let list = if o.kind == KIND_BOX { &mut houses } else { &mut gear };
        // (panels of the fence are thin and long)
        if o.kind == KIND_FENCE && o.hv <= 4.5 && o.hu > 40.0 {
            continue;
        }
        if !list.iter().any(|p| (p.x - q.x).abs() + (p.y - q.y).abs() < 1.0) {
            list.push(q);
        }
    }
    let mut bad = 0;
    for i in 0..houses.len() {
        for k in (i + 1)..houses.len() {
            if meet(&houses[i], &houses[k], 20.0) {
                bad += 1;
            }
        }
        for k in 0..gear.len() {
            if meet(&houses[i], &gear[k], 0.0) {
                bad += 1;
            }
        }
    }
    let d = plan::dir_b(af);
    for q in 0..bays.len() {
        let car = Rect { x: bays[q].0, y: bays[q].1, ux: d.0, uy: d.1, hu: 95.0, hv: 50.0 };
        for i in 0..houses.len() {
            bad += meet(&car, &houses[i], 30.0) as u32;
        }
        for i in 0..gear.len() {
            bad += meet(&car, &gear[i], 30.0) as u32;
        }
    }
    let mut pieces = Vec::new();
    let mid = plan::at(af, 0.0, 1400.0);
    if let Some(roads) = &w.cache.roads {
        roads.pieces_near(mid.0 - 19000.0, mid.1 - 19000.0, mid.0 + 19000.0, mid.1 + 19000.0, 0.0, &mut pieces);
    }
    // the chicane's blocks stand on the road on purpose
    let mut solids = Vec::new();
    plan::solids(af, &mut solids);
    let mut in_road = 0;
    for i in 0..pieces.len() {
        let p = pieces[i];
        let (dx, dy) = (p.x2 - p.x1, p.y2 - p.y1);
        let l = (dx * dx + dy * dy).sqrt().max(1.0);
        let road = Rect { x: (p.x1 + p.x2) * 0.5, y: (p.y1 + p.y2) * 0.5, ux: dx / l, uy: dy / l, hu: l * 0.5, hv: p.hw };
        for k in 0..houses.len() {
            in_road += meet(&road, &houses[k], 0.0) as u32;
        }
        for k in 0..gear.len() {
            let block = solids.iter().any(|s| s.kind == plan::BLOCK && (s.x - gear[k].x).abs() + (s.y - gear[k].y).abs() < 1.0);
            if !block {
                in_road += meet(&road, &gear[k], 0.0) as u32;
            }
        }
    }
    let mut due = 0;
    for q in 0..bays.len() {
        due += plan::clear_of_others(af, &ctxs[0].air, bays[q].0, bays[q].1, 0.0) as usize;
    }
    r.check(bad == 0 && in_road == 0 && parked == due, id, &format!("{} buildings and {} pieces of gear apart ({} meet, {} in a road), {} parked cars", houses.len(), gear.len(), bad, in_road, parked));

    // ---- the roads and the houses beside them
    let mut sides = Vec::new();
    plan::stretches(af, &mut sides);
    let mut crossed = 0;
    for i in 0..pieces.len() {
        let p = pieces[i];
        for k in 0..sides.len() {
            let s = sides[k];
            if cross((p.x1, p.y1), (p.x2, p.y2), plan::at(af, s[0], s[1]), plan::at(af, s[2], s[3])) {
                crossed += 1;
            }
        }
    }
    let mut farms = 0;
    if let Some(roads) = &w.cache.roads {
        for i in 0..roads.lots.len() {
            let l = &roads.lots[i];
            let (a, b) = plan::ab(af, l.x, l.y);
            if inside(af, a, b, -(l.w + l.d) * 0.5) {
                farms += 1;
            }
        }
    }
    r.check(crossed == 0 && farms == 0, id, &format!("{} roads across the fence, {} roadside houses inside it", crossed, farms));

    // ---- what grows
    let mut grown = 0;
    let mut planted = 0;
    for i in 0..near.len() {
        let o = &near[i];
        if built(o) {
            continue;
        }
        grown += 1;
        for k in 0..sides.len() {
            let s = sides[k];
            let (p, q) = (plan::at(af, s[0], s[1]), plan::at(af, s[2], s[3]));
            if seg_distance(o.x, o.y, p.0, p.1, q.0, q.1) < o.reach() + 10.0 {
                planted += 1;
            }
        }
        for k in 0..houses.len() {
            let disc = Rect { x: o.x, y: o.y, ux: 1.0, uy: 0.0, hu: o.reach(), hv: o.reach() };
            planted += meet(&disc, &houses[k], 0.0) as u32;
        }
    }
    r.check(planted == 0, id, &format!("no trunk or rock on the fence or in a building ({} of {} near by)", planted, grown));

    // ---- far away
    let mut baker = FarBaker::new();
    let seed = w.seed;
    let (mut there, mut shown, mut unlike) = (0, 0, 0);
    let places = [plan::gatehouse(af), plan::store(af), plan::barracks(af)];
    for k in 0..places.len() {
        let p = places[k];
        let built_here = near.iter().any(|o| o.kind == KIND_BOX && (o.x - p.x).abs() + (o.y - p.y).abs() < 40.0);
        let (tx, ty) = ((p.x / TILE_GU).floor() as i32, (p.y / TILE_GU).floor() as i32);
        baker.bake_now(&w.pal, &seed, p.x, p.y);
        let (mut out, mut owners) = (Vec::new(), Vec::new());
        build_tile(&seed, &mut w.cache, &baker.front, &w.pal, tx, ty, &mut out, &mut owners);
        // (the middle of a record, as tree.vert's house mode reads it)
        let stands = out.iter().any(|t| {
            let x = (tx as f64) * TILE_GU - MARGIN_GU + ((t.x as u32) >> 4) as f64 * POS_STEP;
            let y = (ty as f64) * TILE_GU - MARGIN_GU + ((t.z as u32) >> 4) as f64 * POS_STEP;
            (x - p.x).abs() + (y - p.y).abs() < 40.0
        });
        there += built_here as u32;
        shown += stands as u32;
        unlike += (built_here != stands) as u32;
    }
    r.check(unlike == 0, id, &format!("far away the same buildings ({} near, {} stand-ins)", there, shown));
}

// The compass heading of a direction in game axes (x east, y south).
fn heading(dx: f64, dy: f64) -> i32 {
    (dx.atan2(-dy).to_degrees().round() as i32 + 360) % 360
}

fn places(seed: &str) {
    let w = world_of(seed);
    let fields = compounds(&w);
    for n in 0..fields.len() {
        let af = fields[n];
        let show = |what: &str, p: (f64, f64), way: (f64, f64)| {
            println!("{} {}: {:.0} {:.0} {:.0} {}", n, what, p.0, p.1, af.alt, heading(way.0, way.1));
        };
        let (da, db) = (plan::dir_a(&af), plan::dir_b(&af));
        let gate = plan::gate(&af);
        println!("{} airfield at {:.0} {:.0} alt {:.0} dir {:.3} {:.3} end {} side {}", n, af.cx, af.cy, af.alt, af.dx, af.dy, af.end, af.side);
        show("gate", plan::at(&af, gate.0, gate.1), (-db.0, -db.1));
        let c = plan::corners(&af);
        show("fence past the near end", plan::at(&af, c[1][0] - 500.0, c[1][1] + 900.0), (da.0 + db.0 * -0.7, da.1 + db.1 * -0.7));
        let s = plan::store(&af);
        show("inside the store", (s.x + s.fx * (s.d * 0.5 - 60.0), s.y + s.fy * (s.d * 0.5 - 60.0)), (-s.fx, -s.fy));
        let h = plan::gatehouse(&af);
        show("inside the gatehouse", (h.x + h.fx * (h.d * 0.5 - 50.0), h.y + h.fy * (h.d * 0.5 - 50.0)), (-h.fx, -h.fy));
        let b = plan::barracks(&af);
        show("inside the barracks", (b.x + b.fx * (b.d * 0.5 - 60.0), b.y + b.fy * (b.d * 0.5 - 60.0)), (-b.fx, -b.fy));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "where" {
        places(&args[2]);
        return;
    }
    let seed = if args.len() > 1 { args[1].clone() } else { String::from("dead-signal") };
    if check(&seed) > 0 {
        std::process::exit(1);
    }
}
