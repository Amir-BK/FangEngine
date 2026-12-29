// Wrecks: furniture and doors give way to so many blows; what lay on or in a piece lies on the floor then, and nothing of it is lost or
// doubled; what is broken stays so while the house is unloaded, and is whole again in a new life.

use fang::host::{BUTTON_LEFT, KEY_UP};
use fang::math::{atan2, cos, sin};
use survival::bag::{self, Cell, HANDS};
use survival::breaking;
use survival::door;
use survival::item;
use survival::needs::Needs;
use survival::weapon;
use worldgen::furnish::{self, front_of, Piece, REMOVED};
use worldlib::breakwall::stuff_of;
use worldlib::character::Boom;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{find_plan, piece_at, piece_block, to_world};
use worldlib::obstacle::{Obstacle, KIND_CAR, KIND_ROCK};
use worldlib::survive::EventKind;
use worldlib::town::HouseSpec;
use worldlib::wreck::{made_of, PieceHit};

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

fn calm(g: &mut Game, keys: u64, buttons: u8, frames: u32, what: EventKind) -> u32 {
    let mut n = 0;
    for _k in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        frame(g, &input(keys, buttons));
        n += seen(g, what);
    }
    n
}

fn arm(g: &mut Game, id: Option<item::ItemId>) {
    let s = survival_mut(g);
    let _ = s.bag.lift(Cell::on(HANDS));
    if let Some(i) = id {
        let mut home = None;
        let _ = s.bag.hand_over(&[bag::loose(i, 1)], &mut home);
    }
    s.hand_from = None;
    s.fight.cooldown = 0.0;
    s.fight.coming = 0.0;
}

fn put(g: &mut Game, at: (f64, f64, f64), to: (f64, f64), tilt: f32) {
    let yaw = atan2(-(to.0 - at.0) as f32, -(to.1 - at.1) as f32);
    g.ch.place(at.0, at.1, yaw);
    g.ch.z = g.world.stand(at.0, at.1, at.2);
    g.boom = Boom::new(yaw);
    calm(g, 0, 0, 2, EventKind::Chop); // (a new boom begins level)
    g.boom.tilt += tilt;
    calm(g, 0, 0, 2, EventKind::Chop);
}

// Blows until something of this kind happens: how many; 0: not in `most`.
fn blows(g: &mut Game, most: u32, what: EventKind) -> u32 {
    let from = survival(g).fight.swings;
    calm(g, 0, 0, 70, what);
    while survival(g).fight.swings - from < most {
        if calm(g, 0, BUTTON_LEFT, 1, what) > 0 {
            return survival(g).fight.swings - from;
        }
    }
    if calm(g, 0, 0, 20, what) > 0 { survival(g).fight.swings - from } else { 0 }
}

// The open homes: slot, house, plan.
fn homes(g: &Game) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            if let (0, Some(p)) = (h.spec.civic, find_plan(&g.world.plans, &h.spec)) {
                if g.world.plans[p].ready() {
                    out.push((i, k, p));
                }
            }
        }
    }
    out
}

fn house_of(g: &Game, lot: (f64, f64)) -> Option<(usize, usize, usize)> {
    homes(g).into_iter().find(|m| g.world.plans[m.2].x == lot.0 && g.world.plans[m.2].y == lot.1)
}

fn hit_of(g: &Game, m: (usize, usize, usize), n: usize) -> PieceHit {
    PieceHit { t: 0.5, slot: m.0, house: m.1, plan: m.2, n: n, piece: g.world.plans[m.2].pieces[n] }
}

// How many things there are in the houses about and on the ground.
fn count(g: &Game) -> u32 {
    let l = &survival(g).loot;
    let mut n = 0;
    for h in l.shelves.houses.iter() {
        for t in h.things.iter() {
            n += t.stack.count as u32;
        }
    }
    for t in l.ground.iter() {
        n += t.stack.count as u32;
    }
    n
}

// What broken things leave themselves (wood, nails, cloth, scrap), of the ground.
fn left_of(g: &Game, from: usize) -> u32 {
    survival(g).loot.ground.iter().skip(from).map(|t| t.stack.count as u32).sum()
}

// By hand: one piece of each kind that has room before it.
fn by_hand(c: &mut Check, g: &mut Game) {
    let mut done: Vec<u8> = Vec::new();
    let mut right = 0;
    let mut told = String::new();
    let mut scratch = Vec::new();
    for m in homes(g) {
        let lot = (g.world.plans[m.2].x, g.world.plans[m.2].y);
        for n in 0..g.world.plans[m.2].pieces.len() {
            let m = match house_of(g, lot) {
                Some(m) => m,
                None => break,
            };
            let p = g.world.plans[m.2].pieces[n];
            let (named, stuff, size) = match made_of(p.kind) {
                Some(q) => q,
                None => continue,
            };
            if p.state == REMOVED || !p.blocks || p.floor != 0 || done.contains(&p.kind) || p.kind == furnish::CHAIR {
                continue;
            }
            let (spec, floor, feet) = {
                let h = &g.world.slots[m.0].open[m.1];
                let f = front_of(p.turn);
                let off = (if p.turn % 2 == 0 { p.hy } else { p.hx }) + 22.0;
                (h.spec, h.floor_z(0), to_world(&h.spec, h.a0 + p.x + f.0 * off, h.f0 + p.y + f.1 * off))
            };
            let (mut x, mut y) = feet;
            if g.world.collide_circle(&mut x, &mut y, 13.0, floor, &mut scratch) || !g.world.indoors(x, y, floor + 30.0) {
                continue;
            }
            let to = piece_at(&spec, &p);
            arm(g, Some(item::HATCHET));
            let want = (breaking::blows(weapon::HATCHET, stuff) * size - 1.0e-6).ceil() as u32;
            // a low piece is looked down at
            let mut got = 0;
            for tilt in [0.0f32, 0.25, 0.5, 0.75] {
                put(g, (feet.0, feet.1, floor), to, tilt);
                let before = g.world.doors.wrecks.len();
                calm(g, 0, 0, 70, EventKind::Breaks);
                let swings = survival(g).fight.swings;
                while survival(g).fight.swings == swings {
                    calm(g, 0, BUTTON_LEFT, 1, EventKind::Breaks);
                }
                calm(g, 0, 0, 50, EventKind::Breaks);
                let struck = g.world.doors.wrecks.len() > before && g.world.doors.wrecks.last().map(|w| w.kind == p.kind && w.x == p.x && w.y == p.y).unwrap_or(false);
                if struck {
                    got = if g.world.doors.wrecks.last().map(|w| w.left <= 0.0).unwrap_or(false) { 1 } else { 1 + blows(g, want + 3, EventKind::Breaks) };
                    break;
                }
            }
            calm(g, 0, 0, 2, EventKind::Breaks);
            if got == 0 {
                continue; // (something stands before it)
            }
            done.push(p.kind);
            let gone = house_of(g, lot).map(|m| g.world.plans[m.2].pieces[n].state == REMOVED).unwrap_or(false);
            let ok = got == want && gone && survival(g).breaking.named == named;
            right += if ok { 1 } else { 0 };
            told.push_str(&format!("{} {} of {}{}; ", named, got, want, if ok { "" } else { " WRONG" }));
        }
    }
    println!("      {}", told);
    c.line(done.len() >= 8 && right == done.len(), &format!("a hatchet breaks {} kinds of furniture in as many blows as the rules say: {}", done.len(), right));
}

// Everything in some homes: it all goes, and what lay about is all still there.
fn strip(c: &mut Check, g: &mut Game) {
    let list: Vec<(f64, f64)> = homes(g).iter().map(|m| (g.world.plans[m.2].x, g.world.plans[m.2].y)).collect();
    let mut pieces = 0;
    let mut stuck = 0;
    let mut solid = 0;
    let mut spilled = 0;
    let mut lost = 0;
    let mut slowest = 0.0f64;
    let mut looked = 0;
    for lot in list.iter().take(6) {
        let m = match house_of(g, *lot) {
            Some(m) => m,
            None => continue,
        };
        let (x, y) = {
            let h = &g.world.slots[m.0].open[m.1];
            to_world(&h.spec, h.spec.shift, h.f1 + 60.0)
        };
        g.teleport(x, y, 0.0);
        calm(g, 0, 0, 200, EventKind::Breaks);
        let m = match house_of(g, *lot) {
            Some(m) => m,
            None => continue,
        };
        looked += 1;
        let before = count(g);
        let ground = survival(g).loot.ground.len();
        for n in 0..g.world.plans[m.2].pieces.len() {
            let hit = hit_of(g, m, n);
            if hit.piece.state == REMOVED || made_of(hit.piece.kind).is_none() {
                continue;
            }
            pieces += 1;
            if g.world.hurt_piece(&hit, 1.0) > 0.0 {
                stuck += 1;
            }
            let spec = g.world.slots[m.0].open[m.1].spec;
            let floor = g.world.slots[m.0].open[m.1].floor_z(hit.piece.floor);
            let all: Vec<Piece> = g.world.plans[m.2].pieces.clone();
            survival_mut(g).spill(&spec, &all, n, floor);
        }
        spilled += survival(g).loot.ground.len() - ground;
        let t = std::time::Instant::now();
        calm(g, 0, 0, 1, EventKind::Breaks);
        slowest = slowest.max(t.elapsed().as_secs_f64() * 1000.0);
        calm(g, 0, 0, 5, EventKind::Breaks);
        let after = count(g);
        if after != before {
            lost += 1;
            println!("      {} things before, {} after", before, after);
        }
        if let Some(m) = house_of(g, *lot) {
            solid += g.world.slots[m.0].open[m.1].pieces.len();
            for n in 0..g.world.plans[m.2].pieces.len() {
                let p = g.world.plans[m.2].pieces[n];
                if p.state != REMOVED && made_of(p.kind).is_some() {
                    solid += 1;
                }
            }
        }
    }
    println!("      {} pieces of {} homes, {} stacks fell out of them; the slowest frame {:.1} ms", pieces, looked, spilled, slowest);
    c.line(pieces > 60 && stuck == 0 && solid == 0, &format!("homes can be emptied: {} pieces, {} would not break, {} still in the way", pieces, stuck, solid));
    c.line(spilled > 3 && lost == 0, &format!("what lay on and in them is on the floor, no more and no less ({} stacks)", spilled));
    c.line(slowest < 120.0, &format!("and no frame takes long over it: {:.1} ms", slowest));
    // away and back
    let at = match list.first() {
        Some(l) => *l,
        None => return,
    };
    let wrecks = g.world.doors.wrecks.len();
    g.teleport(at.0 + 14000.0, at.1, 0.0);
    calm(g, 0, 0, 120, EventKind::Breaks);
    g.teleport(at.0 + 80.0, at.1, 0.0);
    calm(g, 0, 0, 400, EventKind::Breaks);
    let bare = house_of(g, at).map(|m| g.world.plans[m.2].pieces.iter().filter(|p| p.state != REMOVED && made_of(p.kind).is_some()).count());
    c.line(bare == Some(0) && g.world.doors.wrecks.len() == wrecks, &format!("a home is as it was left when the player comes back ({:?} pieces stand)", bare));
}

// A shut door, from inside: by hatchet, by fist, and barred.
fn doors(c: &mut Check, g: &mut Game) {
    let mut scratch = Vec::new();
    let mut tried = 0;
    let mut right = 0;
    let mut through = 0;
    for m in homes(g) {
        if tried >= 4 {
            break;
        }
        for n in 0..g.world.slots[m.0].open[m.1].doors.len() {
            let (spec, cut, floor) = {
                let h = &g.world.slots[m.0].open[m.1];
                (h.spec, h.cuts[h.doors[n].cut], h.floor_z(0))
            };
            if cut.floor != 0 || cut.side >= 0 && !cut.front {
                continue;
            }
            let mid = (cut.lo + cut.hi) * 0.5;
            let across = (cut.t0 + cut.t1) * 0.5;
            let at = |v: f64| if cut.along_i { to_world(&spec, mid, v) } else { to_world(&spec, v, mid) };
            let (mut feet, mut to) = (at(across + 34.0), at(across - 34.0));
            let free = |g: &Game, p: (f64, f64), scratch: &mut Vec<_>| -> bool {
                let (mut x, mut y) = p;
                !g.world.collide_circle(&mut x, &mut y, 13.0, floor, scratch) && g.world.indoors(p.0, p.1, floor + 30.0)
            };
            if !free(g, feet, &mut scratch) {
                std::mem::swap(&mut feet, &mut to);
                if !free(g, feet, &mut scratch) {
                    continue;
                }
            }
            let d = DoorAt { slot: m.0, house: m.1, n: n };
            let how = tried % 4;
            // (the fourth is barred)
            let (id, w) = if how == 1 { (None, weapon::FISTS) } else if how == 2 { (Some(item::BAT), weapon::BAT) } else { (Some(item::HATCHET), weapon::HATCHET) };
            g.world.set_door(d, false);
            let mut want = breaking::blows(w, breaking::DOOR);
            if how == 3 {
                g.world.bar_door(d, door::BARS);
                want *= (door::HP + door::BARS) / door::HP;
            }
            let want = (want - 1.0e-6).ceil() as u32;
            arm(g, id);
            put(g, (feet.0, feet.1, floor), to, 0.0);
            let ground = survival(g).loot.ground.len();
            let got = blows(g, want + 4, EventKind::DoorBroken);
            let wood = survival(g).loot.ground.iter().skip(ground).any(|t| t.stack.item == item::WOOD);
            tried += 1;
            if got == want && wood && g.world.door_hp(d) <= 0.0 {
                right += 1;
            }
            println!("      a door{}: {} blows of {}, wood: {}", ["", " by fist", " by bat", " that is barred"][how], got, want, wood);
            put(g, (feet.0, feet.1, floor), to, 0.0);
            calm(g, KEY_UP, 0, 40, EventKind::DoorBroken);
            if (g.ch.x - feet.0) * (to.0 - feet.0) + (g.ch.y - feet.1) * (to.1 - feet.1) > 45.0 * 68.0 {
                through += 1;
            }
            break;
        }
    }
    c.line(tried >= 4 && right == tried, &format!("doors give way in as many blows as the rules say, and bars hold longer: {} of {}", right, tried));
    c.line(through == tried, &format!("and one walks through: {} of {}", through, tried));
}

fn new_life(c: &mut Check, g: &mut Game) {
    let plain = |g: &Game| -> bool { homes(g).iter().all(|m| g.world.plans[m.2].pieces.iter().all(|p| p.state != REMOVED)) };
    let m = match homes(g).first() {
        Some(m) => *m,
        None => return,
    };
    let lot = (g.world.plans[m.2].x, g.world.plans[m.2].y);
    let mut boxes = 0;
    for n in 0..g.world.plans[m.2].pieces.len() {
        let hit = hit_of(g, m, n);
        if hit.piece.blocks && made_of(hit.piece.kind).is_some() {
            boxes += 1;
        }
        let b = piece_block(&g.world.plans[m.2].spec, &hit.piece);
        if b.a1 > b.a0 {
            g.world.hurt_piece(&hit, 1.0);
        }
    }
    calm(g, 0, 0, 3, EventKind::Breaks);
    let broken = !plain(g);
    survival_mut(g).dead = true;
    frame(g, &input(fang::host::KEY_RESTART, 0));
    calm(g, 0, 0, 200, EventKind::Breaks);
    let back = house_of(g, lot).map(|m| g.world.slots[m.0].open[m.1].pieces.len() >= boxes).unwrap_or(true);
    c.line(broken && plain(g) && back && g.world.doors.wrecks.is_empty(), "a new life begins with all furniture whole");
}

// Rocks and parked cars: from beside them, by hatchet.
fn heavy(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    g.enable_cars();
    calm(&mut g, 0, 0, 300, EventKind::Breaks);
    let home = (g.ch.x, g.ch.y);
    for (kind, stuff, name) in [(KIND_CAR, breaking::CAR, "car"), (KIND_ROCK, breaking::STONE, "rock")] {
        let mut found = 0;
        let mut right = 0;
        let mut scratch = Vec::new();
        let mut far = 0;
        while found < 3 && far < 16 {
            let spot = beside(&g, kind, &mut scratch);
            let (o, x, y) = match spot {
                Some(s) => s,
                None => {
                    // (farther out)
                    far += 1;
                    let turn = far as f32 * 0.9;
                    let d = 3000.0 + 2500.0 * far as f64;
                    g.teleport(home.0 + cos(turn) as f64 * d, home.1 + sin(turn) as f64 * d, 0.0);
                    calm(&mut g, 0, 0, 250, EventKind::Breaks);
                    continue;
                }
            };
            found += 1;
            let size = stuff_of(&o).map(|s| s.1).unwrap_or(0.0);
            let want = (breaking::blows(weapon::HATCHET, stuff) * size - 1.0e-6).ceil() as u32;
            arm(&mut g, Some(item::HATCHET));
            put(&mut g, (x, y, 1.0e6), (o.x, o.y), 0.0);
            let ground = survival(&g).loot.ground.len();
            let got = blows(&mut g, want + 4, EventKind::Breaks);
            calm(&mut g, 0, 0, 90, EventKind::Breaks);
            let more = left_of(&g, ground);
            let gets: u32 = breaking::remains(stuff, size).iter().map(|r| r.1 as u32).sum();
            let mut about = Vec::new();
            g.world.obstacles_near(o.x, o.y, 5.0, &mut about);
            let gone = !about.iter().any(|q| q.kind == kind && q.x == o.x && q.y == o.y);
            let ok = got == want && gone && more == gets;
            right += if ok { 1 } else { 0 };
            println!("      a {}: {} blows of {}, gone {}, {} things left of {}", name, got, want, gone, more, gets);
            // and it is not there again when its chunk is made anew
            let (hx, hy) = (g.ch.x, g.ch.y);
            g.teleport(hx + 14000.0, hy, 0.0);
            calm(&mut g, 0, 0, 60, EventKind::Breaks);
            g.teleport(hx, hy, 0.0);
            calm(&mut g, 0, 0, 200, EventKind::Breaks);
            let mut about = Vec::new();
            g.world.obstacles_near(o.x, o.y, 5.0, &mut about);
            if about.iter().any(|q| q.kind == kind && (q.x - o.x).abs() < 0.01 && (q.y - o.y).abs() < 0.01) {
                right = 0;
                println!("      a {} is back", name);
            }
        }
        c.line(found == 3 && right == 3, &format!("a hatchet takes a {} apart in as many blows as the rules say, for good: {} of {}", name, right, found));
    }
}

// The nearest thing of this kind with room beside it.
fn beside(g: &Game, kind: u8, scratch: &mut Vec<Obstacle>) -> Option<(Obstacle, f64, f64)> {
    let mut best = None;
    let mut near = 1.0e18;
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].obs.len() {
            let o = g.world.slots[i].obs[k];
            let d = (o.x - g.ch.x) * (o.x - g.ch.x) + (o.y - g.ch.y) * (o.y - g.ch.y);
            if o.kind != kind || d >= near || !g.world.slots[i].live {
                continue;
            }
            for side in [1.0, -1.0] {
                let off = (if o.is_box() { o.hv } else { o.hu }) + 24.0;
                let (x, y) = (o.x - o.uy * off * side, o.y + o.ux * off * side);
                let z = g.world.footing(x, y);
                let (mut px, mut py) = (x, y);
                if z < g.world.water(x, y) + 1.0 || (z - g.world.footing(o.x, o.y)).abs() > 12.0 || g.world.collide_circle(&mut px, &mut py, 14.0, z, scratch) || g.world.indoors(x, y, z + 30.0) {
                    continue;
                }
                near = d;
                best = Some((o, x, y));
                break;
            }
        }
    }
    best
}

// The outer walls of public buildings of every kind that is found: a piece by hand, and then all of them.
fn public(c: &mut Check) {
    let mut g = new_game();
    g.world.set_rich(true);
    calm(&mut g, 0, 0, 100, EventKind::Breaks);
    let home = (g.ch.x, g.ch.y);
    let mut list: Vec<HouseSpec> = Vec::new();
    for n in 0..40 {
        for i in 0..g.world.slots.len() {
            for s in g.world.slots[i].lots.iter() {
                if g.world.slots[i].live && s.civic != 0 && !worldlib::sites::of_sites(s.civic) && worldlib::housewalk::may_open(s) && !list.iter().any(|q| q.civic == s.civic) {
                    list.push(*s);
                }
            }
        }
        let d = 6000.0 * (1 + n / 8) as f64;
        let turn = (n % 8) as f32 * 0.785;
        g.teleport(home.0 + cos(turn) as f64 * d, home.1 + sin(turn) as f64 * d, 0.0);
        calm(&mut g, 0, 0, 40, EventKind::Breaks);
    }
    let mut looked = 0;
    let mut by_hand = 0;
    let mut stuck = 0;
    let mut shut = 0;
    let mut slowest = 0.0f64;
    let mut wrong = 0;
    let mut hanging = 0;
    for s in list.iter() {
        let door = to_world(s, s.shift, s.front_b + 90.0);
        g.teleport(door.0, door.1, 0.0);
        calm(&mut g, 0, 0, 300, EventKind::Breaks);
        let at = |g: &Game| -> Option<(usize, usize)> {
            for i in 0..g.world.slots.len() {
                for k in 0..g.world.slots[i].open.len() {
                    let q = g.world.slots[i].open[k].spec;
                    if q.lcx == s.lcx && q.lcy == s.lcy {
                        return Some((i, k));
                    }
                }
            }
            None
        };
        let (i, k) = match at(&g) {
            Some(v) => v,
            None => {
                println!("      civic {} did not open", s.civic);
                continue;
            }
        };
        looked += 1;
        // a place along the outer walls, from outside
        let mut spot = None;
        let mut scratch = Vec::new();
        let h = &g.world.slots[i].open[k];
        let floor = h.floor_z(0);
        for n in 0..h.walls.len() {
            let w = h.walls[n];
            let (lo, hi, q0, q1) = if w.along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
            let out = if w.along_i { if q0 <= h.f0 + 0.01 { -1.0 } else if q1 >= h.f1 - 0.01 { 1.0 } else { 0.0 } } else if q0 <= h.a0 + 0.01 { -1.0 } else if q1 >= h.a1 - 0.01 { 1.0 } else { 0.0 };
            if out == 0.0 || w.floor != 0 || spot.is_some() {
                continue;
            }
            let mut u = lo + 20.0;
            while u < hi - 20.0 && spot.is_none() {
                let v = (q0 + q1) * 0.5;
                let p = |v: f64| if w.along_i { to_world(s, u, v) } else { to_world(s, v, u) };
                let (x, y) = p(v + out * 36.0);
                let (tx, ty) = p(v);
                let z = g.world.footing(x, y);
                let (mut px, mut py) = (x, y);
                if (z - floor).abs() < 30.0 && !g.world.collide_circle(&mut px, &mut py, 14.0, z, &mut scratch) {
                    if let Some(m) = g.world.wall_met([x, y, z + 42.0], [tx, ty, z + 42.0], true) {
                        // (and no window beside it, which the crosshair might be on)
                        let mut plain = true;
                        for du in [-45.0, -30.0, -15.0, 0.0, 15.0, 30.0, 45.0] {
                            let q = |v: f64| if w.along_i { to_world(s, u + du, v) } else { to_world(s, v, u + du) };
                            let (a, b) = (q(v + out * 36.0), q(v));
                            for up in [30.0, 42.0, 60.0] {
                                plain = plain && g.world.wall_met([a.0, a.1, z + up], [b.0, b.1, z + up], true).map(|h| h.stuff == m.stuff && h.slot == i && h.house == k).unwrap_or(false);
                            }
                        }
                        if plain && m.stuff != breaking::WINDOW {
                            spot = Some((x, y, tx, ty, m.stuff));
                        }
                    }
                }
                u += 15.0;
            }
        }
        let mut told = String::from("no room beside a wall");
        if let Some((x, y, tx, ty, stuff)) = spot {
            arm(&mut g, Some(item::HATCHET));
            put(&mut g, (x, y, 1.0e6), (tx, ty), 0.0);
            let want = breaking::blows(weapon::HATCHET, stuff) as u32;
            let got = blows(&mut g, want + 4, EventKind::Breaks);
            by_hand += 1;
            wrong += if got == want { 0 } else { 1 };
            told = format!("{} at blow {} of {}", breaking::name(stuff), got, want);
            if got != want {
                let h = g.world.doors.holes.last().map(|h| (h.cut.side, h.cut.lo, h.cut.hi, h.cut.z0, h.cut.z1, h.left));
                println!("      wrong: {} went, the last hole {:?}, by {:.0} {:.0} to {:.0} {:.0}, floor {:.0}, feet {:.0}, {} wrecks", survival(&g).breaking.named, h, x, y, tx, ty, floor, g.ch.z, g.world.doors.wrecks.len());
            }
        }
        // and all of them
        let mut pieces = 0;
        let runs = match at(&g) {
            Some((i, k)) => g.world.slots[i].open[k].walls.len(),
            None => 0,
        };
        let mut most = 0.0f64;
        for n in 0..runs {
            let (i, k) = match at(&g) {
                Some(v) => v,
                None => break,
            };
            let w = g.world.slots[i].open[k].walls[n];
            let z0 = g.world.slots[i].open[k].floor_z(w.floor);
            let (lo, hi, q0, q1) = if w.along_i { (w.b.a0, w.b.a1, w.b.f0, w.b.f1) } else { (w.b.f0, w.b.f1, w.b.a0, w.b.a1) };
            let mut u = lo + 3.0;
            while u < hi {
                for z in [z0 + 8.0, z0 + 45.0, z0 + 85.0] {
                    let p = |v: f64| if w.along_i { to_world(s, u, v) } else { to_world(s, v, u) };
                    let (a, b) = (p(q0 - 0.5), p(q1 + 0.5));
                    if let Some(m) = g.world.wall_met([a.0, a.1, z], [b.0, b.1, z], true) {
                        if m.slot == i && m.house == k {
                            if g.world.hurt_wall(&m, 1.0) <= 0.0 { pieces += 1 } else { stuck += 1 }
                        }
                    }
                }
                u += 19.0;
            }
            let t = std::time::Instant::now();
            calm(&mut g, 0, 0, 1, EventKind::Breaks);
            most = most.max(t.elapsed().as_secs_f64() * 1000.0);
            calm(&mut g, 0, 0, 1, EventKind::Breaks);
        }
        slowest = slowest.max(most);
        let holes = g.world.doors.holes.len();
        // nothing hangs before the holes any more: no triangle has its middle there
        if let Some((i, k)) = at(&g) {
            let slot = &g.world.slots[i];
            let h = &slot.open[k];
            let (ox, oy) = (slot.cx as f64 * 1000.0, slot.cy as f64 * 1000.0);
            for t in 0..slot.land.colors.len() {
                let mut m = [0.0f64; 3];
                let mut size = 0.0f64;
                let first = slot.land.positions[slot.land.indices[t * 3] as usize];
                for n in 0..3 {
                    let p = slot.land.positions[slot.land.indices[t * 3 + n] as usize];
                    // (what stands far out, as a balcony does, has its own hold)
                    let e = p - first;
                    size = size.max((e.x as f64 * s.fx + e.z as f64 * s.fy).abs() * 100.0);
                    m = [m[0] + p.x as f64 * 100.0 / 3.0, m[1] + p.z as f64 * 100.0 / 3.0, m[2] + p.y as f64 * 100.0 / 3.0];
                }
                let (a, f) = worldlib::housewalk::to_local(s, m[0] + ox, m[1] + oy);
                // (the frame of a doorway stays, as its posts do)
                let frame = |c: &worldlib::housewalk::Cut| -> bool {
                    let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                    c.door && u > c.lo - 6.0 && u < c.hi + 6.0 && v > c.t0 - 13.0 && v < c.t1 + 13.0 && m[2] < c.z1 + 6.0 && m[2] > c.z0
                };
                // (a churchyard's low wall stands on the ground)
                if s.civic == worldgen::civic::CHURCH && m[2] < s.base + 30.0 && f < s.front_b && (a - s.shift).abs() > s.w * 0.5 {
                    continue;
                }
                // (and a ladder is held by the roof)
                if size > 18.0 || h.cuts.iter().any(|c| frame(c)) || h.ladders.iter().any(|l| (l.a - a).abs() < 30.0 && (l.f - f).abs() < 30.0) {
                    continue;
                }
                for c in h.holes.iter() {
                    let (u, v) = if c.along_i { (a, f) } else { (f, a) };
                    let d = if c.side == 0 || c.side == 2 { c.t0 - v } else { v - c.t1 };
                    if c.side >= 0 && u > c.lo + 1.0 && u < c.hi - 1.0 && m[2] > c.z0 + 1.0 && m[2] < c.z1 - 1.0 && d > 0.5 && d < 12.0 {
                        if hanging < 12 {
                            println!("      hangs: civic {} a {:.1} f {:.1} h {:.1} side {} d {:.1}, wall {:.0} to {:.0}, floor {:.0}, colour {:?}", s.civic, a, f, m[2], c.side, d, h.a0, h.a1, floor, (slot.land.colors[t].r, slot.land.colors[t].g, slot.land.colors[t].b));
                        }
                        hanging += 1;
                        break;
                    }
                }
            }
        }
        // sight goes in at the side of it now
        let (a, b) = (to_world(s, s.shift + s.w * 0.5 + 30.0, s.front_b - s.d * 0.5 + 9.0), to_world(s, s.shift + s.w * 0.5 - 30.0, s.front_b - s.d * 0.5 + 9.0));
        if pieces < 12 || at(&g).is_none() {
            shut += 1;
        }
        let sees = g.world.wall_met([a.0, a.1, floor + 45.0], [b.0, b.1, floor + 45.0], true).is_none();
        println!("      civic {} at {:.0} {:.0}: {}; {} pieces in all, slowest frame {:.1} ms, open at the side: {}", s.civic, door.0, door.1, told, pieces, most, sees);
        if holes > 0 {
            g.world.mend_walls(); // (a world keeps only so many)
        }
    }
    c.line(looked >= 4 && by_hand >= 3 && wrong == 0, &format!("a hatchet breaks a piece out of {} public buildings of {} in as many blows as the rules say", by_hand - wrong, looked));
    c.line(shut == 0 && stuck == 0, &format!("and their walls can all be broken: {} would not, {} pieces stuck", shut, stuck));
    c.line(hanging == 0, &format!("nothing hangs before the holes: {} triangles", hanging));
    c.line(slowest < 150.0, &format!("no frame takes long over it: {:.1} ms", slowest));
}

pub fn run(c: &mut Check) {
    heavy(c);
    public(c);
    let mut all = true;
    for stuff in [breaking::JOINERY, breaking::CLOTH, breaking::APPLIANCE, breaking::POTTERY, breaking::TRINKET, breaking::DOOR] {
        all = all && breaking::blows(weapon::HATCHET, stuff) > 0.0 && breaking::blows(weapon::BAT, stuff) > 0.0;
    }
    c.line(all, "a hatchet and a bat break all of it in time");
    for part in 0..4 {
        let mut g = new_game();
        g.world.set_rich(true);
        calm(&mut g, 0, 0, 300, EventKind::Breaks);
        match part {
            0 => by_hand(c, &mut g),
            1 => doors(c, &mut g),
            2 => strip(c, &mut g),
            _ => new_life(c, &mut g),
        }
    }
}
