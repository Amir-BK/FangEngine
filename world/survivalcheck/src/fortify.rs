// Making a house fast (survival::structure, worldlib's survive_fortify.rs): what the pieces cost and bear; planning one costs nothing and
// taking the plan back gives all back; feeding, hammering with the key held, breaking off, taking down; that whatever is pressed nothing
// is lost or made; what the pieces stop; zombies that break through; a beam behind a door; the player's axe; and all of it kept in the
// text of a base, with what was crafted to stand in the world.

use fang::batch::Batch;
use fang::host::{KEY_B, KEY_E, KEY_RESTART, KEY_T};
use survival::bag::Stack;
use survival::foe;
use survival::item::{self, ItemId};
use survival::mode::{Mode, ARCADE, HARDCORE};
use survival::needs::Needs;
use survival::senses::Mind;
use survival::structure::{self, BAR, MAX_PARTS, PATCH, PLANKS, PLATE};
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{to_world, Cut};
use worldlib::survive::{Action, EventKind};
use worldlib::survive_craft::CraftProp;
use worldlib::survive_fortify::{Fort, NEXT};
use worldlib::survive_foes::wall_radius;
use worldlib::survive_sill::TAKES;
use worldlib::town::HouseSpec;

use crate::breaking::{knock_out, spots, Spot};
use crate::harness::{frame, input, seen, survival, survival_mut, Check};

const USED: [ItemId; 4] = [item::WOOD, item::NAILS, item::SCRAP, item::TAPE];

fn start(mode: Mode) -> Game {
    let mut g = Game::with_options(6, true, true, false);
    g.mode = mode;
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    g
}

fn calm(g: &mut Game, keys: u64, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).needs = Needs::new();
        frame(g, &input(keys, 0));
    }
}

// The same with nobody about.
fn alone(g: &mut Game, keys: u64, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        calm(g, keys, 1);
    }
}

fn press(g: &mut Game, key: u64) {
    calm(g, key, 1);
    calm(g, 0, 2);
}

// An opening, and where to stand before it: inside the house, or outside.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    spec: HouseSpec,
    cut: Cut,
    pub(crate) z: f64,
    pub(crate) inside: (f64, f64, f32),
    pub(crate) outside: (f64, f64, f32),
}

fn place_of(spec: &HouseSpec, q: &Cut, z: f64) -> Place {
    let low_out = q.side == 0 || q.side == 2;
    let u = (q.lo + q.hi) * 0.5;
    let at = |v: f64| if q.along_i { to_world(spec, u, v) } else { to_world(spec, v, u) };
    let (low, high) = (at(q.t0 - 26.0), at(q.t1 + 26.0));
    let (a, b) = if low_out { (high, low) } else { (low, high) };
    let turn = |p: (f64, f64), to: (f64, f64)| fang::math::atan2(-(to.0 - p.0) as f32, -(to.1 - p.1) as f32);
    Place { spec: *spec, cut: *q, z: z, inside: (a.0, a.1, turn(a, b)), outside: (b.0, b.1, turn(b, a)) }
}

pub(crate) fn openings(g: &Game, door: bool, most: usize) -> Vec<Place> {
    let mut out = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            for q in h.cuts.iter() {
                if h.spec.civic == 0 && q.door == door && q.side >= 0 && q.floor == 0 && out.len() < most {
                    out.push(place_of(&h.spec, q, h.floor_z(0)));
                }
            }
        }
    }
    out
}

fn stand(g: &mut Game, at: (f64, f64, f32), z: f64) {
    g.ch.place(at.0, at.1, at.2);
    g.ch.z = z;
    g.boom = worldlib::character::Boom::new(at.2);
    survival_mut(g).foes.list.clear();
    alone(g, 0, 6);
}

fn give(g: &mut Game, wood: u16, nails: u16, scrap: u16, tape: u16) -> bool {
    let s = survival_mut(g);
    s.bag.clear();
    s.loot.ground.clear();
    s.bag.add(item::DAYPACK, 1);
    s.bag.add(item::WOOD, wood) == wood && s.bag.add(item::NAILS, nails) == nails && s.bag.add(item::SCRAP, scrap) == scrap && s.bag.add(item::TAPE, tape) == tape
}

// So many of a thing there are in the bag, on the ground, brought to pieces, and in those that stand.
fn count(g: &Game, id: ItemId) -> u32 {
    let s = survival(g);
    let mut n = s.bag.count(id);
    for t in s.loot.ground.iter() {
        n += if t.stack.item == id { t.stack.count as u32 } else { 0 };
        n += t.cargo.iter().filter(|e| e.item == id).map(|e| e.count as u32).sum::<u32>();
    }
    for f in g.world.doors.forts.iter() {
        for k in 0..MAX_PARTS {
            if f.planned && f.next().parts[k].item == id {
                n += f.filled[k] as u32;
            }
            for j in 0..f.stage {
                let p = structure::stage(f.kind, j).parts[k];
                n += if p.item == id { p.count as u32 } else { 0 };
            }
        }
    }
    n
}

fn counts(g: &Game) -> [u32; 4] {
    [count(g, USED[0]), count(g, USED[1]), count(g, USED[2]), count(g, USED[3])]
}

fn only(g: &Game) -> Option<Fort> {
    if g.world.doors.forts.len() == 1 { Some(g.world.doors.forts[0]) } else { None }
}

fn stage(g: &Game) -> u8 {
    only(g).map(|f| f.stage).unwrap_or(0)
}

fn at_house(g: &Game, s: &HouseSpec) -> Option<(usize, usize)> {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let q = g.world.slots[i].open[k].spec;
            if g.world.slots[i].live && q.lcx == s.lcx && q.lcy == s.lcy {
                return Some((i, k));
            }
        }
    }
    None
}

fn door_at(g: &Game, p: &Place) -> Option<DoorAt> {
    let (i, k) = at_house(g, &p.spec)?;
    let h = &g.world.slots[i].open[k];
    h.doors.iter().position(|d| h.cuts[d.cut].lo == p.cut.lo && h.cuts[d.cut].t0 == p.cut.t0 && h.cuts[d.cut].floor == p.cut.floor && h.cuts[d.cut].along_i == p.cut.along_i).map(|n| DoorAt { slot: i, house: k, n: n })
}

// A piece as it would stand there, put straight into the book.
fn set(g: &mut Game, p: &Place, kind: u8, stages: u8) {
    let low = !(p.cut.side == 0 || p.cut.side == 2);
    let u = (p.cut.lo + p.cut.hi) * 0.5;
    let v = if low { p.cut.t0 } else { p.cut.t1 };
    let at = if p.cut.along_i { to_world(&p.spec, u, v) } else { to_world(&p.spec, v, u) };
    let hp = structure::strength(kind, stages);
    g.world.add_fort(Fort { id: 0, lot_x: p.spec.lcx, lot_y: p.spec.lcy, kind: kind, cut: p.cut, low: low, stage: stages, hp: hp, whole: hp, planned: false, filled: [0; MAX_PARTS], progress: 0.0, on: kind == BAR, x: at.0, y: at.1, z: (p.cut.z0 + p.cut.z1) * 0.5 });
}

// All the windows of its house but itself shut for good, and its outer doors, if `doors`: what is tried is this opening.
fn close(g: &mut Game, p: &Place, doors: bool) {
    let (i, k) = match at_house(g, &p.spec) {
        Some(v) => v,
        None => return,
    };
    let floor = g.world.slots[i].open[k].floor_z(0);
    for n in 0..g.world.slots[i].open[k].cuts.len() {
        let q = g.world.slots[i].open[k].cuts[n];
        if !q.door && q.side >= 0 && q.floor == 0 && !(q.lo == p.cut.lo && q.side == p.cut.side) {
            set(g, &place_of(&p.spec, &q, floor), PLATE, 1);
            if let Some(f) = g.world.doors.forts.last_mut() {
                f.hp = 1.0e6;
            }
        }
    }
    for n in 0..g.world.slots[i].open[k].doors.len() {
        let h = &g.world.slots[i].open[k];
        let outer = h.cuts[h.doors[n].cut].side >= 0;
        if doors {
            g.world.set_door(DoorAt { slot: i, house: k, n: n }, !outer);
            if outer {
                g.world.slots[i].open[k].doors[n].hp = 1.0e6;
            }
        }
    }
}

// A line through the opening, inside to outside, `up` of its height: is it stopped?
fn shut(g: &Game, p: &Place, up: f64) -> bool {
    let z = p.cut.z0 + (p.cut.z1 - p.cut.z0) * up;
    let mut scratch = Vec::new();
    g.world.sight_blocked([p.inside.0, p.inside.1, z], [p.outside.0, p.outside.1, z], &mut scratch).is_some()
}

fn rules(c: &mut Check) {
    let mut good = true;
    for k in 0..structure::KINDS {
        let mut last = 0.0;
        for n in 0..structure::stages(k) {
            let s = structure::stage(k, n);
            good = good && s.hp > 0.0 && s.seconds > 0.0 && s.noise > 0.0 && s.parts.iter().any(|p| p.count > 0);
            good = good && s.parts.iter().all(|p| p.count == 0 || USED.contains(&p.item));
            let bears = structure::strength(k, n + 1);
            good = good && bears == last + s.hp && structure::standing(k, bears) == n + 1 && structure::standing(k, last + 0.01) == n + 1;
            good = good && structure::whole_enough(k, n + 1, bears) && !structure::whole_enough(k, n + 1, last + 0.01);
            last = bears;
        }
        good = good && structure::find(structure::key(k)) == Some(k) && structure::standing(k, 0.0) == 0;
    }
    c.line(good, "every stage costs something there is, takes time, is heard and adds to what the piece bears");
    let mut seen = [false; 4];
    for n in 0..4 {
        seen[structure::plank_at(n) as usize] = true;
    }
    c.line(seen == [true; 4] && !structure::blocks_sight(PLANKS, 1) && structure::blocks_sight(PLANKS, 4) && structure::blocks_sight(PLATE, 1), "four planks shut a window, each a quarter of it, and so does a plate");
}

fn windows(c: &mut Check) -> Option<Place> {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    let list = openings(&g, false, 40);
    let (mut asked, mut free, mut boards, mut kept, mut stopped, mut stays, mut back) = (0, 0, 0, 0, 0, 0, 0);
    let mut one = None;
    let mut heard = 0;
    for p in list.iter() {
        g.world.doors.forts.clear();
        stand(&mut g, p.inside, p.z);
        if !give(&mut g, 4, 8, 1, 1) {
            c.line(false, "the materials go into a daypack");
            return None;
        }
        calm(&mut g, 0, 2);
        if survival(&g).leap_at.is_none() || survival(&g).fort.spot.is_none() {
            continue; // (furniture before it)
        }
        if survival(&g).door.is_some() || survival(&g).use_prompt().is_some() {
            continue; // (E is for that there)
        }
        asked += 1;
        let before = counts(&g);
        let open = !shut(&g, p, 0.5);
        press(&mut g, KEY_T);
        let first = only(&g).map(|f| f.kind == PLANKS && f.planned && !f.counts()).unwrap_or(false);
        press(&mut g, KEY_T);
        let second = only(&g).map(|f| f.kind == PLATE && f.planned && !f.counts()).unwrap_or(false);
        press(&mut g, KEY_T);
        free += (first && second && g.world.doors.forts.is_empty() && counts(&g) == before && survival(&g).bag.count(item::WOOD) == 4) as i32;
        press(&mut g, KEY_T);
        // E held: all four go up, one after the other
        let mut done = 0;
        let mut ticks = 0;
        for _k in 0..420 {
            calm(&mut g, KEY_E, 1);
            done += seen(&g, EventKind::CraftDone);
            ticks += seen(&g, EventKind::CraftTick);
        }
        boards += (done == 4 && stage(&g) == 4 && survival(&g).leap.is_none()) as i32;
        heard += (ticks >= 8) as i32;
        kept += (counts(&g) == before && survival(&g).bag.count(item::WOOD) == 0 && survival(&g).bag.count(item::NAILS) == 0) as i32;
        calm(&mut g, 0, 2);
        stopped += (open && shut(&g, p, 0.1) && shut(&g, p, 0.4) && shut(&g, p, 0.6) && shut(&g, p, 0.9)) as i32;
        stays += survival(&g).leap_at.is_none() as i32;
        // and down again
        calm(&mut g, KEY_E, 260);
        calm(&mut g, 0, 2);
        back += (g.world.doors.forts.is_empty() && counts(&g) == before && survival(&g).bag.count(item::WOOD) == 4 && !shut(&g, p, 0.5) && survival(&g).leap.is_none()) as i32;
        one = one.or(Some(*p));
    }
    if let Some(p) = &one {
        println!("      the first of them: stand at {:.0} {:.0}, facing {:.2}", p.inside.0, p.inside.1, p.inside.2);
    }
    println!("      {} windows of {}: planned and dropped {}, boarded {}, heard {}, nothing lost {}, shut {}, no way out {}, taken down {}", asked, list.len(), free, boards, heard, kept, stopped, stays, back);
    c.line(asked >= 5 && free == asked, "T before a window plans planks, then a plate, then nothing, and costs nothing");
    c.line(boards == asked && kept == asked && heard == asked, "E held nails up four planks, for four wood and eight nails, and is heard");
    c.line(stopped == asked && stays == asked, "a boarded window stops sight, and nobody climbs out of it");
    c.line(back == asked, "E held again takes them down, and all of it is back in the bag");
    one
}

// Feeding, breaking off, taking a plan back.
fn feeding(c: &mut Check, p: &Place) {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    stand(&mut g, p.inside, p.z);
    give(&mut g, 0, 1, 1, 0);
    survival_mut(&mut g).drop_stack(Stack { item: item::NAILS, count: 5 }, p.inside.0, p.inside.1, p.z);
    calm(&mut g, 0, 2);
    let before = counts(&g);
    survival_mut(&mut g).fort.ask(PLATE);
    calm(&mut g, 0, 2);
    press(&mut g, KEY_E);
    let f = only(&g);
    let part = f.map(|f| f.fed() && !f.ready() && f.stage == 0).unwrap_or(false);
    let lying: u32 = survival(&g).loot.ground.iter().filter(|t| t.stack.item == item::NAILS).map(|t| t.stack.count as u32).sum();
    c.line(part && counts(&g) == before && lying == 4 && survival(&g).bag.count(item::NAILS) == 0, "what is at hand is brought from the bag first, then from the floor, and no more than it takes");
    survival_mut(&mut g).loot.ground.clear();
    survival_mut(&mut g).bag.add(item::TAPE, 1);
    calm(&mut g, 0, 2);
    let before = counts(&g);
    calm(&mut g, KEY_E, 70);
    let half = only(&g).map(|f| f.progress).unwrap_or(0.0);
    calm(&mut g, 0, 30);
    let rest = only(&g).map(|f| f.progress).unwrap_or(0.0);
    c.line(half > 0.9 && half < 1.4 && rest == half && counts(&g) == before && stage(&g) == 0, "the key let go, the work stops where it was");
    // a full bag: it falls to the floor
    {
        let s = survival_mut(&mut g);
        while s.bag.add(item::BEANS, 1) > 0 {}
        while s.bag.add(item::BANDAGE, 1) > 0 {}
        while s.bag.add(item::NAILS, 1) > 0 {}
        while s.bag.add(item::TAPE, 1) > 0 {}
    }
    let before = counts(&g);
    press(&mut g, KEY_T);
    c.line(g.world.doors.forts.is_empty() && counts(&g) == before && survival(&g).loot.ground.len() > 0, "a plan that was fed gives all of it back when it is dropped, onto the floor if the bag is full");
    // somebody else's blow breaks it off: hurt while at it
    give(&mut g, 0, 2, 1, 1);
    survival_mut(&mut g).fort.ask(PLATE);
    calm(&mut g, 0, 2);
    survival_mut(&mut g).foes.spawn(foe::WALKER, p.inside.0 + 14.0, p.inside.1, p.z, 0.0, Mind::Chase, false);
    let mut hurt = 0;
    for _k in 0..200 {
        calm(&mut g, KEY_E, 1);
        hurt += seen(&g, EventKind::Hurt);
        if hurt > 0 {
            break;
        }
    }
    c.line(hurt > 0 && survival(&g).fort.work.is_none() && stage(&g) == 0, "a blow breaks it off");
    // the materials that lie before it are drawn, and the plan
    let mut solid = Batch::new();
    let mut ghost = Batch::new();
    g.world.draw_forts(p.inside.0, p.inside.1, g.ox, g.oy, &mut solid);
    g.world.draw_fort_plans(g.ox, g.oy, &mut ghost);
    c.line(solid.triangle_count() > 0 && ghost.triangle_count() > 0, "the plan is drawn, and what was brought to it");
}

// All kinds of keys in any order: nothing is lost and nothing is made.
fn muddle(c: &mut Check, places: &Vec<Place>) {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    let mut seed = 77u32;
    let mut next = |n: u32| -> u32 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 12) % n
    };
    give(&mut g, 5, 14, 3, 2);
    let before = counts(&g);
    let mut wrong = 0;
    let (mut most, mut done, mut refunds) = (0, 0, 0);
    for _round in 0..260 {
        if next(6) == 0 {
            let p = places[next(places.len() as u32) as usize];
            let at = if next(4) == 0 { p.outside } else { p.inside };
            stand(&mut g, at, p.z);
        }
        let hold = [2, 8, 60, 130][next(4) as usize];
        match next(9) {
            0 | 1 => press(&mut g, KEY_T),
            2 | 3 | 4 => calm(&mut g, KEY_E, hold),
            5 => calm(&mut g, KEY_B, hold),
            6 => {
                let kind = next(4) as u8;
                survival_mut(&mut g).fort.ask(kind);
                calm(&mut g, 0, 1);
            }
            7 => {
                let what = USED[next(4) as usize];
                let cell = survival(&g).bag.find(what);
                if let Some(cell) = cell {
                    survival_mut(&mut g).act(Action::Drop(cell));
                }
                calm(&mut g, 0, 1);
            }
            _ => {
                let n = g.world.doors.forts.len() as u32;
                if n > 0 {
                    let id = g.world.doors.forts[next(n) as usize].id;
                    let s = g.survival.as_mut().unwrap();
                    let _ = s.fort_cancel(&mut g.world, id);
                }
                calm(&mut g, 0, 1);
            }
        }
        survival_mut(&mut g).leap = None;
        calm(&mut g, 0, 2);
        refunds += seen(&g, EventKind::CraftRefund);
        done = done.max(g.world.doors.forts.iter().map(|f| f.stage as usize).sum::<usize>());
        most = most.max(g.world.doors.forts.len());
        wrong += (counts(&g) != before) as i32;
    }
    println!("      260 things done at {} openings: up to {} pieces, {} stages; {:?} of {:?}, {} given back at the end of a step", places.len(), most, done, counts(&g), before, refunds);
    c.line(wrong == 0 && most >= 3 && done >= 3, "whatever is pressed, nothing is lost and nothing comes from nowhere");
}

// A hole that one can walk through, at one of the plain stretches of wall that the check of breaking has: its lower piece.
fn hole_at(g: &mut Game, s: &Spot) -> Option<Place> {
    let first = g.world.doors.holes.len();
    knock_out(g, s, 0.0, 10.0);
    knock_out(g, s, 0.0, 40.0);
    calm(g, 0, 2);
    let cut = g.world.doors.holes.get(first)?.cut;
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let spec = g.world.slots[i].open[k].spec;
            if spec.lcx != s.lot.0 || spec.lcy != s.lot.1 {
                continue;
            }
            // (the doors would let a walker in, too)
            for n in 0..g.world.slots[i].open[k].doors.len() {
                let h = &g.world.slots[i].open[k];
                let front = h.cuts[h.doors[n].cut].side >= 0;
                g.world.set_door(DoorAt { slot: i, house: k, n: n }, !front);
                if front {
                    g.world.slots[i].open[k].doors[n].hp = 1.0e6;
                }
            }
            let mut p = place_of(&spec, &cut, s.floor);
            let yaw = |x: f64, y: f64| fang::math::atan2(-x as f32, -y as f32);
            p.inside = (s.x + s.fx * 32.0, s.y + s.fy * 32.0, yaw(-s.fx, -s.fy));
            p.outside = (s.x - s.fx * 32.0, s.y - s.fy * 32.0, yaw(s.fx, s.fy));
            return Some(p);
        }
    }
    None
}

// Until a walker from outside is in the house, in seconds.
fn way_in(g: &mut Game, p: &Place, most: f64) -> (Option<f64>, u32) {
    let (di, do_) = ((p.inside.0 - p.outside.0) / 64.0, (p.inside.1 - p.outside.1) / 64.0);
    let stand_at = (p.inside.0 + di * 14.0, p.inside.1 + do_ * 14.0, p.inside.2);
    stand(g, stand_at, p.z);
    let (zx, zy) = (p.outside.0 - di * 14.0, p.outside.1 - do_ * 14.0);
    let z = g.world.footing(zx, zy);
    let id = survival_mut(g).foes.spawn(foe::WALKER, zx, zy, z, 0.0, Mind::Hunt, false);
    let mut blows = 0;
    for n in 0..(most * 60.0) as u32 {
        survival_mut(g).needs = Needs::new();
        survival_mut(g).foes.list.retain(|z| z.id == id);
        if let Some(z) = survival_mut(g).foes.list.first_mut() {
            z.hunt = 20.0;
        }
        frame(g, &input(0, 0));
        blows += seen(g, EventKind::Chop);
        let z = match survival(g).foes.list.first() {
            Some(z) => *z,
            None => return (None, blows),
        };
        // over the line of the wall?
        if (z.x - p.outside.0) * di + (z.y - p.outside.1) * do_ > 42.0 {
            return (Some((n as f64) / 60.0), blows);
        }
    }
    (None, blows)
}

fn patches(c: &mut Check) -> Option<(Place, Spot)> {
    let mut found = None;
    for n in 0..12 {
        if found.is_some() {
            break;
        }
        let mut g = start(HARDCORE);
        g.world.set_rich(true);
        calm(&mut g, 0, 300);
        let mut list = spots(&g);
        if n >= list.len() {
            break;
        }
        let spot = list.swap_remove(n);
        let hole = match hole_at(&mut g, &spot) {
            Some(h) => h,
            None => continue,
        };
        let open = way_in(&mut g, &hole, 20.0).0;
        close(&mut g, &hole, false);
        let shutters = g.world.doors.forts.len();
        stand(&mut g, hole.inside, hole.z);
        give(&mut g, 2, 6, 2, 0);
        calm(&mut g, 0, 2);
        let before = counts(&g);
        if open.is_none() || survival(&g).fort.spot.map(|o| o.kind) != Some(PATCH) || survival(&g).use_prompt().is_some() || survival(&g).door.is_some() {
            continue;
        }
        found = Some((hole, spot));
        for _n in 0..2 {
            press(&mut g, KEY_T);
            alone(&mut g, KEY_E, 190);
            alone(&mut g, 0, 2);
        }
        println!("      a hole: stand at {:.0} {:.0}, facing {:.2}", hole.inside.0, hole.inside.1, hole.inside.2);
        let patch = g.world.doors.forts.iter().filter(|f| f.kind == PATCH).map(|f| f.stage).max();
        c.line(patch == Some(3) && counts(&g) == before && survival(&g).bag.count(item::NAILS) == 0, "a hole in a wall takes nailers, planks and metal, for two wood, two scrap and six nails");
        c.line(g.world.doors.forts.iter().filter(|f| f.kind == PATCH).all(|f| shut(&g, &Place { cut: f.cut, ..hole }, 0.5)), "and stops sight then");
        // walked against, it holds
        alone(&mut g, fang::host::KEY_UP, 60);
        let far = (g.ch.x - hole.outside.0) * (hole.inside.0 - hole.outside.0) + (g.ch.y - hole.outside.1) * (hole.inside.1 - hole.outside.1);
        c.line(far > 64.0 * 26.0, "nobody walks through it");
        let (whole, blows) = way_in(&mut g, &hole, 200.0);
        println!("      a walker comes through the open hole in {:.1} s, through the patch in {:.1} s and {} blows", open.unwrap_or(0.0), whole.unwrap_or(-1.0), blows);
        c.line(whole.map(|t| t > open.unwrap_or(0.0) + 8.0).unwrap_or(false) && blows > 5, "a zombie has to break it down first, and does");
        let left: u32 = survival(&g).loot.ground.iter().filter(|t| USED.contains(&t.stack.item)).map(|t| t.stack.count as u32).sum();
        c.line(g.world.doors.forts.len() == shutters && left > 0 && left < 10, "then nothing of it stands, and some of it lies there");
        // who stands in it is not walled in
        while !g.world.doors.forts.is_empty() {
            g.world.drop_fort(0);
        }
        stand(&mut g, hole.inside, hole.z);
        give(&mut g, 1, 2, 0, 0);
        press(&mut g, KEY_T);
        let mid = ((hole.inside.0 + hole.outside.0) * 0.5, (hole.inside.1 + hole.outside.1) * 0.5);
        survival_mut(&mut g).foes.spawn(foe::WALKER, mid.0, mid.1, hole.z, 0.0, Mind::Idle, false);
        let mut in_it = 0;
        for _k in 0..120 {
            if let Some(z) = survival_mut(&mut g).foes.list.first_mut() {
                z.x = mid.0;
                z.y = mid.1;
                z.mind = Mind::Idle;
            }
            calm(&mut g, KEY_E, 1);
            in_it = in_it.max(stage(&g));
        }
        c.line(in_it == 0, "it is not closed while somebody stands in it");
    }
    c.line(found.is_some(), "a hole that a walker comes through was found");
    found
}

fn doors(c: &mut Check) -> Option<Place> {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    let mut doors = 0;
    let (mut asked, mut free, mut up, mut lift, mut again, mut held, mut down) = (0, 0, 0, 0, 0, 0, 0);
    let mut one = None;
    for (n, (x, y)) in crate::harness::STREETS.iter().enumerate() {
        if asked >= 3 {
            break;
        }
        if n > 0 {
            g.teleport(*x, *y, 0.0);
            calm(&mut g, 0, 200);
        }
        let list = openings(&g, true, 30);
        doors += list.len();
        for p in list.iter() {
            g.world.doors.forts.clear();
            stand(&mut g, p.inside, p.z);
            give(&mut g, 1, 2, 1, 0);
            calm(&mut g, 0, 2);
            let at = match door_at(&g, p) {
                Some(d) => d,
                None => continue,
            };
            g.world.set_door(at, false);
            calm(&mut g, 0, 40);
            if survival(&g).door.map(|u| u.at != at || u.open).unwrap_or(true) || survival(&g).fort.spot.map(|o| o.kind) != Some(BAR) {
                continue;
            }
            asked += 1;
            let before = counts(&g);
            press(&mut g, KEY_T);
            free += (only(&g).map(|f| f.kind == BAR && f.planned).unwrap_or(false) && counts(&g) == before) as i32;
            calm(&mut g, KEY_B, 130);
            calm(&mut g, 0, 2);
            up += (stage(&g) == 1 && g.world.beam_at(at).is_some() && counts(&g) == before) as i32;
            // E lifts it, E opens the door, E shuts it, B puts it back
            press(&mut g, KEY_E);
            let off = g.world.beam_at(at).is_none() && !g.world.slots[at.slot].open[at.house].doors[at.n].open;
            press(&mut g, KEY_E);
            lift += (off && g.world.slots[at.slot].open[at.house].doors[at.n].open) as i32;
            g.world.set_door(at, false);
            calm(&mut g, 0, 40);
            press(&mut g, KEY_B);
            again += (g.world.beam_at(at).is_some() && survival(&g).barring.is_none()) as i32;
            // from outside it stays shut
            stand(&mut g, p.outside, p.z);
            press(&mut g, KEY_E);
            held += (g.world.beam_at(at).is_some() && !g.world.slots[at.slot].open[at.house].doors[at.n].open) as i32;
            stand(&mut g, p.inside, p.z);
            calm(&mut g, KEY_B, 80);
            calm(&mut g, 0, 2);
            down += (g.world.doors.forts.is_empty() && counts(&g) == before) as i32;
            one = one.or(Some(*p));
        }
    }
    if let Some(p) = &one {
        println!("      the first of them: stand at {:.0} {:.0}, facing {:.2}", p.inside.0, p.inside.1, p.inside.2);
    }
    println!("      {} doors of {}: planned {}, barred {}, lifted {}, put back {}, held from outside {}, taken down {}", asked, doors, free, up, lift, again, held, down);
    c.line(asked >= 3 && free == asked && up == asked, "behind a shut door T plans a beam, and B held puts it up");
    c.line(lift == asked && again == asked && held == asked, "E lifts it, B puts it back, and from outside the door stays shut");
    c.line(down == asked, "B held takes it down again, with all it cost");
    let p = one?;
    // metal on a beam that is nearly broken: both hold, and are kept
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    stand(&mut g, p.inside, p.z);
    give(&mut g, 0, 0, 1, 0);
    let at = door_at(&g, &p)?;
    g.world.set_door(at, false);
    calm(&mut g, 0, 40);
    set(&mut g, &p, BAR, 1);
    g.world.doors.forts[0].hp = 2.0;
    calm(&mut g, 0, 2);
    press(&mut g, KEY_T);
    calm(&mut g, KEY_B, 130);
    calm(&mut g, 0, 2);
    let both = only(&g).map(|f| f.stage == 2 && f.hp == structure::strength(BAR, 2)).unwrap_or(false);
    let mut h = start(HARDCORE);
    let took = h.take_kept(&g.kept());
    c.line(both && took == 1 && stage(&h) == 2, "metal on a nearly broken beam mends it, and both are there in the next session");
    // a walker outside, the player inside: it beats on the beam first
    let mut times = [0.0; 2];
    let mut whole = true;
    for n in 0..2 {
        let mut g = start(HARDCORE);
        calm(&mut g, 0, 60);
        let (dx, dy) = ((p.inside.0 - p.outside.0) / 64.0, (p.inside.1 - p.outside.1) / 64.0);
        stand(&mut g, (p.inside.0 + dx * 20.0, p.inside.1 + dy * 20.0, p.inside.2), p.z);
        let at = door_at(&g, &p)?;
        g.world.set_door(at, false);
        alone(&mut g, 0, 40);
        close(&mut g, &p, false);
        if n == 1 {
            set(&mut g, &p, BAR, 2);
        }
        let hp = g.world.door_hp(at);
        let z = g.world.footing(p.outside.0, p.outside.1);
        let id = survival_mut(&mut g).foes.spawn(foe::WALKER, p.outside.0, p.outside.1, z, 0.0, Mind::Hunt, false);
        let mut frames = 0;
        while g.world.door_hp(at) > 0.0 && frames < 200 * 60 {
            survival_mut(&mut g).foes.list.retain(|z| z.id == id);
            if let Some(z) = survival_mut(&mut g).foes.list.first_mut() {
                z.hunt = 20.0;
            }
            calm(&mut g, 0, 1);
            whole = whole && (g.world.beam_at(at).is_none() || g.world.door_hp(at) == hp);
            frames += 1;
        }
        times[n] = (frames as f64) / 60.0;
    }
    c.line(whole && times[0] > 3.0 && times[1] > times[0] + 20.0 && times[1] < 199.0, &format!("a walker breaks a door in {:.0} s, with a plated beam in {:.0} s, the beam first", times[0], times[1]));
    one
}

// Where a door was beaten down, B closes the doorway as T closes a hole: nailers, planks, metal.
fn doorway(c: &mut Check, p: &Place) {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    let at = match door_at(&g, p) {
        Some(at) => at,
        None => return c.line(false, "the door is there again"),
    };
    close(&mut g, p, true);
    let shutters = g.world.doors.forts.len();
    g.world.set_door(at, false);
    stand(&mut g, p.inside, p.z);
    give(&mut g, 2, 6, 2, 0);
    calm(&mut g, 0, 2);
    let shut_one = survival(&g).fort_doorway_prompt().is_none();
    g.world.hit_door(at, 1.0e9);
    calm(&mut g, 0, 2);
    let open = way_in(&mut g, p, 20.0).0;
    // with nothing at hand there is nothing for B to do
    stand(&mut g, p.inside, p.z);
    give(&mut g, 0, 0, 0, 0);
    calm(&mut g, 0, 2);
    let bare = survival(&g).fort_doorway_prompt().is_none();
    press(&mut g, KEY_B);
    let bare = bare && g.world.doors.forts.len() == shutters;
    give(&mut g, 2, 6, 2, 0);
    calm(&mut g, 0, 2);
    let before = counts(&g);
    let asked = survival(&g).fort_doorway_prompt();
    c.line(shut_one && bare && asked.as_deref() == Some("Hold B: board up the doorway") && survival(&g).fort.spot.map(|o| o.kind) == Some(PATCH), "where a door was beaten down B boards up the doorway, with boards and nails at hand");
    // the frame and the planks in one go, and the metal with the next
    alone(&mut g, KEY_B, 190);
    alone(&mut g, 0, 2);
    let piece = |g: &Game| g.world.doors.forts.iter().find(|f| f.kind == PATCH).map(|f| (f.stage, f.hp));
    let two = piece(&g).map(|f| f.0);
    let more = survival(&g).fort_doorway_prompt();
    alone(&mut g, KEY_B, 190);
    alone(&mut g, 0, 2);
    let three = piece(&g);
    let done = two == Some(2) && more.is_some() && three == Some((3, structure::strength(PATCH, 3))) && counts(&g) == before && survival(&g).fort_doorway_prompt().is_none();
    c.line(done && shut(&g, p, 0.5) && (g.world.door_bears_all(at) - structure::strength(PATCH, 3)).abs() < 1.0e-6, &format!("it holds nailers, planks and metal then, as many blows as a patch ({:?}), and stops sight", three));
    let mut h = start(HARDCORE);
    let took = h.take_kept(&g.kept());
    c.line(took > 0 && h.world.doors.forts.iter().any(|f| f.kind == PATCH && f.cut.door && f.stage == 3), "it is there in the next session");
    let (whole, blows) = way_in(&mut g, p, 200.0);
    println!("      a walker comes through the open doorway in {:.1} s, through the boards in it in {:.1} s and {} blows", open.unwrap_or(0.0), whole.unwrap_or(-1.0), blows);
    c.line(open.is_some() && whole.map_or(false, |t| t > open.unwrap_or(0.0) + 8.0) && blows > 5 && piece(&g).is_none(), "a zombie has to break that down first, and does");
}

// Somebody of that kind on one side of a window, the player on the other. The doors and the other windows are shut for good.
fn before_window(p: &Place, kind: foe::FoeKind, inside: bool, many: usize) -> Game {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    let (dx, dy) = ((p.inside.0 - p.outside.0) / 64.0, (p.inside.1 - p.outside.1) / 64.0);
    if inside {
        stand(&mut g, (p.outside.0 - dx * 40.0, p.outside.1 - dy * 40.0, p.outside.2), p.z - 18.0);
    } else {
        stand(&mut g, (p.inside.0 + dx * 14.0, p.inside.1 + dy * 14.0, p.inside.2), p.z);
    }
    close(&mut g, p, true);
    survival_mut(&mut g).foes.list.clear();
    for k in 0..many {
        let far = (k as f64) * 24.0;
        let (x, y) = if inside { (p.inside.0, p.inside.1) } else { (p.outside.0 - dx * far, p.outside.1 - dy * far) };
        let z = if inside { p.z } else { g.world.footing(x, y) };
        survival_mut(&mut g).foes.spawn(kind, x, y, z, 0.0, Mind::Hunt, false);
    }
    g
}

// One frame of it, with nobody else about. How many are in a window?
fn hunted(g: &mut Game, many: usize) -> usize {
    let s = survival_mut(g);
    s.needs = Needs::new();
    s.foes.list.truncate(many);
    for z in s.foes.list.iter_mut() {
        z.hunt = 20.0;
    }
    frame(g, &input(0, 0));
    survival(g).foes.list.iter().take(many).filter(|z| z.in_window()).count()
}

// How far the first of them is across the wall of the window: below 0 outside, over 0 inside.
fn across(g: &Game, p: &Place) -> f64 {
    let z = &survival(g).foes.list[0];
    let (dx, dy) = ((p.inside.0 - p.outside.0), (p.inside.1 - p.outside.1));
    let mid = ((p.inside.0 + p.outside.0) * 0.5, (p.inside.1 + p.outside.1) * 0.5);
    ((z.x - mid.0) * dx + (z.y - mid.1) * dy) / (dx * dx + dy * dy).sqrt()
}

// Seconds until the first of them is on the other side and on its feet, and how long it was in the window.
fn crossing(g: &mut Game, inside: bool, most: f64) -> (Option<f64>, f64) {
    let mut held = 0;
    for n in 0..(most * 60.0) as u32 {
        held += hunted(g, 1);
        let z = survival(g).foes.list[0];
        if g.world.indoors(z.x, z.y, z.z + 30.0) != inside && !z.in_window() {
            return (Some((n as f64) / 60.0), (held as f64) / 60.0);
        }
    }
    (None, (held as f64) / 60.0)
}

// Zombies climb through a window that is left as it is (survive_sill.rs), very slowly.
fn sills(c: &mut Check) {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    let list = openings(&g, false, 26);
    let mut scratch = Vec::new();
    let mut free: Vec<Place> = Vec::new();
    let r = wall_radius(foe::WALKER);
    for p in list.iter() {
        if let Some((i, k)) = at_house(&g, &p.spec) {
            let h = &g.world.slots[i].open[k];
            if g.world.sill_toll(h, &p.cut, false, r, &mut scratch).is_some() && g.world.sill_toll(h, &p.cut, true, r, &mut scratch).is_some() {
                free.push(*p);
            }
        }
    }
    let (mut came, mut slow, mut out, mut least, mut longest) = (0, 0, 0, 1.0e9f64, 0.0f64);
    for p in free.iter() {
        let mut g = before_window(p, foe::WALKER, false, 1);
        let (t, held) = crossing(&mut g, false, 40.0);
        came += t.is_some() as usize;
        slow += (held > TAKES - 0.1) as usize;
        least = least.min(t.unwrap_or(1.0e9));
        longest = longest.max(t.unwrap_or(0.0));
        let mut g = before_window(p, foe::WALKER, true, 1);
        let left = crossing(&mut g, true, 40.0).0.is_some();
        out += left as usize;
        if !left {
            let z = &survival(&g).foes.list[0];
            println!("      it did not leave by the window at {:.0} {:.0}: {:.0} across, {:.0} {:.0} off", p.inside.0, p.inside.1, across(&g, p), z.x - p.inside.0, z.y - p.inside.1);
            if let Some((i, k)) = at_house(&g, &p.spec) {
                for q in g.world.slots[i].open[k].pieces.iter() {
                    let (u, v) = worldlib::housewalk::to_local(&p.spec, p.inside.0, p.inside.1);
                    if q.a0 < u + 60.0 && q.a1 > u - 60.0 && q.f0 < v + 60.0 && q.f1 > v - 60.0 && q.z0 < p.z + 40.0 {
                        println!("        a piece from {:.0} {:.0} to {:.0} {:.0}, {:.0} high", q.a0 - u, q.f0 - v, q.a1 - u, q.f1 - v, q.z1 - p.z);
                    }
                }
            }
        }
    }
    println!("      {} windows of {} have room behind them: a walker came in through {}, in {:.1} to {:.1} s, and out through {}", free.len(), list.len(), came, least, longest, out);
    c.line(free.len() >= 5 && came == free.len() && slow == free.len(), "a zombie climbs in through a window left as it is, and it takes long");
    c.line(out == free.len(), "and out after who has left the house");
    let p = match free.first() {
        Some(p) => *p,
        None => return,
    };
    println!("      the first of them: stand at {:.0} {:.0}, facing {:.2}", p.inside.0, p.inside.1, p.inside.2);
    // one at a time
    let mut g = before_window(&p, foe::WALKER, false, 3);
    let mut most = 0;
    let mut first = 0;
    for _n in 0..1500 {
        most = most.max(hunted(&mut g, 3));
        first += seen(&g, EventKind::Climbs);
    }
    c.line(most == 1 && first >= 2, "one at a time: the others wait before it");
    // a feral is no quicker, a brute does not fit
    let mut g = before_window(&p, foe::FERAL, false, 1);
    let quick = crossing(&mut g, false, 40.0);
    let mut g = before_window(&p, foe::BRUTE, false, 1);
    let big = crossing(&mut g, false, 30.0);
    c.line(quick.0.is_some() && quick.1 > TAKES - 0.1 && big.0.is_none() && big.1 == 0.0, "a feral takes as long, and a brute does not fit");
    // pushed, it falls back where it came from; a blow only holds it up
    let mut g = before_window(&p, foe::WALKER, false, 1);
    let mut inside = false;
    for _n in 0..1200 {
        if hunted(&mut g, 1) == 1 && survival(&g).foes.list[0].sill.t > TAKES * 0.75 {
            inside = true;
            break;
        }
    }
    let at = survival(&g).foes.list[0].sill.t;
    let (px, py) = (g.ch.x, g.ch.y);
    if let Some(s) = g.survival.as_mut() {
        s.hurt_zombie(&g.world, 0, 0.1, false, px, py, 0.5, 10.0);
    }
    for _n in 0..20 {
        hunted(&mut g, 1);
    }
    let still = survival(&g).foes.list[0];
    c.line(inside && still.in_window() && still.sill.t == at, "one that is hit in the window reels and stays in it");
    if let Some(s) = g.survival.as_mut() {
        s.push_zombie(&g.world, 0, px, py, 10.0);
    }
    c.line(!survival(&g).foes.list[0].in_window() && across(&g, &p) < -8.0, "one that is shoved is outside again");
    // boards: before it, and while it pulls itself up
    let mut g = before_window(&p, foe::WALKER, false, 1);
    set(&mut g, &p, PLANKS, 4);
    let shutters = g.world.doors.forts.len();
    let mut open = 0.0;
    for _n in 0..12000 {
        if g.world.doors.forts.len() < shutters {
            break;
        }
        open += hunted(&mut g, 1) as f64;
    }
    let broke = g.world.doors.forts.len() == shutters - 1;
    let (t, held) = crossing(&mut g, false, 40.0);
    c.line(broke && open == 0.0 && t.is_some() && held > TAKES - 0.1, "boards have to be broken first, and then it still climbs");
    let mut g = before_window(&p, foe::WALKER, false, 1);
    for _n in 0..600 {
        if hunted(&mut g, 1) == 1 && survival(&g).foes.list[0].sill.t > 2.0 {
            break;
        }
    }
    set(&mut g, &p, PLANKS, 1);
    hunted(&mut g, 1);
    c.line(!survival(&g).foes.list[0].in_window() && across(&g, &p) < -8.0, "a board nailed up before it is in keeps it out");
}

// The axe of who made it, or of anybody.
fn axes(c: &mut Check, p: &Place) {
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    stand(&mut g, p.inside, p.z);
    give(&mut g, 0, 0, 0, 0);
    survival_mut(&mut g).bag.add(item::HATCHET, 1);
    let held = crate::harness::take_in_hand(survival_mut(&mut g), item::HATCHET);
    set(&mut g, p, PLANKS, 2);
    let glass = g.world.doors.holes.len();
    let (mut lost, mut blows) = (0, 0);
    for n in 0..1200 {
        survival_mut(&mut g).needs = Needs::new();
        frame(&mut g, &input(0, if n % 50 < 4 { 1 } else { 0 }));
        blows += seen(&g, EventKind::Chop);
        if g.world.doors.forts.is_empty() {
            lost = n;
            break;
        }
    }
    println!("      two planks: {} blows of a hatchet, {:.1} s", blows, (lost as f64) / 60.0);
    c.line(held && lost > 0 && blows >= 2 && g.world.doors.holes.len() == glass, "a hatchet breaks boards down, and the window behind them is whole");
    // the window broken with boards on it: they come down
    set(&mut g, p, PLANKS, 3);
    survival_mut(&mut g).loot.ground.clear();
    let i = g.world.doors.forts.len() - 1;
    let f = g.world.doors.forts[i];
    g.world.doors.push_hole(worldlib::breakwall::WallHole { lot_x: f.lot_x, lot_y: f.lot_y, cut: f.cut, left: 0.0 });
    let s = g.survival.as_mut().unwrap();
    s.forts_fall(&mut g.world);
    c.line(g.world.doors.forts.is_empty() && count(&g, item::WOOD) == 3 && count(&g, item::NAILS) == 6, "with the window gone its boards lie on the floor, all of them");
}

fn sorted(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    v.sort();
    v
}

fn lines(text: &str, what: &str) -> usize {
    text.lines().filter(|l| l.starts_with(what)).count()
}

// A beam behind the only door, and its man dead or the game closed: it is lifted, whole, and the door opens from outside.
fn lifted(c: &mut Check, door: &Place) {
    let mut good = Vec::new();
    for metal in [1, 2] {
        let mut g = start(HARDCORE);
        calm(&mut g, 0, 60);
        stand(&mut g, door.inside, door.z);
        if let Some(at) = door_at(&g, door) {
            g.world.set_door(at, false);
        }
        set(&mut g, door, BAR, metal);
        g.world.doors.forts[0].hp -= 1.5;
        let was = g.world.doors.forts[0];
        let text = g.kept();
        let mut h = start(HARDCORE);
        let _ = h.take_kept(&text);
        survival_mut(&mut g).dead = true;
        calm(&mut g, KEY_RESTART, 1);
        for g in [&mut g, &mut h] {
            alone(g, 0, 60);
            let now = only(g);
            let whole = now.map_or(false, |f| !f.on && f.stage == was.stage && f.hp == was.hp && f.whole == was.whole);
            stand(g, door.outside, door.z - 18.0);
            let words = survival(g).use_prompt().unwrap_or_default();
            press(g, KEY_E);
            alone(g, 0, 40);
            let open = door_at(g, door).map_or(false, |at| g.world.slots[at.slot].open[at.house].doors[at.n].open);
            good.push((was.on, whole, words == "Open door", open));
        }
    }
    let all = good.len() == 4 && good.iter().all(|t| t.0 && t.1 && t.2 && t.3);
    c.line(all, &format!("a beam is lifted, and as strong as it was, in the next life and when the game is begun again, and the door opens from outside ({:?})", good));
}

fn keeping(c: &mut Check, window: &Place, door: &Place, hole: &(Place, Spot)) {
    let mut g = start(HARDCORE);
    g.world.set_rich(true);
    calm(&mut g, 0, 300);
    let made = hole_at(&mut g, &hole.1);
    stand(&mut g, window.inside, window.z);
    give(&mut g, 1, 3, 0, 0);
    // a plan alone is nothing
    press(&mut g, KEY_T);
    g.world.doors.list.clear();
    c.line(g.world.doors.forts.len() == 1 && g.kept().is_empty(), "a plan to which nothing was brought is not kept");
    g.world.doors.forts.clear();
    set(&mut g, window, PLANKS, 3);
    set(&mut g, door, BAR, 1);
    g.world.doors.forts[0].hp -= 1.5;
    g.world.doors.forts[0].planned = true;
    g.world.doors.forts[0].filled = [1, 0, 0];
    g.world.doors.forts[1].on = false;
    if let Some(h) = &made {
        set(&mut g, h, PATCH, 2);
    }
    survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: survival::craft::PROP_WORKBENCH, x: window.inside.0 + 9000.0, y: window.inside.1, z: 3.0, yaw: 0.7, age: 42.5, hp: 9.0, on: false });
    let text = g.kept();
    c.line(made.is_some() && lines(&text, "fort ") == 3 && lines(&text, "prop ") == 1 && text.contains(" 30 9 0\n") && lines(&text, "wall ") >= 1 && text.starts_with("world ") && text.lines().next().unwrap_or("").ends_with(" hardcore"), "pieces, the hole under a patch and a workbench are in the text of a base");
    c.line(!g.world.is_kept(window.inside.0 + 9000.0, window.inside.1), "but what was crafted keeps nothing round it");
    let mut h = start(HARDCORE);
    h.world.set_rich(true);
    let took = h.take_kept(&text);
    c.line(took == 4 && sorted(&h.kept()) == sorted(&text), &format!("a new game takes the text, and keeps exactly the same ({} things)", took));
    stand(&mut h, window.inside, window.z);
    let boarded = shut(&h, window, 0.1);
    stand(&mut h, hole.0.inside, hole.0.z);
    calm(&mut h, 0, 120);
    let sound = at_house(&h, &hole.0.spec).map(|(i, k)| h.world.slots[i].open[k].boards.len() > 0).unwrap_or(false);
    c.line(boarded && sound && shut(&h, &hole.0, 0.5), "and the house stops what it stopped");
    // a new life in it
    for n in 0..2 {
        survival_mut(&mut h).dead = true;
        calm(&mut h, KEY_RESTART, 1);
        calm(&mut h, 0, 200);
        let after = h.kept();
        let of = |t: &str| -> Vec<String> { sorted(t).into_iter().filter(|l| l.starts_with("fort") || l.starts_with("wall") || l.starts_with("prop")).map(|l| if l.starts_with("prop") { l.split(' ').take(6).collect::<Vec<&str>>().join(" ") } else { l }).collect() };
        c.line(!survival(&h).dead && of(&after) == of(&text), &format!("new life {}: they are as they were", n + 1));
    }
    // another mode, and lines that make no sense
    let mut a = start(ARCADE);
    let before = a.fingerprint();
    c.line(a.take_kept(&text) == 0 && a.fingerprint() == before, "arcade does not take the base of hardcore");
    let good = text.lines().find(|l| l.starts_with("fort ")).unwrap_or("").to_string();
    let words: Vec<&str> = good.split(' ').collect();
    let mut bad = format!("world {}\n", h.mark());
    let mut tried = 0;
    for k in 1..words.len() {
        for odd in ["nan", "-7", "1e300", "", "x"] {
            // (a place may be anywhere: below 0 as well)
            if odd == "-7" && (k == 1 || k == 2 || (k >= 8 && k <= 13) || k >= 25 || k == 23) {
                continue;
            }
            let mut w = words.clone();
            w[k] = odd;
            bad.push_str(&w.join(" "));
            bad.push('\n');
            tried += 1;
        }
    }
    for l in ["fort", "fort 1 2 3", "prop 1", "prop 9 1 1 1 0 0 5 0", "prop 1 1 1 1 0 0 0 0", "plan 99 1 1 1 0 0 0 0 0", "plan 0 1 1 1 0 60000 0 0 0"] {
        bad.push_str(l);
        bad.push('\n');
    }
    let mut b = start(HARDCORE);
    let took = b.take_kept(&bad);
    c.line(took == 0 && b.world.doors.forts.is_empty(), &format!("{} lines that make no sense are passed over ({} taken)", tried + 7, took));
    // drawn
    let mut batch = Batch::new();
    g.world.draw_doors(window.inside.0, window.inside.1, g.ox, g.oy, &mut batch);
    let with = batch.triangle_count();
    g.world.doors.forts.clear();
    let mut batch = Batch::new();
    g.world.draw_doors(window.inside.0, window.inside.1, g.ox, g.oy, &mut batch);
    c.line(with > batch.triangle_count() + 100, "and all of it is drawn with the doors");
}

fn switch(c: &mut Check, p: &Place) {
    let mut off = start(HARDCORE.with_blueprint_build(Some(false)));
    calm(&mut off, 0, 60);
    stand(&mut off, p.inside, p.z);
    give(&mut off, 4, 8, 1, 1);
    press(&mut off, KEY_T);
    survival_mut(&mut off).fort.ask(NEXT);
    calm(&mut off, 0, 2);
    c.line(off.world.doors.forts.is_empty() && survival(&off).fort_hint().is_none(), "with the switch off nothing is planned");
    let mut a = start(ARCADE);
    calm(&mut a, 0, 60);
    stand(&mut a, p.inside, p.z);
    give(&mut a, 4, 8, 1, 1);
    press(&mut a, KEY_T);
    let cubes = survival(&a).building.on && a.world.doors.forts.is_empty();
    press(&mut a, KEY_T);
    survival_mut(&mut a).act(Action::FortPlan(PLANKS));
    calm(&mut a, 0, 2);
    c.line(cubes && only(&a).map(|f| f.kind == PLANKS).unwrap_or(false), "in arcade T is for the cubes, and the list beside the bag plans pieces");
}

pub fn run(c: &mut Check) {
    println!("fortify:");
    rules(c);
    let window = windows(c);
    let door = doors(c);
    let (window, door) = match (window, door) {
        (Some(w), Some(d)) => (w, d),
        _ => {
            c.line(false, "there is a window and a door to try");
            return;
        }
    };
    feeding(c, &window);
    doorway(c, &door);
    let mut g = start(HARDCORE);
    calm(&mut g, 0, 60);
    let mut places = openings(&g, false, 6);
    places.append(&mut openings(&g, true, 4));
    muddle(c, &places);
    let hole = patches(c);
    sills(c);
    axes(c, &window);
    if let Some(h) = &hole {
        keeping(c, &window, &door, h);
        lifted(c, &door);
    }
    switch(c, &window);
}
