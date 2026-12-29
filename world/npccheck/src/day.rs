// day - what an NPC does when nobody is after it (worldlib::survive_npcday): it takes what lies about and what is in houses, searches the dead, boards up a
// house, eats, drinks and dresses wounds; and what it leaves, when it dies, is there for the player and for others.

use fang::host::{Input, KEY_E};
use survival::bag::Stack;
use survival::foe;
use survival::item::{self, ItemId};
use survival::npc::{Level, Nature, Role};
use survival::npcio::{Controls, Hand, View, BODY, HOUSE, NOWHERE, OPENING, POST, THING};
use survival::structure::{self, BAR, PLANKS};
use worldgen::civic;
use worldlib::fingerprint::PARTS;
use worldlib::game::Game;
use worldlib::housewalk::HouseWalk;
use worldlib::survive::Survival;
use worldlib::survive_loot::BodyRef;
use worldlib::survive_npceyes::in_order;
use worldlib::survive_npcs::{Driver, Newcomer, Spot};
use worldlib::town::HouseSpec;

use crate::{arena, step, survival, Tally, DT};

const STANDS: f32 = 0.0;
const PUT: f32 = 1.0; // to the first errand: the check puts it there, for the ways in here go straight
const WALKS: f32 = 2.0; // and on its own feet

fn errand(what: u8) -> bool {
    what == THING || what == BODY || what == OPENING
}

// The driver of these checks. state[0] 1: a bandage, 2: a meal, held; state[1]: how it goes to the first errand, where it holds `act`.
fn hands(v: &View, s: &mut Vec<f32>) -> Controls {
    let mut c = Controls::still();
    if s[0] == 1.0 {
        c.hand = Hand::Bandage;
    } else if s[0] == 2.0 {
        c.hand = Hand::Meal;
    }
    if s[1] != STANDS {
        let on = v.way.what != NOWHERE && errand(v.way.what) && v.places.iter().any(|p| p.what == v.way.what && p.id == v.way.id);
        if !on {
            for k in 0..v.places.len() {
                if errand(v.places[k].what) {
                    c.goal = k as u8;
                    break;
                }
            }
        } else if v.way.there {
            c.act = true;
        } else if s[1] == WALKS {
            c.turn = v.way.bearing.max(-0.3).min(0.3);
            c.walk(v.way.bearing, 1.0);
        }
    }
    c
}

// ---- the arena -------------------------------------------------------------------------------------------------------------------------------

fn spawn(g: &mut Game, role: Role, at: [f64; 3], indoors: bool) -> u32 {
    let s = g.survival.as_mut().unwrap();
    let id = s.npc_spawn(&g.world, Newcomer { role: role, nature: Nature::Friendly, level: Level::Regular, band: 0, number: 0, at: at, indoors: indoors, yaw: 0.0, kit: false });
    let i = s.npcs.at(id).unwrap();
    s.npcs.list[i].driver = Driver::Own(hands, vec![STANDS, STANDS]);
    id
}

fn index(s: &Survival, id: u32) -> usize {
    s.npcs.at(id).unwrap()
}

fn set(g: &mut Game, id: u32, hand: f32, goes: f32) {
    let s = survival(g);
    let i = index(s, id);
    s.npcs.list[i].driver = Driver::Own(hands, vec![hand, goes]);
}

fn give(g: &mut Game, id: u32, what: ItemId, count: u16) -> u16 {
    let s = survival(g);
    let i = index(s, id);
    s.npcs.list[i].bag.add(what, count)
}

fn has(g: &mut Game, id: u32, what: ItemId) -> u32 {
    let s = survival(g);
    let i = index(s, id);
    s.npcs.list[i].bag.count(what)
}

// Steps; one who is PUT stands at once at the errand it goes to.
fn drive(g: &mut Game, id: u32, frames: u32) {
    for _ in 0..frames {
        step(g);
        let s = survival(g);
        let i = match s.npcs.at(id) {
            Some(i) => i,
            None => continue,
        };
        let n = &mut s.npcs.list[i];
        let put = match &n.driver {
            Driver::Own(_, state) => state[1] == PUT,
            _ => false,
        };
        if let Some(spot) = n.going.goal {
            if put && errand(spot.what) && !n.going.there && !n.day.busy() {
                n.feet.x = spot.at[0].to_bits();
                n.feet.y = spot.at[1].to_bits();
                n.feet.z = spot.at[2].to_bits();
                n.before = n.feet;
            }
        }
    }
}

fn spots(g: &mut Game, id: u32) -> Vec<Spot> {
    let s = survival(g);
    let i = index(s, id);
    s.npcs.list[i].eyes.spots.clone()
}

// Everybody and everything of the check before goes.
fn clear(g: &mut Game) {
    let s = survival(g);
    s.npcs.list.clear();
    s.loot.ground.clear();
    s.loot.bodies.clear();
}

fn start() -> Game {
    let mut g = arena(0.0, 0.0);
    for _ in 0..40 {
        step(&mut g);
    }
    clear(&mut g);
    g
}

// A piece of open ground near the player: nothing within 40 units of the points 200 to each side of it, and a clear line between.
fn open_ground(g: &mut Game) -> [f64; 3] {
    let (px, py) = (g.ch.x, g.ch.y);
    let mut scratch = Vec::new();
    for ring in 3..40 {
        for k in 0..24 {
            let a = k as f32 * 0.2618;
            let (x, y) = (px + 60.0 * ring as f64 * fang::math::cos(a) as f64, py + 60.0 * ring as f64 * fang::math::sin(a) as f64);
            let z = g.world.footing(x, y);
            let mut good = true;
            for dx in [-200.0, -100.0, 0.0, 100.0, 200.0] {
                let (mut ax, mut ay) = (x + dx, y);
                let az = g.world.footing(ax, ay);
                good = good && !g.world.collide_circle(&mut ax, &mut ay, 40.0, az, &mut scratch) && g.world.water_over(ax, ay) <= 0.0 && (az - z).abs() < 6.0 && !g.world.indoors(ax, ay, az + 30.0);
            }
            if good && g.world.sight_blocked([x - 200.0, y, z + 40.0], [x + 200.0, y, z + 40.0], &mut scratch).is_none() {
                return [x, y, z];
            }
        }
    }
    println!("FAIL  no open ground");
    std::process::exit(3);
}

// The open dwellings round the player, the nearest first, their things laid out.
fn dwellings(g: &mut Game) -> Vec<HouseSpec> {
    let (px, py) = (g.ch.x, g.ch.y);
    let s = g.survival.as_ref().unwrap();
    let mut out: Vec<(f64, HouseSpec)> = Vec::new();
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            if civic::homes(h.spec.civic) && s.things_in(&h.spec).is_some() {
                out.push(((h.cx - px) * (h.cx - px) + (h.cy - py) * (h.cy - py), h.spec));
            }
        }
    }
    in_order(out.iter().map(|a| -a.0).collect()).iter().map(|&k| out[k].1).collect()
}

fn house<'a>(g: &'a Game, spec: &HouseSpec) -> &'a HouseWalk {
    for slot in g.world.slots.iter() {
        for h in slot.open.iter() {
            if h.spec.lcx == spec.lcx && h.spec.lcy == spec.lcy {
                return h;
            }
        }
    }
    println!("FAIL  the house is gone");
    std::process::exit(3);
}

// A place to stand in a house, on its ground floor.
fn within(g: &Game, spec: &HouseSpec) -> Option<[f64; 3]> {
    let h = house(g, spec);
    let z = h.floor_z(0);
    for u in [0.5, 0.35, 0.65, 0.22, 0.78] {
        for v in [0.5, 0.35, 0.65, 0.22, 0.78] {
            let (x, y) = worldlib::housewalk::to_world(spec, h.a0 + (h.a1 - h.a0) * u, h.f0 + (h.f1 - h.f0) * v);
            let (mut px, mut py) = (x, y);
            if h.indoors(x, y, z + 5.0) && !g.world.push_houses(&mut px, &mut py, 12.5, z) {
                return Some([x, y, z]);
            }
        }
    }
    None
}

fn lay(g: &mut Game, at: [f64; 3], what: ItemId, count: u16) {
    let _ = survival(g).loot.lay(at[0], at[1], at[2], Stack { item: what, count: count }, Vec::new());
}

fn lies(g: &mut Game, what: ItemId) -> u32 {
    let mut n = 0;
    for q in survival(g).loot.ground.iter() {
        if q.stack.item == what {
            n += q.stack.count as u32;
        }
    }
    n
}

// (item, how many), sorted: two lists of the same things are equal.
fn counted(list: &[Stack]) -> Vec<(u8, u32)> {
    let mut out: Vec<(u8, u32)> = Vec::new();
    for s in list {
        match out.iter().position(|q| q.0 == s.item) {
            Some(k) => out[k].1 += s.count as u32,
            None => out.push((s.item, s.count as u32)),
        }
    }
    out.sort();
    out
}

// ---- the checks ------------------------------------------------------------------------------------------------------------------------------

fn things(t: &mut Tally, g: &mut Game) {
    clear(g);
    let p = open_ground(g);
    let id = spawn(g, Role::Scavenger, p, false);
    let at = |k: f64| [p[0] + 100.0, p[1] + 12.0 * k, p[2]];
    lay(g, at(0.0), item::PISTOL, 1);
    lay(g, at(1.0), item::AMMO_9, 15);
    lay(g, at(-1.0), item::KNIFE, 1);
    lay(g, at(-3.0), item::SCRAP, 3);
    lay(g, at(2.0), item::WOOD, 5);
    lay(g, at(-2.0), item::CLOTH, 2);
    drive(g, id, 40);
    let first = spots(g, id);
    drive(g, id, 90);
    let again = spots(g, id);
    // (the houses' things are still being laid out, so more houses may join; what was offered stays as it was)
    let same = first.len() > 1 && first.iter().all(|a| again.iter().any(|b| *a == *b));
    t.line(same && first.iter().filter(|s| s.what == THING).count() == 2, "with nothing it is offered the pistol and the knife alone, and the same from one look to the next");
    set(g, id, STANDS, WALKS);
    drive(g, id, 240);
    let w = item::def(item::PISTOL).weapon;
    let s = survival(g);
    let loaded = s.npcs.list[index(s, id)].hands.loaded[w as usize];
    t.line(has(g, id, item::PISTOL) == 1 && has(g, id, item::AMMO_9) == 15 && loaded > 0, "it walks there and takes the pistol, which has rounds in it, and then the rounds");
    t.line(lies(g, item::PISTOL) == 0 && lies(g, item::AMMO_9) == 0, "and they no longer lie there");
    t.line(has(g, id, item::KNIFE) == 1, "and the knife, for when it is empty");
    t.line(lies(g, item::SCRAP) == 3 && lies(g, item::WOOD) == 5 && lies(g, item::CLOTH) == 2 && has(g, id, item::WOOD) == 0, "what it has no use for it leaves");
    // a pack with room for more, with all that was in the old one
    clear(g);
    let id = spawn(g, Role::Scavenger, p, false);
    let _ = give(g, id, item::WOOD, 7);
    lay(g, [p[0] + 40.0, p[1], p[2]], item::HIKING_PACK, 1);
    set(g, id, STANDS, WALKS);
    drive(g, id, 120);
    t.line(has(g, id, item::HIKING_PACK) == 1 && has(g, id, item::WOOD) == 7 && lies(g, item::DAYPACK) == 1, "a bigger pack it changes for its own, and keeps what was in that");
}

fn indoors(t: &mut Tally, g: &mut Game) {
    clear(g);
    // a house with food behind a front, and a place to stand in it
    let mut found = None;
    for spec in dwellings(g) {
        let food = survival(g).things_in(&spec).unwrap().iter().find(|q| q.inside && item::def(q.stack.item).food > 0.0).copied();
        if let (Some(f), Some(at)) = (food, within(g, &spec)) {
            found = Some((spec, f, at));
            break;
        }
    }
    let (spec, food, at) = match found {
        Some(f) => f,
        None => return t.line(false, "a house with food in a cupboard"),
    };
    let (hx, hy) = (spec.lcx.floor() as i64, spec.lcy.floor() as i64);
    for q in survival(g).loot.shelves.houses.iter_mut() {
        if q.hx == hx && q.hy == hy {
            q.things.retain(|k| k.id == food.id);
        }
    }
    let id = spawn(g, Role::Scavenger, at, true);
    let what = food.stack.item;
    {
        let s = survival(g);
        let i = index(s, id);
        s.npcs.list[i].needs.food = 20.0;
    }
    let shut = !survival(g).loot.shelves.is_open(hx, hy, food.piece);
    set(g, id, STANDS, PUT);
    drive(g, id, 120);
    let there = survival(g).things_in(&spec).unwrap().iter().any(|k| k.id == food.id);
    let gone = survival(g).loot.shelves.gone.iter().any(|q| q.hx == hx && q.hy == hy && q.id == food.id);
    t.line(shut && survival(g).loot.shelves.is_open(hx, hy, food.piece), "hungry in a house, it opens the cupboard");
    t.line(has(g, id, what) >= 1 && !there && gone, "and takes the food, which is gone from the shelves for the player");
    let inside = |s: &Spot| house(g, &spec).indoors(s.at[0], s.at[1], s.at[2] + 5.0);
    let again = {
        let s = g.survival.as_ref().unwrap();
        s.npcs.list[index(s, id)].eyes.spots.iter().any(|s| s.what == HOUSE && inside(s))
    };
    t.line(!again, "with nothing left that it wants, it has looked through the house");
    let before = {
        let s = survival(g);
        s.npcs.list[index(s, id)].needs.food
    };
    set(g, id, 2.0, STANDS);
    drive(g, id, 90);
    let after = {
        let s = survival(g);
        s.npcs.list[index(s, id)].needs.food
    };
    t.line(after > before + 5.0 && has(g, id, what) == 0, &format!("it eats it: food {} to {}", before.round(), after.round()));
}

fn body(g: &mut Game, id: u32) -> (f64, f64, f64, u8) {
    let s = survival(g);
    let n = &s.npcs.list[index(s, id)];
    (n.needs.food, n.needs.water, n.needs.health, n.needs.bleeding)
}

fn meals(t: &mut Tally, g: &mut Game) {
    clear(g);
    let p = open_ground(g);
    let id = spawn(g, Role::Scavenger, p, false);
    let _ = give(g, id, item::BEANS, 1);
    let _ = give(g, id, item::WATER, 1);
    let _ = give(g, id, item::BANDAGE, 1);
    {
        let s = survival(g);
        let i = index(s, id);
        let n = &mut s.npcs.list[i];
        n.needs.food = 30.0;
        n.needs.water = 30.0;
        n.needs.health = 60.0;
        n.needs.bleed();
    }
    set(g, id, 2.0, STANDS);
    drive(g, id, 60);
    let half = body(g, id);
    drive(g, id, 90);
    let (food, water, _, _) = body(g, id);
    t.line(has(g, id, item::WATER) == 0 && has(g, id, item::BEANS) == 0 && food > 60.0 && water > 60.0, &format!("it drinks and eats, the more needed first: food {} water {}", food.round(), water.round()));
    t.line(half.1 > 60.0 && half.0 < 30.0, "one thing at a time, and each takes a while");
    set(g, id, 1.0, STANDS);
    drive(g, id, 75);
    let (_, _, health, bleeding) = body(g, id);
    t.line(health > 60.0 && bleeding == 0 && has(g, id, item::BANDAGE) == 0, &format!("it bandages the wound: health {}", health.round()));
    let _ = give(g, id, item::BANDAGE, 1);
    {
        let s = survival(g);
        let i = index(s, id);
        s.npcs.list[i].needs.health = 60.0;
    }
    drive(g, id, 20);
    let busy = {
        let s = survival(g);
        s.npcs.list[index(s, id)].day.busy()
    };
    survival(g).npc_hurt(id, 2.0, 0, [p[0] + 50.0, p[1], p[2]]);
    drive(g, id, 1);
    set(g, id, STANDS, STANDS);
    drive(g, id, 90);
    t.line(busy && has(g, id, item::BANDAGE) == 1, "a blow stops it, and the bandage is still there");
}

// One with a pistol, rounds and bandages, dead at `at`: its number and what should be on it.
fn dead(g: &mut Game, at: [f64; 3]) -> (u32, Vec<(u8, u32)>) {
    let id = spawn(g, Role::Fighter, at, false);
    let _ = give(g, id, item::PISTOL, 1);
    let _ = give(g, id, item::AMMO_9, 10);
    let _ = give(g, id, item::BANDAGE, 2);
    let carried = {
        let s = survival(g);
        let i = index(s, id);
        let n = &mut s.npcs.list[i];
        n.hands.loaded[item::def(item::PISTOL).weapon as usize] = 7;
        let mut all: Vec<Stack> = n.bag.list.iter().map(|e| Stack { item: e.item, count: e.count }).collect();
        all.push(Stack { item: item::AMMO_9, count: 7 });
        counted(&all)
    };
    survival(g).npc_hurt(id, 1000.0, 0, [at[0] + 50.0, at[1], at[2]]);
    (id, carried)
}

fn tick(g: &mut Game, keys: u64) {
    survival(g).foes.list.clear();
    let mut i = Input::idle(DT);
    i.keys = keys;
    g.update(&i);
    g.update_horde(&i);
}

fn the_dead(t: &mut Tally, g: &mut Game) {
    clear(g);
    let p = open_ground(g);
    let (a, carried) = dead(g, p);
    let id = spawn(g, Role::Scavenger, [p[0] - 120.0, p[1], p[2]], false);
    set(g, id, STANDS, WALKS);
    drive(g, id, 300);
    t.line(has(g, id, item::PISTOL) == 1 && has(g, id, item::AMMO_9) == 17 && has(g, id, item::BANDAGE) == 2, "it searches a dead NPC and takes its gun, the rounds with those of the magazine, and the bandages");
    let left = {
        let s = survival(g);
        counted(&s.npcs.list[index(s, a)].day.left)
    };
    let rest: Vec<(u8, u32)> = carried.iter().filter(|q| q.0 != item::PISTOL && q.0 != item::AMMO_9 && q.0 != item::BANDAGE).copied().collect();
    t.line(left == rest && left.len() >= 3, "the rest stays on the body");
    t.line(!spots(g, id).iter().any(|s| s.what == BODY), "and it does not search it a second time");
    // the player
    clear(g);
    let (_, carried) = dead(g, p);
    let _ = g.teleport(p[0] + 8.0, p[1], 0.0);
    for _ in 0..10 {
        tick(g, 0);
    }
    tick(g, KEY_E);
    let searches = survival(g).loot.search.is_some() && survival(g).loot.container.is_none();
    for _ in 0..60 {
        tick(g, 0);
    }
    let found = survival(g).loot.container.as_ref().map(|c| (c.title, counted(&c.items)));
    t.line(searches && found == Some(("body", carried.clone())), "the player searches a dead NPC and finds what it carried, count for count");
    let other = spawn(g, Role::Scavenger, [p[0] - 100.0, p[1], p[2]], false);
    set(g, other, STANDS, WALKS);
    drive(g, other, 150);
    t.line(has(g, other, item::PISTOL) == 0 && survival(g).loot.container.is_some(), "what the player has open, nobody takes from");
    survival(g).close_container();
    drive(g, other, 200);
    let after = survival(g).loot.container.is_none();
    t.line(after && has(g, other, item::PISTOL) == 1, "and takes from once it is shut");
    let _ = g.teleport(p[0] + 8.0, p[1], 0.0);
    for _ in 0..10 {
        tick(g, 0);
    }
    tick(g, KEY_E);
    let open = survival(g).loot.container.as_ref().map(|c| counted(&c.items));
    t.line(open.map_or(false, |o| o.len() > 0 && !o.iter().any(|q| q.0 == item::PISTOL)), "a searched body opens again, without what was taken");
    survival(g).close_container();
    // zombies' bodies: what an NPC takes, the player does not find
    clear(g);
    let _ = g.teleport(0.0, 0.0, 0.0);
    const BODIES: u32 = 5; // (so few that it has a use for all their rounds)
    for k in 0..BODIES {
        survival(g).loot.bodies.push(BodyRef { id: 7000 + k, kind: foe::POLICE, x: p[0] + 100.0, y: p[1] + 90.0 * k as f64 - 360.0, z: p[2] });
    }
    let id = spawn(g, Role::Scavenger, p, false);
    let _ = give(g, id, item::PISTOL, 1);
    set(g, id, STANDS, PUT);
    drive(g, id, 900);
    let got = has(g, id, item::AMMO_9);
    let mut finds = 0;
    let mut rounds = 0;
    for k in 0..BODIES {
        let b = survival(g).loot.bodies[k as usize];
        let _ = g.teleport(b.x + 8.0, b.y, 0.0);
        for _ in 0..3 {
            tick(g, 0);
        }
        tick(g, KEY_E);
        for _ in 0..60 {
            tick(g, 0);
        }
        if let Some(c) = &survival(g).loot.container {
            finds += 1;
            rounds += c.items.iter().filter(|s| s.item == item::AMMO_9).count();
        }
        survival(g).close_container();
    }
    t.line(got > 0 && finds == BODIES && rounds == 0, &format!("of a zombie's body it takes the rounds ({}), and the player searches it and finds the rest", got));
}

fn stages(g: &mut Game, spec: &HouseSpec) -> (u32, u32, u32) {
    let (mut pieces, mut stages, mut bars) = (0, 0, 0);
    for f in g.world.doors.forts.iter() {
        if f.lot_x == spec.lcx && f.lot_y == spec.lcy {
            pieces += 1;
            stages += f.stage as u32;
            bars += if f.kind == BAR { 1 } else { 0 };
        }
    }
    (pieces, stages, bars)
}

fn builder(t: &mut Tally, g: &mut Game) {
    clear(g);
    // (down the road stands a house with two outer doors)
    let _ = g.teleport(0.0, 3000.0, 0.0);
    for _ in 0..80 {
        step(g);
    }
    clear(g);
    // a house with three windows on the ground floor or more, and two outer doors if there is one
    let mut found = None;
    for spec in dwellings(g) {
        let h = house(g, &spec);
        let windows = h.cuts.iter().filter(|c| c.floor == 0 && c.side >= 0 && !c.door).count();
        let doors = h.cuts.iter().filter(|c| c.floor == 0 && c.side >= 0 && c.door).count();
        if windows >= 3 && (found.is_none() || doors >= 2) {
            if let Some(at) = within(g, &spec) {
                found = Some((spec, at, doors));
                if doors >= 2 {
                    break;
                }
            }
        }
    }
    let (spec, at, doors) = match found {
        Some(f) => f,
        None => return t.line(false, "a house to board up"),
    };
    for q in survival(g).loot.shelves.houses.iter_mut() {
        q.things.clear();
    }
    let id = spawn(g, Role::Builder, at, true);
    let mut wood = give(g, id, item::WOOD, 12) as u32;
    let mut nails = give(g, id, item::NAILS, 24) as u32;
    let none = g.world.doors.forts.len();
    set(g, id, STANDS, PUT);
    let mut quiet = 0;
    let mut frames = 0;
    let mut heard = 0;
    while quiet < 60 && frames < 3000 {
        drive(g, id, 1);
        frames += 1;
        // (more as it runs short)
        if has(g, id, item::WOOD) < 4 {
            wood += give(g, id, item::WOOD, 8) as u32;
            nails += give(g, id, item::NAILS, 16) as u32;
        }
        heard += survival(g).events.iter().filter(|e| e.kind == worldlib::survive::EventKind::CraftTick).count();
        let s = survival(g);
        let n = &s.npcs.list[index(s, id)];
        quiet = if !n.day.busy() && !n.eyes.spots.iter().any(|s| s.what == OPENING) { quiet + 1 } else { 0 };
    }
    let (pieces, put, bars) = stages(g, &spec);
    let h = house(g, &spec);
    let open = h.cuts.iter().filter(|c| c.floor == 0 && c.side >= 0 && !c.door && !h.window_gone(c) && !g.world.boarded(&spec, c)).count();
    t.line(quiet >= 60 && open == 0 && g.world.doors.forts.len() > none, &format!("a builder boards up every ground floor window: {} pieces, {} stages in {} s", pieces, put, frames / 30));
    let used = (wood - has(g, id, item::WOOD), nails - has(g, id, item::NAILS));
    let cost = |kind: u8| structure::stage(kind, 0).parts[0].count;
    t.line(cost(PLANKS) == 1 && cost(BAR) == 1 && used == (put, 2 * put) && heard as u32 >= put * 2, &format!("wood {} and nails {} are gone as the rules say, and the hammer was heard", used.0, used.1));
    t.line(doors >= 2 && bars as usize == doors - 1, &format!("it bars its outer doors but one: {} of {}", bars, doors));
    let post = spots(g, id).iter().any(|s| s.what == POST && house(g, &spec).indoors(s.at[0], s.at[1], s.at[2] + 5.0));
    t.line(post, "then it watches from inside");
}

fn day(t: &mut Tally) -> [u64; PARTS] {
    let mut g = start();
    things(t, &mut g);
    meals(t, &mut g);
    the_dead(t, &mut g);
    indoors(t, &mut g);
    builder(t, &mut g);
    g.fingerprint()
}

pub fn run(t: &mut Tally) {
    let first = day(t);
    println!("... and again");
    let mut second = Tally { failures: 0 };
    let again = day(&mut second);
    t.line(first == again && second.failures == 0, "the same day twice ends in the same numbers");
}
