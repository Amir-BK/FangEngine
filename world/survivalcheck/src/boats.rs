// boats - the boats (docs/design/water.md, "Boats"): where they lie on three seeds, a trip to an islet and across a lake by the
// rules, running aground and getting off, getting out, and nothing of it with the switch off.

use fang::host::{KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_UP};
use worldgen::island;
use worldlib::boatmodel::{self, boat_mesh, hull, MOTOR, ROW};
use worldlib::boats::{self, grounding, hull_point, level_at, survey, Boat, Boats, AT_FERRY, AT_ISLET, AT_LAKE, AT_QUAY, AT_START, AT_VILLAGE};
use worldlib::carbody;
use worldlib::game::{Game, SEEDS};
use worldlib::obstacle::{Obstacle, KIND_BOAT, KIND_BOX};

use crate::harness::{frame, input, Check, DT};

const PI: f64 = 3.141592653589793;

fn game() -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(island::DEFAULT_RADIUS);
    g.set_sea(true);
    g.set_roads(true); // as the scripts start it
    g.enable_survival();
    g
}

fn chunk(v: f64) -> i32 {
    (v / 1000.0).floor() as i32
}

fn load(g: &mut Game, x: f64, y: f64) {
    g.world.stream(chunk(x), chunk(y), 1, 0);
}

fn over(g: &Game, b: &Boat, lx: f64, ly: f64) -> f64 {
    let p = hull_point(b.x, b.y, b.angle, lx, ly);
    g.world.water_over(p.0, p.1)
}

fn far(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((ax - bx) * (ax - bx) + (ay - by) * (ay - by)).sqrt()
}

// How high the nose of a boat stands: over what one stands on is negative.
fn draughts(kind: u8) -> f64 {
    hull(kind).draught as f64
}

// Is every boat that was settled afloat at the stern, on the sand at the bow, off the roads and clear of what stands?
fn all_lie_well(c: &mut Check, g: &mut Game, fleet: &Boats) {
    // (the ferry and what is made fast at a pier do not lie on the sand: ferry.rs)
    let all: Vec<(usize, Boat)> = fleet.berthed().into_iter().filter(|a| fleet.berths[a.0].what != AT_FERRY && fleet.berths[a.0].what != AT_QUAY).collect();
    let (mut afloat, mut aground, mut free, mut off_road, mut floor_dry) = (0, 0, 0, 0, 0);
    let mut scratch: Vec<Obstacle> = Vec::new();
    for i in 0..all.len() {
        let b = all[i].1;
        load(g, b.x, b.y);
        let h = hull(b.kind);
        let stern = over(g, &b, h.stern as f64 + 4.0, 0.0);
        let p = hull_point(b.x, b.y, b.angle, h.bow as f64 * 0.6, 0.0);
        // how far the sand under the fore part is below the water the boat floats in
        let bow = level_at(&g.world, b.kind, b.x, b.y, b.angle) - g.world.footing(p.0, p.1);
        if stern >= draughts(b.kind) - 1.0 {
            afloat += 1;
        }
        if bow <= draughts(b.kind) + 1.0 && bow > -16.0 {
            aground += 1;
        }
        let mut road = false;
        let mut house = false;
        for k in 0..5 {
            let p = hull_point(b.x, b.y, b.angle, h.stern as f64 + boats::length(b.kind) * (k as f64) / 4.0, 0.0);
            road = road || g.world.base(p.0, p.1).1 > 0.5;
            g.world.obstacles_near(p.0, p.1, 4.0, &mut scratch);
            for o in scratch.iter() {
                let mut x = p.0;
                let mut y = p.1;
                house = house || (o.kind != KIND_BOAT && o.top > g.world.water(p.0, p.1) && o.push_out(&mut x, &mut y, 4.0));
                house = house || (o.kind == KIND_BOX && o.house && o.push_out(&mut x, &mut y, 20.0));
            }
        }
        if !road {
            off_road += 1;
        }
        if !house {
            free += 1;
        }
        // the floor stands over the still water at both ends, however the boat lies
        let aft = b.pose.z + (h.stern as f64) * b.pose.pitch + h.floor as f64 - level_at(&g.world, b.kind, b.x, b.y, b.angle);
        if aft > 2.0 {
            floor_dry += 1;
        }
    }
    let n = all.len();
    c.line(n > 0 && afloat == n, &format!("  {} of {} afloat at the stern", afloat, n));
    c.line(aground == n, &format!("  {} of {} with the bow on the sand", aground, n));
    c.line(off_road == n && free == n, &format!("  {} off the roads, {} clear of houses, trees and rocks", off_road, free));
    c.line(floor_dry == n, &format!("  {} with the floor over the water", floor_dry));
}

fn placement(c: &mut Check, g: &mut Game, idx: usize) -> Boats {
    g.world.set_seed(SEEDS[idx], idx);
    let start = g.start_place();
    let mut fleet = Boats::new();
    fleet.set_start(start);
    fleet.settle_all(&mut g.world);
    let all: Vec<(usize, Boat)> = fleet.berthed().into_iter().filter(|a| fleet.berths[a.0].what != AT_FERRY && fleet.berths[a.0].what != AT_QUAY).collect();
    let mut count = [0usize; 5];
    let mut motor = 0;
    for i in 0..all.len() {
        let b = &fleet.berths[all[i].0];
        count[b.what as usize] += 1;
        if all[i].1.kind == MOTOR {
            motor += 1;
        }
    }
    let mut lakes = 0;
    let mut islets = 0;
    let mut beaches = 0;
    let mut manned = 0;
    for b in 0..fleet.berths.len() {
        if fleet.berths[b].what == AT_LAKE {
            lakes += 1;
        }
    }
    for i in 0..island::ISLETS {
        let e = island::islet(g.world.seed.sh, g.world.seed.island, i);
        if e.kind == island::ISLET_NONE {
            continue;
        }
        islets += 1;
        // it has a beach if its shore is free of cliffs somewhere
        let mut beach = false;
        for k in 0..72 {
            let a = 2.0 * PI * (k as f64) / 72.0;
            let (ux, uy) = (worldgen::organic_rng::js_cos(a), worldgen::organic_rng::js_sin(a));
            let mut r = e.r * 1.3;
            while r > 0.0 && island::coast_dist(&g.world.seed, e.x + ux * r, e.y + uy * r) < 0.0 {
                r -= 100.0;
            }
            beach = beach || (r > 0.0 && island::cliff_share(&g.world.seed, e.x + ux * r, e.y + uy * r) == 0.0);
        }
        if beach {
            beaches += 1;
            let mut here = 0;
            for k in 0..all.len() {
                let b = &fleet.berths[all[k].0];
                if b.what == AT_ISLET && b.of == i as u32 {
                    here += 1;
                }
            }
            if here >= 1 && here <= 2 {
                manned += 1;
            }
        }
    }
    // the sandy coast nearest the start, looked for here on its own
    let mut near = 1.0e30;
    let (mut nx, mut ny) = (0.0, 0.0);
    for k in 0..1440 {
        let a = 2.0 * PI * (k as f64) / 1440.0;
        let (ux, uy) = (worldgen::organic_rng::js_cos(a), worldgen::organic_rng::js_sin(a));
        let r = island::shore_on_ray(&g.world.seed, ux, uy);
        let d = far(ux * r, uy * r, start.0, start.1);
        if d < near && island::cliff_share(&g.world.seed, ux * r, uy * r) == 0.0 {
            near = d;
            nx = ux * r;
            ny = uy * r;
        }
    }
    let mut by_start = 1.0e30f64;
    for i in 0..all.len() {
        by_start = by_start.min(far(all[i].1.x, all[i].1.y, nx, ny));
    }
    println!("      seed {:<13} coast {:>3}  villages {:>3}  start {}  lakes {:>2} of {:>2}  islets {}  motor {:>3}  all {:>3}", SEEDS[idx], count[0], count[AT_VILLAGE as usize], count[AT_START as usize], count[AT_LAKE as usize], lakes, count[AT_ISLET as usize], motor, all.len());
    c.line(count[0] + count[AT_VILLAGE as usize] >= 30 && motor > 2, &format!("boats along the coast of {}", SEEDS[idx]));
    c.line(manned == beaches, &format!("  one or two on each of the {} islets with a beach ({} islets)", beaches, islets));
    c.line(count[AT_LAKE as usize] * 2 >= lakes, &format!("  {} of the {} lakes chosen have one", count[AT_LAKE as usize], lakes));
    c.line(by_start < 8333.0, &format!("  one lies {:.0} from the coast's nearest point to the start ({:.0} from it)", by_start, near));
    all_lie_well(c, g, &fleet);
    // the answer does not depend on who asks first
    let again = survey(&g.world, start);
    c.line(again.len() == fleet.berths.len(), "  the survey is the same a second time");
    fleet
}

// Every boat that lies at a berth can be backed off the shore.
fn all_back_off(c: &mut Check, g: &mut Game, fleet: &mut Boats) {
    let mut n = 0;
    let mut off = 0;
    let total = fleet.group_count();
    for i in 0..total {
        let b = fleet.berthed()[i].1;
        load(g, b.x, b.y);
        fleet.board(&mut g.world, i, 0.0, (b.x, b.y, 200.0));
        let mut done = false;
        let mut t = 0.0;
        for f in 0..900 {
            fleet.step(&mut g.world, &input(KEY_DOWN, 0), 0.0, t);
            t += DT as f64;
            if f % 30 == 29 {
                if let Some(d) = &fleet.driven {
                    if far(d.state.x, d.state.y, b.x, b.y) > 120.0 && grounding(&g.world, d.kind, d.state.x, d.state.y, d.state.angle) == 0.0 {
                        done = true;
                    }
                }
            }
            if done {
                break;
            }
        }
        n += 1;
        if done {
            off += 1;
        } else {
            println!("      the one at {:.0},{:.0} stays on the shore", b.x, b.y);
        }
        fleet.abandon(&mut g.world);
    }
    c.line(off == n, &format!("{} of {} boats of the berths back off the shore and float", off, n));
}

// Steers for (tx, ty) until within `near` of it: the frames it took, the longest time without getting nearer, and whether it got there.
fn voyage(g: &mut Game, fleet: &mut Boats, tx: f64, ty: f64, near: f64, limit: usize) -> (usize, f64, bool) {
    let mut t = 0.0;
    let mut best = 1.0e30;
    let mut since = 0.0;
    let mut longest = 0.0f64;
    for f in 0..limit {
        let (x, y, a, rate) = match &fleet.driven {
            Some(d) => (d.state.x, d.state.y, d.state.angle, d.state.rate),
            None => return (f, longest, false),
        };
        let d = far(x, y, tx, ty);
        if d < near {
            return (f, longest, true);
        }
        if d < best - 25.0 {
            best = d;
            since = 0.0;
        }
        since += DT as f64;
        longest = longest.max(since);
        let want = worldgen::organic_rng::js_atan2(ty - y, tx - x);
        let mut turn = want - a;
        while turn > PI {
            turn -= 2.0 * PI;
        }
        while turn < -PI {
            turn += 2.0 * PI;
        }
        let mut keys = KEY_UP;
        if turn - rate * 0.5 < -0.06 {
            keys |= KEY_LEFT;
        }
        if turn - rate * 0.5 > 0.06 {
            keys |= KEY_RIGHT;
        }
        fleet.step(&mut g.world, &input(keys, 0), 0.0, t);
        t += DT as f64;
    }
    (limit, longest, false)
}

// From a boat on the main island's shore to the nearest islet and on to a boat there.
fn to_the_islet(c: &mut Check, g: &mut Game, fleet: &mut Boats) {
    let mut best = 1.0e30;
    let mut to: Option<island::Islet> = None;
    for i in 0..island::ISLETS {
        let e = island::islet(g.world.seed.sh, g.world.seed.island, i);
        if e.kind == island::ISLET_NONE {
            continue;
        }
        let r = island::shore_on_ray(&g.world.seed, e.x / far(e.x, e.y, 0.0, 0.0), e.y / far(e.x, e.y, 0.0, 0.0));
        let d = far(e.x, e.y, 0.0, 0.0) - r - e.r;
        if d < best {
            best = d;
            to = Some(e);
        }
    }
    let e = match to {
        Some(e) => e,
        None => return c.line(false, "there is an islet to go to"),
    };
    let l = far(e.x, e.y, 0.0, 0.0);
    let (ux, uy) = (e.x / l, e.y / l);
    let shore = island::shore_on_ray(&g.world.seed, ux, uy);
    let (sx, sy) = (ux * (shore + 700.0), uy * (shore + 700.0));
    load(g, sx, sy);
    fleet.put_driven(&g.world, sx, sy, worldgen::organic_rng::js_atan2(uy, ux), MOTOR, 0);
    // as far as where its bottom comes up
    let mut out = e.r * 1.3;
    while island::coast_dist(&g.world.seed, e.x - ux * out, e.y - uy * out) < -300.0 {
        out -= 100.0;
    }
    let got = voyage(g, fleet, e.x - ux * out, e.y - uy * out, 250.0, 40000);
    c.line(got.2 && got.1 < 6.0, &format!("a motor boat crosses {:.0} to the nearest islet in {:.0} s, never {:.1} s without getting on", best, got.0 as f64 * DT as f64, got.1.max(0.1)));
}

fn speeds(c: &mut Check, g: &mut Game, fleet: &mut Boats) {
    let x = island::shore_on_ray(&g.world.seed, 1.0, 0.0) + 9000.0;
    for k in 0..2 {
        let kind = if k == 0 { ROW } else { MOTOR };
        load(g, x, 0.0);
        fleet.put_driven(&g.world, x, 0.0, 0.0, kind, 0);
        let mut t = 0.0;
        let mut speed = 0.0;
        let (mut low, mut high) = (1.0e9f64, 0.0f64);
        let mut loud = 0.0;
        for f in 0..900 {
            fleet.step(&mut g.world, &input(KEY_UP, 0), 0.0, t);
            t += DT as f64;
            if let Some(d) = &fleet.driven {
                if f >= 600 {
                    speed += d.state.speed() / 300.0;
                    low = low.min(d.state.speed());
                    high = high.max(d.state.speed());
                }
            }
            loud = fleet.noise();
        }
        let from = fleet.driven.map(|d| (d.state.x, d.state.y)).unwrap_or((0.0, 0.0));
        let mut coast = 0;
        while coast < 3000 && fleet.driven.map(|d| d.state.speed()).unwrap_or(0.0) > 1.0 {
            fleet.step(&mut g.world, &input(0, 0), 0.0, t);
            t += DT as f64;
            coast += 1;
        }
        let at = fleet.driven.map(|d| (d.state.x, d.state.y, d.state.angle)).unwrap_or((0.0, 0.0, 0.0));
        let ran = far(from.0, from.1, at.0, at.1);
        // no way on, no turning
        for _f in 0..60 {
            fleet.step(&mut g.world, &input(KEY_LEFT, 0), 0.0, t);
        }
        let turned = fleet.driven.map(|d| d.state.angle - at.2).unwrap_or(9.0);
        for _f in 0..600 {
            fleet.step(&mut g.world, &input(KEY_DOWN, 0), 0.0, t);
        }
        let astern = fleet.driven.map(|d| d.state.ahead()).unwrap_or(0.0);
        let name = if k == 0 { "rowing" } else { "motor" };
        let right = if k == 0 { speed > 50.0 && speed < 70.0 && high - low > 10.0 && loud < 0.1 } else { speed > 310.0 && speed < 345.0 && loud > 0.9 };
        c.line(right, &format!("the {} boat makes {:.0} a second ({:.0} to {:.0}), as loud as {:.2}", name, speed, low, high, loud));
        c.line(coast > 90 && coast < 1200 && turned.abs() < 0.02 && astern < -15.0 && astern > -200.0, &format!("  coasts {:.0} to rest in {:.1} s, does not turn at rest, goes {:.0} astern", ran, coast as f64 * DT as f64, -astern));
    }
    // the edge of the sea
    let edge = island::sea_end(&g.world.seed, 0.0, 0.0);
    let x = -edge - 4000.0;
    load(g, x, 0.0);
    fleet.put_driven(&g.world, x, 0.0, 0.0, MOTOR, 0);
    let mut t = 0.0;
    let mut most = -1.0e9f64;
    for _f in 0..2400 {
        fleet.step(&mut g.world, &input(KEY_UP, 0), 0.0, t);
        t += DT as f64;
        if let Some(d) = &fleet.driven {
            most = most.max(island::sea_end(&g.world.seed, d.state.x, d.state.y));
        }
    }
    c.line(most < 500.0 && most > -3000.0, &format!("at the edge of the sea she is turned back ({:.0} past it at most)", most.max(0.0)));
}

// Full ahead into the beach at ten places, then off again.
fn aground(c: &mut Check, g: &mut Game, fleet: &mut Boats) {
    let mut places = 0;
    let mut stopped = 0;
    let mut off = 0;
    let mut a: f64 = 0.1;
    let mut tries = 0;
    while places < 10 && tries < 80 {
        tries += 1;
        let (ux, uy) = (worldgen::organic_rng::js_cos(a), worldgen::organic_rng::js_sin(a));
        a += 2.39996;
        let shore = island::shore_on_ray(&g.world.seed, ux, uy);
        if island::cliff_share(&g.world.seed, ux * shore, uy * shore) > 0.0 {
            continue;
        }
        let n = island::inland(&g.world.seed, ux * shore, uy * shore);
        let (x, y) = (ux * shore - n.0 * 900.0, uy * shore - n.1 * 900.0);
        load(g, x, y);
        let kind = if places % 2 == 0 { ROW } else { MOTOR };
        if grounding(&g.world, kind, x, y, worldgen::organic_rng::js_atan2(n.1, n.0)) > 0.0 {
            continue;
        }
        fleet.put_driven(&g.world, x, y, worldgen::organic_rng::js_atan2(n.1, n.0), kind, 0);
        places += 1;
        let mut t = 0.0;
        for _f in 0..1500 {
            fleet.step(&mut g.world, &input(KEY_UP, 0), 0.0, t);
            t += DT as f64;
        }
        let (bx, by) = match &fleet.driven {
            Some(d) => (d.state.x, d.state.y),
            None => (0.0, 0.0),
        };
        let h = hull(kind);
        if let Some(d) = &fleet.driven {
            let p = hull_point(d.state.x, d.state.y, d.state.angle, h.bow as f64 * 0.6, 0.0);
            // stopped near the shore and not up on the land
            if g.world.water_over(p.0, p.1) > -4.0 && g.world.water_over(d.state.x, d.state.y) > -2.0 && far(x, y, d.state.x, d.state.y) > 300.0 {
                stopped += 1;
            }
        }
        for _f in 0..900 {
            fleet.step(&mut g.world, &input(KEY_DOWN, 0), 0.0, t);
            t += DT as f64;
        }
        if let Some(d) = &fleet.driven {
            if grounding(&g.world, d.kind, d.state.x, d.state.y, d.state.angle) == 0.0 && far(bx, by, d.state.x, d.state.y) > 150.0 {
                off += 1;
            }
        }
    }
    c.line(places == 10 && stopped == 10, &format!("full ahead into the beach at {} places: {} stop at the shore", places, stopped));
    c.line(off == places, &format!("  and {} back off and float", off));
}

fn across_a_lake(c: &mut Check, g: &mut Game, fleet: &mut Boats) {
    // the lake boat with the longest straight water before it
    let all = fleet.berthed();
    let mut best = 0.0;
    let mut pick: Option<(usize, f64, f64, f64, f64)> = None;
    for i in 0..all.len() {
        if fleet.berths[all[i].0].what != AT_LAKE {
            continue;
        }
        let b = all[i].1;
        load(g, b.x, b.y);
        let (sx, sy) = hull_point(b.x, b.y, b.angle, -260.0, 0.0);
        for k in 0..32 {
            let a = 2.0 * PI * (k as f64) / 32.0;
            let (ux, uy) = (worldgen::organic_rng::js_cos(a), worldgen::organic_rng::js_sin(a));
            let mut d = 0.0;
            while d < 9000.0 {
                let (x, y) = (sx + ux * (d + 100.0), sy + uy * (d + 100.0));
                load(g, x, y);
                let mut wide = true;
                for s in -1..2 {
                    wide = wide && g.world.water_over(x - uy * 90.0 * s as f64, y + ux * 90.0 * s as f64) > 16.0;
                }
                if !wide {
                    break;
                }
                d += 100.0;
            }
            if d > best {
                best = d;
                pick = Some((i, sx, sy, sx + ux * d, sy + uy * d));
            }
        }
    }
    let p = match pick {
        Some(p) => p,
        None => return c.line(false, "there is a lake with a boat"),
    };
    let b = all[p.0].1;
    load(g, b.x, b.y);
    fleet.board(&mut g.world, p.0, 0.0, (b.x, b.y, 200.0));
    let mut t = 0.0;
    for _f in 0..2400 {
        fleet.step(&mut g.world, &input(KEY_DOWN, 0), 0.0, t);
        t += DT as f64;
        if fleet.driven.map(|d| far(d.state.x, d.state.y, b.x, b.y)).unwrap_or(0.0) > 250.0 {
            break;
        }
    }
    let got = voyage(g, fleet, p.3, p.4, 200.0, 20000);
    c.line(got.2 && got.1 < 12.0, &format!("a rowing boat backs off and crosses {:.0} of a lake in {:.0} s", far(p.1, p.2, p.3, p.4), got.0 as f64 * DT as f64));
    fleet.abandon(&mut g.world);
}

fn getting_out(c: &mut Check, g: &mut Game, fleet: &mut Boats) {
    // at the shore: a boat drawn up
    let all = fleet.berthed();
    let mut shore = 0;
    let mut tried = 0;
    let mut taken = 0;
    let mut i = 0;
    while i < all.len() && tried < 12 {
        let b = all[i].1;
        load(g, b.x, b.y);
        let h = hull(b.kind);
        let beside = hull_point(b.x, b.y, b.angle, h.bow as f64 + 30.0, 0.0);
        if let Some(r) = fleet.in_reach(beside.0, beside.1) {
            tried += 1;
            fleet.board(&mut g.world, r.1, 0.0, (b.x, b.y, 200.0));
            if let Some(p) = fleet.leave(&mut g.world) {
                if g.world.water_over(p.0, p.1) <= 40.0 && far(p.0, p.1, b.x, b.y) < 320.0 {
                    shore += 1;
                }
                // and into it again from where one stands
                if let Some(r) = fleet.in_reach(p.0, p.1) {
                    fleet.board(&mut g.world, r.1, 0.0, (b.x, b.y, 200.0));
                    if fleet.driving() {
                        taken += 1;
                    }
                    fleet.abandon(&mut g.world);
                }
            }
        }
        i += 5;
    }
    c.line(tried >= 8 && shore == tried, &format!("out at the shore {} times of {}: on ground one can stand on", shore, tried));
    c.line(taken * 4 >= tried * 3, &format!("  and {} of those are in reach to get into again", taken));
    // at sea
    let x = island::shore_on_ray(&g.world.seed, 1.0, 0.0) + 9000.0;
    load(g, x, 0.0);
    fleet.put_driven(&g.world, x, 0.0, 1.0, MOTOR, 2);
    let p = fleet.leave(&mut g.world);
    let ok = match p {
        Some(p) => g.world.water_over(p.0, p.1) > 40.0 && far(p.0, p.1, x, 0.0) < 120.0 && fleet.in_reach(p.0, p.1).is_some(),
        None => false,
    };
    c.line(ok, "out at sea: into the water beside the boat, which is in reach again");
    weapon_away(c);
    // under way one stays in
    fleet.put_driven(&g.world, x, 600.0, 0.0, MOTOR, 1);
    let mut t = 0.0;
    for _f in 0..300 {
        fleet.step(&mut g.world, &input(KEY_UP, 0), 0.0, t);
        t += DT as f64;
    }
    let mut wake = Vec::new();
    fleet.wake_line(0.0, 0.0, &mut wake);
    c.line(fleet.leave(&mut g.world).is_none() && wake.len() > 5, "not at speed; the wake follows");
    // a boat in the way stops another
    load(g, x, 0.0);
    fleet.stream(&mut g.world, chunk(x), 0);
    fleet.put_driven(&g.world, x - 700.0, 0.0, 0.0, ROW, 0);
    for _f in 0..1200 {
        fleet.step(&mut g.world, &input(KEY_UP, 0), 0.0, t);
        t += DT as f64;
    }
    let short = fleet.driven.map(|d| x - d.state.x).unwrap_or(0.0);
    c.line(short > 60.0 && short < 400.0, &format!("a boat that lies there stops one rowed into it, {:.0} short of its middle", short));
    fleet.abandon(&mut g.world);
}

fn sizes(c: &mut Check) {
    let row = boat_mesh(ROW, 0, false).triangle_count();
    let motor = boat_mesh(MOTOR, 0, false).triangle_count();
    let row_far = boat_mesh(ROW, 0, true).triangle_count();
    let motor_far = boat_mesh(MOTOR, 0, true).triangle_count();
    let car = carbody::car_mesh(carbody::BODY_SEDAN, 0, false).triangle_count();
    let car_far = carbody::car_mesh(carbody::BODY_SEDAN, 0, true).triangle_count();
    c.line(row < car * 3 / 2 && motor < car * 3 / 2 && row_far < car_far * 3 / 2 && motor_far < car_far * 3 / 2, &format!("triangles: rowing {} ({} far), motor {} ({}), a sedan {} ({})", row, row_far, motor, motor_far, car, car_far));
    c.line(boatmodel::PAINTS == 4, "four paints each");
}

// Who gets into a boat puts away what the hand holds.
fn weapon_away(c: &mut Check) {
    let mut g = game();
    if !g.teleport_boat() {
        return c.line(false, "there is a boat to go to");
    }
    if let Some(s) = g.survival.as_mut() {
        s.director.on = false;
        s.bag.clear();
        s.command("give", "bat 1");
    }
    for _n in 0..30 {
        frame(&mut g, &input(0, 0));
    }
    // (no skeleton here, so nothing is in the picture's hand: the swing under way tells)
    frame(&mut g, &input(0, fang::host::BUTTON_LEFT));
    let swings = g.survival.as_ref().map(|s| s.fight.coming > 0.0).unwrap_or(false);
    frame(&mut g, &input(fang::host::KEY_F, 0));
    frame(&mut g, &input(0, 0));
    let away = g.survival.as_ref().map(|s| s.fight.coming == 0.0 && s.fight.held.is_none()).unwrap_or(false);
    c.line(swings && g.boating() && away, "a swing under way ends when one gets into a boat");
}

pub fn run(c: &mut Check) {
    sizes(c);
    let mut g = game();
    g.set_sea(false);
    let mut none = Boats::new();
    none.settle_all(&mut g.world);
    none.stream(&mut g.world, 0, 0);
    c.line(none.berths.len() == 0 && none.group_count() == 0 && none.in_reach(0.0, 0.0).is_none(), "switch off: no boats anywhere");
    g.set_sea(true);
    for idx in 1..3 {
        placement(c, &mut g, idx);
    }
    let mut fleet = placement(c, &mut g, 0);
    getting_out(c, &mut g, &mut fleet);
    let mut fleet = placement_quiet(&mut g);
    all_back_off(c, &mut g, &mut fleet);
    speeds(c, &mut g, &mut fleet);
    aground(c, &mut g, &mut fleet);
    let mut fleet = placement_quiet(&mut g);
    across_a_lake(c, &mut g, &mut fleet);
    to_the_islet(c, &mut g, &mut fleet);
}

fn placement_quiet(g: &mut Game) -> Boats {
    let mut fleet = Boats::new();
    fleet.set_start(g.start_place());
    fleet.settle_all(&mut g.world);
    fleet
}
