// stairview - where the stairs of the island are, and from where to look at them (docs/design/stairs.md). No pictures: it prints lines for
// tools/shot.sh, in the world worldvk draws by itself.
//   stairview                one building of every kind that has a stair: NAME X Y ALT HEADING PITCH, each flight's foot, head and side;
//                            the warehouse's gallery, and two homes' door steps
//   stairview KIND [N]       the first N (default 6) buildings of that kind (its number, worldgen's civic.rs; 0: homes), whichever finish they have
// tools/stair-sheet.sh takes the pictures.

use fang::math::atan2;
use worldgen::civic::WAREHOUSE;
use worldgen::terrain::{Cache, Ctx};
use worldlib::doors::Doors;
use worldlib::farbuildings::lots_of;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk, PlanSlot};
use worldlib::portside::flight;
use worldlib::sites::CONTROL;
use worldlib::town::HouseSpec;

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

// Its flights: up from before the foot, down from beyond the head, and from the side that has more room.
fn views(h: &HouseWalk, name: &str, all: bool) {
    let s = &h.spec;
    for n in 0..h.stairs.len() {
        let q = h.stairs[n];
        if n > 0 && !all && n + 1 != h.stairs.len() {
            continue;
        }
        let (z0, z1) = (h.floor_z(q.floor), h.floor_z(q.floor + 1));
        let mid = ((q.b.a0 + q.b.a1) * 0.5, (q.b.f0 + q.b.f1) * 0.5, (z0 + z1) * 0.5);
        // out from the stair towards `p`, as far as there is no wall
        let inside = |from: (f64, f64), p: (f64, f64), k: usize| {
            let (a0, a1, f0, f1) = h.foot(k);
            let mut best = from;
            for t in 1..41 {
                let at = |t: i32| (from.0 + (p.0 - from.0) * (t as f64) / 40.0, from.1 + (p.1 - from.1) * (t as f64) / 40.0);
                let (c, d) = (at(t), at(t + 4));
                if d.0 < a0 + 14.0 || d.0 > a1 - 14.0 || d.1 < f0 + 14.0 || d.1 > f1 - 14.0 || h.wall_at(k, d.0, d.1) {
                    break;
                }
                best = c;
            }
            best
        };
        let ends = (q.ends(5.0), q.ends(110.0));
        let p = inside((ends.0).0, (ends.1).0, q.floor);
        view(s, &format!("{}-{}-up", name, q.floor), (p.0, p.1, z0 + 58.0), (mid.0, mid.1, z0 + 48.0));
        let p = inside((ends.0).1, (ends.1).1, q.floor + 1);
        view(s, &format!("{}-{}-down", name, q.floor), (p.0, p.1, z1 + 60.0), (mid.0, mid.1, z1 - 42.0));
        let (wide, long) = if q.up == 1 || q.up == 3 { ((0.0, 1.0), (1.0, 0.0)) } else { ((1.0, 0.0), (0.0, 1.0)) };
        let mut best = (0.0, (mid.0, mid.1));
        for side in [-1.0, 1.0] {
            for back in [-1.0, 1.0] {
                let half = (q.b.a1 - q.b.a0) * 0.5 * wide.0 + (q.b.f1 - q.b.f0) * 0.5 * wide.1;
                let at = |far: f64, on: f64| (mid.0 + wide.0 * (half + far) * side + long.0 * on * back, mid.1 + wide.1 * (half + far) * side + long.1 * on * back);
                let c = inside(at(-2.0, 60.0), at(190.0, 110.0), q.floor);
                let far = (c.0 - mid.0).abs() * wide.0 + (c.1 - mid.1).abs() * wide.1 - half;
                if far > best.0 {
                    best = (far, c);
                }
            }
        }
        if best.0 > 30.0 {
            view(s, &format!("{}-{}-side", name, q.floor), ((best.1).0, (best.1).1, z0 + 62.0), (mid.0, mid.1, z0 + 46.0));
        }
    }
}

// The steps before its front door, where there are at least `least`, from the street and from beside them.
fn door(h: &HouseWalk, name: &str, least: usize) -> bool {
    for d in h.steps.iter() {
        if d.n < least || d.side != 1 {
            continue;
        }
        let z = h.floor_z(0);
        let f = d.face + d.end();
        view(&h.spec, &format!("{}-door", name), (d.mid + 120.0, f + 130.0, z + 40.0), (d.mid, d.face + 40.0, z));
        return true;
    }
    false
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.world.set_rich(true);
    g.enable_survival();
    let (only, want) = if args.len() > 1 {
        (args[1].parse::<u8>().ok(), if args.len() > 2 { args[2].parse::<usize>().unwrap_or(6) } else { 6 })
    } else {
        (None, 1)
    };
    let mut places: Vec<(f64, f64)> = Vec::new();
    if let Some(r) = g.world.cache.roads.as_ref() {
        places.extend(r.lots.iter().map(|l| (l.x, l.y)));
        places.extend(r.sites.iter().flat_map(|t| {
            let mut l = Vec::new();
            t.2.buildings(&mut l);
            l.iter().map(|q| (q.x, q.y)).collect::<Vec<(f64, f64)>>()
        }));
        for f in r.fields.iter() {
            for u in -5..6 {
                for v in -5..6 {
                    places.push((f.cx + (u as f64) * 1000.0, f.cy + (v as f64) * 1000.0));
                }
            }
        }
    }
    let mut had: Vec<(u8, usize)> = Vec::new();
    let mut seen: Vec<(i32, i32)> = Vec::new();
    let mut cache = Cache::new();
    std::mem::swap(&mut cache, &mut g.world.cache);
    for (x, y) in places {
        let (cx, cy) = ((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
        if seen.contains(&(cx, cy)) || seen.len() > 6000 {
            continue;
        }
        seen.push((cx, cy));
        let ctx = Ctx::new(&g.world.seed, &mut cache, cx, cy);
        let mut list = Vec::new();
        lots_of(&ctx, cx, cy, &mut list);
        for s in list.iter() {
            let steep = s.civic == 0 && only.is_none() && had.iter().filter(|h| h.0 == 201).count() < 2;
            let gallery = s.civic == WAREHOUSE && only.is_none() && !had.contains(&(201 + 1, 0));
            if steep || gallery {
                let slot = PlanSlot::new(&g.world.seed, s, cx, cy);
                if housewalk::fits(s, &slot.plan) {
                    let walk = HouseWalk::new(&ctx, s, &slot.plan, s.base, true, &Doors::none());
                    let n = had.iter().filter(|h| h.0 == 201).count();
                    if steep && door(&walk, &format!("k0n{}", n), if n == 0 { 2 } else { 4 }) {
                        had.push((201, n));
                    }
                    if gallery {
                        had.push((202, 0));
                        let q = flight(s);
                        view(s, "k51-0-side", (q.b.a0 - 60.0, q.b.f1 + 190.0, q.b.z0 + 62.0), ((q.b.a0 + q.b.a1) * 0.5, q.b.f1, q.b.z0 + 46.0));
                        view(s, "k51-0-up", (q.b.a0 - 110.0, q.b.f1, q.b.z0 + 58.0), (q.b.a1, q.b.f0 + 20.0, q.b.z0 + 50.0));
                    }
                }
            }
            if s.storeys < 2 || only.is_some() && only != Some(s.civic) {
                continue;
            }
            // (homes of two and of three storeys are two kinds here)
            let key = if s.civic == 0 && s.storeys > 2 { 200 } else { s.civic };
            let count = had.iter().filter(|h| h.0 == key).count();
            if count >= want {
                continue;
            }
            let slot = PlanSlot::new(&g.world.seed, s, cx, cy);
            if !housewalk::fits(s, &slot.plan) {
                continue;
            }
            let walk = HouseWalk::new(&ctx, s, &slot.plan, s.base, true, &Doors::none());
            if s.civic == CONTROL {
                // (its front door and the steps before it are drawn by hand: sites::control_front)
                let f = s.front_b;
                view(s, &format!("k{}n{}-entrance", key, count), (150.0, f + 190.0, walk.floor_z(0) + 50.0), (0.0, f + 20.0, walk.floor_z(0) + 8.0));
            }
            if walk.stairs.len() == 0 {
                continue;
            }
            had.push((key, count));
            views(&walk, &format!("k{}s{}n{}", s.civic, s.storeys, count), false);
        }
    }
}
