// Breaking: a fence, a tree, a lamp and the other things of a street give way to so many blows of a weapon and leave something to pick
// up; the walls of a house break piece by piece, and what is broken lets walkers, zombies, sight and shots through; it is kept when
// the house is unloaded, and whole again in a new life.

use fang::batch::Batch;
use fang::host::{BUTTON_LEFT, KEY_UP};
use fang::math::{atan2, cos, sin};
use survival::bag::{self, Cell, HANDS};
use survival::breaking;
use survival::foe;
use survival::item;
use survival::needs::Needs;
use survival::senses::Mind;
use survival::weapon;
use worldgen::colour::Look;
use worldlib::breakwall::{self, WallHit};
use worldlib::character::Boom;
use worldlib::chunk::build_with;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{self, HouseWalk};
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::survive::EventKind;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

pub(crate) fn arm(g: &mut Game, id: item::ItemId) {
    let s = survival_mut(g);
    let _ = s.bag.lift(Cell::on(HANDS));
    let mut home = None;
    let _ = s.bag.hand_over(&[bag::loose(id, 1)], &mut home);
    s.hand_from = None;
    s.fight.cooldown = 0.0;
    s.fight.coming = 0.0;
    let w = weapon::of_item(Some(id));
    s.fight.loaded[w as usize] = weapon::def(w).magazine;
}

// The figure at a place, looking along (fx, fy); `tilt` down is what a player does to look at something low.
pub(crate) fn put(g: &mut Game, x: f64, y: f64, z: f64, fx: f64, fy: f64) {
    let yaw = atan2(-fx as f32, -fy as f32);
    g.ch.place(x, y, yaw);
    g.ch.z = g.world.stand(x, y, z);
    g.boom = Boom::new(yaw);
    calm(g, 0, 0, 2);
}

// Frames in which nobody is about and the player neither tires nor starves.
fn calm(g: &mut Game, keys: u64, buttons: u8, frames: u32) -> u32 {
    let mut broken = 0;
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        frame(g, &input(keys, buttons));
        broken += seen(g, EventKind::Breaks) + seen(g, EventKind::TreeFalls);
    }
    broken
}

// Blows until something breaks: how many. 0: nothing did in `most`.
fn blows(g: &mut Game, most: u32) -> u32 {
    let from = survival(g).fight.swings;
    // (the last swing before this has landed)
    calm(g, 0, 0, 70);
    while survival(g).fight.swings - from < most {
        if calm(g, 0, BUTTON_LEFT, 1) > 0 {
            return survival(g).fight.swings - from;
        }
    }
    if calm(g, 0, 0, 20) > 0 {
        return survival(g).fight.swings - from;
    }
    0
}

fn lying(g: &Game, id: item::ItemId, x: f64, y: f64, far: f64) -> u32 {
    let mut n = 0;
    for t in survival(g).loot.ground.iter() {
        if t.stack.item == id && (t.x - x).abs() < far && (t.y - y).abs() < far {
            n += t.stack.count as u32;
        }
    }
    n
}

fn there(g: &Game, o: &Obstacle) -> bool {
    let mut out = Vec::new();
    g.world.obstacles_near(o.x, o.y, 5.0, &mut out);
    out.iter().any(|q| q.kind == o.kind && (q.x - o.x).abs() < 0.01 && (q.y - o.y).abs() < 0.01)
}

// The nearest thing made of this with room to stand before it, and the way one then looks.
pub(crate) fn find(g: &Game, stuff: u8, skip: usize) -> Option<(Obstacle, f64, f64, f64)> {
    let mut list: Vec<(f64, Obstacle, f64, f64, f64)> = Vec::new();
    let mut scratch = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].obs.len() {
            let o = g.world.slots[i].obs[k];
            if breakwall::stuff_of(&o).map(|s| s.0) != Some(stuff) || g.world.slots[i].cx != (o.x / 1000.0).floor() as i32 || g.world.slots[i].cy != (o.y / 1000.0).floor() as i32 {
                continue;
            }
            for side in [1.0, -1.0] {
                let (nx, ny, off) = if o.is_box() { (-o.uy * side, o.ux * side, o.hv + 30.0) } else { (side, 0.0, o.hu + 30.0) };
                let (x, y) = (o.x + nx * off, o.y + ny * off);
                let (mut cx, mut cy) = (x, y);
                let z = g.world.footing(x, y);
                if g.world.collide_circle(&mut cx, &mut cy, 14.0, z, &mut scratch) || g.world.indoors(x, y, z + 30.0) || (z - g.world.footing(o.x, o.y)).abs() > 14.0 {
                    continue;
                }
                let d = (o.x - g.ch.x) * (o.x - g.ch.x) + (o.y - g.ch.y) * (o.y - g.ch.y);
                list.push((d, o, -nx, -ny, off));
                break;
            }
        }
    }
    for _n in 0..skip + 1 {
        let mut at = None;
        let mut best = 1.0e18;
        for i in 0..list.len() {
            if list[i].0 < best {
                best = list[i].0;
                at = Some(i);
            }
        }
        let i = at?;
        let f = list.remove(i);
        if _n == skip {
            return Some((f.1, f.2, f.3, f.4));
        }
    }
    None
}

fn things(c: &mut Check, g: &mut Game) {
    let kinds = [
        (breaking::PLANKS, "fence", item::WOOD),
        (breaking::LEAVES, "hedge", item::WOOD),
        (breaking::TREE, "tree", item::WOOD),
        (breaking::LAMP, "street lamp", item::SCRAP),
        (breaking::POST, "post", item::SCRAP),
        (breaking::SHED, "shed", item::NAILS),
    ];
    for (stuff, name, left) in kinds {
        for (id, w) in [(item::HATCHET, weapon::HATCHET), (item::BAT, weapon::BAT)] {
            let (o, fx, fy, off) = match find(g, stuff, 0) {
                Some(f) => f,
                None => {
                    c.line(false, &format!("there is a {} to break", name));
                    continue;
                }
            };
            let size = breakwall::stuff_of(&o).map(|s| s.1).unwrap_or(1.0);
            let want = (breaking::blows(w, stuff) * size - 1.0e-6).ceil() as u32;
            arm(g, id);
            put(g, o.x - fx * off, o.y - fy * off, 1.0e6, fx, fy);
            let before = lying(g, left, o.x, o.y, 90.0);
            let removals = g.world.edits.removals.len();
            let n = blows(g, want + 6);
            let more = lying(g, left, o.x, o.y, 90.0) - before;
            // (a tree's wood is in its log, and so is a lamp's scrap: timber.rs)
            if stuff == breaking::LAMP {
                for _n in 0..240 {
                    frame(g, &input(0, 0)); // until it lies
                }
            }
            let gets: u32 = if stuff == breaking::TREE || stuff == breaking::LAMP { 0 } else { breaking::remains(stuff, size).iter().filter(|r| r.0 == left).map(|r| r.1 as u32).sum() };
            let lines = g.world.edits.removals.len() - removals;
            c.line(n == want && !there(g, &o) && more == gets && lines <= 6, &format!("a {} breaks at blow {} of the {} ({} by the rules), and leaves {} {} ({} edits)", name, n, weapon::def(w).name, want, more, item::def(left).name, lines));
        }
    }
    // a lamp a little to the right or left of straight ahead is meant too; one behind the back is not
    let mut met = [0; 3];
    let mut lamps = 0;
    for skip in 0..5 {
        if let Some((o, fx, fy, _off)) = find(g, breaking::LAMP, skip) {
            lamps += 1;
            for (n, turn) in [(0, 0.7f64), (1, -0.7), (2, 3.1)] {
                arm(g, item::HATCHET);
                let (s, c) = (sin(turn as f32) as f64, cos(turn as f32) as f64);
                put(g, o.x - fx * (o.hu + 24.0), o.y - fy * (o.hu + 24.0), 1.0e6, fx * c - fy * s, fx * s + fy * c);
                calm(g, 0, 0, 70);
                survival_mut(g).breaking.told = 0.0;
                calm(g, 0, BUTTON_LEFT, 1);
                calm(g, 0, 0, 30);
                met[n] += if survival(g).breaking.told > 0.0 { 1 } else { 0 };
            }
        }
    }
    c.line(lamps > 2 && met == [lamps, lamps, 0], &format!("a lamp beside one's way is struck, one behind is not: {:?} of {}", met, lamps));
    // what a weapon does no harm stays, and says so
    if let Some((o, fx, fy, off)) = find(g, breaking::TREE, 0) {
        let _ = survival_mut(g).bag.lift(Cell::on(HANDS));
        put(g, o.x - fx * off, o.y - fy * off, 1.0e6, fx, fy);
        let n = blows(g, 12);
        c.line(n == 0 && there(g, &o) && survival(g).breaking.hard && survival(g).breaking.told > 0.0, "fists do a tree no harm, and the screen says so");
        // a zombie before the tree takes the blow, not the tree
        arm(g, item::HATCHET);
        let from = survival(g).fight.swings;
        let mut struck = 0;
        while survival(g).fight.swings - from < 4 {
            survival_mut(g).needs = Needs::new();
            survival_mut(g).foes.list.clear();
            let (x, y) = (g.ch.x + fx * 14.0 - fy * 26.0, g.ch.y + fy * 14.0 + fx * 26.0);
            let z = g.world.stand(x, y, g.ch.z);
            survival_mut(g).foes.spawn(foe::BRUTE, x, y, z, 0.0, Mind::Hunt, false);
            frame(g, &input(0, BUTTON_LEFT));
            struck += seen(g, EventKind::Chop);
        }
        c.line(struck == 0, "with a zombie in reach the blow is for the zombie");
    }
    // shots: into a tree
    // (another one: the last swing went into that)
    calm(g, 0, 0, 60);
    if let Some((o, fx, fy, _off)) = find(g, breaking::TREE, 1) {
        arm(g, item::RIFLE);
        put(g, o.x - fx * 90.0, o.y - fy * 90.0, 1.0e6, fx, fy);
        let size = breakwall::stuff_of(&o).map(|s| s.1).unwrap_or(1.0);
        let want = (breaking::bullets(breaking::TREE) * size / weapon::def(weapon::RIFLE).damage).ceil() as u32;
        let mut shots = 0;
        let mut gone = false;
        let z = g.world.footing(o.x, o.y) + 30.0;
        while shots < want + 3 && !gone {
            // where a shot along the way one looks stops
            let world = &mut g.world;
            if let Some(s) = g.survival.as_mut() {
                s.events.clear();
                s.chip(world, [o.x - fx * o.hu, o.y - fy * o.hu, z], [fx, fy, 0.0], weapon::RIFLE);
                // (it is told of in the next step)
                gone = !there(g, &o);
            }
            shots += 1;
        }
        c.line(gone && shots == want && !there(g, &o), &format!("{} shots of a rifle fell a tree ({} by the rules)", shots, want));
    }
}

// The houses with rooms near the figure whose outer walls can be broken.
fn homes(g: &Game) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            if h.spec.civic == 0 && h.doors.len() > 0 {
                out.push((i, k));
            }
        }
    }
    out
}

fn house_of(g: &Game, lot: (f64, f64)) -> Option<(usize, usize)> {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let s = g.world.slots[i].open[k].spec;
            if s.lcx == lot.0 && s.lcy == lot.1 {
                return Some((i, k));
            }
        }
    }
    None
}

// A stretch of a home's outer wall on the ground floor without a door or window, with level ground before it and free floor behind it:
// the lot, a point in the middle of a piece, and the way in, in the world.
pub struct Spot {
    pub lot: (f64, f64),
    pub x: f64,
    pub y: f64,
    pub fx: f64,
    pub fy: f64,
    pub floor: f64,
    pub stuff: u8,
}

pub fn spots(g: &Game) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::new();
    let mut scratch = Vec::new();
    for (i, k) in homes(g) {
        let h = &g.world.slots[i].open[k];
        let floor = h.floor_z(0);
        let mid_f = (h.f0 + h.f1) * 0.5;
        for (a, inward) in [(h.a0, 1.0), (h.a1, -1.0)] {
            for step in -4..5 {
                let f = mid_f + (step as f64) * 25.0;
                let p = housewalk::to_world(&h.spec, a - inward * 40.0, f);
                let q = housewalk::to_world(&h.spec, a + inward * 45.0, f);
                let z = g.world.footing(p.0, p.1);
                let met = h.piece_met([p.0, p.1, floor + 15.0], [q.0, q.1, floor + 15.0], true);
                let high = h.piece_met([p.0, p.1, floor + 45.0], [q.0, q.1, floor + 45.0], true);
                let (stuff, cut) = match (met, high) {
                    (Some((_t, c, s)), Some((_u, d, s2))) if s2 == s && d.z0 >= c.z1 - 0.1 => (s, c),
                    _ => continue,
                };
                // the middle of the column
                let u = (cut.lo + cut.hi) * 0.5;
                let m = housewalk::to_world(&h.spec, a, u);
                let p = housewalk::to_world(&h.spec, a - inward * 40.0, u);
                let q = housewalk::to_world(&h.spec, a + inward * 45.0, u);
                let (mut px, mut py) = p;
                let (mut qx, mut qy) = q;
                if floor - z > 20.0 || floor < z || g.world.collide_circle(&mut px, &mut py, 14.0, z, &mut scratch) || g.world.collide_circle(&mut qx, &mut qy, 14.0, floor, &mut scratch) {
                    continue;
                }
                // (nor a shelf or a wardrobe against the wall inside)
                if [28.0, 36.0].iter().any(|t| {
                    let (mut x, mut y) = housewalk::to_world(&h.spec, a + inward * t, u);
                    g.world.collide_circle(&mut x, &mut y, 14.0, floor, &mut scratch)
                }) {
                    continue;
                }
                let d = ((q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1)).sqrt();
                out.push(Spot { lot: (h.spec.lcx, h.spec.lcy), x: m.0, y: m.1, fx: (q.0 - p.0) / d, fy: (q.1 - p.1) / d, floor: floor, stuff: stuff });
                break;
            }
        }
    }
    out
}

// Breaks the piece that a line at height z over the floor meets, without a blow.
pub fn knock_out(g: &mut Game, s: &Spot, side: f64, z: f64) -> Option<WallHit> {
    let (x, y) = (s.x - s.fy * side, s.y + s.fx * side);
    let m = g.world.wall_met([x - s.fx * 40.0, y - s.fy * 40.0, s.floor + z], [x + s.fx * 20.0, y + s.fy * 20.0, s.floor + z], true)?;
    g.world.hurt_wall(&m, 1.0);
    Some(m)
}

// The middle one of these times, and the longest: how long a thing takes, and how long it once took beside whatever else the machine did.
fn times(list: &Vec<f64>) -> (f64, f64) {
    let mut sorted = list.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if sorted.is_empty() {
        return (0.0, 0.0);
    }
    (sorted[sorted.len() / 2], sorted[sorted.len() - 1])
}

fn walls(c: &mut Check, g: &mut Game) {
    let list = spots(g);
    let mut kinds = [false; breaking::STUFFS];
    for s in list.iter() {
        kinds[s.stuff as usize] = true;
    }
    println!("      {} places at the side walls of homes: siding {}, plaster {}, brick {}", list.len(), kinds[breaking::SIDING as usize], kinds[breaking::RENDER as usize], kinds[breaking::BRICK as usize]);
    if list.is_empty() {
        c.line(false, "there is a home with a plain stretch of wall");
        return;
    }
    // by hand: the piece one looks at, blow by blow
    let mut done = 0;
    let mut right = 0;
    let mut took: Vec<f64> = Vec::new();
    for stuff in [breaking::SIDING, breaking::RENDER, breaking::BRICK] {
        if let Some(s) = list.iter().find(|s| s.stuff == stuff) {
            arm(g, item::HATCHET);
            put(g, s.x - s.fx * 34.0, s.y - s.fy * 34.0, s.floor, s.fx, s.fy);
            let holes = g.world.doors.holes.len();
            let want = breaking::blows(weapon::HATCHET, stuff) as u32;
            let n = blows(g, want + 5);
            let hole = g.world.doors.holes.last().map(|h| h.left <= 0.0 && h.lot_x == s.lot.0 && h.lot_y == s.lot.1).unwrap_or(false);
            let wood = lying(g, item::WOOD, s.x, s.y, 70.0);
            done += 1;
            let ok = n == want && hole && g.world.doors.holes.len() == holes + 1 && (wood > 0) == (stuff != breaking::BRICK);
            right += if ok { 1 } else { 0 };
            println!("      {}: broken at blow {} of {}, {} wood", breaking::name(stuff), n, want, wood);
            let t = std::time::Instant::now();
            calm(g, 0, 0, 1);
            took.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    c.line(done > 0 && right == done, &format!("a hatchet breaks a piece out of the walls of {} homes in as many blows as the rules say", done));
    // and a shotgun's pellets do, fired from the hip a step away; those that fly there (survive_rounds.rs) too
    for flying in [false, true] {
        let s = match list.iter().find(|s| s.stuff == breaking::SIDING) {
            Some(s) => s,
            None => break,
        };
        g.set_ballistics(Some(flying));
        g.world.mend_walls();
        calm(g, 0, 0, 3);
        arm(g, item::SHOTGUN);
        put(g, s.x - s.fx * 60.0, s.y - s.fy * 60.0, s.floor, s.fx, s.fy);
        let mut shots = 0;
        let mut broke = 0;
        while shots < 12 && broke == 0 {
            survival_mut(g).fight.loaded[weapon::SHOTGUN as usize] = 6;
            survival_mut(g).fight.cooldown = 0.0;
            broke += calm(g, 0, BUTTON_LEFT, 1) + calm(g, 0, 0, 50);
            shots += 1;
        }
        // (five pellets that spread over two or three pieces)
        c.line(broke > 0 && shots >= 3 && shots <= 10, &format!("{} shots of a shotgun make a hole in a wooden wall{}", shots, if flying { ", with ballistics" } else { "" }));
    }
    g.set_ballistics(None);
    g.world.mend_walls();
    calm(g, 0, 0, 3);

    // a hole one can walk through
    let mut through = 0;
    let mut stopped = 0;
    let mut sees = 0;
    let mut tries = 0;
    let mut ways = 0;
    for s in list.iter().take(8) {
        tries += 1;
        let z = s.floor + 40.0;
        let a = [s.x - s.fx * 40.0, s.y - s.fy * 40.0, z];
        let b = [s.x + s.fx * 40.0, s.y + s.fy * 40.0, z];
        let walk = |g: &mut Game| -> f64 {
            put(g, a[0], a[1], s.floor, s.fx, s.fy);
            calm(g, KEY_UP, 0, 60);
            (g.ch.x - s.x) * s.fx + (g.ch.y - s.y) * s.fy
        };
        let shut = walk(g) < 0.0 && g.world.sight_blocked(a, b, &mut Vec::new()).is_some();
        knock_out(g, s, 0.0, 10.0);
        calm(g, 0, 0, 2);
        // only a hole at the foot: a wall still over it
        let low = walk(g) < 0.0;
        knock_out(g, s, 0.0, 40.0);
        let t = std::time::Instant::now();
        calm(g, 0, 0, 1);
        took.push(t.elapsed().as_secs_f64() * 1000.0);
        calm(g, 0, 0, 1);
        if shut && low {
            stopped += 1;
        }
        if g.world.sight_blocked(a, b, &mut Vec::new()).is_none() {
            sees += 1;
        }
        if let Some((i, k)) = house_of(g, s.lot) {
            ways += if g.world.slots[i].open[k].ways.len() > 0 { 1 } else { 0 };
        }
        if walk(g) > 15.0 {
            through += 1;
        } else {
            println!("      not through at {:.0} {:.0}: {:.1}", s.x, s.y, walk(g));
        }
    }
    c.line(stopped == tries, &format!("a whole wall stops walkers and sight, and one with a hole at its foot walkers: {} of {}", stopped, tries));
    c.line(through == tries && sees == tries && ways == tries, &format!("two pieces out, one over the other, and one walks ({}), sees ({}) and is followed ({}) through, of {}", through, sees, ways, tries));
    let t = times(&took);
    c.line(t.0 < 60.0, &format!("the house is made again in {:.1} ms, {:.1} at most", t.0, t.1));

    // kept while the house is unloaded, and dark in its closed walls
    let s = &list[0];
    let holes = g.world.doors.holes.len();
    let had = house_of(g, s.lot).map(|(i, k)| g.world.slots[i].open[k].holes.len()).unwrap_or(0);
    let (hx, hy) = (g.ch.x, g.ch.y);
    let look = Look::new();
    let dark = |g: &mut Game| -> usize {
        let at = match house_of(g, s.lot) {
            Some((i, _k)) => (g.world.slots[i].cx, g.world.slots[i].cy),
            None => return 0,
        };
        let w = &mut g.world;
        let far = build_with(&w.seed, &mut w.cache, &look, &w.pal, at.0, at.1, true, true, false, &w.plans, &w.doors);
        far.land.colors.len()
    };
    let with = dark(g);
    let kept: Vec<_> = g.world.doors.holes.drain(..).collect();
    g.world.doors.rebuild_hole_index();
    let without = dark(g);
    g.world.doors.set_holes(kept);
    c.line(with > without, &format!("a closed house shows its holes from afar: {} triangles more", with - without.min(with)));
    g.teleport(hx + 12000.0, hy, 0.0);
    calm(g, 0, 0, 120);
    g.teleport(s.x - s.fx * 60.0, s.y - s.fy * 60.0, 0.0);
    calm(g, 0, 0, 400);
    let still = house_of(g, s.lot).map(|(i, k)| g.world.slots[i].open[k].holes.len()).unwrap_or(0);
    c.line(g.world.doors.holes.len() == holes && still == had && had >= 2, &format!("the holes are there when the player comes back: {} of {} in the first house", still, had));
}

// A window goes with the wall under it, and a blow breaks one alone.
fn windows(c: &mut Check, g: &mut Game) {
    g.world.mend_walls();
    calm(g, 0, 0, 60); // (until every house with a hole is made again)
    let mut tries = 0;
    let mut alone = 0;
    let mut both = 0;
    let mut frames = 0;
    for (i, k) in homes(g) {
        if tries >= 6 {
            break;
        }
        let h = &g.world.slots[i].open[k];
        let lot = (h.spec.lcx, h.spec.lcy);
        let win = match h.cuts.iter().find(|c| !c.door && c.side == 1 && c.floor == 0) {
            Some(w) => *w,
            None => continue,
        };
        let u = win.lo + (win.hi - win.lo) * 0.3;
        let line = |z: f64, h: &HouseWalk| -> ([f64; 3], [f64; 3]) {
            let p = housewalk::to_world(&h.spec, u, win.t1 + 30.0);
            let q = housewalk::to_world(&h.spec, u, win.t0 - 10.0);
            ([p.0, p.1, z], [q.0, q.1, z])
        };
        tries += 1;
        let mid = line((win.z0 + win.z1) * 0.5, h);
        let foot = line(win.z0 - 8.0, h);
        let tris = h.tris;
        if let Some(m) = g.world.wall_met(mid.0, mid.1, true) {
            if m.stuff == breaking::WINDOW && g.world.wall_met(mid.0, mid.1, false).is_none() {
                g.world.hurt_wall(&m, 1.0);
                calm(g, 0, 0, 2);
                if let Some((i, k)) = house_of(g, lot) {
                    let h = &g.world.slots[i].open[k];
                    alone += if h.window_gone(&win) && h.holes.len() == 1 { 1 } else { 0 };
                    frames += if h.tris != tris { 1 } else { 0 };
                }
            }
        }
        g.world.mend_walls();
        calm(g, 0, 0, 3);
        if let Some(m) = g.world.wall_met(foot.0, foot.1, true) {
            g.world.hurt_wall(&m, 1.0);
            calm(g, 0, 0, 2);
            if let Some((i, k)) = house_of(g, lot) {
                let h = &g.world.slots[i].open[k];
                // and one gets in there: the sill is gone
                let ok = h.window_gone(&win) && h.holes.len() == 2;
                both += if ok { 1 } else { 0 };
                if !ok {
                    println!("      {} holes, window {:.0} to {:.0} of {} {:.0}, met {} {:.0} to {:.0} at {:.0} to {:.0}", h.holes.len(), win.lo, win.hi, win.floor, win.z0, m.stuff, m.cut.lo, m.cut.hi, m.cut.z0, m.cut.z1);
                }
            }
        }
        g.world.mend_walls();
        calm(g, 0, 0, 3);
    }
    c.line(tries > 0 && alone == tries && frames == tries, &format!("a window breaks alone, frame and all: {} of {}", alone, tries));
    c.line(both == tries, &format!("and goes when the wall under it does: {} of {}", both, tries));
}

// Every piece of every wall of some houses broken one after the other: what is left never holds a hole that does not open, the mesh
// has no face without an area, and the doors keep their numbers.
fn all_of_it(c: &mut Check, g: &mut Game) {
    let mut pieces = 0;
    let mut stuck = 0;
    let mut doors = true;
    let mut empty = 0;
    let mut took: Vec<f64> = Vec::new();
    let list = homes(g);
    for (i, k) in list.iter().take(5) {
        let h = &g.world.slots[*i].open[*k];
        let lot = (h.spec.lcx, h.spec.lcy);
        let before: Vec<(usize, bool)> = h.doors.iter().map(|d| (d.cut, d.flat)).collect();
        let runs = h.walls.len();
        for w in 0..runs {
            let (i, k) = match house_of(g, lot) {
                Some(v) => v,
                None => break,
            };
            let run = g.world.slots[i].open[k].walls[w];
            let z0 = g.world.slots[i].open[k].floor_z(run.floor);
            let (u0, u1, v0, v1) = if run.along_i { (run.b.a0, run.b.a1, run.b.f0, run.b.f1) } else { (run.b.f0, run.b.f1, run.b.a0, run.b.a1) };
            let mut u = u0 + 3.0;
            while u < u1 {
                for z in [z0 + 8.0, z0 + 45.0, z0 + 85.0] {
                    let spec = g.world.slots[i].open[k].spec;
                    let at = |v: f64| if run.along_i { housewalk::to_world(&spec, u, v) } else { housewalk::to_world(&spec, v, u) };
                    let (p, q) = (at(v0 - 0.5), at(v1 + 0.5));
                    if let Some(m) = g.world.wall_met([p.0, p.1, z], [q.0, q.1, z], true) {
                        if m.slot == i && m.house == k {
                            // (as many as there are until the chunk is made again: the same piece is met again till then)
                            if g.world.hurt_wall(&m, 1.0) <= 0.0 {
                                pieces += 1;
                            } else {
                                stuck += 1;
                            }
                        }
                    }
                }
                u += 19.0;
            }
            let t = std::time::Instant::now();
            calm(g, 0, 0, 1);
            took.push(t.elapsed().as_secs_f64() * 1000.0);
            calm(g, 0, 0, 1);
        }
        if let Some((i, k)) = house_of(g, lot) {
            let h = &g.world.slots[i].open[k];
            doors = doors && before == h.doors.iter().map(|d| (d.cut, d.flat)).collect::<Vec<_>>();
            empty += h.solid.iter().filter(|b| b.a1 - b.a0 < 0.005 || b.f1 - b.f0 < 0.005 || b.z1 - b.z0 < 0.005).count();
            let b: &Batch = &g.world.slots[i].land;
            for p in b.positions.iter() {
                if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
                    empty += 1;
                }
            }
        }
    }
    let t = times(&took);
    println!("      {} pieces of {} homes; the slowest frame {:.1} ms, {} records", pieces, list.len().min(5), t.1, g.world.doors.holes.len());
    c.line(pieces > 100 && stuck == 0 && doors && empty == 0, &format!("houses can be stripped to their posts: {} would not break, {} boxes without a size, doors as before: {}", stuck, empty, doors));
    c.line(t.0 < 60.0, &format!("and the frames do not take long over it: {:.1} ms", t.0));
    survival_mut(g).dead = true;
    frame(g, &input(fang::host::KEY_RESTART, 0));
    calm(g, 0, 0, 200);
    let mut open = 0;
    for i in 0..g.world.slots.len() {
        for h in g.world.slots[i].open.iter() {
            open += h.holes.len();
        }
    }
    c.line(!survival(g).dead && g.world.doors.holes.is_empty() && open == 0, "a new life begins with every wall whole");
}

// A hunter outside and the player inside, every door shut and barred: it comes through the hole.
fn followed(c: &mut Check, g: &mut Game) {
    let list = spots(g);
    let mut tries = 0;
    let mut came = 0;
    let mut kept = 0;
    for s in list.iter().take(6) {
        for hole in [false, true] {
            if hole {
                knock_out(g, s, 0.0, 10.0);
                knock_out(g, s, 0.0, 40.0);
                survival_mut(g).foes.list.clear();
            }
            calm(g, 0, 0, 3);
            let (i, k) = match house_of(g, s.lot) {
                Some(v) => v,
                None => continue,
            };
            for n in 0..g.world.slots[i].open[k].doors.len() {
                let front = g.world.slots[i].open[k].cuts[g.world.slots[i].open[k].doors[n].cut].side >= 0;
                g.world.set_door(DoorAt { slot: i, house: k, n: n }, !front);
                if front {
                    // (it would take all night over this one)
                    g.world.slots[i].open[k].doors[n].hp = 1.0e6;
                }
            }
            survival_mut(g).foes.list.clear();
            let (x, y) = (s.x + s.fx * 45.0, s.y + s.fy * 45.0);
            put(g, x, y, s.floor, -s.fx, -s.fy);
            let (zx, zy) = (s.x - s.fx * 45.0, s.y - s.fy * 45.0);
            let z = g.world.footing(zx, zy);
            let id = survival_mut(g).foes.spawn(foe::WALKER, zx, zy, z, 0.0, Mind::Hunt, false);
            let mut near = false;
            for _n in 0..420 {
                survival_mut(g).needs = Needs::new();
                survival_mut(g).foes.list.retain(|z| z.id == id);
                if let Some(z) = survival_mut(g).foes.list.get_mut(0) {
                    z.hunt = 20.0;
                }
                frame(g, &input(0, 0));
                if let Some(z) = survival(g).foes.list.iter().find(|z| z.id == id) {
                    // at arm's length of the player, 45 behind the wall
                    let (dx, dy) = (z.x - g.ch.x, z.y - g.ch.y);
                    // (one still climbing in by an open window beside the spot has come through no wall)
                    near = near || (hole || !z.in_window()) && dx * dx + dy * dy < 40.0 * 40.0;
                }
            }
            if hole {
                tries += 1;
                came += if near { 1 } else { 0 };
                if !near {
                    let z = survival(g).foes.list.get(0).map(|z| (z.x - s.x, z.y - s.y, z.z - s.floor)).unwrap_or((0.0, 0.0, 0.0));
                    println!("      it stayed at {:.0} {:.0} {:.0} of the hole", z.0, z.1, z.2);
                }
            } else {
                kept += if near { 0 } else { 1 };
            }
        }
    }
    c.line(tries > 0 && kept == tries, &format!("barred doors and whole walls keep a hunter out: {} of {}", kept, tries));
    c.line(came == tries, &format!("and it comes in by a hole in the wall: {} of {}", came, tries));
}

// The newer heavy blows: the table's counts (docs/design/arms.md), and a piece out of each kind of wall by hand in as many.
fn newer(c: &mut Check, g: &mut Game) {
    let walls_of = [breaking::PARTITION, breaking::SIDING, breaking::RENDER, breaking::BRICK, breaking::PLATE, breaking::CONCRETE];
    let sledge: Vec<f64> = walls_of.iter().map(|s| breaking::blows(weapon::SLEDGE, *s)).collect();
    let mut best = true;
    for s in walls_of.iter() {
        for w in [weapon::BAT, weapon::HATCHET, weapon::FIRE_AXE, weapon::CROWBAR] {
            best = best && (breaking::blows(w, *s) == 0.0 || breaking::blows(weapon::SLEDGE, *s) <= breaking::blows(w, *s));
        }
    }
    c.line(sledge == vec![3.0, 4.0, 4.0, 9.0, 9.0, 10.0] && best, "the sledgehammer: partition 3, siding 4, render 4, brick 9, plate 9, concrete 10, and no other blow is better on a wall");
    let mut fewer = true;
    for s in 0..breaking::STUFFS as u8 {
        let (axe, hatchet) = (breaking::blows(weapon::FIRE_AXE, s), breaking::blows(weapon::HATCHET, s));
        fewer = fewer && axe <= (hatchet * 0.75).ceil() && axe > 0.0;
    }
    c.line(fewer, "the fire axe needs about a third fewer blows than the hatchet, everywhere");
    let mut crow = true;
    for s in [breaking::PLANKS, breaking::SHED, breaking::WINDOW, breaking::POST] {
        for w in [weapon::BAT, weapon::HATCHET, weapon::MACHETE, weapon::FIRE_AXE, weapon::SLEDGE] {
            crow = crow && breaking::blows(weapon::CROWBAR, s) <= breaking::blows(w, s);
        }
    }
    c.line(crow, "the crowbar is the best on planks, sheds, windows and posts");
    let m = |s| breaking::blows(weapon::MACHETE, s);
    let soft = m(breaking::LEAVES) == breaking::blows(weapon::HATCHET, breaking::LEAVES);
    let hard = [breaking::LAMP, breaking::RENDER, breaking::BRICK, breaking::PLATE, breaking::APPLIANCE, breaking::POTTERY, breaking::STONE, breaking::CAR, breaking::CONCRETE].iter().all(|s| m(*s) == 0.0);
    c.line(soft && hard && m(breaking::TREE) > 2.0 * breaking::blows(weapon::HATCHET, breaking::TREE), "the machete is the hatchet on leaves and far worse on what is hard");
    let list = spots(g);
    let mut wrong = Vec::new();
    let mut done = 0;
    for (id, w) in [(item::SLEDGE, weapon::SLEDGE), (item::FIRE_AXE, weapon::FIRE_AXE), (item::CROWBAR, weapon::CROWBAR)] {
        for stuff in [breaking::SIDING, breaking::RENDER, breaking::BRICK] {
            if let Some(s) = list.iter().find(|s| s.stuff == stuff) {
                g.world.mend_walls();
                calm(g, 0, 0, 3);
                arm(g, id);
                put(g, s.x - s.fx * 34.0, s.y - s.fy * 34.0, s.floor, s.fx, s.fy);
                let want = breaking::blows(w, stuff) as u32;
                let n = blows(g, want + 5);
                done += 1;
                if n != want || g.world.doors.holes.is_empty() {
                    wrong.push(format!("{} {} at {} of {}", weapon::def(w).name, breaking::name(stuff), n, want));
                }
                calm(g, 0, 0, 90);
            }
        }
    }
    if !wrong.is_empty() {
        println!("      {}", wrong.join("; "));
    }
    c.line(done >= 3 && wrong.is_empty(), "the newer heavy ones break a piece out of those walls in as many blows as their rows say");
    g.world.mend_walls();
    calm(g, 0, 0, 3);
}

pub fn run(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true); // the towns have no fences without it
    calm(&mut g, 0, 0, 200);
    // (a parked car would be in the way of some)
    println!("      {} cars about", g.world.slots.iter().map(|s| s.obs.iter().filter(|o| o.kind == KIND_CAR).count()).sum::<usize>());
    things(c, &mut g);
    let mut g = new_game();
    g.world.set_rich(true);
    calm(&mut g, 0, 0, 300);
    walls(c, &mut g);
    windows(c, &mut g);
    followed(c, &mut g);
    all_of_it(c, &mut g);
    pellets(c, &mut g);
    upstairs(c, &mut g);
    // (in a world of its own: it leaves holes and wood behind)
    let mut g = new_game();
    g.world.set_rich(true);
    calm(&mut g, 0, 0, 300);
    newer(c, &mut g);
}

// The pellets of one shot land in one step, and the house has its hole only in the next frame: a piece counts once all the same.
fn pellets(c: &mut Check, g: &mut Game) {
    let list = spots(g);
    let mut tried = 0;
    let mut once = 0;
    for s in list.iter().filter(|s| s.stuff != breaking::BRICK).take(8) {
        g.world.mend_walls();
        survival_mut(g).loot.ground.clear();
        calm(g, 0, 0, 3);
        arm(g, item::SHOTGUN);
        put(g, s.x - s.fx * 45.0, s.y - s.fy * 45.0, s.floor, s.fx, s.fy);
        for _shot in 0..12 {
            survival_mut(g).fight.loaded[weapon::SHOTGUN as usize] = 6;
            survival_mut(g).fight.cooldown = 0.0;
            let broke = calm(g, 0, BUTTON_LEFT, 1) + calm(g, 0, 0, 50);
            if broke > 0 {
                let gone = g.world.doors.holes.iter().filter(|h| h.left <= 0.0).count() as u32;
                let mut wood = 0;
                for (id, count) in breaking::remains(s.stuff, 1.0) {
                    wood += if id == item::WOOD { count as u32 } else { 0 };
                }
                let lies = lying(g, item::WOOD, s.x, s.y, 150.0);
                tried += 1;
                if broke == gone && lies == wood * gone {
                    once += 1;
                } else {
                    println!("      {}: broke {} times, {} pieces are gone, {} wood", breaking::name(s.stuff), broke, gone, lies);
                }
                break;
            }
        }
    }
    g.world.mend_walls();
    calm(g, 0, 0, 3);
    c.line(tried >= 4 && once == tried, &format!("a blast breaks a piece once and leaves its wood once: {} of {}", once, tried));
}

// Out of a hole in the wall upstairs, with nothing built anywhere: a fall that takes its time and hurts.
fn upstairs(c: &mut Check, g: &mut Game) {
    let mut out = 0;
    let mut fell = 0;
    // (houses are made again on the way, so none is known by its number for long)
    let mut list = Vec::new();
    for (i, k) in homes(g) {
        let h = &g.world.slots[i].open[k];
        if h.storeys >= 2 {
            list.push((h.spec, h.a0, (h.f0 + h.f1) * 0.5, h.floor_z(1)));
        }
    }
    for (spec, a0, mid, floor) in list.into_iter().take(5) {
        for step in -4..5 {
            let f = mid + (step as f64) * 25.0;
            let (p, q) = (housewalk::to_world(&spec, a0 - 30.0, f), housewalk::to_world(&spec, a0 + 40.0, f));
            let mut cut = None;
            for z in [10.0, 45.0, 70.0] {
                if let Some(m) = g.world.wall_met([q.0, q.1, floor + z], [p.0, p.1, floor + z], true) {
                    g.world.hurt_wall(&m, 1.0);
                    cut = Some(m.cut);
                }
            }
            calm(g, 0, 0, 2);
            let u = match cut {
                Some(m) => (m.lo + m.hi) * 0.5,
                None => continue,
            };
            let (p, q) = (housewalk::to_world(&spec, a0 - 30.0, u), housewalk::to_world(&spec, a0 + 40.0, u));
            let d = ((p.0 - q.0) * (p.0 - q.0) + (p.1 - q.1) * (p.1 - q.1)).sqrt();
            put(g, q.0, q.1, floor, (p.0 - q.0) / d, (p.1 - q.1) / d);
            let from = g.ch.z;
            let (mut most, mut frames, mut hurt) = (0.0f64, 0, 0);
            for _n in 0..150 {
                let was = g.ch.z;
                calm(g, KEY_UP, 0, 1);
                hurt += seen(g, EventKind::Hurt);
                most = most.max(was - g.ch.z);
                frames += if g.ch.drop > 0.0 { 1 } else { 0 };
            }
            let down = from - g.ch.z;
            if down > 60.0 {
                out += 1;
                if frames >= 8 && most < 16.0 && (hurt == 1) == (down > 91.0) {
                    fell += 1;
                } else {
                    println!("      {:.0} down in {} frames, at most {:.1} in one, hurt {} times", down, frames, most, hurt);
                }
                break;
            }
        }
        g.world.mend_walls();
        calm(g, 0, 0, 3);
    }
    c.line(!g.world.blocks.any() && out >= 2 && fell == out, &format!("out of a hole upstairs one falls, and is hurt: {} of {}", fell, out));
}
