// A felled tree that lies, as something in the way (worldlib's logwalk.rs): walkers and zombies clamber over it, slowly, and nobody is stopped where
// one can climb; vehicles, sight and shots are stopped; the lengths that are gone are gaps. Trees are felled as the game fells them, on flat open
// ground; some places are made up, where a check needs one exact shape.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_T, KEY_UP};
use fang::math::{atan2, cos, sin, PI};
use survival::blast;
use survival::building::{self, SIDE};
use survival::foe;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::timber;
use survival::weapon;
use worldlib::bikes::{self, BikeState};
use worldlib::blocks::{self, Built};
use worldlib::cardrive::{self, CarState};
use worldlib::character::{Boom, Character, BODY_RADIUS};
use worldlib::game::Game;
use worldlib::housewalk::{to_local, to_world};
use worldlib::logs::{self, Log, Off, LANDED};
use worldlib::survive::EventKind;
use worldlib::obstacle::{Obstacle, KIND_LOG, KIND_TRUNK};
use worldlib::walker::{self, Press};
use worldlib::world::World;

use crate::fight::{aim_at, arm, hold_still};
use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const FAR: f64 = 190.0; // to each side of a log, where a crossing starts and ends

fn flat(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ((bx - ax) * (bx - ax) + (by - ay) * (by - ay)).sqrt()
}

// The trees of the loaded chunks, the nearest first.
fn trees(g: &Game) -> Vec<Obstacle> {
    let mut list: Vec<Obstacle> = Vec::new();
    for slot in g.world.slots.iter() {
        for o in slot.obs.iter() {
            if o.kind == KIND_TRUNK && (o.x / 1000.0).floor() as i32 == slot.cx && (o.y / 1000.0).floor() as i32 == slot.cy {
                list.push(*o);
            }
        }
    }
    let at = (g.ch.x, g.ch.y);
    list.sort_by(|a, b| {
        let d = |o: &Obstacle| (o.x - at.0) * (o.x - at.0) + (o.y - at.1) * (o.y - at.1);
        d(a).total_cmp(&d(b))
    });
    list
}

// Open level ground for logs: a place and a way, with room for a tall tree along it and to walk across it from both sides.
fn field(g: &Game) -> Option<((f64, f64), (f64, f64))> {
    let mut near: Vec<Obstacle> = Vec::new();
    for ring in 0..40 {
        for k in 0..12 {
            let a = (k as f32) * PI / 6.0;
            let (x0, y0) = (g.ch.x + (cos(a) as f64) * 150.0 * ring as f64, g.ch.y + (sin(a) as f64) * 150.0 * ring as f64);
            for w in 0..4 {
                let b = (w as f32) * PI / 2.0;
                let (ux, uy) = (cos(b) as f64, sin(b) as f64);
                let z = g.world.footing(x0, y0);
                let mut free = true;
                let mut d = -200.0;
                while free && d <= 1100.0 {
                    let mut side = -FAR - 60.0;
                    while free && side <= FAR + 60.0 {
                        let (x, y) = (x0 + ux * d - uy * side, y0 + uy * d + ux * side);
                        let (mut px, mut py) = (x, y);
                        let h = g.world.footing(x, y);
                        free = (h - z).abs() < 6.0 && g.world.water(x, y) < h && !g.world.indoors(x, y, h + 30.0) && !g.world.collide_circle(&mut px, &mut py, 40.0, h, &mut near);
                        side += 50.0;
                    }
                    d += 50.0;
                }
                if free {
                    return Some(((x0, y0), (ux, uy)));
                }
            }
        }
    }
    None
}

// Trees of the woods far off are felled as the game fells them, waited for, and their logs brought back: the thickest of those in a range of radius.
fn felled(g: &mut Game, from: (f64, f64), thick: (f64, f64), high: f64) -> Option<Log> {
    let (cx, cy) = ((from.0 / 1000.0).floor() as i32, (from.1 / 1000.0).floor() as i32);
    let mut out = None;
    for k in 0..9 {
        g.world.settle(cx + 5 * (k % 3 - 1), cy + 5 * (k / 3 - 1), 2);
        let mut best: Option<Obstacle> = None;
        for o in trees(g).iter() {
            let tall = o.crown_top.max(o.top) - g.world.footing(o.x, o.y);
            if o.hu >= thick.0 && o.hu < thick.1 && tall > high && best.map_or(true, |b| o.hu > b.hu) {
                best = Some(*o);
            }
        }
        if let Some(o) = best {
            g.world.logs.clear();
            if g.world.fell_tree(&o, (1.0, 0.0), 20.0, from) {
                for _n in 0..400 {
                    g.world.logs.step(0.05);
                }
                // (whole here: trees that break have checks of their own)
                out = g.world.logs.list.last().copied().filter(|l| l.lies()).map(|mut l| {
                    l.snaps = 0;
                    l
                });
            }
            g.world.logs.clear();
            break;
        }
    }
    // (back to where the player is)
    g.world.settle((g.ch.x / 1000.0).floor() as i32, (g.ch.y / 1000.0).floor() as i32, 3);
    out
}

// The log, lying at another place: along (ux, uy) from its stump there, as far down as it falls there.
fn lay(g: &mut Game, mut l: Log, at: (f64, f64), way: (f64, f64)) {
    l.x = at.0;
    l.y = at.1;
    l.z = g.world.footing(at.0, at.1);
    l.ux = way.0;
    l.uy = way.1;
    g.world.logs.clear();
    l.rest = g.world.stops_at(&l);
    l.age = 100.0;
    g.world.logs.add(l, at.0, at.1);
}

// A log of a made-up shape, lying where a felled one lay: along (ux, uy) from its stump, leaning `rest`.
fn made(g: &mut Game, at: (f64, f64), way: (f64, f64), r: f64, cut: f64, high: f64, crown: f64, rest: f64) {
    let z = g.world.footing(at.0, at.1);
    let n = timber::lengths(high);
    let l = Log { x: at.0, y: at.1, part: 0, z: z, ux: way.0, uy: way.1, r: r, cut: cut, high: high, crown: crown, crown_r: 60.0, rest: rest, takes: 1.0, age: 100.0, told: LANDED, n: n, first: 0, end: n, gone: 0, snaps: 0, at: 0, left: 1.0, off: Off::none(), tree: None, post: 0, flight: None, burnt: false };
    g.world.logs.clear();
    g.world.logs.add(l, at.0, at.1);
}

// The upper and lower side of the trunk at h above the ground under it, and its radius.
fn sides(w: &World, l: &Log, h: f64) -> (f64, f64, f64) {
    let p = l.point(h);
    let g = w.footing(p[0], p[1]);
    (p[2] - l.thick(h) - g, p[2] + l.thick(h) - g, l.thick(h))
}

// The place `aside` of the trunk at h (to the left of the way it fell).
fn beside(l: &Log, h: f64, aside: f64) -> (f64, f64) {
    let p = l.point(h);
    (p[0] - l.uy * aside, p[1] + l.ux * aside)
}

fn put(g: &mut Game, x: f64, y: f64, fx: f64, fy: f64) {
    let yaw = atan2(-fx as f32, -fy as f32);
    g.ch.place(x, y, yaw);
    let ground = g.world.footing(x, y);
    g.ch.z = g.world.stand(x, y, ground);
    g.boom = Boom::new(yaw);
    calm(g, 0, 2);
}

// Frames in which nobody is about and the player neither tires nor starves.
fn calm(g: &mut Game, keys: u64, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        frame(g, &input(keys, 0));
    }
}

// What a way on foot came to.
struct Went {
    frames: u32,
    got: f64,    // how far along the way
    rose: f64,   // the most the feet were above the ground
    jump: f64,   // the largest change of height in a frame
    slowest: f64, // the least speed once under way
    near: f64,   // the nearest to the trunk's middle line
}

// The player walks from where it is along (fx, fy) until it has gone `far`, or half a minute.
fn walk(g: &mut Game, fx: f64, fy: f64, far: f64) -> Went {
    let from = (g.ch.x, g.ch.y);
    let mut w = Went { frames: 0, got: 0.0, rose: 0.0, jump: 0.0, slowest: 1.0e9, near: 1.0e9 };
    while w.frames < 1800 && w.got < far {
        let was = g.ch.z - g.world.footing(g.ch.x, g.ch.y);
        calm(g, KEY_UP, 1);
        let up = g.ch.z - g.world.footing(g.ch.x, g.ch.y);
        w.frames += 1;
        w.got = (g.ch.x - from.0) * fx + (g.ch.y - from.1) * fy;
        w.rose = w.rose.max(up);
        w.jump = w.jump.max((up - was).abs());
        if w.frames > 30 {
            w.slowest = w.slowest.min(g.ch.speed as f64);
        }
        for l in g.world.logs.list.iter() {
            if let Some((_h, d)) = l.beside(g.ch.x, g.ch.y) {
                w.near = w.near.min(d);
            }
        }
    }
    w
}

// Across the log at h: from one side of it to the other.
fn across(g: &mut Game, h: f64) -> Went {
    let l = g.world.logs.list[g.world.logs.list.len() - 1];
    let (x, y) = beside(&l, h, -FAR);
    put(g, x, y, -l.uy, l.ux);
    walk(g, -l.uy, l.ux, 2.0 * FAR)
}

// The same way with the logs out of the world.
fn without(g: &mut Game, h: f64) -> Went {
    let l = g.world.logs.list[g.world.logs.list.len() - 1];
    let kept: Vec<Log> = g.world.logs.list.clone();
    g.world.logs.clear();
    let (x, y) = beside(&l, h, -FAR);
    put(g, x, y, -l.uy, l.ux);
    let w = walk(g, -l.uy, l.ux, 2.0 * FAR);
    g.world.logs.list = kept;
    g.world.logs.touch();
    w
}

fn crossing(c: &mut Check, g: &mut Game) {
    let l = g.world.logs.list[0];
    let h = (l.crown * 0.6).max(30.0);
    let (under, top, _r) = sides(&g.world, &l, h);
    let with = across(g, h);
    let free = without(g, h);
    c.line(with.got >= 2.0 * FAR && with.rose > 0.6 * top && with.frames > free.frames, &format!("the player clambers over a log ({:.0} to {:.0} up): {} frames against {} without, {:.0} up", under, top, with.frames, free.frames, with.rose));
    c.line((with.slowest - 185.0 * timber::OVER_LOG).abs() < 12.0, &format!("slowly on it: {:.0} of the run's 185", with.slowest));
}

// Along the middle of the trunk, from beyond the top to the stump and back.
fn along(c: &mut Check, g: &mut Game) {
    let l = g.world.logs.list[0];
    let mut jump = 0.0f64;
    let mut far = 0.0;
    for back in [false, true] {
        // (from 90 before the stump outwards, and from 90 beyond the top back)
        let (end, out, fx, fy) = if back { (0.0, -90.0, l.ux, l.uy) } else { (l.high, 90.0, -l.ux, -l.uy) };
        let p = l.point(end);
        let q = (p[0] + l.ux * out, p[1] + l.uy * out);
        put(g, q.0, q.1, fx, fy);
        let w = walk(g, fx, fy, l.high + 120.0);
        jump = jump.max(w.jump);
        far += w.got;
    }
    c.line(jump < 12.0 && far >= 2.0 * (l.high + 120.0), &format!("walking along it end to end throws nobody up: {:.0} of it, at most {:.1} a frame", far, jump));
}

// The hard crossing: the climbable place whose top is highest, at a sprint in the shared step's 30 steps a second.
fn sprinting(c: &mut Check, g: &mut Game, felled: &[Log], at: (f64, f64), way: (f64, f64)) {
    let mut best = (0, 0.0, 0.0);
    for i in 0..felled.len() {
        lay(g, felled[i], at, way);
        let l = g.world.logs.list[0];
        let mut h = 10.0;
        while h < l.crown.min(l.high - 30.0) {
            let (under, top, _r) = sides(&g.world, &l, h);
            // (not where a body would be up against a wall part of it, nearer to the stump)
            let free = h >= 45.0 && sides(&g.world, &l, h - 40.0).1 <= timber::CLIMBED || l.r < 12.0;
            if free && under <= timber::DUCKED && top <= timber::CLIMBED && top > best.2 {
                best = (i, h, top);
            }
            h += 5.0;
        }
    }
    lay(g, felled[best.0], at, way);
    let l = g.world.logs.list[0];
    let mut body = Character::new();
    let mut near: Vec<Obstacle> = Vec::new();
    let mut all = true;
    let mut least: f64 = 1.0e9;
    let mut jump = 0.0f64;
    for n in 0..8 {
        // (at eight phases of the stride against the trunk)
        let (x, y) = beside(&l, best.1, -(150.0 + 1.3 * n as f64));
        let yaw = atan2(l.uy as f32, -l.ux as f32);
        body.place(x, y, yaw);
        body.ground(&g.world);
        body.ground(&g.world);
        let mut feet = body.feet();
        let press = Press { ahead: 255, aside: 128, held: walker::SPRINT, yaw: walker::turn_of(yaw), pitch: 16384 };
        let mut rose = 0.0f64;
        let mut was = 0.0;
        for _step in 0..90 {
            let p = feet.place();
            body.log_pace = g.world.logs.pace(&g.world, p[0], p[1], p[2]) as f32;
            walker::walk(&g.world, &mut body, &mut feet, &press, &mut near);
            let p = feet.place();
            let up = p[2] - g.world.footing(p[0], p[1]);
            rose = rose.max(up);
            jump = jump.max((up - was).abs());
            was = up;
            if let Some((_h, d)) = l.beside(p[0], p[1]) {
                if d < 4.0 {
                    least = least.min(up);
                }
            }
        }
        let end = feet.place();
        let side = -(end[0] - l.x) * l.uy + (end[1] - l.y) * l.ux;
        all = all && side > 40.0 && rose > 0.7 * best.2;
    }
    c.line(all, &format!("at a sprint, 30 steps a second, over the highest climbable place ({:.0}): on it, not through it (on the middle line at least {:.0} up, at most {:.1} a step)", best.2, least, jump));
}

// A zombie comes over the log to the player, who stands on the other side.
fn zombie(c: &mut Check, g: &mut Game) {
    let l = g.world.logs.list[0];
    let h = (l.crown * 0.6).max(30.0);
    let mut times = [0u32; 2];
    let mut rose = 0.0f64;
    let mut jump = 0.0f64;
    let kept: Vec<Log> = g.world.logs.list.clone();
    for k in 0..2 {
        if k == 1 {
            g.world.logs.clear();
        }
        let (px, py) = beside(&l, h, 110.0);
        let (zx, zy) = beside(&l, h, -FAR);
        put(g, px, py, l.uy, -l.ux);
        survival_mut(g).foes.list.clear();
        let z = g.world.footing(zx, zy);
        let id = survival_mut(g).foes.spawn(foe::WALKER, zx, zy, z, atan2(-l.uy as f32, l.ux as f32) + PI, Mind::Chase, true);
        let mut was = 0.0;
        for n in 0..900 {
            survival_mut(g).needs = Needs::new();
            frame(g, &input(0, 0));
            let at = match survival(g).foes.list.iter().find(|z| z.id == id) {
                Some(z) => *z,
                None => break,
            };
            let up = at.z - g.world.footing(at.x, at.y);
            if k == 0 {
                rose = rose.max(up);
                jump = jump.max((up - was).abs());
            }
            was = up;
            if flat(at.x, at.y, g.ch.x, g.ch.y) < 50.0 {
                times[k] = n;
                break;
            }
        }
        survival_mut(g).foes.list.clear();
    }
    g.world.logs.list = kept;
    g.world.logs.touch();
    c.line(times[0] > 0 && times[1] > 0 && times[0] > times[1] && rose > 20.0 && jump < 14.0, &format!("a walker clambers over it and gets to the player: {} frames against {}, {:.0} up, at most {:.1} a frame", times[0], times[1], rose, jump));
}

// The largest tree's butt is a wall; one goes round the stump end.
fn butt(c: &mut Check, g: &mut Game) {
    let l = g.world.logs.list[g.world.logs.list.len() - 1];
    let mut h = 5.0;
    let mut high = 0.0;
    while h < l.high {
        let (under, top, _r) = sides(&g.world, &l, h);
        if under <= timber::DUCKED && top > timber::CLIMBED {
            high = h;
        }
        h += 5.0;
    }
    if high < 30.0 {
        return c.line(false, &format!("the butt of the largest tree (radius {:.0}) is higher than one climbs", l.r));
    }
    let at = high * 0.5;
    let (_under, top, r) = sides(&g.world, &l, at);
    let w = across(g, at);
    let pushed = l.beside(g.ch.x, g.ch.y).map_or(0.0, |v| v.1);
    c.line(w.got < FAR && w.rose < timber::CLIMBED && pushed > r + BODY_RADIUS - 2.0, &format!("the butt of a large tree (radius {:.0}, top {:.0} up) stops a body: {:.0} of {:.0} walked, {:.0} from its middle", l.r, top, w.got, 2.0 * FAR, pushed));
    // round by the stump
    let mut legs = [beside(&l, at, -FAR * 0.6), beside(&l, 0.0, -FAR * 0.6), beside(&l, 0.0, FAR * 0.6), beside(&l, at, FAR * 0.6)];
    for k in 1..3 {
        legs[k] = (legs[k].0 - l.ux * 120.0, legs[k].1 - l.uy * 120.0);
    }
    let mut ok = true;
    put(g, legs[0].0, legs[0].1, -l.ux, -l.uy);
    for k in 1..4 {
        let (dx, dy) = (legs[k].0 - g.ch.x, legs[k].1 - g.ch.y);
        let d = (dx * dx + dy * dy).sqrt();
        let (fx, fy) = (dx / d, dy / d);
        g.boom = Boom::new(atan2(-fx as f32, -fy as f32));
        g.ch.yaw = g.boom.yaw;
        ok = ok && walk(g, fx, fy, d - 4.0).got >= d - 4.0;
    }
    c.line(ok && flat(g.ch.x, g.ch.y, legs[3].0, legs[3].1) < 40.0, "and one goes round its end to the other side");
    // NPCs' ways know it
    let mut boxes: Vec<Obstacle> = Vec::new();
    let z = g.world.footing(l.x, l.y);
    let p = l.point(at);
    g.world.logs.ways(&g.world, p[0], p[1], 60.0, z, &mut boxes);
    c.line(boxes.iter().any(|b| b.kind == KIND_LOG), &format!("who looks for a way takes the butt for a wall ({} boxes there)", boxes.len()));
}

// A log that leans is walked under where it is high.
fn leaning(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 14.0, 20.0, 400.0, 300.0, 1.1);
    let l = g.world.logs.list[0];
    let h = 150.0;
    let (under, top, _r) = sides(&g.world, &l, h);
    let w = across(g, h);
    c.line(under > timber::DUCKED && w.got >= 2.0 * FAR && w.rose < 2.0 && w.slowest > 180.0, &format!("one walks under a log that leans ({:.0} to {:.0} up), at full speed", under, top));
}

fn gaps(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 1.6);
    let (a, b) = g.world.logs.list[0].ends(1);
    let h = (a + b) * 0.5;
    let shut = across(g, h);
    g.world.logs.list[0].gone = 1 << 1;
    g.world.logs.touch();
    let open = across(g, h);
    let free = without(g, h);
    c.line(open.frames == free.frames && open.rose < 2.0 && shut.frames > free.frames && shut.rose > 20.0, &format!("through a gap at full speed: {} frames (without a log {}, over the length before it was taken {})", open.frames, free.frames, shut.frames));
}

fn crown(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    // a trunk high enough to be out of the way of the feet, with its boughs
    made(g, at, way, 12.0, 20.0, 440.0, 200.0, 1.6);
    let l = g.world.logs.list[0];
    let (x, y) = beside(&l, 300.0, 36.0);
    let z = g.world.footing(x, y);
    let pace = g.world.logs.pace(&g.world, x, y, z);
    let (mx, my) = beside(&l, 300.0, 2.0);
    let on = g.world.logs.pace(&g.world, mx, my, z);
    let (fx, fy) = beside(&l, 300.0, 60.0);
    let out = g.world.logs.pace(&g.world, fx, fy, z);
    put(g, x, y, l.ux, l.uy);
    let w = walk(g, l.ux, l.uy, 90.0);
    c.line(pace == timber::IN_CROWN && on == timber::OVER_LOG && out == 1.0 && (w.slowest - 185.0 * timber::IN_CROWN).abs() < 12.0, &format!("in the crown at {:.1} ({:.0} a second), on the trunk {:.1}, beside the boughs {:.0}", pace, w.slowest, on, out));
}

fn sight(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 1.6);
    let l = g.world.logs.list[0];
    let h = 150.0;
    let (under, top, _r) = sides(&g.world, &l, h);
    let (a, b) = (beside(&l, h, -100.0), beside(&l, h, 100.0));
    let mut scratch = Vec::new();
    let line = |w: &World, z: f64, scratch: &mut Vec<Obstacle>| w.sight_blocked([a.0, a.1, w.footing(a.0, a.1) + z], [b.0, b.1, w.footing(b.0, b.1) + z], scratch);
    let knee = line(&g.world, (under + top) * 0.5, &mut scratch);
    let head = line(&g.world, 60.0, &mut scratch);
    let below = line(&g.world, under - 8.0, &mut scratch);
    c.line(knee.map_or(false, |t| (t - 0.5 + l.thick(h) / 200.0).abs() < 0.03) && head.is_none() && below.is_none(), &format!("a line at knee height is stopped ({:.0} to {:.0} up), at head height and under it free", under, top));
    // a zombie stands on one side and a figure lies on the other
    let eye = [a.0, a.1, g.world.footing(a.0, a.1) + 55.0];
    let prone = [beside(&l, h, 40.0).0, beside(&l, h, 40.0).1, g.world.footing(a.0, a.1) + 14.0];
    let stands = [prone[0], prone[1], prone[2] + 50.0];
    c.line(g.world.sight_blocked(eye, prone, &mut scratch).is_some() && g.world.sight_blocked(eye, stands, &mut scratch).is_none(), "who lies behind it is hidden, who stands is seen and looks over it");
    let gone = l.length_at(h);
    g.world.logs.list[0].gone = 1 << gone;
    g.world.logs.touch();
    c.line(line(&g.world, (under + top) * 0.5, &mut scratch).is_none(), "through a gap the line is free");
}

// A shot: low into a zombie's legs behind the log it goes into the wood, at the head over it it goes home.
fn shot(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 13.0, 20.0, 440.0, 440.0, 1.6);
    let l = g.world.logs.list[0];
    let h = 100.0;
    let (from, to) = (beside(&l, h, -150.0), beside(&l, h, 40.0));
    let mut hits = [false; 2];
    for k in 0..2 {
        arm(g, weapon::PISTOL);
        put(g, from.0, from.1, -l.uy, l.ux);
        arm(g, weapon::PISTOL);
        let z = g.world.footing(to.0, to.1);
        survival_mut(g).foes.spawn(foe::WALKER, to.0, to.1, z, atan2(l.uy as f32, -l.ux as f32), Mind::Idle, false);
        aim_at(g, if k == 0 { 18.0 } else { 56.0 }, BUTTON_RIGHT);
        hold_still(g);
        frame(g, &input(0, BUTTON_RIGHT | BUTTON_LEFT));
        for _f in 0..30 {
            hits[k] = hits[k] || seen(g, worldlib::survive::EventKind::Hit) > 0;
            hold_still(g);
            frame(g, &input(0, BUTTON_RIGHT));
        }
        survival_mut(g).foes.list.clear();
    }
    c.line(!hits[0] && hits[1], &format!("a shot at the legs behind it goes into the wood ({}), one at the head over it hits ({})", !hits[0], hits[1]));
}

// A car at speed stops at the trunk, drives through the thin top and over the stump, and gets away from under one.
fn car(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 1.6);
    let l = g.world.logs.list[0];
    let angle = (l.ux).atan2(-l.uy);
    let go = (-l.uy, l.ux);
    let run = |g: &mut Game, h: f64, frames: u32| -> (f64, f64) {
        let p = l.point(h);
        let mut car = CarState { x: p[0] - go.0 * 420.0, y: p[1] - go.1 * 420.0, angle: angle, speed: 0.0, steer: 0.0 };
        let mut scratch = Vec::new();
        let mut fast = 0.0f64;
        for _f in 0..frames {
            car = cardrive::drive_style(&car, 0, 1.0, 0.0, false, 1.0 / 60.0, &g.world, None, &mut scratch);
            fast = fast.max(car.speed);
        }
        ((car.x - p[0]) * go.0 + (car.y - p[1]) * go.1, fast)
    };
    let (stops, fast) = run(g, 150.0, 240);
    c.line(stops < -(cardrive::HALF_LENGTH) && stops > -(cardrive::HALF_LENGTH + 40.0) && fast > 150.0, &format!("a car at {:.0} stops at the trunk, {:.0} before its middle", fast, -stops));
    // thin at the top: a tree of a small radius
    made(g, at, way, 8.0, 20.0, 440.0, 440.0, 1.6);
    let thin = run(g, 430.0, 240).0;
    c.line(thin > 100.0, &format!("and drives through the thin top ({:.1} in radius), {:.0} beyond it", g.world.logs.list[0].thick(430.0), thin));
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 1.6);
    g.world.logs.list[0].gone = 0xffff;
    g.world.logs.touch();
    let over = run(g, 0.0, 240).0;
    c.line(over > 100.0, &format!("over a stump: {:.0} beyond it", over));
    // a log has come down on a car
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 1.6);
    let mut scratch = Vec::new();
    let p = l.point(150.0);
    let mut moved = [0.0f64; 3];
    let angles = [angle, angle + 1.5707963267948966, angle + 0.5];
    for k in 0..3 {
        let start = CarState { x: p[0], y: p[1], angle: angles[k], speed: 0.0, steer: 0.0 };
        let held = cardrive::blocked(&start, &g.world, None, &mut scratch);
        let mut car = start;
        for _f in 0..180 {
            car = cardrive::drive_style(&car, 0, 1.0, 0.0, false, 1.0 / 60.0, &g.world, None, &mut scratch);
        }
        moved[k] = if held { flat(car.x, car.y, start.x, start.y) } else { 0.0 };
    }
    c.line(moved.iter().all(|m| *m > 200.0), &format!("a car that a log lies on drives away, across, along and aslant of it: {:.0}, {:.0}, {:.0}", moved[0], moved[1], moved[2]));
    // the boxes: none where a length is gone, none for the thin top, and what is high up stops no car
    let mut boxes: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(p[0], p[1], 600.0, &mut boxes);
    let n = boxes.iter().filter(|o| o.kind == KIND_LOG).count();
    g.world.logs.list[0].gone = 1 << 1;
    g.world.logs.touch();
    g.world.obstacles_near(p[0], p[1], 600.0, &mut boxes);
    let fewer = boxes.iter().filter(|o| o.kind == KIND_LOG).count();
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 0.9);
    g.world.obstacles_near(p[0], p[1], 600.0, &mut boxes);
    let up = boxes.iter().filter(|o| o.kind == KIND_LOG && o.rooftop).count();
    c.line(n >= 11 && fewer < n && up > 0, &format!("its boxes: {}, {} with a length gone, {} of a leaning one overhead", n, fewer, up));
}

// A cube is not put into a log.
fn cube(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 1.6);
    let l = g.world.logs.list[0];
    survival_mut(g).bag.clear();
    let s = survival_mut(g);
    s.bag.add(survival::item::WOOD, 40);
    s.bag.add(survival::item::SCRAP, 10);
    let (x, y) = beside(&l, 150.0, -70.0);
    put(g, x, y, -l.uy, l.ux);
    let keys = |g: &mut Game, k: u64, b: u8| {
        survival_mut(g).foes.list.clear();
        frame(g, &input(k, b));
    };
    keys(g, KEY_T, 0);
    let mut refused = 0;
    let mut inside = 0;
    for n in 0..40 {
        g.boom.tilt = 0.05 + 0.02 * (n as f32);
        for _f in 0..8 {
            keys(g, 0, 0);
        }
        let spot = match survival(g).building.spot {
            Some(s) => s,
            None => continue,
        };
        let mut boxes: Vec<Obstacle> = Vec::new();
        g.world.obstacles_near(spot.block.x, spot.block.y, 40.0, &mut boxes);
        let hit = boxes.iter().filter(|o| o.kind == KIND_LOG && o.z0 < spot.block.top()).any(|o| {
            let (mut px, mut py) = (spot.block.x, spot.block.y);
            o.push_out(&mut px, &mut py, 18.0)
        });
        if hit && spot.why == "" {
            inside += 1;
        }
        if hit && spot.why == "something stands there" {
            refused += 1;
        }
    }
    keys(g, KEY_T, 0);
    c.line(refused > 0 && inside == 0, &format!("a cube is refused in a log ({} places looked at are, none allowed)", refused));
}

// Pedalled for four seconds at the trunk's middle, and then from under it: a bicycle stops, and one that a log lies on gets away.
fn bicycle(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 14.0, 20.0, 440.0, 440.0, 1.6);
    let l = g.world.logs.list[0];
    let angle = (l.ux).atan2(-l.uy);
    let go = (-l.uy, l.ux);
    let p = l.point(150.0);
    let ride = |g: &mut Game, back: f64, angle: f64| -> (f64, f64) {
        let mut bike = BikeState::at(&g.world, p[0] - go.0 * back, p[1] - go.1 * back, angle);
        let from = (bike.x, bike.y);
        let press = Press { ahead: 255, aside: 128, held: 0, yaw: 0, pitch: 0 };
        let mut near = Vec::new();
        let mut fast = 0.0f64;
        for _n in 0..120 {
            bike = bikes::ride_step(&bike, &press, &g.world, None, &mut near).0;
            fast = fast.max(bike.speed);
        }
        (flat(from.0, from.1, bike.x, bike.y), fast)
    };
    let (went, fast) = ride(g, 200.0, angle);
    c.line(went < 200.0 - 10.0 && fast > 100.0, &format!("a bicycle at {:.0} stops at the trunk, {:.0} before its middle", fast, 200.0 - went));
    let (across, aslant) = (ride(g, 0.0, angle).0, ride(g, 0.0, angle + 0.5).0);
    c.line(across > 150.0 && aslant > 150.0, &format!("one that a log lies on is ridden away, across and aslant of it: {:.0}, {:.0}", across, aslant));
}

// Beside the logs nothing is other than without them; and what they change is at them.
fn nothing(c: &mut Check, g: &mut Game) {
    let kept: Vec<Log> = g.world.logs.list.clone();
    let mut away = 0u32;
    let mut differ = 0u32;
    let mut there = 0u32;
    let mut changed = 0u32;
    let mut scratch: Vec<Obstacle> = Vec::new();
    for l in kept.iter() {
        for n in 0..3000u32 {
            let along = ((n * 137) % 1500) as f64 - 300.0;
            let side = ((n * 263) % 1100) as f64 - 550.0;
            let (x, y) = (l.x + l.ux * along - l.uy * side, l.y + l.uy * along + l.ux * side);
            let z = g.world.footing(x, y);
            // nowhere near any of them, or well on one
            let on = kept.iter().any(|k| k.beside(x, y).map_or(false, |(h, d)| d < k.thick(h) && k.has(k.length_at(h))));
            let clear = kept.iter().all(|k| (x - k.x) * (x - k.x) + (y - k.y) * (y - k.y) > (k.high + k.crown_r + 150.0) * (k.high + k.crown_r + 150.0) || k.beside(x, y).map_or(false, |(_h, d)| d > k.crown_r + 60.0));
            let mut ask = |w: &World| {
                let stand = w.stand(x, y, z);
                let (mut px, mut py) = (x, y);
                w.collide_circle(&mut px, &mut py, 12.0, z, &mut scratch);
                let line = w.sight_blocked([x, y, z + 25.0], [x + 120.0, y + 45.0, z + 25.0], &mut scratch);
                w.obstacles_near(x, y, 20.0, &mut scratch);
                (stand.to_bits(), px.to_bits(), py.to_bits(), line.map(|t| t.to_bits()), scratch.len(), w.logs.pace(w, x, y, z).to_bits())
            };
            if clear {
                let with = ask(&g.world);
                g.world.logs.clear();
                let free = ask(&g.world);
                g.world.logs.list = kept.clone();
                g.world.logs.touch();
                away += 1;
                // (a line that goes off towards a log may meet it)
                differ += if with.0 != free.0 || with.1 != free.1 || with.2 != free.2 || with.4 != free.4 || with.5 != free.5 || with.3 != free.3 && g.world.logs.enter([x, y, z + 25.0], [x + 120.0, y + 45.0, z + 25.0]) > 1.0 { 1 } else { 0 };
            } else if on {
                let with = ask(&g.world);
                g.world.logs.clear();
                let free = ask(&g.world);
                g.world.logs.list = kept.clone();
                g.world.logs.touch();
                there += 1;
                changed += if with != free { 1 } else { 0 };
            }
        }
    }
    g.world.logs.touch();
    c.line(away > 1000 && differ == 0 && there > 10 && changed > there / 2, &format!("away from the logs nothing differs from the world with them taken out ({} places; on them {} of {} do)", away, changed, there));
    // a lying log rests where it did: no tree rests on another, nor on itself
    let mut same = true;
    for l in kept.iter() {
        same = same && (g.world.stops_at(l) - l.rest).abs() < 1.0e-9;
    }
    c.line(same, "where a tree would come to rest is what it was: not on its own log");
}

// One who comes down by parachute lands on the log, on the hump or on top of the butt, and stays on top.
fn landing(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    use worldlib::skydive::{self, Dive, Pull, GROUND};
    made(g, at, way, 24.0, 26.0, 440.0, 440.0, 1.6);
    let l = g.world.logs.list[0];
    let mut ok = true;
    let mut heights = [0.0f64; 2];
    for (k, h) in [(0, 40.0), (1, 260.0)] {
        let p = l.point(h);
        let ground = g.world.footing(p[0], p[1]);
        let mut d = Dive::new(p[0], p[1], ground + 500.0, [0.0, 0.0, -4.0], 0.0);
        d.state = skydive::GLIDES;
        d.open = 1.0;
        let pull = Pull::nothing(0.0);
        let mut landed = None;
        for _n in 0..900 {
            // (straight down on the spot)
            d.x = p[0];
            d.y = p[1];
            landed = skydive::step(&mut d, &g.world, &pull);
            if landed.is_some() {
                break;
            }
        }
        match landed {
            Some(v) => {
                let top = sides(&g.world, &l, h).1;
                heights[k] = v.z - ground;
                ok = ok && v.on == GROUND && (v.z - ground - top).abs() < 6.0;
                let mut ch = Character::new();
                ch.place(v.x, v.y, 0.0);
                ch.z = v.z;
                ch.ground(&g.world);
                let (mut x, mut y) = (ch.x, ch.y);
                let mut scratch = Vec::new();
                g.world.collide_circle(&mut x, &mut y, BODY_RADIUS, ch.z, &mut scratch);
                ok = ok && (ch.z - v.z).abs() < 6.0 && flat(x, y, ch.x, ch.y) < 1.0;
            }
            None => ok = false,
        }
    }
    c.line(ok, &format!("one who comes down on it lands on it: {:.0} up on the butt, {:.0} farther on, and stays there", heights[0], heights[1]));
}

// A trunk that breaks: what is beyond begins where the trunk lay, whatever way that leant, and comes to rest on what is under it.
fn breaks(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    let (mut tried, mut apart, mut reach, mut held, mut deep, mut longest) = (0, 0.0f64, 0, 0, 0.0f64, 0.0f64);
    let mut lengths = true;
    for rest in [0.8, 1.2, 1.5, 1.6] {
        made(g, at, way, 10.0, 20.0, 700.0, 420.0, rest);
        let whole = g.world.logs.list[0];
        for k in 1..whole.n {
            made(g, at, way, 10.0, 20.0, 700.0, 420.0, rest);
            if !g.world.break_log(0, k) {
                continue;
            }
            tried += 1;
            let (a, b) = (g.world.logs.list[0], g.world.logs.list[1]);
            lengths = lengths && (0..whole.n).all(|j| a.has(j) == (j < k) && b.has(j) == (j >= k)) && a.part == 0 && b.part == 1;
            for j in 0..21 {
                let h = b.low() + (b.top() - b.low()) * j as f64 / 20.0;
                let (p, q) = (whole.in_the_end().point(h), b.point(h));
                apart = apart.max(((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt());
            }
            let mut time = 0.0;
            while !g.world.logs.list[1].still() && time < 20.0 {
                g.world.logs_step(0.02);
                time += 0.02;
            }
            longest = longest.max(time);
            let b = g.world.logs.list[1];
            // (one that is long enough to reach the ground from where it broke touches it somewhere, or its crown does; none is far under it)
            let mut least = 1.0e9f64;
            for j in 0..41 {
                let h = b.low() + (b.top() - b.low()) * j as f64 / 40.0;
                let p = b.point(h);
                least = least.min(p[2] - b.thick(h) - g.world.footing(p[0], p[1]));
            }
            let rim = b.rim();
            if rim[2] - g.world.footing(rim[0], rim[1]) < b.top() - b.low() - 20.0 {
                reach += 1;
                held += if least < 16.0 { 1 } else { 0 };
            }
            deep = deep.min(least);
        }
    }
    c.line(tried >= 20 && lengths && apart < 0.01, &format!("{} broken trunks: the farther part begins where the trunk lay ({:.4} units off at most), and each length is in one part only", tried, apart));
    c.line(reach > 8 && held == reach && deep > -4.0 && longest < 4.0, &format!("those that reach the ground come to rest on it ({} of {}; no lower side more than {:.1} units under it) within {:.1} s", held, reach, (-deep).max(0.0), longest));
}

// Trees felled as the game fells them, in the woods and along streets with houses, every one a way drawn from its place. Each is let lie, and looked at.
fn walker_at(g: &mut Game, kind: foe::FoeKind, x: f64, y: f64) -> u32 {
    let z = g.world.footing(x, y);
    survival_mut(g).foes.spawn(kind, x, y, z, 0.0, Mind::Idle, false)
}

fn health(g: &Game, id: u32) -> f64 {
    survival(g).foes.list.iter().find(|z| z.id == id && z.alive()).map_or(0.0, |z| z.hp)
}

// Frames of the game in which those spawned stay where they are, until no log moves; how often each sound of a tree was to be heard.
fn run_down(g: &mut Game, hold: &[(u32, f64, f64)]) -> (u32, u32, u32) {
    let (mut snaps, mut downs, mut falls) = (0, 0, 0);
    let mut calm_for = 0;
    for _n in 0..1500 {
        {
            let z: Vec<(f64, f64, f64)> = hold.iter().map(|h| (h.1, h.2, g.world.footing(h.1, h.2))).collect();
            let s = survival_mut(g);
            s.needs = Needs::new();
            for f in s.foes.list.iter_mut() {
                for (k, h) in hold.iter().enumerate() {
                    if f.id == h.0 && f.alive() {
                        f.x = z[k].0;
                        f.y = z[k].1;
                        f.z = z[k].2;
                        f.mind = Mind::Idle;
                        f.knock = 0.0;
                    }
                }
            }
        }
        frame(g, &input(0, 0));
        snaps += seen(g, EventKind::TreeSnaps);
        downs += seen(g, EventKind::TreeDown);
        falls += seen(g, EventKind::TreeFalls);
        calm_for = if all_still(g) { calm_for + 1 } else { 0 };
        if calm_for > 120 {
            break;
        }
    }
    (snaps, downs, falls)
}

// A wooden cube over the field, as a roof edge: a tall tree comes down on it, breaks past it, and the far part comes off it and falls to the ground
// beyond, where somebody stands.
fn over_cube(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    g.world.settle(12, 12, 2);
    let tree = trees(g).into_iter().find(|o| {
        let h = o.crown_top.max(o.top) - g.world.footing(o.x, o.y);
        h > 500.0 && h < 800.0
    });
    g.world.settle((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32, 3);
    let tree = match tree {
        Some(t) => t,
        None => return c.line(false, "there is a tall tree for the cube"),
    };
    let high = tree.crown_top.max(tree.top) - g.world.footing(tree.x, tree.y) - 20.0;
    let mut found = None;
    'search: for part in [0.45, 0.5, 0.55, 0.6, 0.65, 0.4, 0.35] {
        for back in [0.0, 37.0, 71.0, 113.0, 149.0, 191.0] {
            g.world.blocks.clear();
            g.world.logs.clear();
            let stump = (at.0 + way.0 * back, at.1 + way.1 * back);
            let (x, y) = (stump.0 + way.0 * high * part, stump.1 + way.1 * high * part);
            let ground = g.world.footing(x, y);
            let _ = g.world.blocks.add(Built { kind: building::WOOD, x: x, y: y, ux: way.0, uy: way.1, z: ground + SIDE, foot: ground + SIDE, turn: blocks::WEST, over: true, left: 1.0, hid: 0 });
            let o = moved_to(g, &tree, stump.0, stump.1);
            if !g.world.fell_tree(&o, way, 20.0, stump) {
                continue;
            }
            let_lie(g);
            let b = match g.world.logs.list.get(1) {
                Some(b) => *b,
                None => continue,
            };
            if g.world.logs.list.len() == 2 && b.off.from[2] > 15.0 && b.takes > 0.0 && over_ground(g, &b) < timber::HOLDS {
                found = Some((o, stump, part, b));
                break 'search;
            }
        }
    }
    let (o, stump, part, b) = match found {
        Some(f) => f,
        None => return c.line(false, "a tree comes down on a cube and its far part falls off it"),
    };
    let p = b.in_the_end().point(b.low() + 30.0);
    g.world.logs.clear();
    survival_mut(g).foes.list.clear();
    put(g, stump.0 - way.0 * 300.0, stump.1 - way.1 * 300.0, way.0, way.1);
    let under = walker_at(g, foe::WALKER, p[0] - way.1 * 8.0, p[1] + way.0 * 8.0);
    let apart = walker_at(g, foe::WALKER, p[0] - way.1 * 300.0, p[1] + way.0 * 300.0);
    let hold = [(under, p[0] - way.1 * 8.0, p[1] + way.0 * 8.0), (apart, p[0] - way.1 * 300.0, p[1] + way.0 * 300.0)];
    let felled = g.world.fell_tree(&o, way, 20.0, stump);
    let (snaps, downs, _falls) = run_down(g, &hold);
    let full = foe::def(foe::WALKER).hp;
    c.line(felled && g.world.logs.list.len() == 2 && snaps == 1 && downs == 2, &format!("a tree of {:.0} m over a cube at {:.0} of 100: one crack, two crashes ({} and {}) as the far part falls {:.0} off it", high * 0.03, part * 100.0, snaps, downs, b.off.from[2]));
    c.line(health(g, under) == 0.0 && health(g, apart) == full, "a walker under the part that falls off is dead, one apart is not hurt");
    survival_mut(g).foes.list.clear();
    g.world.blocks.clear();
    g.world.logs.clear();
}

// A felled tree leans on two cubes at so much of its length. A charge laid there takes the cubes and what it wears through of the trunk; what hung beyond
// goes with that, nothing of the rest hangs in the air afterwards, and its wood lies there.
fn blasted(c: &mut Check, g: &mut Game, tree: Log, at: (f64, f64), way: (f64, f64)) {
    let mut lines = Vec::new();
    let mut good = true;
    for part in [0.3, 0.5, 0.7] {
        g.world.blocks.clear();
        g.world.logs.clear();
        survival_mut(g).foes.list.clear();
        put(g, at.0 - way.0 * 700.0, at.1 - way.1 * 700.0, way.0, way.1);
        let (x, y) = (at.0 + way.0 * tree.high * part, at.1 + way.1 * tree.high * part);
        let ground = g.world.footing(x, y);
        for up in 0..2 {
            let z = ground + SIDE * up as f64;
            let _ = g.world.blocks.add(Built { kind: building::WOOD, x: x, y: y, ux: way.0, uy: way.1, z: z, foot: z, turn: blocks::WEST, over: up > 0, left: 1.0, hid: 0 });
        }
        lay(g, tree, at, way);
        calm(g, 0, 30);
        let has = |g: &Game| g.world.logs.list.iter().map(|l| (0..l.n).filter(|&k| l.has(k)).count()).sum::<usize>();
        let (had, leant) = (has(g), g.world.logs.list[0].rest);
        let lay_there = survival(g).loot.ground.len();
        let mut s = g.survival.take();
        if let Some(s) = s.as_mut() {
            s.blast(&mut g.world, blast::CHARGE, [x, y - 30.0, ground + 40.0], 0);
        }
        g.survival = s;
        calm(g, 0, 300);
        // the lowest any of its lengths has either end over the ground, and the highest of those
        let mut hangs = -99.0f64;
        for l in g.world.logs.list.iter() {
            for k in (0..l.n).filter(|&k| l.has(k)) {
                let up = |h: f64| l.point(h)[2] - l.thick(h) - g.world.footing(l.point(h)[0], l.point(h)[1]);
                let (h0, h1) = l.ends(k);
                hangs = hangs.max(up(h0).min(up(h1)));
            }
        }
        let wood = survival(g).loot.ground.len() - lay_there;
        good = good && has(g) < had && wood > 0 && g.world.blocks.list.is_empty() && hangs < timber::HANGS && all_still(g);
        lines.push(format!("at {:.0} of 100 (leaning {:.2}): {} of {} lengths left, {} things lie, none hangs higher than {:.0}", part * 100.0, leant, has(g), had, wood, hangs));
    }
    c.line(good, &format!("a charge under a felled tree that leans on cubes {}", lines.join("; ")));
    g.world.blocks.clear();
    g.world.logs.clear();
}

// Lying on open ground, a made-up tree that cracks: the farther part turns aside, and is in the way where it lies and not where the trunk was.
fn turned_aside(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    let mut found = None;
    for n in 0..60 {
        let start = (at.0 + way.0 * (n as f64) * 3.0, at.1 + way.1 * (n as f64) * 3.0);
        made(g, start, way, 14.0, 20.0, 700.0, 420.0, 1.6);
        let whole = g.world.logs.list[0];
        if g.world.break_log(0, 2) && g.world.logs.list[1].off.turn.abs() > 10.0 * 0.01745 {
            found = Some((start, whole));
            break;
        }
    }
    let (start, whole) = match found {
        Some(f) => f,
        None => return c.line(false, "a made-up tree cracks and turns by ten degrees or more"),
    };
    let mut b = g.world.logs.list[1];
    b.age = 100.0;
    g.world.logs.list[1] = b;
    g.world.logs.touch();
    let h = b.low() + (b.top() - b.low()) * 0.85;
    let (p, q) = (b.point(h), whole.in_the_end().point(h));
    let apart = flat(p[0], p[1], q[0], q[1]);
    let toward = ((p[0] - q[0]) / apart, (p[1] - q[1]) / apart);
    let mut scratch: Vec<Obstacle> = Vec::new();
    let height = p[2];
    let across = |w: &World, m: [f64; 3], half: f64, scratch: &mut Vec<Obstacle>| w.sight_blocked([m[0] - toward.0 * half, m[1] - toward.1 * half, height], [m[0] + toward.0 * half, m[1] + toward.1 * half, height], scratch).is_some();
    let lies = across(&g.world, p, 14.0, &mut scratch);
    let was = across(&g.world, q, 14.0, &mut scratch);
    c.line(apart > 40.0 && lies && !was, &format!("cracked and turned {:.0} degrees, its far end lies {:.0} aside: a line across it there is stopped ({}), where the trunk lay it is free ({})", b.off.turn.abs() / 0.01745, apart, lies, !was));
    // a car from the side where the trunk lay: it goes through there and stops at the part
    let angle = toward.1.atan2(toward.0);
    let mut car = CarState { x: p[0] - toward.0 * 420.0, y: p[1] - toward.1 * 420.0, angle: angle, speed: 0.0, steer: 0.0 };
    let mut fast = 0.0f64;
    for _f in 0..240 {
        car = cardrive::drive_style(&car, 0, 1.0, 0.0, false, 1.0 / 60.0, &g.world, None, &mut scratch);
        fast = fast.max(car.speed);
    }
    let front = (car.x - q[0]) * toward.0 + (car.y - q[1]) * toward.1 + cardrive::HALF_LENGTH;
    let stops = (car.x - p[0]) * toward.0 + (car.y - p[1]) * toward.1;
    c.line(front > 14.0 && stops < -(cardrive::HALF_LENGTH - 12.0) && fast > 150.0, &format!("a car at {:.0} drives {:.0} past where the trunk lay and stops at the part, {:.0} before its middle", fast, front, -stops));
    let _ = start;
    g.world.logs.clear();
}

// One who is under both parts of a tree that cracks where it lies is hurt once, and they come down in the same step.
fn hurt_once(c: &mut Check, g: &mut Game, at: (f64, f64), way: (f64, f64)) {
    made(g, at, way, 14.0, 20.0, 700.0, 420.0, 1.6);
    let mut l = g.world.logs.list[0];
    l.told = logs::HEARD;
    l.takes = 1.0;
    l.age = 0.9;
    l.snaps = 2;
    g.world.logs.list[0] = l;
    survival_mut(g).foes.list.clear();
    let (mut at_once, mut down, mut snaps) = (false, 0, 0);
    for _f in 0..60 {
        calm(g, 0, 1);
        snaps += seen(g, EventKind::TreeSnaps);
        down += seen(g, EventKind::TreeDown);
        if seen(g, EventKind::TreeSnaps) > 0 {
            at_once = g.world.logs.list.len() == 2 && g.world.logs.list.iter().all(|l| l.told == LANDED);
        }
    }
    c.line(at_once && snaps == 1 && down == 1, &format!("one that cracks as it lands: both parts are down in that step, with one crack and one crash ({}, {})", snaps, down));
    // the parts, made to overlap, land again on somebody under both
    let mut b = g.world.logs.list[1];
    b.ux = way.0;
    b.uy = way.1;
    b.off.turn = 0.0;
    b.off.at = [b.off.at[0] - b.ux * 80.0, b.off.at[1] - b.uy * 80.0, b.off.at[2]];
    g.world.logs.list[1] = b;
    g.world.logs.touch();
    let a = g.world.logs.list[0];
    let h = a.top() - 30.0;
    let (x, y) = beside(&a, h, a.thick(h) + 9.0);
    let both = a.beside(x, y).map_or(false, |v| v.1 < a.thick(v.0) + timber::BESIDE) && b.beside(x, y).map_or(false, |v| v.1 < b.thick(v.0) + timber::BESIDE);
    put(g, x, y, way.0, way.1);
    survival_mut(g).needs = Needs::new();
    let before = survival(g).needs.health;
    for i in 0..2 {
        g.world.logs.list[i].told = logs::HEARD;
    }
    frame(g, &input(0, 0));
    let lost = before - survival(g).needs.health;
    survival_mut(g).foes.list.clear();
    let brute = walker_at(g, foe::BRUTE, x, y);
    for i in 0..2 {
        g.world.logs.list[i].told = logs::HEARD;
    }
    frame(g, &input(0, 0));
    let left = health(g, brute);
    c.line(both && (lost - timber::UNDER_TRUNK).abs() < 0.5 && (left - foe::def(foe::BRUTE).hp * (1.0 - timber::BRUTE_LOSES)).abs() < 0.01, &format!("who is under both loses {:.1} once, a brute half once ({:.2} of {:.2} left)", lost, left, foe::def(foe::BRUTE).hp));
    survival_mut(g).foes.list.clear();
    g.world.logs.clear();
}

// The length before a part that hangs on the part on the stump is chopped away: it comes down.
fn chopped_from_under(c: &mut Check, g: &mut Game, f: Option<Fall>) {
    let f = match f {
        Some(f) => f,
        None => return c.line(false, "there is a roof on which a part stays with its lower end up"),
    };
    // (the player stands by, so that the house is there)
    g.world.settle(f.place.0, f.place.1, 3);
    put(g, f.o.x - f.way.0 * 300.0, f.o.y - f.way.1 * 300.0, f.way.0, f.way.1);
    for _n in 0..150 {
        calm(g, 0, 1);
    }
    g.world.logs.clear();
    survival_mut(g).foes.list.clear();
    let near = (g.ch.x, g.ch.y);
    let felled = g.world.fell_tree(&f.o, f.way, 20.0, near);
    let _ = run_down(g, &[]);
    if !felled || g.world.logs.list.len() != 2 {
        return c.line(false, "the tree on that roof breaks again as it did");
    }
    let (a, b) = (g.world.logs.list[0], g.world.logs.list[1]);
    let was = b.rim()[2] - g.world.footing(b.rim()[0], b.rim()[1]);
    for _n in 0..240 {
        frame(g, &input(0, 0));
    }
    let stays = g.world.logs.list.len() == 2 && g.world.logs.list[1].rim()[2] == b.rim()[2] && g.world.logs.list[1].rest == b.rest;
    // (as chop_log takes it)
    g.world.logs.list[0].gone |= 1 << (a.end - 1);
    g.world.logs.touch();
    let (_snaps, downs, falls) = run_down(g, &[]);
    let now = g.world.logs.list[1];
    let low = now.rim()[2] - g.world.footing(now.rim()[0], now.rim()[1]);
    let mut scratch = Vec::new();
    c.line(stays && falls >= 1 && downs >= 1 && low < was - 20.0 && now.lies() && g.world.held_up(&now, &mut scratch), &format!("a part whose lower end is {:.0} up stays on the stub; the stub's last length chopped away, it comes down, to {:.0} up", was, low));
    g.world.logs.clear();
}

// The same input twice.
fn twice(c: &mut Check) {
    let run = || {
        let mut g = new_game();
        g.world.set_rich(true);
        g.world.set_forest(true);
        for _f in 0..30 {
            frame(&mut g, &input(0, 0));
        }
        g.world.settle(12, 12, 2);
        let list: Vec<Obstacle> = trees(&g).into_iter().filter(|o| o.crown_top.max(o.top) - g.world.footing(o.x, o.y) > 500.0).take(40).collect();
        let mut broke = 0;
        for o in list.iter() {
            let a = (worldgen::hash::mixed(o.x, o.y, 11) as f32) * 2.0 * PI;
            let _ = g.world.fell_tree(o, (cos(a) as f64, sin(a) as f64), 20.0, (o.x, o.y));
        }
        for _f in 0..900 {
            frame(&mut g, &input(0, 0));
        }
        for l in g.world.logs.list.iter() {
            broke += if l.part > 0 { 1 } else { 0 };
        }
        (g.fingerprint(), g.world.logs.list.len(), broke)
    };
    let (one, two) = (run(), run());
    c.line(one.0 == two.0 && one.1 == two.1 && one.2 > 5, &format!("two runs of the same input give the same fingerprint ({} logs, {} of them parts)", one.1, one.2));
}

// What many broken trees with walkers about cost a step, and one felling.
fn cost(c: &mut Check, at: (f64, f64), way: (f64, f64)) {
    let whole = stepped(at, way, false);
    let broke = stepped(at, way, true);
    // (limits far above what is usual, so that a busy machine does not reach them; and "ms", so that check-survival.sh does not compare the lines)
    c.line(broke.parts > timber::MOST, &format!("{} trees lie in {} parts ({} broken off)", broke.trees, broke.parts, broke.broken));
    c.time(broke.us < 400.0, &format!("{} trees in {} parts ({} broken off) with 120 walkers cost {:.3} ms a step, the same trees whole {:.3}", broke.trees, broke.parts, broke.broken, broke.us / 1000.0, whole.us / 1000.0));
    c.time(broke.each < 2.0, &format!("felling one, with all it asks, takes {:.3} ms ({:.2} at most)", broke.each, broke.most));
}

struct Cost {
    trees: u32,
    parts: usize,
    broken: usize,
    us: f64,
    each: f64,
    most: f64,
}

fn stepped(at: (f64, f64), way: (f64, f64), breaks: bool) -> Cost {
    let mut g = new_game();
    g.world.set_rich(true);
    g.world.set_forest(true);
    for _f in 0..60 {
        frame(&mut g, &input(0, 0));
    }
    g.world.settle(12, 12, 2);
    let list: Vec<Obstacle> = trees(&g).into_iter().filter(|o| o.crown_top.max(o.top) - g.world.footing(o.x, o.y) > 400.0).collect();
    g.world.settle((at.0 / 1000.0).floor() as i32, (at.1 / 1000.0).floor() as i32, 3);
    // 120 trees about the field, felled and broken
    let mut felled = 0;
    let (mut all, mut most) = (0.0f64, 0.0f64);
    let mut n = 0;
    while g.world.logs.list.iter().filter(|l| l.part == 0).count() < timber::MOST && n < 600 {
        let t = list[n % list.len().max(1)];
        // (as in a wood that has been cleared: a tree to every 10 m square)
        let (row, col) = ((n / 12) as f64, (n % 12) as f64);
        let (x, y) = (at.0 + way.0 * (row - 5.0) * 330.0 - way.1 * (col - 6.0) * 330.0, at.1 + way.1 * (row - 5.0) * 330.0 + way.0 * (col - 6.0) * 330.0);
        n += 1;
        let o = moved_to(&g, &t, x, y);
        let a = (worldgen::hash::mixed(x, y, 11) as f32) * 2.0 * PI;
        let start = std::time::Instant::now();
        let ok = g.world.fell_tree(&o, (cos(a) as f64, sin(a) as f64), 20.0, at);
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if ok && !breaks {
            let last = g.world.logs.list.len() - 1;
            g.world.logs.list[last].snaps = 0;
        }
        if ok {
            felled += 1;
            all += ms;
            most = most.max(ms);
        }
    }
    let_lie(&mut g);
    let parts = g.world.logs.list.len();
    let broken = g.world.logs.list.iter().filter(|l| l.part > 0).count();
    for i in 0..g.world.logs.list.len() {
        g.world.logs.list[i].told = LANDED;
    }
    put(&mut g, at.0, at.1, way.0, way.1);
    survival_mut(&mut g).foes.list.clear();
    for k in 0..120 {
        let (row, col) = ((k / 12) as f64, (k % 12) as f64);
        let (x, y) = (at.0 + way.0 * (row - 5.0) * 330.0 - way.1 * (col - 6.0) * 330.0 + 165.0, at.1 + way.1 * (row - 5.0) * 330.0 + way.0 * (col - 6.0) * 330.0 + 165.0);
        let _ = walker_at(&mut g, foe::WALKER, x, y);
    }
    // the best of several runs of the same frames, with the logs and with them taken out of the world
    let kept: Vec<Log> = g.world.logs.list.clone();
    let who = survival(&g).foes.list.clone();
    let mut best = [1.0e9f64; 2];
    for round in 0..40 {
        let with = round % 2 == 0;
        g.world.logs.list = if with { kept.clone() } else { Vec::new() };
        g.world.logs.touch();
        survival_mut(&mut g).foes.list = who.clone();
        let start = std::time::Instant::now();
        for _f in 0..30 {
            survival_mut(&mut g).needs = Needs::new();
            frame(&mut g, &input(0, 0));
        }
        let us = start.elapsed().as_secs_f64() * 1.0e6 / 30.0;
        let k = if with { 0 } else { 1 };
        best[k] = best[k].min(us);
    }
    Cost { trees: felled.min(timber::MOST as u32), parts: parts, broken: broken, us: best[0] - best[1], each: all / (felled.max(1) as f64), most: most }
}

const PLACES: [(f64, f64); 4] = [(12000.0, 12000.0), (9000.0, -9000.0), (-5000.0, 3000.0), (6000.0, 6000.0)]; // woods, woods, streets, a few houses in woods
const EACH: usize = 120; // trees at each place
const ROWS: usize = 5; // (a number: the prover does not work out HEIGHTS.len() in a constant)
const HEIGHTS: [f64; ROWS] = [7.0, 12.0, 16.0, 22.0, 100.0]; // metres: the bounds of the rows of the table

#[derive(Clone, Copy)]
struct Row {
    felled: u32,
    broke: u32,
    parts: [u32; 3], // into two, three and four
    edges: u32,
}

struct Worst {
    value: f64,
    x: f64,
    y: f64,
    part: u8,
}

impl Worst {
    fn take(&mut self, value: f64, l: &Log) {
        if value > self.value {
            self.value = value;
            self.x = l.x;
            self.y = l.y;
            self.part = l.part;
        }
    }

    fn named(&self) -> String {
        format!("{:.1} (part {} of the tree at {:.0}, {:.0})", self.value, self.part, self.x, self.y)
    }
}

// How far the lower side of the trunk of `l` is above what is under it, at least, and at most how far it is in it, short of the thin top of the tree.
// (The boughs of the crown hold it off.)
fn lies_on(w: &World, l: &Log) -> (f64, f64) {
    let lie = l.in_the_end();
    let mut near: Vec<Obstacle> = Vec::new();
    let held = (l.crown_r * 0.12).min(14.0);
    let (mut least, mut deep) = (1.0e9f64, 0.0f64);
    let mut h = l.low();
    while h <= l.top() {
        if l.has(l.length_at(h.min(l.top() - 0.001))) {
            let p = lie.point(h);
            let lower = p[2] - l.thick(h);
            let under = w.bears(p[0], p[1], 1.0e9, &mut near);
            // (the lower end of a part lies where it lies, boughs or not)
            let held = held * if l.part == 0 { 1.0 } else { (h - l.low()) / (l.top() - l.low()) };
            least = least.min(lower - under - if h > l.crown { held } else { 0.0 });
            if h <= l.high * 0.96 {
                deep = deep.max(under - lower);
            }
        }
        h += 4.0;
    }
    (least, deep)
}

fn wood_of(l: &Log, n: u8) -> u32 {
    (0..n).map(|k| timber::wood(k, n, l.r, l.crown / l.high) as u32).sum()
}

fn all_still(g: &Game) -> bool {
    g.world.logs.list.iter().all(|l| l.still() && l.snaps == 0)
}

fn survey(c: &mut Check, g: &mut Game) {
    let mut rows = [Row { felled: 0, broke: 0, parts: [0; 3], edges: 0 }; ROWS];
    let (mut low_ground, mut shortest, mut most, mut outside, mut most_more, mut most_less, mut wood, mut whole_wood) = (0, 1.0e9f64, 0, 0, 0i32, 0i32, 0u32, 0u32);
    let (mut unheld, mut unmet, mut falls, mut moving) = (0, 0, 0, 0);
    let mut gap = Worst { value: -1.0e9, x: 0.0, y: 0.0, part: 0 };
    let mut deep = Worst { value: -1.0e9, x: 0.0, y: 0.0, part: 0 };
    let mut broken_parts = 0;
    for place in PLACES {
        let (cx, cy) = ((place.0 / 1000.0).floor() as i32, (place.1 / 1000.0).floor() as i32);
        g.world.settle(cx, cy, 3);
        let mut list: Vec<Obstacle> = Vec::new();
        for slot in g.world.slots.iter() {
            for o in slot.obs.iter() {
                if o.kind == KIND_TRUNK && slot.cx == (o.x / 1000.0).floor() as i32 && slot.cy == (o.y / 1000.0).floor() as i32 && (slot.cx - cx).abs() <= 2 && (slot.cy - cy).abs() <= 2 {
                    list.push(*o);
                }
            }
        }
        list.sort_by(|a, b| {
            let d = |o: &Obstacle| (o.x - place.0) * (o.x - place.0) + (o.y - place.1) * (o.y - place.1);
            d(a).total_cmp(&d(b))
        });
        for o in list.iter().take(EACH) {
            let a = (worldgen::hash::mixed(o.x, o.y, 11) as f32) * 2.0 * PI;
            g.world.logs.clear();
            if !g.world.fell_tree(o, (cos(a) as f64, sin(a) as f64), 20.0, (o.x, o.y)) {
                continue;
            }
            let whole = g.world.logs.list[0];
            let edge = g.world.rests_on(&whole).1.is_some();
            let mut t = 0.0;
            while !all_still(g) && t < 30.0 {
                g.world.logs_step(0.05);
                t += 0.05;
            }
            moving += if all_still(g) { 0 } else { 1 };
            let tall = (o.crown_top.max(o.top) - g.world.footing(o.x, o.y)) * 0.03;
            let row = HEIGHTS.iter().position(|&h| tall < h).unwrap_or(ROWS - 1);
            let parts = g.world.logs.list.len();
            rows[row].felled += 1;
            most = most.max(parts);
            if parts > 1 {
                rows[row].broke += 1;
                rows[row].parts[(parts - 2).min(2)] += 1;
                rows[row].edges += if edge { 1 } else { 0 };
                low_ground += if tall < 7.0 && !edge { 1 } else { 0 };
                let usual = timber::lengths(whole.high);
                outside += if whole.n + 1 < usual || whole.n > usual + 2 || whole.n < 2 || whole.n > 8 { 1 } else { 0 };
                most_more = most_more.max(whole.n as i32 - usual as i32);
                most_less = most_less.max(usual as i32 - whole.n as i32);
                wood += wood_of(&whole, whole.n);
                whole_wood += wood_of(&whole, usual);
            }
            let logs: Vec<Log> = g.world.logs.list.clone();
            let mut near: Vec<Obstacle> = Vec::new();
            for l in logs.iter() {
                if parts > 1 {
                    broken_parts += 1;
                    shortest = shortest.min(l.top() - l.low());
                    let (least, under) = lies_on(&g.world, l);
                    gap.take(least, l);
                    deep.take(under, l);
                    unmet += if least > 16.0 { 1 } else { 0 };
                    unheld += if l.part > 0 && !g.world.held_up(l, &mut near) { 1 } else { 0 };
                    // (what survival asks of a log that leans on something: would it fall on at once?)
                    falls += if g.world.stops_at(l) > l.rest + 0.05 { 1 } else { 0 };
                }
            }
        }
    }
    g.world.logs.clear();
    println!("      felled by height (m): under 7 | 7-12 | 12-16 | 16-22 | over 22");
    let line = |name: &str, f: &dyn Fn(&Row) -> u32| println!("      {:<14}{:>5}{:>7}{:>7}{:>7}{:>7}", name, f(&rows[0]), f(&rows[1]), f(&rows[2]), f(&rows[3]), f(&rows[4]));
    line("felled", &|r| r.felled);
    line("broke", &|r| r.broke);
    line("in two", &|r| r.parts[0]);
    line("in three", &|r| r.parts[1]);
    line("in four", &|r| r.parts[2]);
    line("at an edge", &|r| r.edges);
    let felled: u32 = rows.iter().map(|r| r.felled).sum();
    let broke: u32 = rows.iter().map(|r| r.broke).sum();
    let edges: u32 = rows.iter().map(|r| r.edges).sum();
    c.line(felled >= 300 && broke > 20 && edges > 0 && edges < broke && low_ground == 0, &format!("{} trees felled, {} break, {} of them at an edge; under 7 m none but at an edge ({})", felled, broke, edges, low_ground));
    c.line(shortest >= timber::SHORTEST - 0.001 && most <= timber::PARTS && outside == 0 && moving == 0, &format!("no part under {:.0} long (the shortest {:.0}), at most {} parts (the most {}), {} more or {} fewer lengths than usual, all come to lie ({} still move)", timber::SHORTEST, shortest, timber::PARTS, most, most_more, most_less, moving));
    let ratio = wood as f64 / whole_wood.max(1) as f64;
    c.line(ratio > 0.9 && ratio < 1.15, &format!("the trees that broke are worth {} wood, {} unbroken ({:.2})", wood, whole_wood, ratio));
    c.line(unmet == 0, &format!("each of {} parts lies on something (within 16; the farthest off {})", broken_parts, gap.named()));
    c.line(deep.value < 6.0, &format!("none is more than 6 into what is under it but for its thin top (the worst {})", deep.named()));
    c.line(unheld == 0 && falls == 0, &format!("the lower end of each is held ({} are not), and none would fall on at once ({})", unheld, falls));
}

// Trees of these heights, moved before the side walls of houses and felled square at them: those that break at an edge. Where is one of these that
// comes off the roof, and one of which a part stays on the edge with its lower end up there: the game is run again to them.
#[derive(Clone, Copy)]
struct Fall {
    o: Obstacle,
    way: (f64, f64),
    place: (i32, i32),
}

// The same tree standing at (x, y) instead.
fn moved_to(g: &Game, o: &Obstacle, x: f64, y: f64) -> Obstacle {
    let up = g.world.footing(x, y) - g.world.footing(o.x, o.y);
    Obstacle { x: x, y: y, z0: o.z0 + up, top: o.top + up, crown_z0: o.crown_z0 + up, crown_top: o.crown_top + up, ..*o }
}

fn let_lie(g: &mut Game) {
    let mut t = 0.0;
    while !all_still(g) && t < 30.0 {
        g.world.logs_step(0.05);
        t += 0.05;
    }
}

// Lying, what is under the lower end of a part: how high over the bare ground.
fn over_ground(g: &Game, l: &Log) -> f64 {
    let rim = l.rim();
    rim[2] - g.world.footing(rim[0], rim[1])
}

fn over_houses(c: &mut Check, g: &mut Game) -> (Option<Fall>, Option<Fall>) {
    g.world.settle(-5, 3, 3);
    for _n in 0..150 {
        frame(g, &input(0, 0));
    }
    let start = (g.ch.x, g.ch.y);
    // the trees to move: three heights of those there are
    g.world.settle(12, 12, 2);
    let mut tall: Vec<Obstacle> = Vec::new();
    for (low, high) in [(350.0, 450.0), (500.0, 620.0), (700.0, 1000.0)] {
        let found = trees(g).into_iter().find(|o| {
            let h = o.crown_top.max(o.top) - g.world.footing(o.x, o.y);
            h > low && h < high
        });
        tall.extend(found);
    }
    let (mut tried, mut broke, mut held, mut near_stays, mut off, mut grounded, mut stays_up) = (0, 0, 0, 0, 0, 0, 0);
    let (mut least_past, mut most_past) = (1.0e9f64, -1.0e9f64);
    let (mut falls, mut hinged) = (None, None);
    for place in [(-5, 3), (6, 6), (0, 0), (3, 0), (-3, 1)] {
        g.world.settle(place.0, place.1, 3);
        let mut homes: Vec<(usize, usize)> = Vec::new();
        for i in 0..g.world.slots.len() {
            for k in 0..g.world.slots[i].open.len() {
                if g.world.slots[i].open[k].spec.civic == 0 && (g.world.slots[i].cx - place.0).abs() <= 2 && (g.world.slots[i].cy - place.1).abs() <= 2 {
                    homes.push((i, k));
                }
            }
        }
        for (i, k) in homes {
            let house = &g.world.slots[i].open[k];
            let (spec, floor) = (house.spec, house.floor_z(0));
            let (a0, a1, f0, f1) = (house.a0, house.a1, house.f0, house.f1);
            for tree in tall.iter() {
                for back in [60.0, 130.0, 220.0, 320.0, 450.0, 600.0] {
                    if tried >= 600 {
                        break;
                    }
                    let mid = (f0 + f1) * 0.5;
                    let stump = to_world(&spec, a0 - back, mid);
                    let wall = to_world(&spec, a0, mid);
                    let way = ((wall.0 - stump.0) / back, (wall.1 - stump.1) / back);
                    let (mut x, mut y) = stump;
                    let ground = g.world.footing(x, y);
                    let mut near: Vec<Obstacle> = Vec::new();
                    if g.world.indoors(x, y, ground + 30.0) || g.world.collide_circle(&mut x, &mut y, 16.0, ground, &mut near) || (ground - floor).abs() > 30.0 {
                        continue;
                    }
                    let o = moved_to(g, tree, stump.0, stump.1);
                    g.world.logs.clear();
                    if !g.world.fell_tree(&o, way, 20.0, start) {
                        continue;
                    }
                    let whole = g.world.logs.list[0];
                    let (contact, edge) = g.world.rests_on(&whole);
                    let lie = whole.in_the_end();
                    let p = lie.point(contact);
                    let roof = g.world.bears(p[0], p[1], 1.0e9, &mut near) - g.world.footing(p[0], p[1]);
                    if edge.is_none() || roof < 60.0 {
                        continue;
                    }
                    tried += 1;
                    let at = whole.ends(if whole.snaps > 0 { whole.snaps } else { 1 }).0;
                    let_lie(g);
                    if g.world.logs.list.len() < 2 {
                        continue;
                    }
                    broke += 1;
                    let past = at - contact;
                    least_past = least_past.min(past);
                    most_past = most_past.max(past);
                    // where it broke and where the parts end, seen across the house from the side the tree came from
                    let across = |q: [f64; 3]| (to_local(&spec, q[0], q[1]).0 - a0) / (a1 - a0);
                    let edge_at = across(lie.point(at));
                    let a = g.world.logs.list[0];
                    let b = g.world.logs.list[1];
                    let end_a = a.in_the_end().point(a.top());
                    let (low_b, far_b) = (b.in_the_end().point(b.low()), b.in_the_end().point(b.top()));
                    held += if g.world.logs.list.iter().skip(1).all(|q| g.world.held_up(q, &mut near)) { 1 } else { 0 };
                    near_stays += if g.world.stops_at(&a) <= a.rest + 0.05 { 1 } else { 0 };
                    // did it come off? (its lower end fell from where it broke)
                    let fell = b.off.from[2] > 15.0;
                    if fell {
                        off += 1;
                        let down = over_ground(g, &b) < timber::HOLDS;
                        grounded += if down { 1 } else { 0 };
                        if down && falls.is_none() && g.world.logs.list.len() == 2 && b.takes > 0.0 {
                            falls = Some(Fall { o: o, way: way, place: place });
                        }
                    } else {
                        stays_up += 1;
                        if over_ground(g, &b) > 2.0 * timber::HOLDS && hinged.is_none() && g.world.logs.list.len() == 2 {
                            hinged = Some(Fall { o: o, way: way, place: place });
                        }
                    }

                    if broke <= 8 {
                        println!("      a tree of {:.0} m on a house ({:.0} to its ridge): breaks {:.0} past where it rests, {:.2} across; the stub ends {:.2} across, the other part lies from {:.2} ({:.0} up) to {:.2} ({:.0} up), {}", whole.high * 0.03, roof, past, edge_at, across(end_a), across(low_b), over_ground(g, &b), across(far_b), far_b[2] - g.world.footing(far_b[0], far_b[1]), if fell { "it came off" } else { "over the edge" });
                    }
                }
            }
        }
    }
    g.world.logs.clear();
    c.line(tried > 20 && broke as f64 > 0.8 * tried as f64, &format!("{} trees lean on a roof with much in the air beyond, {} break there (9 in 10 should)", tried, broke));
    c.line(least_past >= timber::PAST_LEAST - 0.001 && most_past <= timber::PAST + 90.0, &format!("it breaks {:.0} to {:.0} past where it rests on the roof", least_past, most_past));
    c.line(held == broke && near_stays == broke, &format!("the part on the stump stays on the edge ({} of {}) and the lower end of each other part is held ({})", near_stays, broke, held));
    c.line(off > 0 && stays_up > 0, &format!("{} parts turn over the edge, {} come off it, of which {} lie on the ground beyond (the roofs are wide)", stays_up, off, grounded));
    if let (Some(f), Some(h)) = (falls, hinged) {
        println!("      a part falls from a roof at {:.0}, {:.0} ({} {}), one stays up at {:.0}, {:.0} ({} {})", f.o.x, f.o.y, f.way.0, f.place.0, h.o.x, h.o.y, h.way.0, h.place.0);
    }
    (falls, hinged)
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    g.world.set_forest(true);
    for _f in 0..240 {
        frame(&mut g, &input(0, 0));
    }
    // a middling tree (its trunk is clambered over) and a large one
    let middling = felled(&mut g, (9000.0, -9000.0), (8.0, 11.0), 300.0);
    let large = felled(&mut g, (9000.0, 9000.0), (14.5, 40.0), 500.0);
    let (middling, large) = match (middling, large) {
        (Some(a), Some(b)) => (a, b),
        _ => return c.line(false, "a middling and a large tree are felled"),
    };
    let (at, way) = match field(&g) {
        Some(v) => v,
        None => return c.line(false, "open level ground"),
    };
    lay(&mut g, middling, at, way);
    let l = g.world.logs.list[0];
    c.line(true, &format!("felled trees lie: radius {:.1} and {:.1}, {:.0} and {:.0} long, the crown from {:.0}, leaning {:.2}", l.r, large.r, l.high, large.high, l.crown, l.rest));
    crossing(c, &mut g);
    along(c, &mut g);
    zombie(c, &mut g);
    nothing(c, &mut g);
    lay(&mut g, large, at, way);
    butt(c, &mut g);
    sprinting(c, &mut g, &[middling, large], at, way);
    // shapes made up, at the same place
    leaning(c, &mut g, at, way);
    gaps(c, &mut g, at, way);
    crown(c, &mut g, at, way);
    sight(c, &mut g, at, way);
    shot(c, &mut g, at, way);
    car(c, &mut g, at, way);
    bicycle(c, &mut g, at, way);
    cube(c, &mut g, at, way);
    landing(c, &mut g, at, way);
    breaks(c, &mut g, at, way);
    g.world.logs.clear();
    survey(c, &mut g);
    over_cube(c, &mut g, at, way);
    blasted(c, &mut g, large, at, way);
    turned_aside(c, &mut g, at, way);
    hurt_once(c, &mut g, at, way);
    let (_falls, hinged) = over_houses(c, &mut g);
    chopped_from_under(c, &mut g, hinged);
    twice(c);
    cost(c, at, way);
}
