// The stand-in for fights (docs/design/multiplayer.md, "The stand-in"), played against the real server by scripted players, until slice 5 takes it out: a
// zombie that has hold of somebody sends them away with all that they have, unless they step aside in time or something is between; a blow with the fists
// kills one that is near, in front and in sight. tools/check-horde.sh runs it, lane "fists": four at once, each part with players and a town of its own, on
// a server that has their save, and then it is looked whether the dead are dead when the server is started again.
//   netwalk fists PART URL WORD KEPT DEAD      caught: the 1st player, who has a full pack; door: the 2nd; back: the 3rd; strike: the 4th and the 5th
//   netwalk fists again URL WORD KEPT DEAD     the 6th, who has not been about. DEAD.PART: the numbers of those that fell

use std::collections::{HashMap, HashSet, VecDeque};
use std::f64::consts::PI;

use survival::foe;
use survival::weapon::{self, FISTS};
use worldlib::character::BODY_RADIUS;
use worldlib::doorways::{DoorName, OPEN};
use worldlib::horde::{resident_home, Body, Herd};
use worldlib::led::Wish;
use worldlib::obstacle::Obstacle;
use worldlib::standin::{every, habit, Reach, SWING};
use worldlib::throng::{DOWN, LUNGES, WINDS};
use worldlib::walker::{self, Feet, Press, FACE};
use worldlib::world::World;

use crate::horde::{draw_one, flat, herds, latest, Z};
use crate::ladder::{end, players};
use crate::{bag_of, open_all, put_back, way, Check, Client, Stage3, Task};

const LEVEL: f64 = 40.0; // on one floor
const CHEST: f64 = 40.0;
const QUIET: f64 = 290.0; // no spot is taken with a zombie nearer than 1000 units; but one may come into the world there with the player, never as near as 300
const ABOUT: f64 = 400.0; // outside, and after whoever is in the house; how near it gets is by the wall that it comes to

pub fn turn_to(from: [f64; 3], to: [f64; 3]) -> u16 {
    walker::turn_of((-(to[0] - from[0])).atan2(-(to[1] - from[1])) as f32)
}

// Which way one steps aside for whoever is about to lunge: as far as one gets on foot, and as far from all of them as can be.
pub fn aside(world: &World, me: [f64; 3], list: &[Z], near: &mut Vec<Obstacle>) -> u16 {
    let mut best = (-1.0e9, 0u16);
    for k in 0..16u16 {
        let yaw = k * 4096;
        let a = walker::angle_of(yaw) as f64;
        let (mut at, mut least) = (me, 1.0e9f64);
        for n in 0..20 {
            let (x, y) = (at[0] - a.sin() * 12.0, at[1] - a.cos() * 12.0);
            let z = world.stand(x, y, at[2]);
            let (mut px, mut py) = (x, y);
            if (z - at[2]).abs() > 14.0 || world.water_over(x, y) > 5.0 || world.collide_circle(&mut px, &mut py, BODY_RADIUS + 1.0, z, near) {
                break;
            }
            at = [x, y, z];
            if n > 2 {
                least = list.iter().filter(|z| z.state != DOWN).map(|z| flat(&z.at, &at)).fold(least, f64::min);
            }
        }
        let score = if least > 1.0e8 { 0.0 } else { least.min(120.0) * 2.0 } + flat(&me, &at);
        if score > best.0 {
            best = (score, yaw);
        }
    }
    best.1
}

// Those that are about to have hold of one who stands here.
pub fn is_threat(z: &Z, me: &[f64; 3]) -> bool {
    (z.state == WINDS || z.state == LUNGES) && flat(&z.at, me) < 180.0 && (z.at[2] - me[2]).abs() < 60.0
}

fn joins(s: &mut Stage3, url: &str, word: &str, stamp: u32, kept: &str, who: &[usize]) -> bool {
    let all = players(kept);
    for k in who {
        let mut c = Client::new(url, &format!("L{}", k), word, all[*k].0.clone(), stamp);
        c.herds = Some(Vec::new());
        c.dodges = true;
        s.clients.push(c);
    }
    s.until(30.0, |s| s.clients.iter().all(|c| c.here() && c.led.placed)) && s.until(15.0, |s| s.clients.iter().all(|c| latest(c).len() > 0))
}

// The nearest that is alive and on the same floor, and how far off.
fn nearest(c: &Client) -> Option<(f64, Z)> {
    let p = c.place();
    latest(c).into_iter().filter(|z| z.state != DOWN && (z.at[2] - p[2]).abs() < LEVEL).map(|z| (flat(&z.at, &p), z)).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
}

// Who fell in all that this one has been told, with the step in which it was first said, and where.
fn fallen(c: &Client) -> HashMap<u32, (u32, [f64; 3], f64)> {
    let mut out = HashMap::new();
    for r in herds(c) {
        for z in r.list.iter().filter(|z| z.state == DOWN) {
            out.entry(z.id).or_insert((r.step, z.at, r.now));
        }
    }
    out
}

fn write_dead(dead: &str, part: &str, who: &HashSet<u32>) {
    std::fs::write(format!("{}.{}", dead, part), who.iter().map(|id| format!("{}\n", id)).collect::<String>()).unwrap();
}

// ---- caught

fn caught(s: &mut Stage3, check: &mut Check) {
    let bag = bag_of(&s.clients[0]);
    let until = s.now() + 120.0;
    while s.now() < until && s.clients[0].flights < 3 && s.clients[0].session.caught == 0 {
        if !draw_one(s) {
            break;
        }
        s.clients[0].task = Task::Stand;
        let n = s.clients[0].flights;
        s.until(12.0, |s| s.clients[0].flights > n || s.clients[0].session.caught > 0);
        s.run(1.6, false); // (as long as that lunge takes, and what comes of it is on its way)
    }
    let c = &s.clients[0];
    check.line(c.flights >= 3 && c.session.caught == 0, &format!("who steps aside while it draws back is not caught ({} times of {})", c.flights - c.session.caught.min(c.flights), c.flights));

    s.clients[0].dodges = false;
    let until = s.now() + 90.0;
    while s.now() < until && s.clients[0].session.caught == 0 {
        s.clients[0].task = Task::Stand;
        if !s.until(8.0, |s| s.clients[0].session.caught > 0) {
            draw_one(s);
        }
    }
    s.clients[0].task = Task::Stand;
    let came = s.clients[0].session.caught == 1 && s.until(10.0, |s| s.clients[0].led.placed);
    let at = s.clients[0].jumps.last().cloned().unwrap_or(0.0);
    s.run(0.4, false);
    let c = &s.clients[0];
    let was = c.trail.iter().rev().find(|t| t.0 < at - 0.05).map_or([0.0; 3], |t| t.1);
    let is = c.place();
    let (mut winds, mut lunges) = (0, 0);
    let mut kind = 0;
    for r in herds(c).iter().filter(|r| r.now > at - 1.5 && r.now <= at) {
        winds += r.list.iter().any(|z| z.state == WINDS && flat(&z.at, &was) < 180.0) as u32;
        if let Some(z) = r.list.iter().find(|z| z.state == LUNGES && flat(&z.at, &was) < 180.0) {
            lunges += 1;
            kind = z.kind;
        }
    }
    let h = habit(kind);
    check.line(came && winds >= (h.winds / 2) as u32 - 1 && lunges >= (h.lunges / 2) as u32 - 1, &format!("who stands still is caught, and has seen it draw back for {} reports and lunge for {} (it does so for {} and {} steps)", winds, lunges, h.winds, h.lunges));
    let next = herds(c).iter().find(|r| r.now > at + 0.05 && !r.list.is_empty()).map_or(1.0e9, |r| r.list.iter().map(|z| flat(&z.at, &is)).fold(1.0e9, f64::min));
    let home = walker::landing(&s.world);
    let from_home = |p: &[f64; 3]| (p[0] - home.0).hypot(p[1] - home.1) * 0.03;
    check.line(came && flat(&was, &is) > 1000.0 && next > QUIET, &format!("they wake {:.0} m from there ({:.0} m from the landing, and it was {:.0} m from it){}", flat(&was, &is) * 0.03, from_home(&is), from_home(&was), if next < 1.0e8 { format!(", the next zombie {:.0} m off", next * 0.03) } else { String::from(", no zombie about") }));
    check.line(bag.len() > 40 && bag_of(c) == bag, &format!("with all that they had, {} things", c.led.bag.list.len()));
    check.line(c.session.notices.len() == 1 && c.session.notices[0] == netplay::moved(1) && c.led.corrected == 0, &format!("the screen says why (\"{}\"), and nobody is put right", c.session.notices.first().map_or("", |n| n.as_str())));
    s.clients[0].task = Task::Wander;
    s.run(8.0, false);
    let c = &s.clients[0];
    let gone: f64 = c.trail.windows(2).filter(|w| w[0].0 > at + 0.4).map(|w| flat(&w[0].1, &w[1].1)).sum();
    check.line(c.session.caught == 1 && c.led.corrected == 0 && gone > 300.0, &format!("and they walk on from there ({:.0} m), unnoticed", gone * 0.03));
}

// ---- behind a shut door

struct Den {
    name: DoorName,
    at: (f64, f64),
    behind: [f64; 3], // right behind it,
    clear: [f64; 3],  // and out of its way
    aside: f64, // the yaw at which one looks at the door from there
    before: [f64; 3],
}

// The nearest house with a door that keeps out whoever is outside: where one stands right behind it, and the way there.
fn den(s: &mut Stage3) -> Option<Den> {
    let me = s.clients[0].place();
    let mut doors: Vec<(f64, DoorName, (f64, f64))> = Vec::new();
    for i in 0..s.world.slots.len() {
        for h in 0..s.world.slots[i].open.len() {
            for n in 0..s.world.slots[i].open[h].doors.len() {
                let at = worldlib::doors::DoorAt { slot: i, house: h, n: n };
                let b = s.world.door_middle(at);
                doors.push(((b.0 - me[0]).hypot(b.1 - me[1]), s.world.door_name(at), b));
            }
        }
    }
    doors.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut near = Vec::new();
    for (_, name, at) in doors.into_iter().take(60) {
        for k in 0..16 {
            let a = (k as f64) * PI / 8.0;
            let spot = |r: f64| (at.0 + r * a.sin(), at.1 + r * a.cos());
            let (p, q, r) = (spot(18.0), spot(-26.0), spot(36.0));
            let as_is = open_all(&mut s.world);
            let z = s.world.footing(q.0, q.1);
            let floor = s.world.stand(p.0, p.1, z);
            let mut free = |p: (f64, f64)| { let (mut x, mut y) = p; !s.world.collide_circle(&mut x, &mut y, BODY_RADIUS, floor, &mut near) };
            let fits = free(p) && free(r) && (floor - z).abs() < 14.0 && s.world.indoors(p.0, p.1, floor + 1.0) && !s.world.indoors(q.0, q.1, z + 1.0);
            let to = if fits { way(&s.world, me, p) } else { None };
            put_back(&mut s.world, as_is);
            if to.is_none() {
                continue;
            }
            let behind = [p.0, p.1, floor];
            // (with the doors as they are nobody gets from one side to the other)
            if s.world.sight_blocked([p.0, p.1, floor + CHEST], [q.0, q.1, z + CHEST], &mut near).is_none() || way(&s.world, behind, q).is_some() {
                continue;
            }
            return Some(Den { name: name, at: at, behind: behind, clear: [r.0, r.1, floor], aside: a, before: [q.0, q.1, z] });
        }
    }
    None
}

// The first player goes somewhere, through doors, and finds another way whenever it had to step aside.
fn goes_to(s: &mut Stage3, to: [f64; 3], most: f64) -> bool {
    let until = s.now() + most;
    let mut had = u32::MAX;
    let caught = s.clients[0].session.caught;
    while s.now() < until && s.clients[0].session.caught == caught {
        let c = &s.clients[0];
        if c.led.placed && flat(&c.place(), &to) < 14.0 {
            return true;
        }
        if had != c.flights && c.flees.is_none() {
            had = c.flights;
            let me = c.place();
            let as_is = open_all(&mut s.world);
            let w = way(&s.world, me, (to[0], to[1]));
            put_back(&mut s.world, as_is);
            s.last = s.now();
            if let Some(mut w) = w {
                w.push_back((to[0], to[1]));
                s.clients[0].way = w;
                s.clients[0].task = Task::Follow;
            }
        }
        s.frame(false);
    }
    false
}

fn is_open(s: &Stage3, name: &DoorName) -> bool {
    s.world.door_named(name).map_or(false, |at| s.world.door_left(at).state & OPEN != 0)
}

fn door(s: &mut Stage3, check: &mut Check) {
    s.run(2.0, false);
    let mut start = s.clients[0].place();
    let mut den = match den(s) {
        Some(d) => d,
        None => return check.line(false, "there is a house to hide in"),
    };
    // (nobody has opened a door so far)
    through(s, check, &den);
    s.last = s.now();
    // to the house, until somebody there is after it, in, and the door shut. Behind it, it steps to and fro and strikes in every input: whoever is
    // outside hears that. (If nobody does, out again.)
    // (Who is caught before the door is shut, for one does not get out of everybody's way in a town, looks for another house from where it wakes.)
    let (mut hidden, mut held, mut least) = (0, 0.0, 1.0e9f64);
    let mut had = s.clients[0].session.caught;
    let mut inside = false;
    let until = s.now() + 160.0;
    while s.now() < until && held < 6.0 && !(inside && s.clients[0].session.caught > had) {
        inside = false;
        if s.clients[0].session.caught > had && s.until(15.0, |s| s.clients[0].led.placed) {
            s.run(2.0, false);
            println!("     caught on the way: to another house");
            had = s.clients[0].session.caught;
            start = s.clients[0].place();
            den = match crate::standin::den(s) {
                Some(d) => d,
                None => break,
            };
            s.last = s.now();
        }
        s.clients[0].dodges = true;
        if !goes_to(s, den.before, 60.0) || !draw_one(s) || !goes_to(s, den.clear, 40.0) {
            continue;
        }
        // (whoever follows is let come up to 9 m first, or it might go somewhere else)
        s.clients[0].dodges = false;
        s.clients[0].flees = None;
        s.clients[0].task = Task::Stand;
        s.until(10.0, |s| s.clients[0].session.caught > had || nearest(&s.clients[0]).map_or(false, |(d, z)| d < 300.0 && z.state > 2));
        let shuts = s.now() + 5.0;
        while s.now() < shuts && is_open(s, &den.name) {
            s.clients[0].task = Task::Stand;
            s.clients[0].led.wishes.push(Wish::Door { name: den.name, open: false });
            s.run(0.2, false);
        }
        if s.clients[0].session.caught > had || flat(&s.clients[0].place(), &den.clear) >= 14.0 || is_open(s, &den.name) {
            continue;
        }
        hidden += 1;
        inside = true;
        let yaw = walker::turn_of(den.aside as f32);
        let mut right = true;
        let mut lonely = s.now() + 15.0;
        while s.now() < lonely && held < 6.0 && s.clients[0].session.caught == had && !is_open(s, &den.name) {
            let p = s.clients[0].place();
            // (to the right of one who looks that way)
            let side = (p[0] - den.behind[0]) * den.aside.cos() - (p[1] - den.behind[1]) * den.aside.sin();
            right = if side > 8.0 { false } else if side < -8.0 { true } else { right };
            s.clients[0].task = Task::Keep;
            s.clients[0].press = Press { ahead: 150, aside: if right { 255 } else { 0 }, held: FACE | SWING, yaw: yaw, pitch: 16384 };
            let was = s.now();
            s.frame(false);
            if let Some((d, z)) = nearest(&s.clients[0]) {
                if d < ABOUT && z.state > 1 {
                    held += s.now() - was;
                    least = least.min(d);
                    lonely = s.now() + 15.0;
                }
            }
        }
    }
    let got = inside && s.clients[0].session.caught > had;
    let had = s.clients[0].session.caught;
    check.line(hidden > 0 && !got, &format!("a player with a zombie after it goes into a house and shuts the door behind it ({} times)", hidden));
    let c = &s.clients[0];
    check.line(held >= 6.0 && !got && fallen(c).is_empty(), &format!("one that hears it is outside for {:.1} s ({:.1} m off at the least) and does not catch it, nor does a blow through the wall kill it ({} fell)", held, least * 0.03, fallen(c).len()));
    let from = s.now();
    while s.now() < from + 6.0 && !is_open(s, &den.name) {
        s.clients[0].task = Task::Stand;
        s.clients[0].led.wishes.push(Wish::Door { name: den.name, open: true });
        s.run(0.4, false);
    }
    // (out again, to where it came from: not everybody finds the way to it by the house)
    let from = s.now();
    s.clients[0].dodges = true;
    goes_to(s, start, 30.0);
    s.clients[0].dodges = false;
    while s.now() < from + 60.0 && s.clients[0].session.caught == had {
        draw_one(s);
        s.until(20.0, |s| s.clients[0].session.caught > had);
    }
    check.line(s.clients[0].session.caught > had, &format!("the door open and the player away from the house, it is caught after {:.1} s", s.now() - from));
}

// What the server asks of the world (worldlib's standin.rs), with a zombie as near as can be to one who stands behind the door: 1 m, and that is in reach.
fn through(s: &mut Stage3, check: &mut Check, den: &Den) {
    let mut reach = Reach::new();
    let (a, z) = (den.aside, den.behind[2]);
    let foe = Body::at(foe::WALKER, den.at.0 - 14.0 * a.sin(), den.at.1 - 14.0 * a.cos(), z);
    let mut me = Feet::nowhere();
    (me.x, me.y, me.z) = (den.behind[0].to_bits(), den.behind[1].to_bits(), z.to_bits());
    let yaw = walker::turn_of(a as f32);
    let mut ask = |world: &World| [reach.could(world, &foe, &me, true).is_some(), reach.holds(world, &foe, &me), reach.meets(world, &me, yaw, &foe)];
    let shut = ask(&s.world);
    let as_is = open_all(&mut s.world);
    let open = ask(&s.world);
    put_back(&mut s.world, as_is);
    // (whoever walks into one moves it, as in single player; one who is not near does not)
    let c = s.clients[0].place();
    let off = |world: &World, d: f64| {
        let mut b = Body::at(foe::WALKER, c[0] + d, c[1], c[2]);
        let mut f = Feet::nowhere();
        (f.x, f.y, f.z) = (c[0].to_bits(), c[1].to_bits(), c[2].to_bits());
        let mut herd = Herd::new();
        herd.begin();
        herd.put(&b, false);
        herd.makes_way(world, 0, &mut b, &f);
        flat(&[b.place().0, b.place().1, b.place().2], &c)
    };
    let (inside, near) = (off(&s.world, 6.0), off(&s.world, 45.0));
    check.line(inside > 31.0 && inside < 33.0 && (near - 45.0).abs() < 0.1, &format!("one that stands 0.18 m from the player is moved {:.2} m away, and one 1.35 m off is left there ({:.2} m)", inside * 0.03, near * 0.03));
    check.line(shut == [false; 3] && open == [true; 3], &format!("a zombie 1 m off, right behind the door, cannot lunge, nor hold the player, nor be struck {:?}; with the door open all three {:?}", shut, open));
}

// ---- blows

// With its back to whoever comes it strikes in every input.
fn back(s: &mut Stage3, check: &mut Check) {
    s.run(2.0, false);
    let mut behind = 0.0;
    let until = s.now() + 120.0;
    let mut lonely = 0.0;
    while s.now() < until && s.clients[0].session.caught == 0 {
        // (one that sees it may not find a way to it)
        if s.now() > lonely {
            s.clients[0].dodges = true;
            draw_one(s);
            s.clients[0].dodges = false;
            lonely = s.now() + 25.0;
        }
        let me = s.clients[0].place();
        let mut held = 0;
        if let Some((d, z)) = nearest(&s.clients[0]) {
            s.clients[0].press = netplay::still(turn_to(me, z.at).wrapping_add(32768), 16384);
            // (turned round before anybody is near)
            held = if d < 400.0 { FACE | SWING } else { FACE };
            if d < 70.0 {
                behind += 0.012;
            }
        }
        s.clients[0].press.held = held;
        s.clients[0].task = Task::Keep;
        s.frame(false);
    }
    let c = &s.clients[0];
    check.line(c.session.caught == 1 && behind > 0.1 && fallen(c).is_empty(), &format!("who strikes with the back to them hits nobody ({} fell, one was behind it for {:.1} s) and is caught", fallen(c).len(), behind));
}

// The blows of another as a client has been told of them.
fn blows_of(c: &Client, who: u16) -> u32 {
    c.struck.get(&who).map_or(0, |s| s.1)
}

fn strike(s: &mut Stage3, check: &mut Check, dead: &str) {
    s.run(2.0, false);
    let names = [s.clients[0].session.who, s.clients[1].session.who];
    // the first strikes in every input, with nobody near
    let (from, had) = (s.now(), blows_of(&s.clients[1], names[0]));
    let step = herds(&s.clients[1]).last().map_or(0, |r| r.step);
    let mut alone = 1.0e9f64;
    while s.now() < from + 5.0 {
        s.clients[0].task = Task::Keep;
        s.clients[0].press.held = SWING;
        s.frame(false);
        alone = alone.min(nearest(&s.clients[0]).map_or(1.0e9, |n| n.0));
    }
    s.clients[0].press.held = 0;
    s.run(0.6, false);
    let steps = herds(&s.clients[1]).last().map_or(0, |r| r.step) - step;
    let n = blows_of(&s.clients[1], names[0]) - had;
    let most = steps / (every() as u32) + 1;
    check.line(n >= 5 && n <= most, &format!("a blow asked for in every input of 5 s comes {} times, as the other one sees it: no more than one in {} steps", n, every()));

    // then both fight whoever comes: they go for one that is near, and strike as the game does
    let mut aims: [VecDeque<(f64, u16)>; 2] = [VecDeque::new(), VecDeque::new()];
    let mut judged: HashSet<u32> = HashSet::new();
    let mut wrong: Vec<String> = Vec::new();
    let mut farthest = 0.0f64;
    let until = s.now() + 150.0;
    let mut next = 0.0;
    let mut last = 0.0;
    while s.now() < until && !(judged.len() >= 5 && s.now() > last + 3.0) {
        let now = s.now();
        let mut busy = false;
        for k in 0..2 {
            let me = s.clients[k].place();
            let foe = nearest(&s.clients[k]).filter(|n| n.0 < 170.0 && s.clients[k].led.placed && judged.len() < 5);
            if let Some((d, z)) = foe {
                let yaw = turn_to(me, z.at);
                s.clients[k].flees = None;
                s.clients[k].dodges = false;
                s.clients[k].task = Task::Keep;
                s.clients[k].press = Press { ahead: if d > 55.0 { 255 } else { 128 }, aside: 128, held: FACE, yaw: yaw, pitch: 16384 };
                s.clients[k].led.strikes = d < 74.0;
                busy = true;
            } else {
                s.clients[k].dodges = true;
                if s.clients[k].task == Task::Keep {
                    s.clients[k].task = Task::Stand;
                }
            }
            aims[k].push_back((now, s.clients[k].press.yaw));
            while aims[k].front().map_or(false, |a| a.0 < now - 1.2) {
                aims[k].pop_front();
            }
        }
        // (they go to the nearest of those that do not come by themselves)
        if !busy && now >= next && judged.len() < 5 {
            next = now + 3.0;
            for k in 0..2 {
                let p = s.clients[k].place();
                let mut them = latest(&s.clients[k]);
                them.retain(|z| z.state != DOWN);
                them.sort_by(|a, b| flat(&a.at, &p).partial_cmp(&flat(&b.at, &p)).unwrap());
                if let Some(w) = them.iter().take(4).find_map(|z| way(&s.world, p, (z.at[0], z.at[1]))) {
                    s.clients[k].way = w;
                    s.clients[k].task = Task::Follow;
                }
            }
            s.last = s.now();
        }
        s.frame(false);
        // each that fell was in reach of one of the two, and before them
        for k in 0..2 {
            for (id, (step, at, told)) in fallen(&s.clients[k]) {
                // (where the other one was in that step may be on its way still)
                if s.now() < told + 0.4 || !judged.insert(id) {
                    continue;
                }
                last = s.now();
                let mut fair = false;
                let mut nearer = false;
                let mut far = 1.0e9f64;
                // (those that were about in the report before)
                let others: Vec<Z> = herds(&s.clients[k]).iter().rev().find(|r| r.step < step).map_or(Vec::new(), |r| r.list.iter().filter(|z| z.id != id && z.state != DOWN).cloned().collect());
                for j in 0..2 {
                    for (_, p) in s.clients[j].mine.iter().filter(|m| m.0 + 5 >= step && m.0 <= step) {
                        let d = flat(p, &at);
                        let hits = |yaw: u16, at: &[f64; 3]| { let y = walker::angle_of(yaw) as f64; weapon::blow_reaches(FISTS, at[0] - p[0], at[1] - p[1], -y.sin(), -y.cos()) };
                        far = far.min(d);
                        for a in aims[j].iter().filter(|a| hits(a.1, &at)) {
                            fair = true;
                            // (one goes 11 units from one report to the next at the most when it does not lunge)
                            nearer = nearer || others.iter().any(|z| flat(&z.at, p) < d - 25.0 && (z.at[2] - p[2]).abs() < LEVEL && hits(a.1, &z.at));
                        }
                    }
                }
                farthest = farthest.max(far);
                if !fair || nearer {
                    wrong.push(format!("{} fell {:.2} m from the nearer of them{}", id, far * 0.03, if nearer { ", with another one nearer" } else { "" }));
                }
            }
        }
    }
    for w in wrong.iter() {
        println!("     {}", w);
    }
    let swings = s.clients[0].led.blows.swings + s.clients[1].led.blows.swings;
    check.line(judged.len() >= 5 && wrong.is_empty() && judged.len() as u32 <= swings, &format!("{} fell to {} blows, each within reach ({:.2} m at the most), in front of who struck and none with another one nearer", judged.len(), swings, farthest * 0.03));
    // what the two have been told of them
    let (a, b) = (fallen(&s.clients[0]), fallen(&s.clients[1]));
    let same = a.iter().filter(|f| b.get(f.0).map_or(false, |o| o.0 == (f.1).0 && o.1 == (f.1).1)).count();
    let seen = blows_of(&s.clients[1], names[0]) + blows_of(&s.clients[0], names[1]);
    check.line(a.len() >= 5 && same == a.len() && a.len() == b.len() && seen > n, &format!("both see the same {} fall, in the same step and place, and the other one's blows ({})", same, seen));
    s.run(3.0, false);
    let (mut again, mut last) = (0, 0);
    for c in s.clients.iter() {
        for (id, (step, _, _)) in fallen(c) {
            for r in herds(c).iter().filter(|r| r.step > step) {
                if let Some(z) = r.list.iter().find(|z| z.id == id) {
                    again += (z.state != DOWN) as u32;
                    last = last.max(r.step - step);
                }
            }
        }
    }
    check.line(again == 0 && last > 45 && last < 70, &format!("they are told of for {} steps as they fall, and then no more", last + 2));
    write_dead(dead, "strike", &judged);
}

pub fn part(world: World, stamp: u32, part: &str, url: &str, word: &str, kept: &str, dead: &str) {
    let mut check = Check { failures: 0 };
    let mut s = Stage3::new(world, 20.0, 5.0);
    let who: &[usize] = match part {
        "caught" => &[0],
        "door" => &[1],
        "back" => &[2],
        "again" => &[5],
        _ => &[3, 4],
    };
    let there = joins(&mut s, url, word, stamp, kept, who);
    check.line(there, &format!("{}: in a town with zombies", part));
    if there {
        match part {
            "caught" => caught(&mut s, &mut check),
            "door" => door(&mut s, &mut check),
            "back" => back(&mut s, &mut check),
            "strike" => strike(&mut s, &mut check, dead),
            _ => again(&mut s, &mut check, dead),
        }
    }
    if part != "again" && part != "strike" {
        let all: HashSet<u32> = s.clients.iter().flat_map(|c| fallen(c).into_keys()).collect();
        write_dead(dead, part, &all);
    }
    end(&check);
}

// The server has been started again: those that fell are still dead.
fn again(s: &mut Stage3, check: &mut Check, dead: &str) {
    let dead: HashSet<u32> = std::fs::read_to_string(dead).unwrap().lines().map(|l| l.parse().unwrap()).collect();
    s.run(8.0, false);
    let mut seen = HashSet::new();
    let mut homes = HashSet::new();
    for c in s.clients.iter() {
        for r in herds(c) {
            for z in r.list.iter() {
                seen.insert(z.id);
            }
            for id in dead.iter() {
                let h = resident_home(*id);
                if (h.0 - r.area[0]).abs() <= 2 && (h.1 - r.area[1]).abs() <= 2 {
                    homes.insert(*id);
                }
            }
        }
    }
    let back = seen.intersection(&dead).count();
    check.line(homes.len() >= 3 && !seen.is_empty() && back == 0, &format!("the server started again: of the {} that fell and live about here {} are there, among {} others", homes.len(), back, seen.len()));
}
