// roomview - from where to look at houses and at the rooms in them (docs/design/bleak.md). No pictures: it prints lines for tools/shot.sh, in the
// world worldvk draws by itself.
//   roomview [N [KIND]]      the first N (default 4) homes that differ in storeys or in what their walls are made of, or buildings of a kind (its
//                            number, worldgen's civic.rs): NAME X Y ALT HEADING PITCH, for the front, the back and every room, and # NAME SIZE m2
// tools/room-sheet.sh takes the pictures.

use fang::math::{atan2, cos, sin};
use worldgen::furnish::{REMOVED, RUG};
use worldgen::houseplan::{ROOM_BATHROOM, ROOM_BEDROOM, ROOM_KITCHEN, ROOM_LIVING};
use worldgen::terrain::{Cache, Ctx};
use worldlib::airfield;
use worldlib::doors::Doors;
use worldlib::farbuildings::lots_of;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk, PlanSlot};
use worldlib::town::{self, wall_material, HouseSpec};

const EYE: f64 = 58.0; // above the floor, as the camera of the game indoors
const STEP: f64 = 12.0;
const TURNS: usize = 24;
const CLEAR: f64 = 45.0; // so far the eye stays from windows and doorways, whose frames would fill the picture

// Is a point of the world in a house's footprint, or so near to it?
fn inside(s: &HouseSpec, x: f64, y: f64, near: f64) -> bool {
    let (a, f) = housewalk::to_local(s, x, y);
    (a - s.shift).abs() < s.w * 0.5 + near && f > s.front_b - s.d - near && f < s.front_b + near
}

// A place outside from which a side of the house is seen: `out` 1 the front, -1 the back. No other house stands there or between.
fn outside(s: &HouseSpec, all: &Vec<(HouseSpec, f64, f64)>, out: f64) -> Option<(f64, f64)> {
    let face = if out > 0.0 { s.front_b } else { s.front_b - s.d };
    let size = s.w.max(s.d).max((s.top() - s.base) * 1.7);
    for back in [0.95, 0.75, 1.2, 0.6] {
        for turn in [32.0, -32.0, 20.0, -20.0, 45.0, -45.0, 5.0f32] {
            let t = turn / 57.29578;
            let (a, f) = (s.shift + sin(t) as f64 * size * back, face + out * cos(t) as f64 * size * back);
            let (x, y) = housewalk::to_world(s, a, f);
            let mut free = true;
            for n in 0..20 {
                let u = n as f64 / 20.0;
                let (px, py) = housewalk::to_world(s, a + (s.shift - a) * u, f + (face - f) * u);
                for o in all.iter() {
                    let own = o.0.lcx == s.lcx && o.0.lcy == s.lcy;
                    free = free && !(!own && inside(&o.0, px, py, 25.0));
                }
            }
            if free && !inside(s, x, y, 30.0) {
                return Some((a, f));
            }
        }
    }
    None
}

fn view(s: &HouseSpec, name: &str, from: (f64, f64, f64), to: (f64, f64, f64)) {
    let (x, y) = housewalk::to_world(s, from.0, from.1);
    let (u, v) = housewalk::to_world(s, to.0, to.1);
    let flat = ((u - x) * (u - x) + (v - y) * (v - y)).sqrt();
    let mut h = (atan2((u - x) as f32, -(v - y) as f32) * 57.29578).round() as i32;
    if h < 0 {
        h += 360;
    }
    let p = (atan2((to.2 - from.2) as f32, flat as f32) * 57.29578).round() as i32;
    println!("{} {} {} {} {} {}", name, x.round() as i64, y.round() as i64, from.2.round() as i64, h, p);
}

fn room_name(kind: u8) -> String {
    match kind {
        ROOM_LIVING => String::from("living"),
        ROOM_KITCHEN => String::from("kitchen"),
        ROOM_BEDROOM => String::from("bedroom"),
        ROOM_BATHROOM => String::from("bath"),
        0 => String::from("hall"),
        _ => format!("room{}", kind),
    }
}

// How far it is from (a, f) along (da, df) to a wall of storey k.
fn free(h: &HouseWalk, k: usize, a: f64, f: f64, da: f64, df: f64) -> f64 {
    let mut t = 0.0;
    while t < 700.0 {
        t += 8.0;
        let (x, y) = (a + da * t, f + df * t);
        if !h.inside_footprint(x, y) || h.wall_at(k, x, y) {
            return t;
        }
    }
    t
}

// The place in a room and the way to look that show the most of it: furniture, windows and floor.
fn room(h: &HouseWalk, slot: &PlanSlot, k: usize, r: usize, name: &str) {
    let s = &h.spec;
    let plan = &slot.plan;
    let (cw, ch) = (s.w / plan.cw as f64, s.d / plan.ch as f64);
    let at_room = |a: f64, f: f64| plan.floors[k].room_at((a - h.a0) / cw, (f - h.f0) / ch, plan.cw, plan.ch) == r as i32;
    let mut best = (0.0f64, 0.0, 0.0, 0.0f32);
    let nx = (s.w / STEP) as i32;
    let ny = (s.d / STEP) as i32;
    for j in 1..ny {
        for i in 1..nx {
            let (a, f) = (h.a0 + i as f64 * STEP, h.f0 + j as f64 * STEP);
            if !at_room(a, f) || h.wall_at(k, a, f) {
                continue;
            }
            let near = |x: f64, y: f64| !h.inside_footprint(x, y) || h.wall_at(k, x, y);
            if near(a - 12.0, f) || near(a + 12.0, f) || near(a, f - 12.0) || near(a, f + 12.0) {
                continue;
            }
            let by_cut = |c: &worldlib::housewalk::Cut| {
                let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                let (du, dv) = ((c.lo - u).max(u - c.hi).max(0.0), (c.t0 - v).max(v - c.t1).max(0.0));
                c.floor == k && du * du + dv * dv < CLEAR * CLEAR
            };
            if h.cuts.iter().any(by_cut) {
                continue;
            }
            let (x, y) = (a - h.a0, f - h.f0);
            if slot.pieces.iter().any(|p| p.floor == k && p.state != REMOVED && p.base + p.height > 45.0 && (x - p.x).abs() < p.hx + 14.0 && (y - p.y).abs() < p.hy + 14.0) {
                continue;
            }
            for t in 0..TURNS {
                let turn = t as f32 * (6.2831855 / TURNS as f32);
                let (da, df) = (cos(turn) as f64, sin(turn) as f64);
                let ahead = free(h, k, a, f, da, df);
                if ahead < 60.0 {
                    continue;
                }
                let mut score = ahead.min(260.0) * 0.012;
                let sees = |qa: f64, qf: f64| {
                    let (va, vf) = (qa - a, qf - f);
                    let d = (va * va + vf * vf).sqrt();
                    d > 45.0 && (va * da + vf * df) / d > 0.80 && free(h, k, a, f, va / d, vf / d) > d - 16.0
                };
                for p in slot.pieces.iter() {
                    if p.floor == k && p.room == r && p.state != REMOVED && p.kind != RUG && sees(h.a0 + p.x, h.f0 + p.y) {
                        score += 0.6 + (p.hx * p.hy).sqrt() * 0.02;
                    }
                }
                for c in h.cuts.iter() {
                    if c.floor == k && !c.door && c.side >= 0 {
                        let (u, v) = ((c.lo + c.hi) * 0.5, (c.t0 + c.t1) * 0.5);
                        let (ca, cf) = if c.along_i { (u, v) } else { (v, u) };
                        if sees(ca, cf) {
                            score += 0.9;
                        }
                    }
                }
                if score > best.0 {
                    best = (score, a, f, turn);
                }
            }
        }
    }
    if best.0 > 0.0 {
        let z = h.floor_z(k) + EYE;
        let (a, f) = (best.1, best.2);
        view(s, name, (a, f, z), (a + cos(best.3) as f64 * 100.0, f + sin(best.3) as f64 * 100.0, z - 14.0));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let want = if args.len() > 1 { args[1].parse::<usize>().unwrap_or(4) } else { 4 };
    let kind = if args.len() > 2 { args[2].parse::<u8>().unwrap_or(0) } else { 0 };
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.world.set_rich(true);
    g.enable_survival();
    let mut places: Vec<(f64, f64)> = Vec::new();
    if let Some(r) = g.world.cache.roads.as_ref() {
        for f in r.fields.iter() {
            for u in -6..7 {
                for v in -6..7 {
                    places.push((f.cx + (u as f64) * 1000.0, f.cy + (v as f64) * 1000.0));
                }
            }
        }
        places.extend(r.lots.iter().map(|l| (l.x, l.y)));
        for t in r.sites.iter() {
            let mut l = Vec::new();
            t.2.buildings(&mut l);
            places.extend(l.iter().map(|q| (q.x, q.y)));
        }
    }
    let mut had: Vec<(i32, u8)> = Vec::new();
    let mut seen: Vec<(i32, i32)> = Vec::new();
    let mut cache = Cache::new();
    std::mem::swap(&mut cache, &mut g.world.cache);
    for (x, y) in places {
        let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
        if had.len() >= want || seen.len() > 6000 {
            break;
        }
        if seen.contains(&(cx, cy)) {
            continue;
        }
        seen.push((cx, cy));
        let ctx = Ctx::new(&g.world.seed, &mut cache, cx, cy);
        let mut list = Vec::new();
        lots_of(&ctx, cx, cy, &mut list);
        airfield::add_lots(&ctx, cx, cy, &mut list); // the control tower and the hangar
        let mut all = Vec::new();
        town::houses(&ctx, cx, cy, 900.0, &mut all);
        for s in list.iter() {
            let key = (s.storeys, wall_material(s));
            if had.len() >= want || s.civic != kind || kind == 0 && had.contains(&key) {
                continue;
            }
            let mut slot = PlanSlot::new(&g.world.seed, s, cx, cy);
            if !housewalk::fits(s, &slot.plan) {
                continue;
            }
            while !slot.ready() {
                slot.furnish_next(&g.world.seed, s);
            }
            let walk = HouseWalk::new(&ctx, s, &slot.plan, s.base, true, &Doors::none());
            let n = had.len();
            had.push(key);
            let top = s.top() - s.base;
            for (what, out) in [("front", 1.0), ("back", -1.0)] {
                if let Some((a, f)) = outside(s, &all, out) {
                    let (x, y) = housewalk::to_world(s, a, f);
                    let face = if out > 0.0 { s.front_b } else { s.front_b - s.d };
                    view(s, &format!("h{}-{}", n, what), (a, f, ctx.ground(x, y).max(s.base - 30.0) + EYE + 12.0), (s.shift, face, s.base + top * 0.50));
                }
            }
            if s.civic == worldgen::civic::WAREHOUSE {
                // its gallery, which is no storey of the plan: the windows at its end and in both long walls
                let (x, y, z) = (s.shift - s.w * 0.5, s.front_b - s.d, s.base + housewalk::GROUND_UP + worldlib::portside::GALLERY + EYE);
                view(s, &format!("h{}-gallery-front", n), (x + 665.0, y + 200.0, z), (x + 735.0, y + s.d, z - 40.0));
                view(s, &format!("h{}-gallery-back", n), (x + 665.0, y + 330.0, z), (x + 760.0, y, z - 40.0));
            }
            for k in 0..slot.plan.floors.len() {
                if k >= 3 && k + 1 < slot.plan.floors.len() {
                    continue; // (of a tower: its foot and its top)
                }
                for r in 0..slot.plan.floors[k].rooms.len() {
                    let plan = &slot.plan;
                    let name = format!("h{}-{}{}{}", n, k, room_name(plan.floors[k].rooms[r].kind), r);
                    let mut cells = 0.0;
                    for b in plan.floors[k].rooms[r].rects.iter() {
                        cells += (b[2] - b[0]) * (b[3] - b[1]);
                    }
                    println!("# {} {:.0} m2", name, cells * s.w / plan.cw as f64 * s.d / plan.ch as f64 * 0.0009);
                    room(&walk, &slot, k, r, &name);
                }
            }
        }
    }
}
