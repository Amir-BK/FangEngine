// The church (worldlib::church) on lots of every depth a town has: the open house is walked over as the game's step is pushed about
// (its walls, what stands in it and its rails, at the walker's height), on the nave's floor, on the loft and in the belfry. Every room
// of the plan is reached from the front door, each ladder from where it starts, the next from where the one before lands, and from the
// belfry's floor its front and side arches (the back one is looked through across the ladder's shaft); no piece of furniture stands in a wall or a doorway, what holds things can be got at, and the open
// house's windows are where the closed house has them. Who holds which town has one is in `kinds` (main.rs).

use worldgen::furnish::{floor_geo, rect, Rect};
use worldgen::hash::Seed;
use worldgen::houseplan::{OPEN_INNER, OPEN_WINDOW};
use worldgen::terrain::{Cache, Ctx};
use worldlib::church;
use worldlib::housewalk::{Block, HouseWalk, PlanSlot, GROUND_UP, HEAD, STEP_UP};
use worldlib::ladders;
use worldlib::town::HouseSpec;

const BODY: f64 = 12.0; // the walker's (character::BODY_RADIUS)

// Where one who stands with his feet at `z` can get to from (x, y), in the plan's places.
fn walk_level(walk: &HouseWalk, z: f64, x: f64, y: f64) -> Vec<(f64, f64)> {
    let s = &walk.spec;
    let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
    let mut stop: Vec<Rect> = Vec::new();
    let mut add = |q: &Block| {
        if z + HEAD > q.z0 && z + STEP_UP < q.z1 {
            stop.push(rect(q.a0 - a0, q.f0 - f0, q.a1 - a0, q.f1 - f0));
        }
    };
    for q in walk.solid.iter().chain(walk.pieces.iter()).chain(walk.edges.iter()) {
        add(q);
    }
    crate::reached(&stop, &Vec::new(), s.w, s.d, BODY, x, y)
}

fn any(walked: &[(f64, f64)], x0: f64, x1: f64, y0: f64, y1: f64) -> bool {
    walked.iter().any(|p| p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1)
}

// What is wrong with the church on a lot `w` by `d`, if anything.
fn lot(seed: &Seed, ctx: &Ctx, w: f64, d: f64) -> String {
    let s = church::spec(HouseSpec { civic: worldgen::civic::CHURCH, lcx: 0.0, lcy: 0.0, fx: 0.0, fy: 1.0, w: w, d: d, front_b: d * 0.5, shift: 0.0, storeys: 1, wi: 0, ri: 0, pitched: false, ridge_lat: false, base: 0.0, door_side: 0 });
    let mut slot = PlanSlot::new(seed, &s, 0, 0);
    while !slot.ready() {
        slot.furnish_next(seed, &s);
    }
    if !crate::supplies(&slot, s.civic) {
        return "too little to find".to_string();
    }
    let mut walk = HouseWalk::new(ctx, &s, &slot.plan, s.base, true, &crate::unharmed(true));
    walk.add_pieces(&slot.pieces);
    church::fit(&mut walk);
    ladders::fit(&mut walk, ctx);
    if walk.ladders.len() != 2 {
        return format!("{} ladders", walk.ladders.len());
    }
    let floor = s.base + GROUND_UP;
    let (cw, ch) = (slot.plan.cw, slot.plan.ch);
    let (a0, f0) = (s.shift - s.w * 0.5, s.front_b - s.d);
    let geo = floor_geo(&slot.plan, s.w, s.d, 0);
    for i in 0..slot.pieces.len() {
        let p = slot.pieces[i];
        if geo.walls.iter().any(|q| q.r.hits(&p.rect())) {
            return format!("piece {} of kind {} at {:.0} {:.0} is in a wall", i, p.kind, p.x, p.y);
        }
        for h in geo.holes.iter() {
            let near = if h.door { 24.0 } else { 8.0 };
            let z = if h.along_x { rect(h.lo, h.t0 - near, h.hi, h.t1 + near) } else { rect(h.t0 - near, h.lo, h.t1 + near, h.hi) };
            if h.door && z.hits(&p.rect()) {
                return format!("piece {} of kind {} at {:.0} {:.0} is before a door", i, p.kind, p.x, p.y);
            }
        }
        let q = p.rect();
        if walk.pieces.iter().skip(slot.pieces.len()).any(|b| b.z0 < floor + 20.0 && rect(b.a0 - a0, b.f0 - f0, b.a1 - a0, b.f1 - f0).hits(&q)) {
            return format!("piece {} of kind {} at {:.0} {:.0} is in what stands in the church", i, p.kind, p.x, p.y);
        }
    }
    // the windows of the open house are the plan's, at the heights the closed one draws them
    let openings = slot.plan.floors[0].openings.iter().filter(|o| o.kind != OPEN_INNER).count();
    let outer = walk.cuts.iter().filter(|c| c.side >= 0).count();
    let windows = slot.plan.floors[0].openings.iter().filter(|o| o.kind == OPEN_WINDOW).count();
    let right = walk.cuts.iter().filter(|c| !c.door && c.side >= 0).filter(|c| {
        let y = if c.side >= 2 { (c.lo + c.hi) * 0.5 - f0 } else { 0.0 };
        let (z0, z1) = church::window(&s, c.side as i32, y);
        c.z0 == floor + z0 && c.z1 == floor + z1 && c.z1 < walk.top()
    }).count();
    if openings != outer || windows != right {
        return format!("{} holes in the outer walls of {} openings, {} of {} windows at their height", outer, openings, right, windows);
    }
    // the nave's floor, from inside the front door
    let ground = walk_level(&walk, floor, s.w * 0.5, s.d - 30.0);
    for r in 0..slot.plan.floors[0].rooms.len() {
        if !ground.iter().any(|p| slot.plan.floors[0].room_at(p.0 * cw as f64 / s.w, p.1 * ch as f64 / s.d, cw, ch) == r as i32) {
            return format!("room {} cannot be got to", r);
        }
    }
    for i in 0..slot.pieces.len() {
        let p = slot.pieces[i];
        if survival::loot::searchable(p.kind) && !ground.iter().any(|q| crate::away(&p.rect(), q.0, q.1) < 30.0) {
            return format!("piece {} of kind {} at {:.0} {:.0} cannot be got at", i, p.kind, p.x, p.y);
        }
    }
    // the ladders: a walker takes hold before the rungs, and gets off behind the edge
    let m = [walk.ladders[0], walk.ladders[1]];
    let at = |k: usize| (m[k].a - a0, m[k].f - f0);
    let foot = |walked: &[(f64, f64)], k: usize| any(walked, at(k).0 - 12.0, at(k).0 + 12.0, at(k).1 - 9.0, at(k).1 + 12.0);
    let landing = |k: usize| (at(k).0, at(k).1 + m[k].over);
    if !foot(&ground, 0) {
        return "the ladder to the loft cannot be got to".to_string();
    }
    let loft = walk_level(&walk, m[0].deck, landing(0).0, landing(0).1);
    if loft.is_empty() {
        return "no room to stand at the top of the ladder to the loft".to_string();
    }
    if !foot(&loft, 1) {
        return "the ladder to the belfry cannot be got to".to_string();
    }
    let belfry = walk_level(&walk, m[1].deck, landing(1).0, landing(1).1);
    if belfry.is_empty() {
        return "no room to stand in the belfry".to_string();
    }
    let (mid, my) = ((church::TOWER_X0 + church::TOWER_X1) * 0.5, s.d - church::TOWER_DEEP * 0.5);
    let in_from = church::TOWER_T + BODY + 6.0;
    let front = any(&belfry, mid - 20.0, mid + 20.0, s.d - in_from, s.d);
    let west = any(&belfry, church::TOWER_X0, church::TOWER_X0 + in_from, my - 24.0, my + 24.0);
    let east = any(&belfry, church::TOWER_X1 - in_from, church::TOWER_X1, my - 24.0, my + 24.0);
    if !(front && west && east) {
        return format!("the belfry's arches cannot all be got to: front {}, sides {} {}", front, west, east);
    }
    // off the deck one comes to the ladder again from behind the rail, to climb down
    for k in 0..2 {
        let walked = if k == 0 { &loft } else { &belfry };
        if !any(walked, at(k).0 - 12.0, at(k).0 + 12.0, at(k).1 + 33.5, at(k).1 + m[k].over + 13.0) {
            return format!("ladder {} cannot be taken hold of from above", k);
        }
    }
    String::new()
}

pub fn layouts(seed: &Seed) -> bool {
    let mut cache = Cache::new();
    let ctx = Ctx::new(seed, &mut cache, 0, 0);
    let (mut lots, mut bad) = (0, 0);
    for w in [520.0, 660.0, 800.0] {
        for d in [480.0, 500.0, 528.0, 544.0, 560.0, 620.0] {
            lots += 1;
            let wrong = lot(seed, &ctx, w, d);
            if !wrong.is_empty() {
                bad += 1;
                println!("  church on {} by {}: {}", w, d, wrong);
            }
        }
    }
    println!("church laid out on {} lots: {} wrong", lots, bad);
    bad == 0
}
