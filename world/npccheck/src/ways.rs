// ways - the way to a place, room and cover (worldlib::survive_npcways). In two towns: ways outdoors, into houses, upstairs and from house to house, walked by
// NPCs that only follow View::way; a second's walk along every direction said to be free; cover in made-up fights; and what it all takes. The times are the only
// thing here that is not the same every run.
//   npccheck ways          both towns
//   npccheck ways K        only town K (0: the one in the middle of the map)
//   npccheck ways K say    and every way, direction and place that failed

use std::time::Instant;

use fang::math::{atan2, cos, sin, TWO_PI};
use fang::rng::Rng;
use survival::npc::{Level, Nature, Role};
use survival::npcio::{Controls, View, GO_ON, POST, ROOM, TURN, WAYS};
use worldgen::isleroads::towns_of;
use worldgen::roads::{OMT_F, VILLAGE};
use worldlib::character::{Character, BODY_RADIUS, RUN_SPEED};
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk;
use worldlib::obstacle::Obstacle;
use worldlib::survive_npcs::{Driver, Newcomer, Npc, Spot};
use worldlib::survive_npcways::{COVER_CHEST, COVER_HEAD, SIDE_STEP, STANDING, THERE};
use worldlib::walker::{self, Press};

use crate::{arena, step, survival, Tally};

const AROUND: f64 = 1700.0; // from the middle of the town: where ways begin and end
const FRAMES: u32 = 240; // until the rooms of the houses round about are made
const AT_ONCE: usize = 24;
const COUNT: [usize; 4] = [12, 6, 6, 6]; // ways of each kind in a town

// One way to walk.
#[derive(Clone, Copy)]
struct Trip {
    kind: usize,
    from: [f64; 3],
    from_in: bool,
    to: [f64; 3],
}

const KINDS: [&str; 4] = ["out to out", "into a house", "upstairs", "house to house"];

fn follow(v: &View, _state: &mut Vec<f32>) -> Controls {
    let mut c = Controls::still();
    if v.way.on && !v.way.there {
        c.turn = v.way.bearing.max(-TURN).min(TURN);
        c.walk(v.way.bearing, 1.0);
    }
    c.goal = GO_ON;
    c
}

fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

fn town(at: (f64, f64)) -> Game {
    let mut g = arena(at.0, at.1);
    for _ in 0..FRAMES {
        step(&mut g);
    }
    g
}

// The town in the middle of the map, and the nearest other one of some size: their middles, and how far their streets go.
fn places() -> Vec<(f64, f64, f64)> {
    let g = arena(0.0, 0.0);
    let mut best = (1.0e18, 0.0, 0.0, 0.0);
    let mut own = 0.0;
    for t in towns_of(&g.world.seed).iter() {
        if t.tx == 0 && t.ty == 0 {
            own = t.r;
        }
        let (x, y) = ((t.cx as f64) * OMT_F, (t.cy as f64) * OMT_F);
        let d = (x * x + y * y).sqrt();
        if t.class >= VILLAGE && d > 6000.0 && d < best.0 {
            best = (d, x, y, t.r);
        }
    }
    vec![(0.0, 0.0, own), (best.1, best.2, best.3)]
}

fn unmoved(g: &Game, p: [f64; 3], r: f64, near: &mut Vec<Obstacle>) -> bool {
    let (mut x, mut y) = (p[0], p[1]);
    g.world.collide_circle(&mut x, &mut y, r, p[2], near);
    (x - p[0]).abs() + (y - p[1]).abs() < 0.5
}

// A place to stand under the open sky.
fn outdoors(g: &Game, rng: &mut Rng, mid: (f64, f64), near: &mut Vec<Obstacle>) -> Option<[f64; 3]> {
    for _ in 0..40 {
        let x = mid.0 + (rng.next_f32() as f64 * 2.0 - 1.0) * AROUND;
        let y = mid.1 + (rng.next_f32() as f64 * 2.0 - 1.0) * AROUND;
        let p = [x, y, g.world.footing(x, y)];
        if g.world.water_over(x, y) <= 0.0 && !g.world.indoors(x, y, p[2] + 30.0) && !g.world.inside_building(x, y, p[2] + 10.0, near) && unmoved(g, p, 20.0, near) {
            return Some(p);
        }
    }
    None
}

// The open houses round a town, as (slot, house).
fn houses(g: &Game, mid: (f64, f64)) -> Vec<(usize, usize)> {
    let mut all = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            if h.spec.civic == 0 && (h.cx - mid.0).abs() < AROUND && (h.cy - mid.1).abs() < AROUND {
                all.push((i, k));
            }
        }
    }
    all
}

// A place to stand on floor `k` of some open house round about.
fn inside(g: &Game, rng: &mut Rng, mid: (f64, f64), k: usize, near: &mut Vec<Obstacle>) -> Option<[f64; 3]> {
    let all = houses(g, mid);
    for _ in 0..300 {
        if all.is_empty() {
            return None;
        }
        let (slot, n) = all[(rng.next_u32() as usize) % all.len()];
        let h = &g.world.slots[slot].open[n];
        if k >= h.storeys {
            continue;
        }
        let a = h.a0 + 24.0 + (rng.next_f32() as f64) * (h.a1 - h.a0 - 48.0);
        let f = h.f0 + 24.0 + (rng.next_f32() as f64) * (h.f1 - h.f0 - 48.0);
        if h.stairs.iter().any(|s| s.b.has(a, f)) {
            continue;
        }
        let (x, y) = housewalk::to_world(&h.spec, a, f);
        let z = h.floor_z(k);
        let p = [x, y, z];
        if (g.world.stand(x, y, z) - z).abs() < 3.0 && unmoved(g, p, 16.0, near) {
            return Some(p);
        }
    }
    None
}

fn trips(g: &Game, seed: u32, mid: (f64, f64)) -> Vec<Trip> {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    let mut out = Vec::new();
    for kind in 0..4 {
        let mut made = 0;
        let mut tries = 0;
        while made < COUNT[kind] && tries < 600 {
            tries += 1;
            // (every other one from house to house begins upstairs)
            let from = if kind == 3 { inside(g, &mut rng, mid, made % 2, &mut near) } else { outdoors(g, &mut rng, mid, &mut near) };
            let to = match kind {
                0 => outdoors(g, &mut rng, mid, &mut near),
                2 => inside(g, &mut rng, mid, 1, &mut near),
                _ => inside(g, &mut rng, mid, 0, &mut near),
            };
            if let (Some(from), Some(to)) = (from, to) {
                let d = flat(from, to);
                if d >= 300.0 && d <= 1500.0 {
                    out.push(Trip { kind: kind, from: from, from_in: kind == 3, to: to });
                    made += 1;
                }
            }
        }
    }
    out
}

fn newcomer(at: [f64; 3], indoors: bool) -> Newcomer {
    Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Regular, band: 0, number: 0, at: at, indoors: indoors, yaw: 0.0, kit: false }
}

struct Walked {
    arrived: [usize; 4],
    all: [usize; 4],
    walled: usize,
    lost: usize,
    slowest: f64, // of those that came, in shares of the time they had
    print: u64,
}

// Walks them, AT_ONCE at a time.
fn walk_all(g: &mut Game, list: &Vec<Trip>, say: bool) -> Walked {
    let mut w = Walked { arrived: [0; 4], all: [0; 4], walled: 0, lost: 0, slowest: 0.0, print: 0 };
    let mut near = Vec::new();
    let mut next = 0;
    while next < list.len() {
        let many = AT_ONCE.min(list.len() - next);
        let mut ids: Vec<u32> = Vec::new();
        let mut limit: Vec<u32> = Vec::new();
        let mut done: Vec<bool> = Vec::new();
        for k in 0..many {
            let t = list[next + k];
            let s = g.survival.as_mut().unwrap();
            let id = s.npc_spawn(&g.world, newcomer(t.from, t.from_in));
            let i = s.npcs.at(id).unwrap();
            s.npcs.list[i].driver = Driver::Own(follow, Vec::new());
            s.npcs.list[i].going.go_to(Spot { what: POST, id: 1 + k as u32, at: t.to, worth: 1.0, side: 0 });
            ids.push(id);
            limit.push(((3.0 * flat(t.from, t.to) / RUN_SPEED as f64 + 5.0) * 30.0) as u32);
            done.push(false);
            w.all[t.kind] += 1;
        }
        let mut left = many;
        let mut tick = 0;
        while left > 0 {
            step(g);
            tick += 1;
            for k in 0..many {
                if done[k] {
                    continue;
                }
                let t = list[next + k];
                let s = survival(g);
                let i = s.npcs.at(ids[k]).unwrap();
                let p = s.npcs.list[i].place();
                let there = flat(p, t.to) < THERE + 1.0 && (t.kind == 0 || (p[2] - t.to[2]).abs() < 40.0) && s.npcs.list[i].going.there;
                if !there && tick < limit[k] {
                    continue;
                }
                done[k] = true;
                left -= 1;
                let lost = s.npcs.list[i].going.lost;
                let (going_left, next_at) = (s.npcs.list[i].going.left, s.npcs.list[i].going.next);
                if !unmoved(g, p, BODY_RADIUS - 2.0, &mut near) {
                    w.walled += 1;
                    println!("      in a wall at {:.0} {:.0} {:.0}", p[0], p[1], p[2]);
                }
                if there {
                    w.arrived[t.kind] += 1;
                    w.slowest = w.slowest.max(tick as f64 / limit[k] as f64);
                } else {
                    if lost {
                        w.lost += 1;
                    }
                    if say {
                        println!("      {}: from {:.0} {:.0} {:.0} to {:.0} {:.0} {:.0}, stopped at {:.0} {:.0} {:.0} ({:.0} left, lost {}, next {:.0} {:.0})", KINDS[t.kind], t.from[0], t.from[1], t.from[2], t.to[0], t.to[1], t.to[2], p[0], p[1], p[2], going_left, lost, next_at[0], next_at[1]);
                    }
                }
                // out of the way of the others
                let s = survival(g);
                let i = s.npcs.at(ids[k]).unwrap();
                s.npcs.list.remove(i);
            }
        }
        next += many;
    }
    w.print = g.fingerprint()[3];
    w
}

fn open_doors(g: &Game) -> usize {
    let mut n = 0;
    for s in g.world.slots.iter() {
        for h in s.open.iter() {
            for d in h.doors.iter() {
                if d.open {
                    n += 1;
                }
            }
        }
    }
    n
}

// Sends one to a house whose outer doors are all barred: whether it finds that there is no way, and stays out.
fn barred(g: &mut Game, seed: u32, mid: (f64, f64)) -> bool {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    for _ in 0..40 {
        let to = match inside(g, &mut rng, mid, 0, &mut near) {
            Some(p) => p,
            None => return false,
        };
        let mut house = None;
        for (i, k) in houses(g, mid) {
            if g.world.slots[i].open[k].indoors(to[0], to[1], to[2] + 30.0) {
                house = Some((i, k));
            }
        }
        let (slot, k) = match house {
            Some(h) => h,
            None => continue,
        };
        // every way in from outside has a door, and it is shut and barred
        let mut doors = Vec::new();
        let mut open = false;
        {
            let h = &g.world.slots[slot].open[k];
            for n in 0..h.passages() {
                let c = h.passage(n);
                if c.door && c.side >= 0 && c.floor == 0 {
                    match (0..h.doors.len()).find(|d| h.doors[*d].cut == n) {
                        Some(d) => doors.push(d),
                        None => open = true,
                    }
                }
            }
        }
        if open {
            continue;
        }
        for d in doors.iter() {
            let at = DoorAt { slot: slot, house: k, n: *d };
            g.world.set_door(at, false);
            g.world.bar_door(at, 100.0);
        }
        let from = match outdoors(g, &mut rng, (to[0], to[1]), &mut near) {
            Some(p) => p,
            None => return false,
        };
        let s = g.survival.as_mut().unwrap();
        let id = s.npc_spawn(&g.world, newcomer(from, false));
        let i = s.npcs.at(id).unwrap();
        s.npcs.list[i].driver = Driver::Own(follow, Vec::new());
        s.npcs.list[i].going.go_to(Spot { what: POST, id: 1, at: to, worth: 1.0, side: 0 });
        let (mut lost, mut entered) = (false, false);
        for _ in 0..600 {
            step(g);
            let s = survival(g);
            let i = s.npcs.at(id).unwrap();
            let p = s.npcs.list[i].place();
            lost = lost || s.npcs.list[i].going.lost;
            entered = entered || g.world.slots[slot].open[k].indoors(p[0], p[1], p[2] + 30.0);
        }
        let s = survival(g);
        let i = s.npcs.at(id).unwrap();
        s.npcs.list.remove(i);
        let shut = doors.iter().all(|d| !g.world.slots[slot].open[k].doors[*d].open);
        return lost && !entered && shut;
    }
    false
}

// Every direction said to be free is walked for a second: how many there were, and how many of them were blocked.
fn room(g: &mut Game, seed: u32, mid: (f64, f64), say: bool) -> (usize, usize) {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    let mut body = Character::new();
    let (mut free, mut blocked) = (0, 0);
    for round in 0..120 {
        let at = if round % 4 == 3 { inside(g, &mut rng, mid, 0, &mut near) } else { outdoors(g, &mut rng, mid, &mut near) };
        let at = match at {
            Some(p) => p,
            None => continue,
        };
        body.place(at[0], at[1], 0.0);
        body.z = at[2];
        body.ground(&g.world);
        body.speed = 0.0;
        let mut n = Npc::nobody();
        n.feet = body.feet();
        let far = g.survival.as_mut().unwrap().npc_room(&g.world, &n);
        for k in 0..WAYS {
            if far[k] < ROOM {
                continue;
            }
            free += 1;
            let yaw = TWO_PI * k as f32 / WAYS as f32;
            body.place(at[0], at[1], yaw);
            body.z = at[2];
            body.ground(&g.world);
            body.speed = 0.0;
            let mut f = body.feet();
            let press = Press { ahead: 255, aside: 128, held: 0, yaw: walker::turn_of(yaw), pitch: 16384 };
            let mut wet: f64 = 0.0;
            for _ in 0..30 {
                walker::walk(&g.world, &mut body, &mut f, &press, &mut near);
                wet = wet.max(g.world.water_over(body.x, body.y));
            }
            let p = f.place();
            let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
            let (fx, fy) = (-(sin(yaw) as f64), -(cos(yaw) as f64));
            let (along, off) = (dx * fx + dy * fy, (dx * fy - dy * fx).abs());
            if (along < 150.0 && wet <= 3.0) || off > 24.0 {
                blocked += 1;
                if say {
                    println!("      blocked from {:.0} {:.0} {:.0} way {}: {:.0} along, {:.0} off", at[0], at[1], at[2], k, along, off);
                }
            }
        }
    }
    (free, blocked)
}

struct Covered {
    fights: usize,
    with: usize,
    spots: usize,
    seen: usize,  // spots that do not hide,
    stood: usize, // cannot be stood on,
    round: usize, // or have no line to the side
    sides: [usize; 3],
    print: u64,
    time: f64,
}

// Made-up fights in the town: one here, the other so far off.
fn cover(g: &mut Game, seed: u32, mid: (f64, f64), town: f64, fights: usize, say: bool) -> Covered {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    let mut out: Vec<Spot> = Vec::new();
    let mut c = Covered { fights: 0, with: 0, spots: 0, seen: 0, stood: 0, round: 0, sides: [0; 3], print: 0, time: 0.0 };
    while c.fights < fights {
        let at = match outdoors(g, &mut rng, mid, &mut near) {
            Some(p) => p,
            None => break,
        };
        // (among the town's streets, not in the fields round it)
        if flat(at, [mid.0, mid.1, 0.0]) > town {
            continue;
        }
        let turn = rng.next_f32() * TWO_PI;
        let far = 300.0 + 900.0 * rng.next_f32() as f64;
        let (x, y) = (at[0] + cos(turn) as f64 * far, at[1] + sin(turn) as f64 * far);
        let from = [x, y, g.world.footing(x, y) + STANDING];
        if g.world.water_over(x, y) > 0.0 || g.world.inside_building(x, y, from[2], &mut near) {
            continue;
        }
        c.fights += 1;
        let began = Instant::now();
        g.survival.as_mut().unwrap().npc_cover(&g.world, at, from, 520.0, &mut out);
        c.time += began.elapsed().as_secs_f64();
        if !out.is_empty() {
            c.with += 1;
        }
        for s in out.iter() {
            c.spots += 1;
            c.print = c.print.wrapping_mul(1099511628211) ^ s.at[0].to_bits() ^ s.at[1].to_bits().rotate_left(17) ^ s.id as u64;
            let mut hidden = |g: &Game, p: [f64; 3], up: f64| g.world.sight_blocked(from, [p[0], p[1], p[2] + up], &mut near).is_some();
            let seen = !hidden(g, s.at, COVER_CHEST) || !hidden(g, s.at, COVER_HEAD);
            let (dx, dy) = (from[0] - s.at[0], from[1] - s.at[1]);
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            let (fx, fy) = (dx / d, dy / d);
            // (its left, facing `from`, is (fy, -fx))
            let step = s.side as f64 * SIDE_STEP;
            let beside = [s.at[0] + fy * step, s.at[1] - fx * step, s.at[2]];
            let line = if s.side == 0 { !hidden(g, s.at, STANDING) } else { !hidden(g, beside, STANDING) };
            let stands = g.world.water_over(s.at[0], s.at[1]) <= 0.0 && unmoved(g, s.at, BODY_RADIUS - 0.5, &mut near) && (g.world.stand(s.at[0], s.at[1], s.at[2]) - s.at[2]).abs() <= 3.0 && flat(s.at, at) <= 521.0;
            if seen {
                c.seen += 1;
            }
            if !line {
                c.round += 1;
            }
            if !stands {
                c.stood += 1;
            }
            if say && (seen || !line || !stands) {
                println!("      cover at {:.0} {:.0} {:.0} side {} from {:.0} {:.0}: seen {}, line {}, stands {}", s.at[0], s.at[1], s.at[2], s.side, from[0], from[1], seen, line, stands);
            }
            c.sides[(s.side + 1) as usize] += 1;
        }
    }
    c
}

struct Cost {
    plans: u32,
    plan: f64,  // seconds of the calls that planned,
    ways: f64,  // of all calls,
    rooms: f64, // and of the rooms
    calls: u32,
    steps: u32,
}

// 24 of them walking: the check steps them itself, so that only what is asked for here is timed.
fn cost(g: &mut Game, list: &Vec<Trip>) -> Cost {
    let mut c = Cost { plans: 0, plan: 0.0, ways: 0.0, rooms: 0.0, calls: 0, steps: 0 };
    let mut ids: Vec<u32> = Vec::new();
    let mut body = Character::new();
    let mut near = Vec::new();
    let mut turn = 0;
    for k in 0..24 {
        let t = list[(k * 7) % list.len()];
        let s = g.survival.as_mut().unwrap();
        let id = s.npc_spawn(&g.world, newcomer(t.from, t.from_in));
        let i = s.npcs.at(id).unwrap();
        s.npcs.list[i].going.go_to(Spot { what: POST, id: 1 + k as u32, at: t.to, worth: 1.0, side: 0 });
        ids.push(id);
    }
    while c.steps < 450 {
        c.steps += 1;
        for k in 0..ids.len() {
            let s = g.survival.as_mut().unwrap();
            let i = s.npcs.at(ids[k]).unwrap();
            let mut n = std::mem::replace(&mut s.npcs.list[i], Npc::nobody());
            s.npcs.tick = c.steps;
            let before = s.npcs.ways.plans;
            let began = Instant::now();
            s.npc_way(&mut g.world, &mut n);
            let took = began.elapsed().as_secs_f64();
            c.ways += took;
            if s.npcs.ways.plans != before {
                c.plans += s.npcs.ways.plans - before;
                c.plan += took;
            }
            if (c.steps + k as u32) % 6 == 0 {
                let began = Instant::now();
                let far = s.npc_room(&g.world, &n);
                c.rooms += began.elapsed().as_secs_f64();
                c.calls += 1;
                n.eyes.room = far;
            }
            // who has come there goes on to the next place
            if n.going.there || n.going.lost {
                turn += 1;
                let t = list[(turn * 5 + k) % list.len()];
                n.going.go_to(Spot { what: POST, id: 100 + turn as u32, at: t.to, worth: 1.0, side: 0 });
            } else {
                let p = n.place();
                let yaw = atan2(-(n.going.next[0] - p[0]) as f32, -(n.going.next[1] - p[1]) as f32);
                n.look = yaw;
                n.controls.ahead = 1.0;
                let press = Press { ahead: 255, aside: 128, held: 0, yaw: walker::turn_of(yaw), pitch: 16384 };
                walker::walk(&g.world, &mut body, &mut n.feet, &press, &mut near);
            }
            s.npcs.list[i] = n;
        }
    }
    survival(g).npcs.list.clear();
    c
}

pub fn run(t: &mut Tally) {
    let args: Vec<String> = std::env::args().collect();
    let only = if args.len() > 2 { args[2].parse::<usize>().ok() } else { None };
    let say = args.len() > 3;
    let began = Instant::now();
    let at = places();
    let (mut arrived, mut all, mut walled) = (0, 0, 0);
    let mut twice = false;
    for k in 0..at.len() {
        if only.map_or(false, |o| o != k) {
            continue;
        }
        let mid = (at[k].0, at[k].1);
        let streets = at[k].2.min(AROUND);
        let mut g = town(mid);
        let list = trips(&g, 71 + k as u32, mid);
        let w = walk_all(&mut g, &list, say);
        let opened = open_doors(&g);
        let mut said = String::new();
        for kind in 0..4 {
            said.push_str(&format!("{}{} {}/{}", if kind > 0 { ", " } else { "" }, KINDS[kind], w.arrived[kind], w.all[kind]));
            arrived += w.arrived[kind];
            all += w.all[kind];
        }
        walled += w.walled;
        t.line(opened > 0, &format!("town {}: {} doors were opened on the way", k, opened));
        println!("      town {} at {:.0} {:.0} (streets to {:.0}), {} open houses: {}; {} lost; the slowest took {:.0} % of its time", k, mid.0, mid.1, at[k].2, houses(&g, mid).len(), said, w.lost, w.slowest * 100.0);
        let (free, blocked) = room(&mut g, 5 + k as u32, mid, say);
        t.line(free > 100 && blocked == 0, &format!("town {}: room: {} of {} directions said to be free were blocked within a second's walk", k, blocked, free));
        let c = cover(&mut g, 9 + k as u32, mid, streets, 100, say);
        t.line(c.spots > 0 && c.seen == 0 && c.stood == 0 && c.round == 0, &format!("town {}: cover: {} places ({} right, {} over the top, {} left); {} do not hide, {} cannot be stood on, {} have no line to the side", k, c.spots, c.sides[0], c.sides[1], c.sides[2], c.seen, c.stood, c.round));
        t.line(c.with * 5 >= c.fights * 4, &format!("town {}: cover in {} of {} fights", k, c.with, c.fights));
        let kept_out = barred(&mut g, 13 + k as u32, mid);
        t.line(kept_out, &format!("town {}: a barred house is a wall: no way in, and one says so", k));
        let spent = cost(&mut g, &list);
        let secs = spent.steps as f64 / 30.0;
        let frame = (spent.ways + spent.rooms) / (secs * 60.0) * 1000.0;
        let plan = spent.plan / spent.plans.max(1) as f64 * 1000.0;
        println!("      cost: {} plans ({:.1} a second each) of {:.3} ms; room {:.3} ms a call; cover {:.3} ms a call", spent.plans, spent.plans as f64 / secs / 24.0, plan, spent.rooms / spent.calls.max(1) as f64 * 1000.0, c.time / c.fights.max(1) as f64 * 1000.0);
        t.line(plan < 0.15 && frame < 0.2, &format!("town {}: a plan takes {:.3} ms, and all of 24 walking {:.3} ms a frame of 1/60 s", k, plan, frame));
        if !twice {
            twice = true;
            // the same again, from the start
            let mut g = town(mid);
            let list = trips(&g, 71 + k as u32, mid);
            let again = walk_all(&mut g, &list, false);
            let _ = room(&mut g, 5 + k as u32, mid, false);
            let d = cover(&mut g, 9 + k as u32, mid, streets, 100, false);
            t.line((again.print, d.print) == (w.print, c.print), "the same run twice gives the same numbers");
        }
    }
    t.line(all > 0 && arrived * 100 >= all * 95, &format!("{} of {} ways arrive in time", arrived, all));
    t.line(walled == 0, &format!("{} end inside a wall", walled));
    println!("      {:.0} s", began.elapsed().as_secs_f64());
}
