// lens - the camera behind the player keeps out of walls, doors, ceilings and tall furniture, wherever one can stand in and round the
// houses near the start (Boom::update; housewalk.rs, HouseWalk::enter). The picture is cut open when a surface is nearer to the camera
// than the corners of its near plane.

use fang::math::{atan2, cos, sin, PI};
use worldlib::character::{Boom, LEVEL_TILT};
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::housewalk::{to_local, to_world, Block, HouseWalk};

use crate::harness::{frame, input, new_game, set_all_doors, survival, survival_mut, Check};

pub const BODY: f64 = 12.0;
const GRID: f64 = 28.0; // game units between the places tried
const NEAR: f64 = 5.0; // the near plane's distance, and half its width and height at 16 to 9
const WIDE: f64 = 5.2;
const HIGH: f64 = 2.9;

// How far a point is from a box, 0 in it.
pub fn gap(b: &Block, a: f64, f: f64, z: f64) -> f64 {
    let ea = a - a.max(b.a0).min(b.a1);
    let ef = f - f.max(b.f0).min(b.f1);
    let ez = z - z.max(b.z0).min(b.z1);
    (ea * ea + ef * ef + ez * ez).sqrt()
}

// The nearest thing of the house to a point: how far, and what.
pub fn nearest(h: &HouseWalk, a: f64, f: f64, z: f64) -> (f64, usize) {
    let mut best = (1.0e9, 0);
    let mut take = |b: &Block, what: usize| {
        let d = gap(b, a, f, z);
        if d < best.0 {
            best = (d, what);
        }
    };
    for b in h.solid.iter() { take(b, 0); }
    for b in h.floors.iter() { take(b, 1); }
    for b in h.cover.iter() { take(b, 2); }
    for b in h.trim.iter() { take(b, 5); }
    for n in 0..h.doors.len() {
        if let Some(b) = h.door_block(n) { take(&b, 3); }
    }
    for b in h.pieces.iter() { take(b, 4); }
    best
}

const WHAT: [&str; 6] = ["wall", "floor", "ceiling, porch or stair", "door", "furniture", "frame or sill"];

// Right beside a parked car, turning once round, level and looking up and down: whatever the car does to the camera on the way, it does not stay at
// the player's neck where a camera that comes fresh stands clear of it.
fn beside_cars(c: &mut Check) {
    let mut g = Game::with_options(6, true, true, false);
    g.enable_cars();
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    for _n in 0..120 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    let mut cars: Vec<Obstacle> = Vec::new();
    for slot in g.world.slots.iter() {
        for o in slot.obs.iter() {
            if o.kind == KIND_CAR && cars.len() < 10 {
                cars.push(*o);
            }
        }
    }
    let mut scratch: Vec<Obstacle> = Vec::new();
    let (mut places, mut looks, mut squeezed, mut longest) = (0, 0u32, 0u32, 0);
    for o in cars.iter() {
        for k in 0..4 {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let (along, across) = if k < 2 { (0.0, side * (o.hv + BODY + 2.0)) } else { (side * (o.hu + BODY + 2.0), 0.0) };
            let (x, y) = (o.x + o.ux * along - o.uy * across, o.y + o.uy * along + o.ux * across);
            // (can_stand asks for a step of room all round)
            let (mut fx, mut fy) = (x, y);
            let z = g.world.footing(x, y);
            if z < g.world.water(x, y) || g.world.collide_circle(&mut fx, &mut fy, BODY, z, &mut scratch) {
                continue;
            }
            places += 1;
            g.ch.place(x, y, 0.0);
            g.ch.z = g.world.footing(x, y);
            for tilt in [LEVEL_TILT, LEVEL_TILT - 0.26, 0.2] {
                let mut boom = Boom::new(0.0);
                boom.tilt = tilt;
                let mut streak = 0;
                for n in 0..480 {
                    boom.yaw = PI * 2.0 * (n as f32) / 480.0;
                    boom.update(&g.world, &g.ch, 0.0, false, 1.0 / 60.0, n == 0, &mut scratch);
                    let mut fresh = Boom::new(boom.yaw);
                    fresh.tilt = tilt;
                    fresh.update(&g.world, &g.ch, 0.0, false, 1.0 / 60.0, true, &mut scratch);
                    looks += 1;
                    streak = if boom.close && fresh.t > 0.5 { streak + 1 } else { 0 };
                    squeezed += (streak > 0) as u32;
                    longest = longest.max(streak);
                }
            }
        }
    }
    println!("lens: {} cars, {} places beside them, {} looks: {} with the camera at the neck for nothing, the longest {} frames", cars.len(), places, looks, squeezed, longest);
    c.line(cars.len() >= 5 && places >= 10 && longest <= 6, "beside a car the camera comes back from the player's neck");
}

// Between two doors, looking half at each: the one that is being beaten down is the one E and B are about.
fn struck_door(c: &mut Check) {
    let mut g = new_game();
    for _n in 0..240 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    set_all_doors(&mut g, false);
    let mut pairs = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let n = g.world.slots[i].open[k].doors.len();
            for m in 0..n {
                for o in (m + 1)..n {
                    let (p, q) = (DoorAt { slot: i, house: k, n: m }, DoorAt { slot: i, house: k, n: o });
                    let (a, b) = (g.world.door_place(p), g.world.door_place(q));
                    let d = ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt();
                    if d > 45.0 && d < 130.0 && (a.2 - b.2).abs() < 1.0 {
                        pairs.push((p, q, a, b));
                    }
                }
            }
        }
    }
    // the door E would work for somebody at (x, y) who looks at `to`, with blows on the one at `struck`
    let mut obs: Vec<Obstacle> = Vec::new();
    let door_for = |g: &mut Game, x: f64, y: f64, z: f64, to: (f64, f64), struck: Option<(f64, f64, f64)>| {
        let yaw = atan2((x - to.0) as f32, (y - to.1) as f32);
        g.ch.place(x, y, yaw);
        g.ch.z = z;
        g.boom = Boom::new(yaw);
        for _k in 0..2 {
            survival_mut(g).foes.list.clear();
            survival_mut(g).door_told = if struck.is_some() { 3.0 } else { 0.0 };
            survival_mut(g).door_at = struck.unwrap_or((0.0, 0.0, 0.0));
            frame(g, &input(0, 0));
        }
        survival(g).door.map(|u| u.at)
    };
    let (mut tried, mut right, mut before, mut kept) = (0, 0, 0, 0);
    for n in 0..pairs.len() {
        let (p, q, a, b) = pairs[n];
        let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        for k in 0..81 {
            let (mut x, mut y) = (mid.0 + ((k % 9) as f64 - 4.0) * 12.0, mid.1 + ((k / 9) as f64 - 4.0) * 12.0);
            g.world.push_houses(&mut x, &mut y, BODY, a.2);
            g.world.collide_circle(&mut x, &mut y, BODY, a.2, &mut obs);
            // a place from where one can work either
            if door_for(&mut g, x, y, a.2, (a.0, a.1), None) != Some(p) || door_for(&mut g, x, y, a.2, (b.0, b.1), None) != Some(q) {
                continue;
            }
            // looking between them
            let (da, db) = (((a.0 - x) * (a.0 - x) + (a.1 - y) * (a.1 - y)).sqrt().max(1.0), ((b.0 - x) * (b.0 - x) + (b.1 - y) * (b.1 - y)).sqrt().max(1.0));
            let to = (x + (a.0 - x) / da + (b.0 - x) / db, y + (a.1 - y) / da + (b.1 - y) / db);
            let plain = door_for(&mut g, x, y, a.2, to, None);
            if plain != Some(p) && plain != Some(q) {
                continue;
            }
            for (at, place) in [(p, a), (q, b)] {
                tried += 1;
                before += (plain == Some(at)) as i32;
                right += (door_for(&mut g, x, y, a.2, to, Some(place)) == Some(at)) as i32;
                // who looks straight at the other still gets the other
                let (other, there) = if at == p { (q, b) } else { (p, a) };
                kept += (door_for(&mut g, x, y, a.2, (there.0, there.1), Some(place)) == Some(other)) as i32;
            }
        }
    }
    println!("      between two doors: the struck one {} of {} times, {} if it were not struck ({} pairs)", right, tried, before, pairs.len());
    println!("      looking straight at the other: that one {} of {} times", kept, tried);
    c.line(tried >= 10 && right * 100 >= tried * 80, "of two doors the one being beaten down is the one to bar");
    c.line(kept * 100 >= tried * 85, "unless one looks straight at the other");
}

// B and E are about what one looks at. The figure keeps its face to a door while the camera turns away from it: then B neither bars that door
// nor E takes its bars off, and E, held, goes out of a window only when it is the window one looks at.
fn looked_at(c: &mut Check) {
    let mut g = new_game();
    for _n in 0..240 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    set_all_doors(&mut g, false);
    let mut obs: Vec<Obstacle> = Vec::new();
    // there, the figure's face to `face`, the camera turned `turn` from it
    let look = |g: &mut Game, x: f64, y: f64, z: f64, face: f32, turn: f32| {
        g.ch.place(x, y, face);
        g.ch.z = z;
        g.boom = Boom::new(face + turn);
        for _k in 0..2 {
            survival_mut(g).foes.list.clear();
            frame(g, &input(0, 0));
        }
    };
    let (mut doors, mut bars, mut off, mut wrong) = (0, 0, 0, 0);
    let (mut panes, mut out, mut leaps) = (0, 0, 0);
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let (spec, z) = (g.world.slots[i].open[k].spec, g.world.slots[i].open[k].floor_z(0));
            for n in 0..g.world.slots[i].open[k].doors.len() {
                let at = DoorAt { slot: i, house: k, n: n };
                let p = g.world.door_place(at);
                if (p.2 - z).abs() > 1.0 {
                    continue;
                }
                for way in 0..4 {
                    let (dx, dy) = ([1.0, -1.0, 0.0, 0.0][way], [0.0, 0.0, 1.0, -1.0][way]);
                    let (x, y) = (p.0 + (dx * spec.fx - dy * spec.fy) * 34.0, p.1 + (dx * spec.fy + dy * spec.fx) * 34.0);
                    let (mut mx, mut my) = (x, y);
                    if !g.world.indoors(x, y, z + 30.0) || g.world.push_houses(&mut mx, &mut my, BODY, z) || g.world.collide_circle(&mut mx, &mut my, BODY, z, &mut obs) {
                        continue;
                    }
                    let face = atan2((x - p.0) as f32, (y - p.1) as f32);
                    look(&mut g, x, y, z, face, 0.0);
                    if survival(&g).door.map(|u| u.at) != Some(at) || !survival(&g).bar_prompt() {
                        continue;
                    }
                    doors += 1;
                    g.world.bar_door(at, 60.0);
                    look(&mut g, x, y, z, face, 0.0);
                    bars += survival(&g).door.map_or(false, |u| u.at == at && u.barred) as i32;
                    for turn in [1.5, 2.4, 3.1, -2.4, -1.5] {
                        look(&mut g, x, y, z, face, turn);
                        off += 1;
                        wrong += survival(&g).door.map_or(false, |u| u.at == at && u.barred) as i32;
                    }
                    g.world.unbar_door(at, 60.0);
                    for turn in [1.5, 2.4, 3.1, -2.4, -1.5] {
                        look(&mut g, x, y, z, face, turn);
                        off += 1;
                        wrong += (survival(&g).bar_prompt() && survival(&g).door.map(|u| u.at) == Some(at)) as i32;
                    }
                }
            }
            for n in 0..g.world.slots[i].open[k].cuts.len() {
                let cut = g.world.slots[i].open[k].cuts[n];
                if cut.door || cut.side < 0 || cut.floor > 0 {
                    continue;
                }
                let way = if cut.side == 0 || cut.side == 2 { 1.0 } else { -1.0 };
                let (u, face) = ((cut.lo + cut.hi) * 0.5, if way > 0.0 { cut.t0 } else { cut.t1 });
                let place = |v: f64| if cut.along_i { to_world(&spec, u, v) } else { to_world(&spec, v, u) };
                let (p, q) = (place(face), place(face + way * 44.0));
                let (mut mx, mut my) = q;
                if !g.world.indoors(q.0, q.1, z + 30.0) || g.world.push_houses(&mut mx, &mut my, BODY, z) || g.world.collide_circle(&mut mx, &mut my, BODY, z, &mut obs) {
                    continue;
                }
                let yaw = atan2((q.0 - p.0) as f32, (q.1 - p.1) as f32);
                look(&mut g, q.0, q.1, z, yaw, 0.0);
                if survival(&g).leap_at.is_none() {
                    continue; // (a police station's bars, a wardrobe beside it)
                }
                panes += 1;
                let to = survival(&g).leap_at.map(|l| (l.to[0], l.to[1]));
                for turn in [1.2, 1.9, 3.1, -1.9, -1.2] {
                    look(&mut g, q.0, q.1, z, yaw, turn);
                    out += 1;
                    leaps += (survival(&g).leap_at.map(|l| (l.to[0], l.to[1])) == to) as i32;
                }
            }
        }
    }
    println!("      {} doors looked at, bars seen on {}; turned away: of {} looks {} still about it", doors, bars, off, wrong);
    println!("      {} windows looked at; turned away: of {} looks {} would jump out", panes, out, leaps);
    c.line(doors >= 20 && bars == doors && wrong == 0, "B bars a door, and E takes its bars off, only when one looks at it");
    c.line(panes >= 20 && leaps == 0, "and nobody jumps out of a window that is behind or beside them");
}

pub fn run(c: &mut Check) {
    struck_door(c);
    looked_at(c);
    beside_cars(c);
    let mut g = new_game();
    g.world.set_rich(true);
    for _n in 0..240 {
        survival_mut(&mut g).foes.list.clear();
        frame(&mut g, &input(0, 0));
    }
    let mut obs: Vec<Obstacle> = Vec::new();
    let mut looks = [0u32; 2];
    let mut bad = [[0u32; 6]; 2];
    let mut houses = 0;
    let mut told = 0;
    let mut hidden = [0u32; 2];
    let mut out = [0.0f64; 2];
    let mut lost = [0u32; 2];
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            houses += 1;
            let storeys = g.world.slots[i].open[k].storeys;
            for floor in 0..storeys {
                let (a0, a1, f0, f1, z) = {
                    let h = &g.world.slots[i].open[k];
                    (h.a0 - 60.0, h.a1 + 60.0, h.f0 - 60.0, h.f1 + 60.0, h.floor_z(floor))
                };
                let na = ((a1 - a0) / GRID) as i32;
                let nf = ((f1 - f0) / GRID) as i32;
                for n in 0..(na * nf) {
                    let (a, f) = (a0 + GRID * ((n % na) as f64 + 0.5), f0 + GRID * ((n / na) as f64 + 0.5));
                    let within = {
                        let h = &g.world.slots[i].open[k];
                        a > h.a0 && a < h.a1 && f > h.f0 && f < h.f1
                    };
                    if !within && floor > 0 {
                        continue;
                    }
                    let spec = g.world.slots[i].open[k].spec;
                    let (mut x, mut y) = to_world(&spec, a, f);
                    // where a body fits, against the walls too: that is where the camera has least room
                    let ground = g.world.footing(x, y);
                    let feet = if within { z } else { ground };
                    g.world.push_houses(&mut x, &mut y, BODY, feet);
                    g.world.collide_circle(&mut x, &mut y, BODY, feet, &mut obs);
                    let (pa, pf) = to_local(&spec, x, y);
                    {
                        let h = &g.world.slots[i].open[k];
                        if h.solid.iter().chain(h.pieces.iter()).any(|b| gap(b, pa, pf, feet + 30.0) < BODY - 1.0) {
                            continue;
                        }
                        // (pushed out of the house, upstairs, or over the well of the stair: nobody stands there)
                        if floor > 0 && !h.surface(x, y, feet).map_or(false, |q| (q.0 - feet).abs() < 0.5) {
                            continue;
                        }
                    }
                    g.ch.place(x, y, 0.0);
                    g.ch.z = feet;
                    for m in 0..128 {
                        let (turn, tilt, aim) = (m % 16, (m / 16) % 4, m / 64);
                        let mut boom = Boom::new(PI * (turn as f32) / 8.0);
                        boom.shoulder = true;
                        boom.zoom = aim as f32;
                        boom.look(0.0, [LEVEL_TILT, 0.3, -0.35, -1.1][tilt]);
                        let v = boom.update(&g.world, &g.ch, 0.0, aim == 1, 1.0 / 60.0, true, &mut obs);
                        let h = &g.world.slots[i].open[k];
                        let (ca, cf) = to_local(&spec, v.x, v.y);
                        // the four corners of the near plane, and the eye itself
                        let (sy, cy, sp, cp) = (sin(v.yaw) as f64, cos(v.yaw) as f64, sin(v.pitch) as f64, cos(v.pitch) as f64);
                        let (mut d, mut what) = nearest(h, ca, cf, v.alt);
                        for corner in 0..4 {
                            let u = if corner % 2 == 0 { WIDE } else { -WIDE };
                            let w = if corner < 2 { HIGH } else { -HIGH };
                            let ahead = NEAR * cp - w * sp;
                            let (qa, qf) = to_local(&spec, v.x - sy * ahead + cy * u, v.y - cy * ahead - sy * u);
                            let (e, thing) = nearest(h, qa, qf, v.alt + NEAR * sp + w * cp);
                            if e < d {
                                d = e;
                                what = thing;
                            }
                        }
                        let side = if within { 0 } else { 1 };
                        looks[side] += 1;
                        hidden[side] += boom.close as u32;
                        out[side] += boom.t.min(boom.door) as f64;
                        // drawn up to the figure's head, though the line back from it is free?
                        if boom.close {
                            let (up, back) = if side == 0 { (14.0, 96.0) } else { (30.0, 160.0) };
                            let from = [x, y, feet + 45.0];
                            let to = [x + sin(v.yaw) as f64 * back, y + cos(v.yaw) as f64 * back, from[2] + up * if tilt == 0 { 0.3 } else { 1.0 }];
                            if tilt < 2 && g.world.house_enter(from, to, 2.0) > 0.6 {
                                lost[side] += 1;
                            }
                        }
                        if d <= 0.0 {
                            bad[side][what] += 1;
                            if told < 12 {
                                told += 1;
                                println!("        {} civic {} floor {} at a {:.0} f {:.0} yaw {} tilt {} aim {}: camera a {:.0} f {:.0} z {:.0}, {:.1} from a {}, boom {:.2}, hidden {}", if within { "in" } else { "out" }, spec.civic, floor, pa, pf, turn, tilt, aim, ca, cf, v.alt - z, d, WHAT[what], boom.t, boom.close);
                            }
                        }
                    }
                }
            }
        }
    }
    println!("      {} houses, {} looks indoors, {} outside", houses, looks[0], looks[1]);
    for side in 0..2 {
        println!("      {}: the figure not drawn in {:.1} of a hundred, the boom {:.2} of its length out", if side == 0 { "indoors" } else { "outside" }, hidden[side] as f64 * 100.0 / looks[side].max(1) as f64, out[side] / looks[side].max(1) as f64);
    }
    println!("      up to the figure's head though the way back is free: indoors {:.2} of a hundred, outside {:.2}", lost[0] as f64 * 100.0 / looks[0].max(1) as f64, lost[1] as f64 * 100.0 / looks[1].max(1) as f64);
    for side in 0..2 {
        for w in 0..6 {
            println!("      {}: camera in a {} {} times", if side == 0 { "indoors" } else { "outside" }, WHAT[w], bad[side][w]);
        }
    }
    c.line(houses > 3 && looks[0] > 10000 && looks[1] > 10000, "there are houses to look round in");
    c.line(bad[0].iter().sum::<u32>() == 0, "indoors the camera is never in a wall, a door or a piece of furniture");
    c.line(bad[1].iter().sum::<u32>() == 0, "nor beside a house");
    c.line(lost[0] as u64 * 1000 < looks[0] as u64 * 5 && lost[1] as u64 * 1000 < looks[1] as u64 * 5, "and it does not go up to the figure's head where the way back is free");
}
