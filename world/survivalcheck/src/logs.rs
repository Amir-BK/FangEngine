// A felled tree that lies, as something in the way (worldlib's logwalk.rs): walkers and zombies clamber over it, slowly, and nobody is stopped where
// one can climb; vehicles, sight and shots are stopped; the lengths that are gone are gaps. Trees are felled as the game fells them, on flat open
// ground; some places are made up, where a check needs one exact shape.

use fang::host::{BUTTON_LEFT, BUTTON_RIGHT, KEY_T, KEY_UP};
use fang::math::{atan2, cos, sin, PI};
use survival::foe;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::timber;
use survival::weapon;
use worldlib::bikes::{self, BikeState};
use worldlib::cardrive::{self, CarState};
use worldlib::character::{Boom, Character, BODY_RADIUS};
use worldlib::game::Game;
use worldlib::logs::{Log, Off, LANDED};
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
    let l = Log { x: at.0, y: at.1, part: 0, z: z, ux: way.0, uy: way.1, r: r, cut: cut, high: high, crown: crown, crown_r: 60.0, rest: rest, takes: 1.0, age: 100.0, told: LANDED, n: n, first: 0, end: n, gone: 0, snaps: 0, at: 0, left: 1.0, off: Off::none(), tree: None };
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
}
