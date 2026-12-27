// The zombies of the island, as its players are told of them (docs/design/multiplayer.md, "Slice 4"): whether everybody is told the same, where they
// come into the world, whether they walk through walls, whom they go for, and what so many of them cost a server whose players are in sixteen places.
// tools/check-horde.sh runs it. The players are put into towns in the save (ladder.rs has how), since nobody lives where one arrives.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use fangnet::{Socket, State};
use netplay::PROTOCOL;
use survival::foe;
use wire_rs::ask::{self, Ask};
use wire_rs::near;
use wire_rs::tell::{self, Tell};
use worldlib::character::BODY_RADIUS;
use worldlib::farforest::towns_near;
use worldlib::horde::{resident_home, Herd};
use worldlib::survive_foes::wall_radius;
use worldlib::throng::{DOWN, HUNTS, LUNGES, SEES};
use worldlib::walker::{self, lies_at};
use worldlib::world::World;

use crate::ladder::{end, players, put_in};
use crate::{way, way_within, Check, Client, Dice, Stage3, Task};

pub const HERD: u8 = 15; // the first byte of that message
const NEVER: f64 = 300.0; // nobody comes into the world as near as this, nor in sight within
const IN_VIEW: f64 = 1900.0;
const FASTEST: f64 = 24.0; // game units in the two steps from one report to the next: a feral's rush and somebody's elbow

// ... and in two steps of its lunge (foe.rs), with that elbow.
fn fastest_lunge(kind: u8) -> f64 {
    let a = foe::def(kind).attack;
    a.lunge_distance / (a.lunge_time * 15.0) + 12.0
}

#[derive(Clone, Copy, PartialEq)]
pub struct Z {
    pub id: u32,
    pub at: [f64; 3],
    pub turn: u8,
    pub kind: u8,
    pub state: u8,
}

pub struct Report {
    pub now: f64,
    pub step: u32,
    pub area: [i32; 2],
    pub list: Vec<Z>,
}

impl Report {
    pub fn of(now: f64, m: &[u8]) -> Report {
        match tell::read(m) {
            Some(Tell::Herd { step, area_x, area_y, list }) => Report {
                now: now,
                step: step,
                area: [area_x as i32 - 32768, area_y as i32 - 32768],
                list: list.iter().map(|z| { let p = lies_at([near::whole(z.x, area_x), near::whole(z.y, area_y), near::whole_up(z.z)]); Z { id: z.id, at: [p.0, p.1, p.2], turn: z.turn, kind: z.kind, state: z.state } }).collect(),
            },
            _ => Report { now: now, step: 0, area: [0, 0], list: Vec::new() },
        }
    }
}

pub fn flat(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// The middles of the towns, the nearest to the landing first, no two so near that they share zombies.
pub(crate) fn middles(world: &World) -> Vec<(f64, f64)> {
    middles_by(world, false)
}

// The same with the real towns before villages and hamlets, which have few zombies or hardly any (foe.rs, "who lives where").
pub(crate) fn crowded(world: &World) -> Vec<(f64, f64)> {
    middles_by(world, true)
}

fn middles_by(world: &World, large_first: bool) -> Vec<(f64, f64)> {
    let home = walker::landing(world);
    let r = 250000.0;
    let mut towns = Vec::new();
    towns_near(&world.seed, home.0 - r, home.1 - r, home.0 + r, home.1 + r, &mut towns);
    let far = |p: &(f64, f64)| (p.0 - home.0).hypot(p.1 - home.1);
    let mut all: Vec<(i32, (f64, f64))> = towns.iter().map(|t| (if large_first { -t.class } else { 0 }, ((t.cx as f64) * 960.0, (t.cy as f64) * 960.0))).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then(far(&a.1).partial_cmp(&far(&b.1)).unwrap()));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (_, t) in all {
        if out.iter().all(|o| (o.0 - t.0).hypot(o.1 - t.1) > 9000.0) {
            out.push(t);
        }
    }
    out
}

// Where one can stand in the open, the nearest to a place; several, a little apart.
fn open_spots(s: &mut Stage3, at: (f64, f64), count: usize) -> Vec<(f64, f64, f64)> {
    s.settle_round(at.0, at.1, 1);
    let mut near = Vec::new();
    let mut out: Vec<(f64, f64, f64)> = Vec::new();
    for ring in 0..18 {
        for k in 0..16 {
            let a = (k as f64) * 0.3927;
            let (x, y) = (at.0 + 50.0 * (ring as f64) * a.cos(), at.1 + 50.0 * (ring as f64) * a.sin());
            let (mut px, mut py) = (x, y);
            let z = s.world.footing(x, y);
            if out.len() < count && out.iter().all(|o| (o.0 - x).hypot(o.1 - y) > 45.0) && s.world.water_over(x, y) <= 0.0 && s.world.house_surface(x, y, z).is_none() && !s.world.collide_circle(&mut px, &mut py, BODY_RADIUS + 12.0, z, &mut near) {
                out.push((x, y, z));
            }
        }
    }
    out
}

// The k-th player who has come is put into the town named k-th.
pub fn towns(world: World, save: &str, kept: &str, which: &[String]) {
    let mut check = Check::new();
    let which: Vec<usize> = which.iter().map(|w| w.parse().unwrap()).collect();
    let mids = crowded(&world);
    let mut s = Stage3::new(world, 0.0, 0.0);
    let mut free: HashMap<usize, Vec<(f64, f64, f64)>> = HashMap::new();
    let mut spots = Vec::new();
    let mut next = 0;
    for w in which.iter() {
        // (a town whose middle is under water or built over is passed by)
        if !free.contains_key(w) {
            while next < mids.len() {
                next += 1;
                let list = open_spots(&mut s, mids[next - 1], 4);
                if list.len() == 4 {
                    free.insert(*w, list);
                    break;
                }
            }
        }
        if let Some(p) = free.get_mut(w).and_then(|l| if l.is_empty() { None } else { Some(l.remove(0)) }) {
            spots.push(p);
        }
    }
    let moved = put_in(save, kept, &spots);
    check.line(moved == which.len(), &format!("{} of them are put into {} towns in the save", moved, free.len()));
    end(&check);
}

fn all_in(s: &mut Stage3, url: &str, word: &str, stamp: u32, kept: &str) -> bool {
    for (k, (key, _)) in players(kept).iter().enumerate() {
        let mut c = Client::new(url, &format!("L{}", k), word, key.clone(), stamp);
        c.herds = Some(Vec::new());
        s.clients.push(c);
    }
    s.until(20.0, |s| s.clients.iter().all(|c| c.here() && c.led.placed))
}

pub fn herds(c: &Client) -> &[Report] {
    c.herds.as_ref().map_or(&[], |h| h.as_slice())
}

// The zombies that the player has been told of last.
pub fn latest(c: &Client) -> Vec<Z> {
    herds(c).last().map_or(Vec::new(), |r| r.list.clone())
}

fn walks_after(z: &Z) -> bool {
    z.state == SEES || z.state == HUNTS
}

// (also while it draws back, lunges and gets its breath: standin.rs)
fn is_after(z: &Z) -> bool {
    z.state == SEES || (z.state >= HUNTS && z.state != DOWN)
}

// The first player goes to where zombies are, until one is after it.
pub fn draw_one(s: &mut Stage3) -> bool {
    let end = s.now() + 40.0;
    let mut next = 0.0;
    let mut tries = 0;
    while s.now() < end {
        let me = s.clients[0].place();
        if latest(&s.clients[0]).iter().any(|z| z.state == SEES && flat(&z.at, &me) < IN_VIEW) {
            s.clients[0].task = Task::Stand;
            return true;
        }
        if s.now() >= next {
            next = s.now() + 3.0;
            let p = s.clients[0].place();
            let mut them = latest(&s.clients[0]);
            them.sort_by(|a, b| flat(&a.at, &p).partial_cmp(&flat(&b.at, &p)).unwrap());
            // (the nearest may be behind walls, and stay so: every third time it goes for others)
            tries += 1;
            for z in them.iter().skip(if tries % 3 == 0 { 4 } else { 0 }).take(6) {
                if let Some(w) = way_within(&s.world, p, (z.at[0], z.at[1]), None, 60_000) {
                    s.clients[0].way = w;
                    s.clients[0].task = Task::Follow;
                    break;
                }
            }
        }
        s.frame(false);
    }
    false
}

// Three players: two in one town, the third in another.
pub fn meet(world: World, stamp: u32, url: &str, word: &str, kept: &str, folk: &str) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 20.0, 5.0);
    let there = all_in(&mut s, url, word, stamp, kept);
    check.line(there, "two players stand in one town and a third in another");
    if !there {
        end(&check);
    }
    let from = s.now();
    s.until(15.0, |s| latest(&s.clients[0]).len() > 4 && latest(&s.clients[2]).len() > 4);
    check.line(latest(&s.clients[0]).len() > 4 && latest(&s.clients[2]).len() > 4, &format!("after {:.1} s there are {} zombies round the two and {} round the third", s.now() - from, latest(&s.clients[0]).len(), latest(&s.clients[2]).len()));
    s.run(6.0, false);

    // ---- the first draws one, the other one comes along: it comes up to the first, has hold of them, and goes for the other one
    s.clients[0].dodges = true;
    let seen = draw_one(&mut s) || draw_one(&mut s);
    s.clients[0].dodges = false;
    check.line(seen, "a player who goes near one is seen by it");
    let mut p = s.clients[0].place();
    let mut near = 1.0e9f64;
    let mut was: Vec<u32> = Vec::new();
    let mut gone = 0.0;
    let mut turned = String::new();
    let mut next = 0.0;
    let end_by = s.now() + 60.0;
    while s.now() < end_by && turned.is_empty() {
        let now = s.now();
        let (me, q) = (s.clients[0].place(), s.clients[1].place());
        if gone == 0.0 && now >= next {
            next = now + 2.0;
            // (the other one stays a few steps behind, or it might be the first)
            s.clients[1].task = Task::Stand;
            if flat(&q, &p) > 260.0 {
                if let Some(mut w) = way(&s.world, q, (p[0], p[1])) {
                    let keep = w.iter().position(|w| (w.0 - p[0]).hypot(w.1 - p[1]) < 200.0).unwrap_or(w.len());
                    w.truncate(keep.max(1));
                    s.clients[1].way = w;
                    s.clients[1].task = Task::Follow;
                }
                s.last = s.now();
            }
            // (one that lost sight of them is looked for again)
            if !latest(&s.clients[0]).iter().any(|z| is_after(z)) {
                s.clients[0].dodges = true;
                draw_one(&mut s);
                s.clients[0].dodges = false;
            }
        }
        s.frame(false);
        for z in latest(&s.clients[0]).iter().filter(|z| is_after(z) && gone == 0.0 && (z.at[2] - me[2]).abs() < 40.0) {
            near = near.min(flat(&z.at, &me));
        }
        if gone == 0.0 && s.clients[0].session.caught > 0 {
            gone = s.now();
            // (it may have been caught on the run, in draw_one: who was after it, and where, is in what it was told before)
            let c = &s.clients[0];
            let end = c.jumps.last().cloned().unwrap_or(gone);
            for r in herds(c).iter().rev().filter(|r| r.now < end).take_while(|r| r.now > end - 3.0) {
                if let Some((_, q)) = c.trail.iter().find(|t| t.0 >= r.now) {
                    for z in r.list.iter().filter(|z| is_after(z) && (z.at[2] - q[2]).abs() < 40.0 && flat(&z.at, q) < 200.0) {
                        if was.is_empty() {
                            p = *q;
                        }
                        near = near.min(flat(&z.at, q));
                        if !was.contains(&z.id) {
                            was.push(z.id);
                        }
                    }
                }
            }
            s.clients[1].task = Task::Stand;
        }
        if gone > 0.0 {
            let q = s.clients[1].place();
            // (it may stand round a corner: then it goes to where one of them is, or the first one was)
            if now > gone + 6.0 && now >= next && !latest(&s.clients[1]).iter().any(|z| is_after(z) && flat(&z.at, &q) < 400.0) {
                next = now + 6.0;
                let to = latest(&s.clients[1]).iter().find(|z| was.contains(&z.id)).map_or((p[0], p[1]), |z| (z.at[0], z.at[1]));
                if let Some(w) = way(&s.world, q, to).or_else(|| way(&s.world, q, (p[0], p[1]))) {
                    s.clients[1].way = w;
                    s.clients[1].task = Task::Follow;
                }
                s.last = s.now();
            }
            if s.clients[1].session.caught > 0 {
                turned = String::from("has hold of them");
            } else if latest(&s.clients[1]).iter().any(|z| was.contains(&z.id) && is_after(z) && flat(&z.at, &q) < 90.0) {
                turned = String::from("stands by them");
            } else if s.now() > gone + 45.0 {
                break;
            }
        }
    }
    check.line(near < 60.0, &format!("it comes up to the player ({:.1} m)", near * 0.03));
    check.line(gone > 0.0 && !was.is_empty() && !turned.is_empty(), &format!("the player is caught and gone, whom {} were after, and {:.1} s later one of them {}: the other one, who was near", was.len(), s.now() - gone, if turned.is_empty() { "has not come to" } else { turned.as_str() }));
    s.run(3.0, false);

    // ---- what the messages of all that time say
    let (a, b) = (herds(&s.clients[0]), herds(&s.clients[1]));
    let theirs: HashMap<u32, &Report> = b.iter().map(|r| (r.step, r)).collect();
    let (mut both, mut other, mut same) = (0, 0, 0);
    for r in a.iter() {
        if let Some(o) = theirs.get(&r.step) {
            both += 1;
            let list: HashMap<u32, Z> = o.list.iter().map(|z| (z.id, *z)).collect();
            for z in r.list.iter() {
                let c = [(z.at[0] / 1000.0).floor() as i32, (z.at[1] / 1000.0).floor() as i32];
                match list.get(&z.id) {
                    Some(q) if q == z => same += 1,
                    Some(_) => other += 1,
                    // (one that the other is too far from)
                    None => other += ((c[0] - o.area[0]).abs() <= 2 && (c[1] - o.area[1]).abs() <= 2) as u32,
                }
            }
        }
    }
    check.line(both > 100 && same > 1000 && other == 0, &format!("the two are told the same: {} zombies in {} reports, {} of them otherwise", same, both, other));
    let (mut twice, mut out, mut leaps, mut fastest, mut most) = (0, 0, 0, 0.0f64, 0);
    let mut kinds: HashMap<u32, u8> = HashMap::new();
    let mut other_kind = 0;
    let mut leap = String::new();
    let mut walls = Vec::new();
    let mut walled = 0;
    let (mut least, mut then, mut beside) = (1.0e9f64, 0, 0); // how near one was to its player, by where the server had both in the same step
    let all: Vec<HashMap<u32, [f64; 3]>> = s.clients.iter().map(|c| c.mine.iter().cloned().collect()).collect();
    let mut squeezed = 0;
    for (n, c) in s.clients.iter().enumerate() {
        let own = &all[n];
        let mut was: HashMap<u32, (u32, [f64; 3], u8)> = HashMap::new();
        for r in herds(c) {
            let ids: HashSet<u32> = r.list.iter().map(|z| z.id).collect();
            twice += r.list.len() - ids.len();
            most = most.max(r.list.len());
            for z in r.list.iter() {
                if let Some(p) = own.get(&r.step) {
                    let d = flat(&z.at, p);
                    if (z.at[2] - p[2]).abs() < 38.0 && d < 60.0 {
                        beside += 1;
                        // (one with a wall behind it cannot make way: neither can it in single player)
                        let out = foe::PLAYER_RADIUS + foe::def(z.kind).radius - foe::PLAYER_OVERLAP;
                        let (gx, gy) = (p[0] + (z.at[0] - p[0]) / d.max(1.0e-6) * out, p[1] + (z.at[1] - p[1]) / d.max(1.0e-6) * out);
                        let (mut x, mut y) = (gx, gy);
                        if d < 18.0 && s.world.collide_circle(&mut x, &mut y, wall_radius(z.kind), z.at[2], &mut walls) && (x - gx).hypot(y - gy) > 1.0 {
                            walled += 1;
                        } else if d < least {
                            least = d;
                            then = z.state;
                        }
                    }
                }
                let c = [(z.at[0] / 1000.0).floor() as i32, (z.at[1] / 1000.0).floor() as i32];
                out += ((c[0] - r.area[0]).abs() > 3 || (c[1] - r.area[1]).abs() > 3) as u32;
                other_kind += (*kinds.entry(z.id).or_insert(z.kind) != z.kind) as u32;
                if let Some((step, p, state)) = was.insert(z.id, (r.step, z.at, z.state)) {
                    if r.step == step + 2 {
                        let d = flat(&p, &z.at);
                        if d > if z.state == LUNGES || state == LUNGES { fastest_lunge(z.kind) } else { FASTEST } {
                            // (with a wall at its back it cannot make way for a player who walks into it, until they are past its middle: then it comes out on their
                            // other side, as in single player)
                            let (mut x, mut y) = (p[0], p[1]);
                            let wall = s.world.collide_circle(&mut x, &mut y, wall_radius(z.kind) + 8.0, p[2], &mut walls);
                            let touched = all.iter().any(|a| [step, r.step].iter().any(|t| a.get(t).map_or(false, |q| flat(q, &p) < 60.0 && (q[2] - p[2]).abs() < 40.0)));
                            if wall && touched && d < 90.0 {
                                squeezed += 1;
                                continue;
                            }
                            leaps += 1;
                            if let (Some(a), Some(b)) = (own.get(&step), own.get(&r.step)) {
                                leap = format!("; {:.2} m, in state {} and then {}, {:.2} and {:.2} m from a player who went {:.2} m", d * 0.03, state, z.state, flat(&p, a) * 0.03, flat(&z.at, b) * 0.03, flat(a, b) * 0.03);
                            }
                        }
                        fastest = fastest.max(d);
                    }
                }
            }
        }
    }
    check.line(twice == 0 && other_kind == 0 && most < 512, &format!("each is there once, and stays what it is ({} different ones, {} at once at the most)", kinds.len(), most));
    check.line(out == 0, "nobody is told of one more than three chunks away");
    check.line(least > 18.0 && beside > 2, &format!("none is ever inside the player, whatever both do: {:.2} m at the least, in state {}, of {} looks at one beside them ({} more with a wall behind it)", least * 0.03, then, beside - walled, walled));
    check.line(leaps == 0, &format!("none leaps: {:.2} m from one report to the next at the most{} ({} came out from between a player and a wall)", fastest * 0.03, leap, squeezed));

    // ---- where they were when they were first told of, and whether they stand in walls
    let mut herd = Herd::new();
    let (mut born, mut shown, mut ahead) = (0, 0, 0);
    let mut worst = String::new();
    let mut near = Vec::new();
    let (mut looked, mut inside) = (0, 0);
    let mut wall = String::new();
    for k in [0, 1, 2] {
        let c = &s.clients[k];
        let own: HashMap<u32, [f64; 3]> = c.mine.iter().cloned().collect();
        let mut known: HashSet<u32> = HashSet::new();
        let first = herds(c).first().map_or(0.0, |r| r.now);
        for (n, r) in herds(c).iter().enumerate() {
            // (where the player was then, near enough: its own picture's place)
            let me = match c.trail.iter().find(|t| t.0 >= r.now) {
                Some(t) => t.1,
                None => continue,
            };
            for z in r.list.iter() {
                let d = flat(&z.at, &me);
                // (nor when it has just been put elsewhere: that is as if it had come)
                let late = r.now > first + 5.0 && c.jumps.iter().all(|j| r.now < *j || r.now > *j + 5.0);
                if known.insert(z.id) && late && s.world.has((z.at[0] / 1000.0).floor() as i32, (z.at[1] / 1000.0).floor() as i32) {
                    born += 1;
                    // (it came in one of the two steps before the report: by where the server had the player then, for their own picture is ahead of that)
                    let then = [r.step, r.step.wrapping_sub(2)];
                    let sees = |p: &[f64; 3], herd: &mut Herd| {
                        let d = flat(&z.at, p);
                        d < NEVER || (d < IN_VIEW && herd.is_free(&s.world, *p, z.at))
                    };
                    if sees(&me, &mut herd) && !then.iter().all(|t| own.get(t).map_or(true, |p| sees(p, &mut herd))) {
                        ahead += 1;
                    } else if sees(&me, &mut herd) {
                        shown += 1;
                        worst = format!(", {} {:.0} m from {} at {:.1} s", z.id, d * 0.03, k, r.now - first);
                    }
                }
                if n % 15 == 0 && d < 1500.0 {
                    looked += 1;
                    let (mut x, mut y) = (z.at[0], z.at[1]);
                    let hit = s.world.collide_circle(&mut x, &mut y, 5.0, z.at[2], &mut near);
                    let deep = (x - z.at[0]).hypot(y - z.at[1]);
                    // (a wall is there a step higher too; the side of a flight of stairs is not, for one who stands on its lowest step)
                    let (mut u, mut v) = (z.at[0], z.at[1]);
                    let higher = s.world.collide_circle(&mut u, &mut v, 5.0, z.at[2] + 18.0, &mut near) && (u - z.at[0]).hypot(v - z.at[1]) > 1.5;
                    if hit && higher && deep > 1.5 {
                        inside += 1;
                        wall = format!(", kind {} in state {} at {:.0} {:.0} {:.0}, {:.2} m deep, {:.2} m from player {}, {:.1} s after they came", z.kind, z.state, z.at[0], z.at[1], z.at[2], deep * 0.03, d * 0.03, k, r.now - first);
                    }
                }
            }
        }
    }
    check.line(shown == 0, &format!("{} came into the world after the first seconds, {} of them in somebody's sight{} ({} only where the player's own picture was ahead)", born, shown, worst, ahead));
    check.line(looked > 200 && inside == 0, &format!("of {} looks at one near a player {} found it in a wall{}", looked, inside, wall));
    let mut text = String::new();
    for (id, kind) in kinds.iter() {
        text.push_str(&format!("{} {}\n", id, kind));
    }
    std::fs::write(folk, text).unwrap();
    end(&check);
}

// How fast walkers are that are after a player: game units a step, the middle of each one's looks by (kind, number), of those that were seen
// to walk five times or more; and how many looks at walkers there were.
fn paces_of(s: &Stage3) -> (Vec<((u8, u32), f64, usize)>, u32) {
    let mut paces: HashMap<(u8, u32), Vec<f64>> = HashMap::new();
    let mut looks = 0;
    for c in s.clients.iter() {
        let mut was: HashMap<u32, (u32, Z)> = HashMap::new();
        for r in herds(c) {
            // (one that touches its player is pushed along by it, as fast as the player is)
            let me = match c.trail.iter().find(|t| t.0 >= r.now) {
                Some(t) => t.1,
                None => continue,
            };
            for z in r.list.iter() {
                if let Some((step, p)) = was.insert(z.id, (r.step, *z)) {
                    if r.step == step + 2 && walks_after(z) && walks_after(&p) && flat(&z.at, &me) > 80.0 {
                        let d = flat(&p.at, &z.at) / 2.0;
                        if d > 1.5 {
                            looks += (z.kind == foe::WALKER) as u32;
                            paces.entry((z.kind, z.id)).or_insert(Vec::new()).push(d);
                        }
                    }
                }
            }
        }
    }
    let middle_of = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v.get(v.len() / 2).cloned().unwrap_or(0.0)
    };
    let list = paces.into_iter().filter(|p| p.1.len() >= 5).map(|(who, v)| (who, v.len(), middle_of(v))).map(|(who, n, m)| (who, m, n)).collect();
    (list, looks)
}

// Every player is in a town of its own, and goes to zombies that have not been after it yet, and away again: for 45 s, and on until three walkers were
// after them (who is near and sees them is by chance), 135 s at the most.
pub fn pace(world: World, stamp: u32, url: &str, word: &str, kept: &str, out: &str) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 5.0, 0.0);
    let there = all_in(&mut s, url, word, stamp, kept);
    s.until(15.0, |s| s.clients.iter().all(|c| latest(c).len() > 4));
    let start: Vec<[f64; 3]> = s.clients.iter().map(|c| c.place()).collect();
    let mut had: Vec<HashSet<u32>> = vec![HashSet::new(); start.len()]; // those that have been after each
    let from = s.now();
    let mut turn = 0;
    let (mut list, mut looks) = (Vec::new(), 0);
    for round in 1..4 {
        while s.now() < from + 45.0 * round as f64 {
            for k in 0..s.clients.len() {
                let p = s.clients[k].place();
                let mut goals = vec![(start[k][0], start[k][1])];
                let mut them = latest(&s.clients[k]);
                had[k].extend(them.iter().filter(|z| is_after(z)).map(|z| z.id));
                if turn % 3 == 0 {
                    // (first to those that have not been after it: the others are at its heels)
                    let old = |z: &Z| (had[k].contains(&z.id), flat(&z.at, &p));
                    them.sort_by(|a, b| old(a).partial_cmp(&old(b)).unwrap());
                    goals = them.iter().take(6).map(|z| (z.at[0], z.at[1])).collect();
                }
                if let Some(w) = goals.iter().find_map(|g| way(&s.world, p, *g)) {
                    s.clients[k].way = w;
                    s.clients[k].task = Task::Follow;
                }
            }
            turn += 1;
            s.run(3.0, false);
        }
        let seen = paces_of(&s);
        list = seen.0;
        looks = seen.1;
        if list.iter().filter(|p| (p.0).0 == foe::WALKER).count() >= 3 {
            break;
        }
    }
    let mut text = String::new();
    for ((kind, id), m, n) in list.iter() {
        text.push_str(&format!(" {}:{:x}:{:.2} ({})", kind, id, m, n));
    }
    println!("     kind, number, units a step, in {:.0} s:{}", s.now() - from, text);
    let walkers: Vec<f64> = list.iter().filter(|p| (p.0).0 == foe::WALKER).map(|p| p.1).collect();
    let most = walkers.iter().cloned().fold(0.0, f64::max);
    check.line(there && walkers.len() >= 3, &format!("{} walkers were after the players ({} looks at them): the fastest made {:.2} m a second", walkers.len(), looks, most * 0.9));
    std::fs::write(out, format!("{:.0}\n", most * 1000.0)).unwrap();
    end(&check);
}

// The server has been started again: the same ones live there.
pub fn again(world: World, stamp: u32, url: &str, word: &str, kept: &str, folk: &str) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 5.0, 0.0);
    let there = all_in(&mut s, url, word, stamp, kept);
    s.until(15.0, |s| latest(&s.clients[2]).len() > 4);
    s.run(5.0, false);
    let was: HashMap<u32, u8> = std::fs::read_to_string(folk).unwrap().lines().filter_map(|l| l.split_once(' ').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).collect();
    let mut now: HashMap<u32, u8> = HashMap::new();
    for c in s.clients.iter() {
        for z in latest(c) {
            now.insert(z.id, z.kind);
        }
    }
    let common = now.iter().filter(|z| was.contains_key(z.0)).count();
    let same = now.iter().filter(|z| was.get(z.0) == Some(z.1)).count();
    check.line(there && common > 8 && same == common, &format!("the server started again: {} zombies are there, {} of them were before, {} as the same kind", now.len(), common, same));
    let homes: HashSet<(i32, i32)> = now.keys().map(|id| resident_home(*id)).collect();
    check.line(homes.len() > 4, &format!("they live in {} different chunks", homes.len()));
    end(&check);
}

// The keeper of the server says something. Answers the first line that comes back.
fn keeper(url: &str, secret: &str, line: &str) -> String {
    let mut socket = match Socket::open(url) {
        Ok(s) => s,
        Err(_) => return String::new(),
    };
    let from = Instant::now();
    let mut said = false;
    while from.elapsed().as_secs_f64() < 5.0 {
        if socket.state() == State::Open && !said {
            said = true;
            socket.send(&ask::write(&Ask::Keep { secret: secret.as_bytes().to_vec(), line: line.as_bytes().to_vec() }));
        }
        while let Some(m) = socket.next() {
            if let Some(Tell::Kept { line }) = tell::read(&m) {
                return String::from_utf8_lossy(&line).to_string();
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    String::new()
}

fn ids(c: &Client) -> HashSet<u32> {
    latest(c).iter().map(|z| z.id).collect()
}

// Which third of the residents of a chunk it is in (world/areas, graves.rt).
fn third(id: u32) -> u32 {
    id % 8 % 3
}

// The k-th player comes in (again).
fn comes_in(s: &mut Stage3, k: usize, url: &str, word: &str, stamp: u32, kept: &str) -> bool {
    let (key, _) = players(kept).swap_remove(k);
    let mut c = Client::new(url, &format!("L{}", k), word, key, stamp);
    c.herds = Some(Vec::new());
    s.clients[k] = c;
    s.until(15.0, |s| s.clients[k].here() && s.clients[k].led.placed && latest(&s.clients[k]).len() > 0)
}

// All round two players in two towns are killed, on a server where they are back 60 times sooner: a third each after 20, 30 and 40 s. The first player is sent off and
// comes back between; the third stays, and none comes back round it. Then all are killed once more and the server ends: `dead` gets who that was.
pub fn killed(world: World, stamp: u32, url: &str, word: &str, kept: &str, dead: &str, secret: &str) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 5.0, 0.0);
    let there = all_in(&mut s, url, word, stamp, kept);
    let who: Vec<u16> = s.clients.iter().map(|c| c.session.who).collect();
    s.until(15.0, |s| latest(&s.clients[0]).len() > 4 && latest(&s.clients[2]).len() > 4);
    s.run(3.0, false);
    // (the second player is only there so that the towns are those of `meet`: it goes, or its figure would keep the first town busy)
    let away = keeper(url, secret, &format!("off {}", who[1]));
    // (60 m round each are killed; who is not so near may also have gone out of sight)
    let round = |c: &Client| -> HashSet<u32> {
        let p = c.place();
        latest(c).iter().filter(|z| flat(&z.at, &p) < 1700.0).map(|z| z.id).collect()
    };
    let before = [round(&s.clients[0]), round(&s.clients[2])];
    let answers = [keeper(url, secret, &format!("clear {}", who[0])), keeper(url, secret, &format!("clear {}", who[2]))];
    let from = s.now();
    s.run(1.0, false);
    let gone = [&before[0] - &ids(&s.clients[0]), &before[1] - &ids(&s.clients[2])];
    let mut thirds = [0; 3];
    for id in gone[0].iter() {
        thirds[third(*id) as usize] += 1;
    }
    check.line(there && away == "sent off" && gone.iter().all(|g| g.len() > 4) && thirds.iter().all(|n| *n > 0), &format!("the keeper has all round two players killed ({}, {}): {} and {} are gone, {:?} by thirds", answers[0], answers[1], gone[0].len(), gone[1].len(), thirds));
    let off = keeper(url, secret, &format!("off {}", who[0]));
    s.clients[0].cut();
    let mut back_beside = 0;
    let mut wait = |s: &mut Stage3, till: f64| {
        while s.now() < from + till {
            s.frame(false);
            back_beside += (&ids(&s.clients[2]) & &gone[1]).len();
        }
    };
    wait(&mut s, 10.0);
    let came = comes_in(&mut s, 0, url, word, stamp, kept);
    let at = s.now() - from;
    wait(&mut s, at + 2.0);
    let early = &ids(&s.clients[0]) & &gone[0];
    check.line(off == "sent off" && came && at < 18.0 && early.is_empty(), &format!("who comes back {:.0} s later finds {} of them", at, early.len()));
    keeper(url, secret, &format!("off {}", who[0]));
    s.clients[0].cut();
    wait(&mut s, 24.0);
    let came = comes_in(&mut s, 0, url, word, stamp, kept);
    let at = s.now() - from;
    wait(&mut s, at + 2.0);
    let some = &ids(&s.clients[0]) & &gone[0];
    check.line(came && at < 29.0 && !some.is_empty() && some.iter().all(|id| third(*id) == 0), &format!("after {:.0} s {} are back, all of the first third", at, some.len()));
    keeper(url, secret, &format!("off {}", who[0]));
    s.clients[0].cut();
    wait(&mut s, 45.0);
    let came = comes_in(&mut s, 0, url, word, stamp, kept);
    let at = s.now() - from;
    wait(&mut s, at + 3.0);
    let all = &ids(&s.clients[0]) & &gone[0];
    check.line(came && all.iter().any(|id| third(*id) == 1) && all.iter().any(|id| third(*id) == 2), &format!("after {:.0} s {} of the {} are, of every third", at, all.len(), gone[0].len()));
    check.line(back_beside == 0, &format!("and none of the {} round the player who stayed", gone[1].len()));

    // ---- and into the save
    let again = round(&s.clients[0]);
    let last = keeper(url, secret, &format!("clear {}", who[0]));
    s.run(1.0, false);
    let mut text = String::new();
    for id in (&again - &ids(&s.clients[0])).iter().chain(gone[1].iter()) {
        text.push_str(&format!("{}\n", id));
    }
    std::fs::write(dead, text).unwrap();
    let count = |a: &str| a.split(' ').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    std::fs::write(format!("{}.count", dead), format!("{}\n", count(&last) + count(&answers[1]))).unwrap();
    end(&check);
}

// The server has been started again: they are still dead.
pub fn dead(world: World, stamp: u32, url: &str, word: &str, kept: &str, dead: &str) {
    let mut check = Check::new();
    let mut s = Stage3::new(world, 5.0, 0.0);
    let there = all_in(&mut s, url, word, stamp, kept);
    let dead: HashSet<u32> = std::fs::read_to_string(dead).unwrap().lines().map(|l| l.parse().unwrap()).collect();
    let mut seen = HashSet::new();
    let from = s.now();
    while s.now() < from + 8.0 {
        s.frame(false);
        for c in s.clients.iter() {
            seen.extend(ids(c));
        }
    }
    let back = (&seen & &dead).len();
    check.line(there && dead.len() > 8 && seen.len() > 0 && back == 0, &format!("the server started again: of {} that were dead {} are there, among {} others", dead.len(), back, seen.len()));
    end(&check);
}

// A client that has no world and draws nothing: it walks by dice.
struct Light {
    socket: Option<Socket>,
    name: String,
    key: Vec<u8>,
    greeted: bool,
    seq: u32,
    yaw: u16,
    reports: u32,
    zombies: u64,
    most: usize,
    after: u64,
    bytes: u64,
    last: f64,
    longest: f64,
    at: Option<(f64, f64)>,
    way: f64,
    known: HashSet<u32>,
    born: u32,
    nearest: f64, // that one has come into the world
}

// As many players as have come, each in a town of its own, on a server that is kept to one processor. What it says of its steps is for the script.
pub fn full(stamp: u32, url: &str, word: &str, kept: &str, seconds: f64) {
    let mut check = Check::new();
    let mut dice = Dice { s: 5 };
    let mut all: Vec<Light> = players(kept).into_iter().enumerate().map(|(k, (key, _))| Light { socket: Socket::open(url).ok(), name: format!("L{}", k), key: key, greeted: false, seq: 0, yaw: (k as u16) * 4096, reports: 0, zombies: 0, most: 0, after: 0, bytes: 0, last: 0.0, longest: 0.0, at: None, way: 0.0, known: HashSet::new(), born: 0, nearest: 1.0e9 }).collect();
    let from = Instant::now();
    let mut steps = 0u32;
    let mut start = 0.0;
    let mut came = 0.0;
    let mut closed = 0;
    loop {
        std::thread::sleep(Duration::from_millis(5));
        let now = from.elapsed().as_secs_f64();
        for c in all.iter_mut() {
            let s = match c.socket.as_mut() {
                Some(s) => s,
                None => continue,
            };
            if s.state() == State::Open && !c.greeted {
                c.greeted = true;
                s.send(&ask::write(&Ask::Hello { protocol: PROTOCOL, world: stamp, key: c.key.clone(), name: c.name.as_bytes().to_vec(), word: word.as_bytes().to_vec(), looks: Vec::new() }));
            }
            while let Some(m) = s.next() {
                c.bytes += m.len() as u64;
                match tell::read(&m) {
                    Some(Tell::Now { own, .. }) => {
                        let p = (f64::from_bits(own.x), f64::from_bits(own.y));
                        if let Some(q) = c.at {
                            c.way += (p.0 - q.0).hypot(p.1 - q.1);
                            c.longest = c.longest.max(now - c.last);
                        }
                        c.at = Some(p);
                        c.last = now;
                        c.reports += 1;
                    }
                    Some(Tell::Herd { list, .. }) => {
                        if let Some(p) = c.at {
                            for z in Report::of(now, &m).list {
                                if c.known.insert(z.id) {
                                    c.born += 1;
                                    c.nearest = c.nearest.min((z.at[0] - p.0).hypot(z.at[1] - p.1));
                                }
                            }
                        }
                        c.zombies += list.len() as u64;
                        c.most = c.most.max(list.len());
                        c.after += list.iter().filter(|z| z.state == SEES || z.state == HUNTS).count() as u64;
                    }
                    _ => {}
                }
            }
            closed += (s.state() == State::Closed) as u32;
        }
        if start == 0.0 {
            // (the first five seconds the world is made round all of them)
            let ready = all.iter().all(|c| c.at.is_some());
            came = if ready && came == 0.0 { now } else { came };
            if (ready && now > came + 5.0) || now > 30.0 {
                start = now;
                for c in all.iter_mut() {
                    c.reports = 0;
                    c.bytes = 0;
                    c.longest = 0.0;
                    c.last = now;
                }
            }
            continue;
        }
        while (steps as f64) < (now - start) * 30.0 {
            steps += 1;
            for (k, c) in all.iter_mut().enumerate() {
                if steps % 90 == (k as u32) * 5 {
                    c.yaw = c.yaw.wrapping_add((dice.below(24000) as u16).wrapping_sub(12000));
                }
                c.seq += 1;
                if let Some(s) = c.socket.as_mut() {
                    // (half of them run, and are heard)
                    s.send(&ask::write(&Ask::Step { seq: c.seq, ahead: 255, aside: 128, held: if k % 2 == 0 { walker::SPRINT } else { 0 }, yaw: c.yaw, pitch: 16384, turn: 0 }));
                }
            }
        }
        if now > start + seconds || closed > 0 {
            break;
        }
    }
    let took = from.elapsed().as_secs_f64() - start;
    check.line(closed == 0 && all.iter().all(|c| c.at.is_some()), &format!("{} players are in towns of their own, and none is let go", all.len()));
    let slow = all.iter().map(|c| c.reports as f64 / took).fold(1.0e9, f64::min);
    let longest = all.iter().map(|c| c.longest).fold(0.0, f64::max);
    check.line(slow > 14.0, &format!("everybody gets {:.1} reports a second or more, and never waited longer than {:.0} ms for one", slow, longest * 1000.0));
    let told: Vec<f64> = all.iter().map(|c| c.zombies as f64 / (c.reports.max(1) as f64)).collect();
    let least = told.iter().cloned().fold(1.0e9, f64::min);
    check.line(least > 5.0, &format!("each is told of {:.0} zombies or more ({:.0} on the average, {} at the most), {:.1} of them after somebody", least, told.iter().sum::<f64>() / told.len() as f64, all.iter().map(|c| c.most).max().unwrap_or(0), all.iter().map(|c| c.after as f64 / (c.reports.max(1) as f64)).sum::<f64>()));
    let nearest = all.iter().map(|c| c.nearest).fold(1.0e9, f64::min);
    check.line(nearest > NEVER - 20.0, &format!("{} came into the world round them, the nearest {:.1} m from its player", all.iter().map(|c| c.born).sum::<u32>(), nearest * 0.03));
    println!("     they walked {:.0} m on the average; {:.1} KB a second to each", all.iter().map(|c| c.way).sum::<f64>() * 0.03 / all.len() as f64, all.iter().map(|c| c.bytes).sum::<u64>() as f64 / 1024.0 / took / all.len() as f64);
    end(&check);
}
