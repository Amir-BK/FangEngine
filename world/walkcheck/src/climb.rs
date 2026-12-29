// Ladders (worldlib's ladders.rs, docs/design/ladders.md): of every kind of building that has one the figure walks to its foot, goes up,
// hangs there with nothing pressed, comes down a little with the back key and goes up again, over the edge onto the roof (in the barn onto
// the loft), against every side and corner of that, and head first at the ladder down again. Nothing may jump, and nothing may fall.
//   walkcheck ladders        only these
//   walkcheck ladders K      only the Kth kind of them; after the last, the way to every ladder of eight towns
//   walkcheck ladders views  where to look at them from, for tools/shot.sh

use worldgen::civic::{BARN, DINER, FIRE, FLATS, POLICE, SCHOOL, SHOP};
use worldgen::terrain::Ctx;
use worldlib::character::BODY_RADIUS;
use worldlib::housewalk::{self, HouseWalk};
use worldlib::ladders::{self, Hold};
use worldlib::town::{openable_lots, HouseSpec};

use crate::*;

const COUNT: usize = 7; // (a number: the prover does not work out KINDS.len() in a constant)
const KINDS: [(u8, &str); COUNT] = [(FLATS, "block of flats"), (SHOP, "shop"), (DINER, "diner"), (POLICE, "police station"), (SCHOOL, "school"), (FIRE, "fire station"), (BARN, "barn")];

// The towns' buildings of the survival game's island, from the first town outwards, so many towns.
fn lots(g: &mut Game, towns: usize, out: &mut Vec<HouseSpec>) {
    let seed = g.world.seed;
    let near = g.towns_near();
    for t in near.iter().take(towns) {
        let (cx, cy) = ((t.1 / 1000.0).floor() as i32, (t.2 / 1000.0).floor() as i32);
        for y in cy - 7..cy + 8 {
            for x in cx - 7..cx + 8 {
                let ctx = Ctx::new(&seed, &mut g.world.cache, x, y);
                openable_lots(&ctx, x, y, out);
            }
        }
    }
}

pub(crate) fn find(kind: u8) -> Option<(Game, HouseSpec)> {
    let mut g = skilift::game(true);
    if kind == BARN {
        let lot = *g.world.cache.roads.as_ref()?.lots.iter().find(|l| l.civic == BARN)?;
        g.teleport(lot.x, lot.y, 0.0);
        let s = *g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.lots.iter()).find(|s| s.civic == BARN && s.lcx == lot.x && s.lcy == lot.y)?;
        return Some((g, s));
    }
    for towns in [2, 6] {
        let mut all = Vec::new();
        lots(&mut g, towns, &mut all);
        if let Some(s) = all.iter().find(|s| s.civic == kind) {
            return Some((g, *s));
        }
    }
    None
}

pub(crate) fn walk_of<'a>(g: &'a Game, s: &HouseSpec) -> Option<&'a HouseWalk> {
    g.world.slots.iter().filter(|c| c.live).flat_map(|c| c.open.iter()).find(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy)
}

struct Climber {
    hold: Hold,
    leap: f64,  // the largest change of height in a frame,
    slide: f64, // and of place
    lost: u32,  // frames up there below or above the deck
    worst: (f64, f64, f64), // where the largest change of place was: beside the ladder, out from it, over the ground before it
}

impl Climber {
    fn step(&mut self, g: &mut Game, i: &Input) {
        let p = (g.ch.x, g.ch.y, g.ch.z);
        g.update(i);
        self.leap = self.leap.max((g.ch.z - p.2).abs());
        let slide = (g.ch.x - p.0).hypot(g.ch.y - p.1);
        if slide > self.slide {
            self.slide = slide;
            let q = self.at(g);
            self.worst = (q.0, q.1, g.ch.z - self.hold.foot);
        }
    }

    fn at(&self, g: &Game) -> (f64, f64) {
        self.hold.from(g.ch.x, g.ch.y)
    }

    // Towards (side, out) of the ladder for some frames, or until `done`; steers by the mouse, but not on the ladder.
    fn walk(&mut self, g: &mut Game, side: f64, out: f64, frames: u32, done: fn(&Game, &Hold) -> bool) -> bool {
        let to = self.hold.at(side, out);
        for _i in 0..frames {
            let (dx, dy) = (g.ch.x - to.0, g.ch.y - to.1);
            let mut i = input(KEY_UP);
            if !g.ch.climbing {
                i.dx = (-wrap_angle(atan2(dx as f32, dy as f32) - g.boom.yaw) / MOUSE_SENS).round() as i32;
            }
            self.step(g, &i);
            if done(g, &self.hold) || (!g.ch.climbing && (g.ch.x - to.0).hypot(g.ch.y - to.1) < 6.0) {
                return true;
            }
        }
        false
    }

    fn keys(&mut self, g: &mut Game, keys: u64, frames: u32) {
        for _i in 0..frames {
            self.step(g, &input(keys));
        }
    }
}

fn never(_g: &Game, _h: &Hold) -> bool {
    false
}

fn check(rep: &mut Report, kind: u8, name: &str) {
    println!("-- the ladder of a {}", name);
    let (mut g, s) = match find(kind) {
        Some(f) => f,
        None => return rep.line(false, "one was found"),
    };
    let m = match ladders::mount(&s) {
        Some(m) => m,
        None => return rep.line(false, "it has a ladder"),
    };
    // before it, or for the barn's in the hall, with the rooms there
    let (x, y) = housewalk::to_world(&s, m.a + m.oa * 90.0, m.f + m.of * 90.0);
    g.teleport(x, y, 0.0);
    let mut n = 0;
    while n < 400 && walk_of(&g, &s).is_none() {
        g.update(&input(0));
        n += 1;
    }
    let (hold, count, inside) = match walk_of(&g, &s) {
        // (the barn's loft ends where its ladder is)
        Some(h) if h.ladders.len() > 0 => (h.hold(0), h.ladders.len(), (h.a0, h.a1, h.f0, if kind == BARN { m.f - 19.0 } else { h.f1 })),
        _ => return rep.line(false, "the open building has its ladder"),
    };
    let yaw = hold.facing();
    let mut scratch = Vec::new();
    let mut far = 90.0;
    while far > 30.0 && !free(&g, hold.at(0.0, far).0, hold.at(0.0, far).1, hold.foot, BODY_RADIUS, &mut scratch) {
        far -= 4.0;
    }
    let (x, y) = hold.at(0.0, far);
    g.ch.place(x, y, yaw);
    g.ch.z = if kind == BARN { hold.foot } else { g.world.footing(x, y) };
    g.boom = Boom::new(yaw);
    let mut c = Climber { hold: hold, leap: 0.0, slide: 0.0, lost: 0, worst: (0.0, 0.0, 0.0) };
    c.keys(&mut g, 0, 60);
    let foot = g.ch.z;
    rep.line(count == 1 && hold.deck - hold.foot > 100.0 && (c.at(&g).1 - far).abs() < 2.0, &format!("one stands before it; it is {:.0} high, {:.0} to go over at the top", hold.deck - hold.foot, hold.crest - hold.deck));

    // up, hanging still, down a little, up
    c.leap = 0.0;
    c.slide = 0.0;
    let took = c.walk(&mut g, 0.0, 0.0, 120, |g, _h| g.ch.climbing);
    c.keys(&mut g, KEY_UP, 60);
    let up = g.ch.z - hold.foot;
    let still = (g.ch.x, g.ch.y, g.ch.z);
    c.keys(&mut g, 0, 40);
    let hangs = still == (g.ch.x, g.ch.y, g.ch.z) && g.ch.climbing;
    c.keys(&mut g, KEY_DOWN, 30);
    let back = still.2 - g.ch.z;
    rep.line(took && up > 30.0 && hangs && back > 15.0 && c.at(&g).0.abs() < 0.01 && c.at(&g).1.abs() < 0.01, &format!("takes hold, {:.0} up in a second, hangs still, {:.0} down in half of one", up, back));
    let mut frames = 0;
    while frames < 1200 && g.ch.climbing {
        c.step(&mut g, &input(KEY_UP | KEY_THRUST));
        frames += 1;
    }
    let (a, f) = housewalk::to_local(&s, g.ch.x, g.ch.y);
    let on = a > inside.0 && a < inside.1 && f > inside.2 && f < inside.3 && (g.ch.z - hold.deck).abs() < 0.01;
    rep.line(!g.ch.climbing && on, &format!("up and over the edge in {:.1} s more, to {:.0} over the deck", frames as f64 / 60.0, g.ch.z - hold.deck));
    rep.line(c.leap < 3.0 && c.slide < 6.0, &format!("no jump on the way: {:.1} up or down and {:.1} along at most in a frame (at {:.0} {:.0} {:.0})", c.leap, c.slide, c.worst.0, c.worst.1, c.worst.2));

    // round up there: against every side and corner
    c.walk(&mut g, 0.0, -hold.over - 40.0, 120, never);
    c.leap = 0.0;
    let half = ((inside.1 - inside.0) * 0.5, (inside.3 - inside.2) * 0.5);
    let mid = ((inside.0 + inside.1) * 0.5, (inside.2 + inside.3) * 0.5);
    let (mut a0, mut a1, mut f0, mut f1) = (1.0e9f64, -1.0e9f64, 1.0e9f64, -1.0e9f64);
    for to in [(-1.0, 0.0), (-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (-1.0, 1.0), (0.0, 0.0)] {
        let p = housewalk::to_world(&s, mid.0 + to.0 * (half.0 + 200.0), mid.1 + to.1 * (half.1 + 200.0));
        let mut q = hold.from(p.0, p.1);
        if q.0.abs() < 100.0 && q.1 > -hold.over {
            q.0 = if c.at(&g).0 < 0.0 { -100.0 } else { 100.0 }; // (beside the ladder, or he goes down it)
        }
        for _i in 0..45 {
            if g.ch.climbing {
                c.lost += 1;
                break;
            }
            c.walk(&mut g, q.0, q.1, 8, never);
            let (a, f) = housewalk::to_local(&s, g.ch.x, g.ch.y);
            a0 = a0.min(a);
            a1 = a1.max(a);
            f0 = f0.min(f);
            f1 = f1.max(f);
            if (g.ch.z - hold.deck).abs() > 0.01 {
                c.lost += 1;
            }
        }
    }
    // (in the loft hay is in the way to its walls)
    let gaps = [a0 - inside.0, inside.1 - a1, f0 - inside.2, inside.3 - f1];
    let within = gaps.iter().all(|g| *g > 11.0 && (*g < 40.0 || kind == BARN));
    rep.line(within && c.lost == 0 && c.leap < 0.01, &format!("its edge holds: {:.0} {:.0} {:.0} {:.0} from the walls at the nearest, never off the deck ({})", gaps[0], gaps[1], gaps[2], gaps[3], c.lost));

    // down again, as one walks out at it
    let there = c.walk(&mut g, 0.0, -hold.over - 30.0, 900, never);
    c.leap = 0.0;
    c.slide = 0.0;
    let took = c.walk(&mut g, 0.0, 40.0, 120, |g, _h| g.ch.climbing);
    let mut frames = 0;
    while frames < 1200 && g.ch.climbing {
        c.step(&mut g, &input(KEY_UP));
        frames += 1;
    }
    let low = (g.ch.z - foot).abs() < 20.0 && c.leap < 3.0 && c.slide < 6.0;
    rep.line(there && took && low, &format!("head first at it and down in {:.1} s, no jump ({:.1}, {:.1})", frames as f64 / 60.0, c.leap, c.slide));
    c.keys(&mut g, KEY_UP, 30);
    // (on the ground, or on the step of a door beside it)
    let stays = !g.ch.climbing && (g.ch.z - g.world.stand(g.ch.x, g.ch.y, g.ch.z)).abs() < 1.0 && g.ch.z < hold.foot + 45.0;
    let (after, over) = (c.at(&g), g.ch.z - hold.foot);
    c.keys(&mut g, 0, 5);
    c.walk(&mut g, 0.0, far.min(60.0), 120, never);
    let again = c.walk(&mut g, 0.0, -20.0, 60, |g, _h| g.ch.climbing);
    let end = c.at(&g);
    rep.line(stays && again, &format!("the key still held does not take one up again (at {:.0} {:.0} after half a second, on what is there, {:.0} over the ladder's foot); pressed anew it does (at {:.0} {:.0})", after.0, after.1, over, end.0, end.1));
}

// Of every building with one outside in the first towns: can one walk from before its front door to the ladder's foot? Over squares of 12 units,
// as far as 260 from its walls.
fn check_feet(rep: &mut Report) {
    println!("-- the way to the ladders of eight towns");
    let mut g = skilift::game(true);
    let mut all_lots = Vec::new();
    lots(&mut g, 8, &mut all_lots);
    let (mut all, mut reached) = (0, 0);
    let mut had = [0; COUNT];
    for s in all_lots.iter() {
        let k = match KINDS.iter().position(|k| k.0 == s.civic) {
            Some(k) if had[k] < 9 && s.civic != BARN => k,
            _ => continue,
        };
        had[k] += 1;
        all += 1;
        let m = match ladders::mount(s) {
            Some(m) => m,
            None => {
                println!("      the {} at {:.0} {:.0} has none", KINDS[k].1, s.lcx, s.lcy);
                continue;
            }
        };
        g.world.stream((s.lcx / 1000.0).floor() as i32, (s.lcy / 1000.0).floor() as i32, 1, 0);
        const N: usize = 160;
        const CELL: f64 = 12.0;
        let (ca, cf) = (s.shift - CELL * 80.0, s.front_b - s.d * 0.5 - CELL * 80.0);
        let mut scratch = Vec::new();
        let mut seen = vec![false; N * N];
        let first = (((s.door() - ca) / CELL) as usize, ((s.front_b + 70.0 - cf) / CELL) as usize);
        let mut todo = Vec::new();
        todo.push(first);
        seen[first.1 * N + first.0] = true;
        let mut near = 1.0e9f64;
        while let Some((i, j)) = todo.pop() {
            let (a, f) = (ca + (i as f64 + 0.5) * CELL, cf + (j as f64 + 0.5) * CELL);
            near = near.min((a - m.a).hypot(f - m.f));
            for (di, dj) in [(0i32, 1i32), (1, 0), (0, -1), (-1, 0)] {
                let (p, q) = (i as i32 + di, j as i32 + dj);
                if p < 0 || q < 0 || p >= N as i32 || q >= N as i32 || seen[q as usize * N + p as usize] {
                    continue;
                }
                let (a, f) = (ca + (p as f64 + 0.5) * CELL, cf + (q as f64 + 0.5) * CELL);
                let within = (a - s.shift).abs() < s.w * 0.5 + 260.0 && f > s.front_b - s.d - 260.0 && f < s.front_b + 260.0;
                let house = (a - s.shift).abs() < s.w * 0.5 + 10.0 && f > s.front_b - s.d - 10.0 && f < s.front_b + 10.0;
                let (x, y) = housewalk::to_world(s, a, f);
                if within && !house && free(&g, x, y, g.world.footing(x, y), BODY_RADIUS, &mut scratch) {
                    seen[q as usize * N + p as usize] = true;
                    todo.push((p as usize, q as usize));
                }
            }
        }
        if near < 14.0 {
            reached += 1;
        } else {
            println!("      the {} at {:.0} {:.0}: no nearer than {:.0}", KINDS[k].1, s.lcx, s.lcy, near);
        }
    }
    rep.line(all >= 20 && reached == all, &format!("{} of {} can be walked to ({:?} of a kind)", reached, all, &had[..COUNT - 1]));
}

pub const PARTS: usize = COUNT + 1;

pub fn run(rep: &mut Report, only: Option<usize>) {
    for n in 0..COUNT {
        if only.is_none() || only == Some(n) {
            check(rep, KINDS[n].0, KINDS[n].1);
        }
    }
    if only.is_none() || only == Some(COUNT) {
        check_feet(rep);
    }
}

// Camera positions for tools/shot.sh: X Y ALT HEADING PITCH, of the ladder from the ground and from beside it at the top.
pub fn views() {
    for (kind, name) in KINDS {
        let (_g, s) = match find(kind) {
            Some(f) => f,
            None => continue,
        };
        let m = match ladders::mount(&s) {
            Some(m) => m,
            None => continue,
        };
        let foot = s.base;
        for (what, side, out, alt, down) in [("foot", 130.0, 210.0, foot + 70.0, foot + 90.0), ("top", 120.0, 120.0, m.deck + 90.0, m.deck), ("roof", 90.0, -190.0, m.deck + 90.0, m.deck + 10.0)] {
            let p = housewalk::to_world(&s, m.a + m.oa * out + m.of * side, m.f + m.of * out + m.oa * side);
            let q = housewalk::to_world(&s, m.a, m.f);
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let heading = (atan2(dx as f32, -dy as f32) * 57.29578 + 360.0) as i32 % 360;
            let pitch = atan2((down - alt) as f32, dx.hypot(dy) as f32) * 57.29578;
            println!("{}-{} {} {} {} {} {}", name.replace(" ", "-"), what, p.0.round() as i64, p.1.round() as i64, alt.round() as i64, heading, pitch.round() as i32);
        }
    }
}
