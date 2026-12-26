// ways - the way to a place, room and cover (worldlib::survive_npcways). In two towns: ways outdoors, into houses, upstairs and from house to house, walked by
// NPCs that only follow View::way; a second's walk along every direction said to be free; cover in made-up fights; ways to and from the cover; ways longer than
// the squares of a search reach; dead ends, a row of benches and a wood with rocks and fences, planted for it; and what it all takes. The times are printed and not judged: they are the only thing
// here that is not the same every run.
// Past the leaf of an open door, which has to be shut for it; and nobody shuts a door on one who stands in it.
//   npccheck ways          both towns
//   npccheck ways K        only town K (0: the one in the middle of the map)
//   npccheck ways K say    and every way, direction and place that failed

use std::time::Instant;

use fang::math::{atan2, cos, sin, TWO_PI};
use fang::rng::Rng;
use survival::craft::PROP_WORKBENCH;
use survival::npc::{Level, Nature, Role};
use survival::npcio::{Controls, View, GO_ON, POST, ROOM, TURN, WAYS};
use worldgen::isleroads::towns_of;
use worldgen::roads::{OMT_F, VILLAGE};
use worldlib::character::{Character, BODY_RADIUS, RUN_SPEED};
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk;
use worldlib::obstacle::{Obstacle, KIND_FENCE, KIND_ROCK, KIND_TRUNK};
use worldlib::survive_craft::CraftProp;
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
fn outdoors(g: &Game, rng: &mut Rng, mid: (f64, f64), spread: f64, near: &mut Vec<Obstacle>) -> Option<[f64; 3]> {
    for _ in 0..40 {
        let x = mid.0 + (rng.next_f32() as f64 * 2.0 - 1.0) * spread;
        let y = mid.1 + (rng.next_f32() as f64 * 2.0 - 1.0) * spread;
        let p = [x, y, g.world.footing(x, y)];
        if g.world.water_over(x, y) <= 0.0 && !g.world.indoors(x, y, p[2] + 30.0) && !g.world.inside_building(x, y, p[2] + 10.0, near) && unmoved(g, p, 20.0, near) {
            return Some(p);
        }
    }
    None
}

// The open houses round a town, as (slot, house).
fn houses(g: &Game, mid: (f64, f64)) -> Vec<(usize, usize)> {
    let mut all = buildings(g, mid);
    all.retain(|b| g.world.slots[b.0].open[b.1].spec.civic == 0);
    all
}

// And its open buildings of every kind.
fn buildings(g: &Game, mid: (f64, f64)) -> Vec<(usize, usize)> {
    let mut all = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            if (h.cx - mid.0).abs() < AROUND && (h.cy - mid.1).abs() < AROUND {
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
            let from = if kind == 3 { inside(g, &mut rng, mid, made % 2, &mut near) } else { outdoors(g, &mut rng, mid, AROUND, &mut near) };
            let to = match kind {
                0 => outdoors(g, &mut rng, mid, AROUND, &mut near),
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
                for v in [tick as u64, p[0].to_bits(), p[1].to_bits(), p[2].to_bits(), lost as u64] {
                    w.print = mix(w.print, v);
                }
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
    w
}

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(1099511628211)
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
        let from = match outdoors(g, &mut rng, (to[0], to[1]), AROUND, &mut near) {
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

struct Leaves {
    doors: usize, // open doors whose leaf stands in the room,
    ways: usize,  // ways past them, from either side,
    came: usize,  // those that arrived,
    shut: usize,  // and after how many the door was shut
    kept: usize,  // doors the player is not offered to shut while an NPC stands in them, but is without him
}

// Furniture from the end of an open door's leaf to the far wall: who wants to get to its other side has to shut the door, as somebody who came in from outside
// and finds a chair beside the leaf. At `most` doors of a town.
fn leaves(g: &mut Game, mid: (f64, f64), most: usize) -> Leaves {
    let mut out = Leaves { doors: 0, ways: 0, came: 0, shut: 0, kept: 0 };
    let mut near = Vec::new();
    for (i, k) in buildings(g, mid) {
        for n in 0..g.world.slots[i].open[k].doors.len() {
            if out.doors >= most {
                return out;
            }
            let at = DoorAt { slot: i, house: k, n: n };
            let (spec, leaf, z, piece) = {
                let h = &g.world.slots[i].open[k];
                let d = &h.doors[n];
                let c = &h.cuts[d.cut];
                if !d.in_way || d.hp <= 0.0 || c.floor != 0 {
                    continue;
                }
                let (z, wall) = (h.floor_z(0), (c.t0 + c.t1) * 0.5);
                let mut b = d.rest;
                b.z0 = z;
                b.z1 = z + 40.0;
                if c.along_i {
                    if (b.f0 + b.f1) * 0.5 > wall { (b.f0, b.f1) = (b.f1, h.f1) } else { (b.f0, b.f1) = (h.f0, b.f0) }
                } else {
                    if (b.a0 + b.a1) * 0.5 > wall { (b.a0, b.a1) = (b.a1, h.a1) } else { (b.a0, b.a1) = (h.a0, b.a0) }
                }
                (h.spec, d.rest, z, b)
            };
            let (a, f) = ((leaf.a0 + leaf.a1) * 0.5, (leaf.f0 + leaf.f1) * 0.5);
            let along_a = g.world.slots[i].open[k].cuts[g.world.slots[i].open[k].doors[n].cut].along_i;
            let place = |v: f64| {
                let (x, y) = if along_a { housewalk::to_world(&spec, a + v, f) } else { housewalk::to_world(&spec, a, f + v) };
                [x, y, z]
            };
            g.world.set_door(at, false);
            // (with the door shut there has to be a way straight across)
            if (0..11).any(|s| !unmoved(g, place(-30.0 + 6.0 * s as f64), 11.0, &mut near)) {
                continue;
            }
            out.doors += 1;
            g.world.slots[i].open[k].pieces.push(piece);
            for (from, to) in [(place(-30.0), place(30.0)), (place(30.0), place(-30.0))] {
                g.world.set_door(at, true);
                let s = g.survival.as_mut().unwrap();
                let id = s.npc_spawn(&g.world, newcomer(from, true));
                let e = s.npcs.at(id).unwrap();
                s.npcs.list[e].driver = Driver::Own(follow, Vec::new());
                s.npcs.list[e].going.go_to(Spot { what: POST, id: 1, at: to, worth: 1.0, side: 0 });
                let mut came = false;
                for _ in 0..240 {
                    step(g);
                    let s = survival(g);
                    let e = s.npcs.at(id).unwrap();
                    if s.npcs.list[e].going.there {
                        came = true;
                        break;
                    }
                }
                out.ways += 1;
                out.came += came as usize;
                out.shut += !g.world.slots[i].open[k].doors[n].open as usize;
                survival(g).npcs.list.clear();
            }
            g.world.slots[i].open[k].pieces.pop();
            // the player before the open door, somebody in it and nobody
            g.world.set_door(at, true);
            let hole = g.world.door_place(at);
            let me = {
                let (ha, hf) = housewalk::to_local(&spec, hole.0, hole.1);
                if along_a { housewalk::to_world(&spec, ha, hf + if f > hf { 40.0 } else { -40.0 }) } else { housewalk::to_world(&spec, ha + if a > ha { 40.0 } else { -40.0 }, hf) }
            };
            let s = g.survival.as_mut().unwrap();
            s.player.x = me.0;
            s.player.y = me.1;
            s.player.z = z;
            s.gaze = atan2((me.0 - hole.0) as f32, (me.1 - hole.1) as f32);
            s.player.yaw = s.gaze;
            let free = s.find_door(&g.world, 1.0e9).map_or(false, |u| u.at == at && u.open && !u.occupied);
            s.npc_spawn(&g.world, newcomer([hole.0, hole.1, z], true));
            let held = s.find_door(&g.world, 1.0e9).map_or(false, |u| u.at == at && u.occupied);
            out.kept += (free && held) as usize;
            s.npcs.list.clear();
            g.world.set_door(at, false);
        }
    }
    out
}

// Every direction said to be free is walked for a second: how many there were, and how many of them were blocked.
fn room(g: &mut Game, seed: u32, mid: (f64, f64), spread: f64, say: bool) -> (usize, usize, u64) {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    let mut body = Character::new();
    let (mut free, mut blocked) = (0, 0);
    let mut print = 0;
    for round in 0..120 {
        let at = if round % 4 == 3 && spread >= AROUND { inside(g, &mut rng, mid, 0, &mut near) } else { outdoors(g, &mut rng, mid, spread, &mut near) };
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
            print = mix(print, far[k].to_bits() as u64);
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
    (free, blocked, print)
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
fn cover(g: &mut Game, seed: u32, mid: (f64, f64), town: f64, fights: usize, say: bool, found: &mut Vec<[f64; 3]>) -> Covered {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    let mut out: Vec<Spot> = Vec::new();
    let mut c = Covered { fights: 0, with: 0, spots: 0, seen: 0, stood: 0, round: 0, sides: [0; 3], print: 0, time: 0.0 };
    while c.fights < fights {
        let at = match outdoors(g, &mut rng, mid, town.min(AROUND), &mut near) {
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
            found.push(s.at);
        }
    }
    c
}

struct Cost {
    plans: u32,
    looked: u32, // squares, in all of them
    plan: f64,  // seconds of the calls that planned,
    ways: f64,  // of all calls,
    rooms: f64, // and of the rooms
    calls: u32,
    steps: u32,
}

// `many` of them walking: the check steps them itself, so that only what is asked for here is timed.
fn cost(g: &mut Game, list: &Vec<Trip>, many: usize) -> Cost {
    let mut c = Cost { plans: 0, looked: 0, plan: 0.0, ways: 0.0, rooms: 0.0, calls: 0, steps: 0 };
    let mut ids: Vec<u32> = Vec::new();
    let mut body = Character::new();
    let mut near = Vec::new();
    let mut turn = 0;
    let looked = survival(g).npcs.ways.looked;
    for k in 0..many {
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
    c.looked = survival(g).npcs.ways.looked.wrapping_sub(looked);
    survival(g).npcs.list.clear();
    c
}

// The best of three times, which a busy machine spoils the least: a plan and a frame of 1/60 s, in ms.
fn timed(g: &mut Game, list: &Vec<Trip>, many: usize) -> (Cost, f64, f64) {
    let (mut plan, mut frame) = (1.0e9f64, 1.0e9f64);
    let mut last = cost(g, list, many);
    for round in 0..3 {
        if round > 0 {
            last = cost(g, list, many);
        }
        plan = plan.min(last.plan / last.plans.max(1) as f64 * 1000.0);
        frame = frame.min((last.ways + last.rooms) / (last.steps as f64 / 30.0 * 60.0) * 1000.0);
    }
    (last, plan, frame)
}

// What stands round a town, by kind.
fn kinds(g: &Game, mid: (f64, f64)) -> String {
    let mut n = [0usize; 10];
    for s in g.world.slots.iter() {
        for o in s.obs.iter() {
            if (o.x - mid.0).abs() < AROUND && (o.y - mid.1).abs() < AROUND {
                n[o.kind as usize] += 1;
            }
        }
    }
    let names = ["houses", "trunks", "rocks", "poles", "cars", "fences and hedges", "boats", "posts and pumps", "blocks", "bicycles"];
    let mut said = String::new();
    for k in 0..10 {
        said.push_str(&format!("{}{} {}", if k > 0 { ", " } else { "" }, n[k], names[k]));
    }
    said
}

// To places of cover and on from there: `spots` are hard against something.
fn by_cover(g: &mut Game, seed: u32, mid: (f64, f64), spots: &Vec<[f64; 3]>, say: bool) -> (usize, usize) {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    let mut list = Vec::new();
    let mut k = 0;
    while list.len() < 40 && k < spots.len() {
        let spot = spots[k];
        k += 7;
        if let Some(p) = outdoors(g, &mut rng, (spot[0], spot[1]), 700.0, &mut near) {
            if flat(spot, p) >= 200.0 && (spot[0] - mid.0).abs() < AROUND && (spot[1] - mid.1).abs() < AROUND {
                list.push(Trip { kind: 0, from: spot, from_in: false, to: p });
                list.push(Trip { kind: 0, from: p, from_in: false, to: spot });
            }
        }
    }
    let w = walk_all(g, &list, say);
    (w.arrived[0], w.all[0])
}

// Two ways longer than the squares of one search reach.
fn far_ways(g: &Game, seed: u32, mid: (f64, f64)) -> Vec<Trip> {
    let mut rng = Rng::new(seed);
    let mut near = Vec::new();
    let mut list = Vec::new();
    for _ in 0..4000 {
        if list.len() == 2 {
            break;
        }
        if let (Some(a), Some(b)) = (outdoors(g, &mut rng, mid, AROUND, &mut near), outdoors(g, &mut rng, mid, AROUND, &mut near)) {
            let d = flat(a, b);
            if d >= 2300.0 && d <= 2800.0 {
                list.push(Trip { kind: 0, from: a, from_in: false, to: b });
            }
        }
    }
    list
}

fn plant(g: &mut Game, o: Obstacle) {
    if let Some(i) = g.world.get((o.x / 1000.0).floor() as i32, (o.y / 1000.0).floor() as i32) {
        g.world.slots[i].obs.push(o);
    }
}

// Dead ends a little wider than a body, on open ground: at several places against the squares of a search, so that in some of them no square is free.
fn slots(g: &mut Game, mid: [f64; 3], say: bool) -> (usize, usize) {
    let kept: Vec<usize> = g.world.slots.iter().map(|s| s.obs.len()).collect();
    let mut list = Vec::new();
    for k in 0..8 {
        let (x, y) = (mid[0] + ((k % 2) as f64) * 300.0 - 150.0, mid[1] + ((k / 2) as f64) * 123.0 - 185.0);
        let z = g.world.footing(x, y);
        // two sides and a back, open towards +x
        for (dx, dy, hu, hv) in [(0.0, -17.0, 20.0, 3.0), (0.0, 17.0, 20.0, 3.0), (-23.0, 0.0, 3.0, 20.0)] {
            let mut o = Obstacle::new(KIND_FENCE);
            o.x = x + dx;
            o.y = y + dy;
            o.hu = hu;
            o.hv = hv;
            o.z0 = z;
            o.top = z + 36.0;
            plant(g, o);
        }
        // from its far end to a place behind it
        let (fx, tx) = (x - 4.0, x - 120.0);
        list.push(Trip { kind: 0, from: [fx, y, g.world.footing(fx, y)], from_in: false, to: [tx, y, g.world.footing(tx, y)] });
    }
    let w = walk_all(g, &list, say);
    for (i, s) in g.world.slots.iter_mut().enumerate() {
        s.obs.truncate(kept[i]);
    }
    (w.arrived[0], w.all[0])
}

// A row of workbenches that somebody crafted, across every way, on open ground: one goes round it.
fn benches(g: &mut Game, mid: [f64; 3], say: bool) -> (usize, usize) {
    let mut list = Vec::new();
    for k in 0..5 {
        let y = mid[1] + (k as f64 - 2.0) * 50.0;
        let z = g.world.footing(mid[0], y);
        let bench = CraftProp { id: 0, kind: PROP_WORKBENCH, x: mid[0], y: y, z: z, yaw: TWO_PI * 0.25, age: 0.0, hp: 16.0, on: false };
        let _ = survival(g).craft.put_prop(bench);
        for side in [-1.0, 1.0] {
            let end = |far: f64| [mid[0] + far * side, y, g.world.footing(mid[0] + far * side, y)];
            list.push(Trip { kind: 0, from: end(130.0), from_in: false, to: end(-130.0) });
        }
    }
    step(g);
    let w = walk_all(g, &list, say);
    survival(g).craft.props.clear();
    step(g);
    (w.arrived[0], w.all[0])
}

// A wood with rocks and two fences where nothing stood: ways through it, room in it and cover among it.
fn wood(t: &mut Tally, g: &mut Game, town: (f64, f64), say: bool) {
    let mut rng = Rng::new(31);
    let mut near = Vec::new();
    let mut mid = None;
    for _ in 0..4000 {
        if let Some(p) = outdoors(g, &mut rng, town, AROUND, &mut near) {
            g.world.obstacles_near(p[0], p[1], 360.0, &mut near);
            if near.is_empty() && g.world.water_over(p[0] + 300.0, p[1]) <= 0.0 && g.world.water_over(p[0] - 300.0, p[1]) <= 0.0 {
                mid = Some(p);
                break;
            }
        }
    }
    let mid = match mid {
        Some(p) => p,
        None => return t.line(false, "a wood: no open ground for it"),
    };
    let (came, of) = slots(g, mid, say);
    t.line(came == of, &format!("out of dead ends a little wider than a body: {} of {}", came, of));
    let (came, of) = benches(g, mid, say);
    t.line(came == of, &format!("round a row of crafted workbenches: {} of {}", came, of));
    for k in 0..70 {
        let x = mid[0] + (rng.next_f32() as f64 * 2.0 - 1.0) * 250.0;
        let y = mid[1] + (rng.next_f32() as f64 * 2.0 - 1.0) * 250.0;
        let z = g.world.footing(x, y);
        let o = if k < 56 { Obstacle::circle(KIND_TRUNK, x, y, 6.0 + 8.0 * rng.next_f32() as f64, z, z + 160.0) } else { Obstacle::circle(KIND_ROCK, x, y, 20.0 + 20.0 * rng.next_f32() as f64, z, z + 46.0) };
        plant(g, o);
    }
    for side in [-1.0, 1.0] {
        let mut o = Obstacle::new(KIND_FENCE);
        o.x = mid[0] + side * 120.0;
        o.y = mid[1] + side * 60.0;
        o.hu = 3.0;
        o.hv = 170.0;
        o.z0 = g.world.footing(o.x, o.y);
        o.top = o.z0 + 36.0;
        plant(g, o);
    }
    // straight through, from one side to the other
    let mut list = Vec::new();
    for k in 0..24 {
        let a = TWO_PI * k as f32 / 24.0;
        let end = |way: f64| {
            let (x, y) = (mid[0] + cos(a) as f64 * 330.0 * way, mid[1] + sin(a) as f64 * 330.0 * way);
            [x, y, g.world.footing(x, y)]
        };
        let (from, to) = (end(1.0), end(-1.0));
        if unmoved(g, from, 16.0, &mut near) && unmoved(g, to, 16.0, &mut near) {
            list.push(Trip { kind: 0, from: from, from_in: false, to: to });
        }
    }
    let w = walk_all(g, &list, say);
    t.line(w.all[0] >= 16 && w.arrived[0] * 100 >= w.all[0] * 95 && w.walled == 0, &format!("a wood: {} of {} ways through trunks, rocks and fences arrive in time", w.arrived[0], w.all[0]));
    let at = (mid[0], mid[1]);
    let (free, blocked, _) = room(g, 33, at, 260.0, say);
    t.line(free > 100 && blocked == 0, &format!("a wood: room: {} of {} directions said to be free were blocked", blocked, free));
    let mut found = Vec::new();
    let c = cover(g, 35, at, 240.0, 60, say, &mut found);
    t.line(c.spots > 0 && c.seen == 0 && c.stood == 0 && c.round == 0 && c.with * 5 >= c.fights * 4, &format!("a wood: cover in {} of {} fights, {} places ({} over the top); {} do not hide, {} cannot be stood on, {} have no line to the side", c.with, c.fights, c.spots, c.sides[1], c.seen, c.stood, c.round));
}

pub fn run(t: &mut Tally) {
    let args: Vec<String> = std::env::args().collect();
    let only = if args.len() > 2 { args[2].parse::<usize>().ok() } else { None };
    let say = args.len() > 3;
    let began = Instant::now();
    let at = places();
    let (mut arrived, mut all, mut walled) = (0, 0, 0);
    let mut twice = false;
    let mut leafed = 0;
    for k in 0..at.len() {
        if only.map_or(false, |o| o != k) {
            continue;
        }
        let mid = (at[k].0, at[k].1);
        let streets = at[k].2.min(AROUND); // (made-up fights are within this of the middle)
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
        println!("      town {} at {:.0} {:.0}, {} open houses; round it {}", k, mid.0, mid.1, houses(&g, mid).len(), kinds(&g, mid));
        println!("      {}; {} lost; the slowest took {:.0} % of its time", said, w.lost, w.slowest * 100.0);
        t.line(opened > 0, &format!("town {}: {} doors were opened on the way", k, opened));
        let (free, blocked, rooms) = room(&mut g, 5 + k as u32, mid, AROUND, say);
        t.line(free > 100 && blocked == 0, &format!("town {}: room: {} of {} directions said to be free were blocked within a second's walk", k, blocked, free));
        let mut spots = Vec::new();
        let c = cover(&mut g, 9 + k as u32, mid, streets, 100, say, &mut spots);
        t.line(c.spots > 0 && c.seen == 0 && c.stood == 0 && c.round == 0, &format!("town {}: cover: {} places ({} right, {} over the top, {} left); {} do not hide, {} cannot be stood on, {} have no line to the side", k, c.spots, c.sides[0], c.sides[1], c.sides[2], c.seen, c.stood, c.round));
        t.line(c.with * 5 >= c.fights * 4, &format!("town {}: cover in {} of {} fights", k, c.with, c.fights));
        if !twice {
            twice = true;
            // the same again, from the start
            let mut g = town(mid);
            let list = trips(&g, 71 + k as u32, mid);
            let again = walk_all(&mut g, &list, false);
            let (_, _, more) = room(&mut g, 5 + k as u32, mid, AROUND, false);
            let d = cover(&mut g, 9 + k as u32, mid, streets, 100, false, &mut Vec::new());
            t.line((again.print, more, d.print) == (w.print, rooms, c.print), "the same run twice gives the same numbers: ticks and places of every way, room and cover");
        }
        let (came, of) = by_cover(&mut g, 41 + k as u32, mid, &spots, say);
        t.line(of >= 24 && came * 100 >= of * 95, &format!("town {}: {} of {} ways to and from places of cover arrive in time", k, came, of));
        let kept_out = barred(&mut g, 13 + k as u32, mid);
        t.line(kept_out, &format!("town {}: a barred house is a wall: no way in, and one says so", k));
        let l = leaves(&mut g, mid, 6);
        leafed += l.doors;
        t.line(l.came == l.ways && l.shut == l.ways, &format!("town {}: {} of {} ways past the leaf of an open door arrive, {} by shutting it", k, l.came, l.ways, l.shut));
        t.line(l.kept == l.doors, &format!("town {}: nobody shuts a door on one who stands in it: {} of {}", k, l.kept, l.doors));
        // what it takes: counted and judged, timed and printed
        let (spent, plan, frame) = timed(&mut g, &list, 24);
        let secs = spent.steps as f64 / 30.0;
        let rate = spent.plans as f64 / secs / 24.0;
        let squares = spent.looked / spent.plans.max(1);
        println!("      cost (best of 3): a plan {:.3} ms (aim: under 0.15), 24 walking {:.3} ms a frame of 1/60 s (aim: under 0.2); room {:.3} ms a call, cover {:.3} ms a call", plan, frame, spent.rooms / spent.calls.max(1) as f64 * 1000.0, c.time / c.fights.max(1) as f64 * 1000.0);
        t.line(rate < 2.5 && squares < 600, &format!("town {}: {:.1} plans a second for each, of {} squares on average", k, rate, squares));
        let far = far_ways(&g, 51 + k as u32, mid);
        let w = walk_all(&mut g, &far, say);
        t.line(w.all[0] == 2 && w.arrived[0] == 2 && w.walled == 0, &format!("town {}: {} of {} ways of 2300 to 2800 units arrive in time", k, w.arrived[0], w.all[0]));
        if far.len() == 2 {
            let (spent, plan, _) = timed(&mut g, &far, 2);
            println!("      their plans: {} squares on average, {:.3} ms each", spent.looked / spent.plans.max(1), plan);
        }
        if k == 0 {
            wood(t, &mut g, mid, say);
        }
    }
    t.line(leafed > 0 || only.is_some(), &format!("{} doors with a leaf that stands in the room", leafed));
    t.line(all > 0 && arrived * 100 >= all * 95, &format!("{} of {} ways arrive in time", arrived, all));
    t.line(walled == 0, &format!("{} end inside a wall", walled));
    println!("      all of it took {:.0} ms", began.elapsed().as_secs_f64() * 1000.0);
}
