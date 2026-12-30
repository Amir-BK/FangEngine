// airlift - Airlift (worldlib's airlift.rs): where the colonies are and that one can land at each; then a whole job flown with nothing but the keys, from the pad with a crate on the
// line to another colony; and what makes one fail: an empty tank, a crate let go too high, a wreck, the dead at the walls.

use fang::host::{Input, KEY_1, KEY_B, KEY_CTRL, KEY_DOWN, KEY_E, KEY_FIRE, KEY_LEFT, KEY_Q, KEY_R, KEY_RESTART, KEY_RIGHT, KEY_T, KEY_THRUST, KEY_UP};
use survival::airlift::{self as rules, Kind};
use worldlib::airlift::{Airlift, Goal};
use worldlib::flight::GU;
use worldlib::game::Game;

use crate::harness::{input, Check};

const STEP: f32 = 1.0 / 30.0;

fn start() -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.world.set_detail(16);
    g.world.set_rich(true);
    g.enable_houses();
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.world.large = true;
    g.set_roads(true);
    g.enable_cars();
    let _ = g.enable_airlift();
    g
}

fn go(g: &mut Game, i: &Input) {
    g.update(i);
    g.update_horde(i);
}

fn keys(g: &mut Game, frames: u32, keys: u64) {
    let mut i = input(keys, 0);
    i.dt = STEP;
    for _ in 0..frames {
        go(g, &i);
    }
}

fn air(g: &Game) -> &Airlift {
    g.airlift.as_ref().expect("a run")
}

// Where the helicopter is, metres (x, y, z), and how fast it goes.
fn at(g: &Game) -> ([f64; 3], [f64; 3], f64) {
    let f = g.flight.as_ref().expect("a helicopter");
    let (x, y, z) = f.pos_game();
    let v = f.plane.vel;
    let (_b, _p, hd) = f.plane.bank_pitch_heading();
    ([x / GU, y / GU, z / GU], [v.x as f64, v.z as f64, v.y as f64], hd as f64)
}

fn stands(g: &Game) -> bool {
    g.flight.as_ref().map_or(false, |f| f.can_leave())
}

fn crashed(g: &Game) -> bool {
    g.flight.as_ref().map_or(true, |f| f.plane.crashed())
}

// Somebody at the keys, who knows where to: they are tapped as often as it takes.
struct Hand {
    owes: [f64; 4], // ahead, to the right, up, turn
    b: bool,        // the hover's key was down
}

impl Hand {
    fn tap(&mut self, k: usize, want: f64, plus: u64, minus: u64) -> u64 {
        self.owes[k] = (self.owes[k] + want.max(-1.0).min(1.0)).max(-1.5).min(1.5);
        if self.owes[k] > 0.5 {
            self.owes[k] -= 1.0;
            plus
        } else if self.owes[k] < -0.5 {
            self.owes[k] += 1.0;
            minus
        } else {
            0
        }
    }

    // One frame on the way to (x, y) at `up` metres above the sea, no faster than `most` metres a second.
    fn flies(&mut self, g: &mut Game, to: [f64; 3], most: f64, more: u64) -> f64 {
        let (p, v, hd) = at(g);
        let (dx, dy) = (to[0] - p[0], to[1] - p[1]);
        let far = (dx * dx + dy * dy).sqrt();
        // close by it is done in the hover, whose stick says how fast
        let hover = g.flight.as_ref().map_or(false, |f| f.ctl.assist);
        let close = far < 40.0 && most < 20.0 && (v[0] * v[0] + v[1] * v[1]).sqrt() < 14.0;
        let more = if hover != close && !self.b { more | KEY_B } else { more };
        self.b = more & KEY_B != 0;
        let fast = (2.0 * 1.3 * far).sqrt().min(if hover { 0.25 } else { 0.45 } * far).min(most);
        let (wx, wy) = if far > 0.01 { (dx / far * fast, dy / far * fast) } else { (0.0, 0.0) };
        let (ax, ay) = ((wx - v[0]) * 0.55, (wy - v[1]) * 0.55);
        let (ax, ay) = if hover { (wx * 0.9, wy * 0.9) } else { (ax, ay) };
        let (s, c) = (hd.sin(), hd.cos());
        let (ahead, right) = (ax * s - ay * c, ax * c + ay * s);
        // (nose down no further than it still climbs)
        let lean = if hover { 1.0 } else { (0.7 + 0.12 * v[2] - 0.012 * (to[2] - p[2]).max(0.0)).max(0.15).min(0.62) };
        let mut k = self.tap(0, (ahead / 4.0).max(-0.6).min(lean), KEY_UP, KEY_DOWN) | self.tap(1, (right / 4.0).max(-0.5).min(0.5), KEY_RIGHT, KEY_LEFT);
        let climb = ((to[2] - p[2]) * 0.5).max(-2.5).min(6.0);
        k |= self.tap(2, (climb - v[2]) * 0.35, KEY_THRUST, KEY_CTRL);
        if far > 80.0 {
            let mut turn = dx.atan2(-dy) - hd;
            while turn > 3.14159 {
                turn -= 6.28318;
            }
            while turn < -3.14159 {
                turn += 6.28318;
            }
            k |= self.tap(3, turn * 1.2, KEY_E, KEY_Q);
        }
        let mut i = input(k | more, 0);
        i.dt = STEP;
        go(g, &i);
        far
    }
}

// How high one has to be to clear the ground between here and there (metres above the sea).
fn over(g: &mut Game, a: [f64; 3], b: [f64; 3]) -> f64 {
    let seed = g.world.seed;
    let mut top = a[2].max(b[2]);
    for n in 0..41 {
        let t = n as f64 / 40.0;
        let (x, y) = ((a[0] + (b[0] - a[0]) * t) * GU, (a[1] + (b[1] - a[1]) * t) * GU);
        let ctx = worldgen::terrain::Ctx::new(&seed, &mut g.world.cache, (x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32);
        top = top.max(ctx.ground(x, y) / GU);
    }
    top + 70.0
}

pub fn run(c: &mut Check) {
    let mut g = start();
    if g.airlift.is_none() {
        c.line(false, "a run begins");
        return;
    }
    let a = air(&g);
    println!("      {} colonies, {} towns, {} homes of the dead", a.colonies.len(), a.towns.len(), g.swarm.as_ref().map_or(0, |w| w.homes.len()));
    for (i, k) in a.colonies.iter().enumerate() {
        println!("      {}: at {:.1} {:.1} km, stores {:.2}, fuel {:.2}{}", k.name, k.at[0] / 1000.0, k.at[1] / 1000.0, k.stores, k.fuel, if a.halves[i] > 0.0 { ", walled" } else { "" });
    }
    c.line(a.colonies.len() >= 5 && a.colonies.iter().filter(|k| k.walled).count() >= 2, "there are five colonies or more, and two of them walled");
    c.line(g.aboard() && stands(&g), "one sits in the helicopter, on the ground");
    keys(&mut g, 2, 0);
    let a = air(&g);
    c.line(a.here == Some(0) && a.offers.len() >= 2, "home has two jobs or more to choose from");

    // every pad and dock is clear and level
    let n = a.colonies.len();
    let mut bad = 0;
    for i in 0..n {
        let p = air(&g).pads[i];
        g.world.stream((p.x / 1000.0).floor() as i32, (p.y / 1000.0).floor() as i32, 2, 0);
        if let Some(a) = g.airlift.as_mut() {
            a.settle(&g.world);
        }
        let (p, d) = (air(&g).pads[i], air(&g).docks[i]);
        let good = p.known && d.known && ((p.x - d.x).powi(2) + (p.y - d.y).powi(2)).sqrt() > 7.0 * GU;
        let mut near = Vec::new();
        g.world.obstacles_near(p.x, p.y, 6.0 * GU, &mut near);
        let free = near.iter().filter(|o| { let (mut x, mut y) = (p.x, p.y); o.push_out(&mut x, &mut y, 6.0 * GU) }).count() == 0;
        if !good || !free {
            bad += 1;
            println!("      {}: pad known {} dock known {} free {}", air(&g).colonies[i].name, p.known, d.known, free);
        }
    }
    c.line(bad == 0, "every colony has a clear pad, and a clear place for a crate beside it");

    // a job, with the keys (the player's own chunks come back first)
    keys(&mut g, 60, 0);
    let here = at(&g).0;
    let mut job = None;
    for (k, j) in air(&g).offers.iter().enumerate() {
        if j.kind == Kind::Deliver {
            job = Some((k, *j));
            break;
        }
    }
    let (k, j) = match job {
        Some(j) => j,
        None => {
            c.line(false, "something is to be delivered");
            return;
        }
    };
    keys(&mut g, 1, KEY_1 << k);
    keys(&mut g, 1, 0);
    c.line(air(&g).job == Some(j) && air(&g).load.is_some(), "a job is taken with its key, and the crate stands there");
    let mut hand = Hand { owes: [0.0; 4], b: false };
    // the rotor winds up
    keys(&mut g, 400, KEY_THRUST);
    let up = here[2] + 45.0;
    for _ in 0..300 {
        hand.flies(&mut g, [here[0], here[1], up], 5.0, 0);
    }
    keys(&mut g, 1, KEY_R);
    let mut took = 0;
    for f in 0..1800 {
        let crate_at = match air(&g).load {
            Some(l) => l.at,
            None => break,
        };
        // (over it first, then down until the hook is at it)
        let (p, _v, _h) = at(&g);
        let off = ((crate_at[0] - p[0]).powi(2) + (crate_at[1] - p[1]).powi(2)).sqrt();
        let z = crate_at[2] + if off < 2.5 { 22.0 } else { 30.0 };
        hand.flies(&mut g, [crate_at[0], crate_at[1], z], 8.0, 0);
        if f % 90 == 0 && std::env::var("TRACE").is_ok() {
            let a = air(&g);
            println!("      {} at {:.1} {:.1} {:.1} crate {:.1} {:.1} {:.1} hook {:.1} {:.1} {:.1} line {:.1} \"{}\"", f, p[0], p[1], p[2], crate_at[0], crate_at[1], crate_at[2], a.hook.at[0], a.hook.at[1], a.hook.at[2], a.hook.line, a.said);
        }
        if air(&g).weight() > 0.0 {
            took = f + 1;
            break;
        }
    }
    println!("      hooked after {:.0} s, crashed {}", took as f64 * STEP as f64, crashed(&g));
    c.line(took > 0, "the hook takes the crate");
    if took == 0 {
        return;
    }
    let goal = air(&g).goal().map(|t| t.1);
    c.line(goal == Some(Goal::Colony(j.to)), "and the way is to the colony that wants it");
    let to = air(&g).colonies[j.to].at;
    let there = [to[0], to[1], 0.0];
    let from = at(&g).0;
    let high = over(&mut g, from, there);
    let fuel = air(&g).fuel;
    let (mut t, mut far) = (0.0, 1.0e9);
    let mut swing = 0.0f64;
    let mut level = false;
    while t < 260.0 && far > 60.0 && !crashed(&g) {
        // (up first, and only then on)
        level = level || at(&g).0[2] > high - 30.0;
        let aim = if level { [to[0], to[1], high] } else { [from[0], from[1], high] };
        let d = hand.flies(&mut g, aim, 40.0, 0);
        far = if level { d } else { 1.0e9 };
        t += STEP as f64;
        let (p, _v, _h) = at(&g);
        let h = air(&g).hook.at;
        if crashed(&g) {
            break;
        }
        if (t as f32 / STEP).round() as i32 % 150 == 0 && std::env::var("TRACE").is_ok() {
            let f = g.flight.as_ref().expect("it");
            let a = air(&g);
            println!("      {:.0} s: at {:.0} {:.0} {:.0} going {:.1} {:.1} {:.1}, far {:.0}, high {:.0} lever {:.2} hover {} fuel {:.2} hook {:.1} {:.1} {:.1}", t, p[0], p[1], p[2], _v[0], _v[1], _v[2], d, high, f.plane.heli.map_or(0.0, |h| h.lever), f.ctl.assist, a.fuel, h[0] - p[0], h[1] - p[1], h[2] - p[2]);
        }
        swing = swing.max(((h[0] - p[0]).powi(2) + (h[1] - p[1]).powi(2)).sqrt());
    }
    let km = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt() / 1000.0;
    println!("      {:.1} km with the crate in {:.0} s; fuel {:.2} to {:.2}; the line leans {:.1} m at most; crashed {}", km, t, fuel, air(&g).fuel, swing, crashed(&g));
    c.line(far <= 60.0 && air(&g).weight() > 0.0, "it is flown there and still hangs");
    c.line(air(&g).fuel < fuel && air(&g).fuel > 0.1, "that takes fuel, and not all of it");
    c.line(swing < 14.0, "the line does not lie flat behind");
    // down over the dock until the crate stands, then it is let go
    let done = air(&g).done;
    let stores = air(&g).colonies[j.to].stores;
    for f in 0..3600 {
        let d = air(&g).docks[j.to];
        let l = match air(&g).load {
            Some(l) => l,
            None => break,
        };
        let (p, _v, _h) = at(&g);
        let off = ((d.x / GU - p[0]).powi(2) + (d.y / GU - p[1]).powi(2)).sqrt();
        let z = if off < 4.0 && d.known { d.z / GU + 19.0 } else if off < 60.0 { d.z / GU + 45.0 } else { high };
        let down = d.known && l.at[2] - d.z / GU < 0.4;
        if f % 150 == 0 && std::env::var("TRACE").is_ok() {
            println!("      {} at {:.1} {:.1} {:.1} dock {:.1} {:.1} {:.1} {} crate {:.1} {:.1} {:.1} hung {} hover {} off {:.1} \"{}\"", f, p[0], p[1], p[2], d.x / GU, d.y / GU, d.z / GU, d.known, l.at[0], l.at[1], l.at[2], l.hung, g.flight.as_ref().map_or(false, |f| f.ctl.assist), off, air(&g).said);
        }
        hand.flies(&mut g, [d.x / GU, d.y / GU, z.max(if d.known { 0.0 } else { high })], 12.0, if down { KEY_FIRE } else { 0 });
    }
    println!("      set down: {} jobs done, stores {:.2} to {:.2}, \"{}\"", air(&g).done, stores, air(&g).colonies[j.to].stores, air(&g).said);
    c.line(air(&g).done == done + 1 && air(&g).colonies[j.to].stores > stores + 0.05, "the crate is set down inside, and the stores are fuller");
    keys(&mut g, 1, KEY_R);
    // and landed on the pad
    let mut down = false;
    for _ in 0..3000 {
        let p = air(&g).pads[j.to];
        let (q, _v, _h) = at(&g);
        let off = ((p.x / GU - q[0]).powi(2) + (p.y / GU - q[1]).powi(2)).sqrt();
        hand.flies(&mut g, [p.x / GU, p.y / GU, if off < 1.5 { p.z / GU - 3.0 } else { p.z / GU + 24.0 }], 8.0, 0);
        if stands(&g) || crashed(&g) {
            down = stands(&g);
            break;
        }
    }
    c.line(down, "one lands on the pad between the walls");
    let fuel = air(&g).fuel;
    keys(&mut g, 150, 0);
    c.line(air(&g).fuel > fuel + 0.1 && !air(&g).offers.is_empty(), "there one is given fuel, and other jobs");

    // a crate that falls from high up breaks
    let _ = g.airlift_take(Kind::Deliver);
    keys(&mut g, 2, 0);
    if let Some(l) = g.airlift.as_mut().and_then(|a| a.load.as_mut()) {
        l.at[2] += 12.0;
        l.lies = false;
    }
    keys(&mut g, 90, 0);
    c.line(air(&g).job.is_none() && air(&g).load.is_none(), "a crate let go too high breaks, and the job is gone");

    // the dead at the walls: they wear them down, and a siren draws them off
    c.line(g.airlift_take(Kind::Relieve), "a colony is besieged");
    let who = air(&g).job.map_or(0, |j| j.to);
    let walls = air(&g).colonies[who].walls;
    keys(&mut g, 300, 0);
    c.line(air(&g).colonies[who].siege && air(&g).colonies[who].walls < walls, "its walls are worn");
    let _ = KEY_T;

    // an empty tank: it comes down by itself, and softly enough
    keys(&mut g, 400, KEY_THRUST);
    let home = at(&g).0;
    for _ in 0..240 {
        hand.flies(&mut g, [home[0], home[1], home[2] + 40.0], 5.0, 0);
    }
    if let Some(a) = g.airlift.as_mut() {
        a.fuel = 0.0;
    }
    for _ in 0..1500 {
        hand.flies(&mut g, [home[0], home[1], home[2] + 40.0], 5.0, 0);
        if stands(&g) || crashed(&g) {
            break;
        }
    }
    c.line(stands(&g), "with an empty tank one comes down, and lands");

    // a wreck: the next helicopter, until there is none
    let spares = air(&g).spares;
    for n in 0..spares + 1 {
        if let Some(f) = g.flight.as_mut() {
            f.plane.crash_into(flightlib::model::Crash::Obstacle);
        }
        keys(&mut g, 200, 0);
        if n == 0 {
            c.line(air(&g).spares == spares - 1 && !crashed(&g) && stands(&g), "after a wreck one sits in the next helicopter");
        }
    }
    c.line(air(&g).over, "and without another it is over");
    keys(&mut g, 1, KEY_RESTART);
    keys(&mut g, 2, 0);
    c.line(!air(&g).over && air(&g).spares == rules::SPARES && stands(&g), "Enter begins again");
}
