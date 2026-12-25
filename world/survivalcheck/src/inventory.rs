// The inventory of single player (docs/design/inventory.md), in a game: clothes put on and taken off with what is in them, the hands,
// the keys, and that nothing is made or lost by any of it.

use fang::host::{KEY_1, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9, KEY_E, KEY_I};
use fang::rng::Rng;
use survival::bag::{Bag, Cell, Entry, Stack, BACK, HANDS, HEAD, INSIDE, LEGS, LYING, SHOULDER, SIDE, TOP, VEST};
use survival::item::{self, ItemId, Kind};
use worldlib::game::Game;
use worldlib::people;
use worldlib::survive::{Action, EventKind, Survival};

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const KEYS: [u64; 9] = [KEY_1, KEY_1 << 1, KEY_1 << 2, KEY_1 << 3, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9];

// A game with nobody about and nothing lying, and one's things as `bag` says.
fn game(bag: Bag) -> Game {
    let mut g = new_game();
    frame(&mut g, &input(0, 0));
    let s = survival_mut(&mut g);
    s.foes.list.clear();
    s.loot.ground.clear();
    s.bag = bag;
    frame(&mut g, &input(0, 0));
    g
}

fn give(g: &mut Game, what: ItemId, n: u16) {
    survival_mut(g).bag.add(what, n);
}

fn act(g: &mut Game, a: Action) {
    survival_mut(g).act(a);
    frame(g, &input(0, 0));
}

fn tap(g: &mut Game, key: u64) {
    frame(g, &input(key, 0));
    frame(g, &input(0, 0));
}

// What is at a place on the body.
fn on(g: &Game, place: u8) -> Option<ItemId> {
    survival(g).bag.get(Cell::on(place)).map(|e| e.item)
}

fn place_of(g: &Game, what: ItemId) -> Option<u8> {
    survival(g).bag.find(what).map(|c| c.place)
}

fn count(g: &Game, what: ItemId) -> u32 {
    survival(g).bag.count(what)
}

// What is in the first thing of a kind that lies on the ground.
fn lying_holds(g: &Game, garment: ItemId, what: ItemId) -> u32 {
    let mut n = 0;
    for t in survival(g).loot.ground.iter() {
        if t.stack.item == garment {
            for e in t.cargo.iter() {
                if e.item == what {
                    n += e.count as u32;
                }
            }
            return n;
        }
    }
    n
}

// A garment with these things in it, as one that was filled and taken off gives it (the garment first).
fn filled(garment: ItemId, things: &[(ItemId, u16)]) -> Vec<Entry> {
    let mut b = Bag::empty();
    b.add(garment, 1);
    for t in things.iter() {
        b.add(t.0, t.1);
    }
    let at = b.find(garment).unwrap_or(Cell::on(HANDS));
    b.lift(at)
}

fn garments(c: &mut Check) {
    let g = new_game();
    let s = survival(&g);
    c.line(s.bag.list.len() == 2 && s.bag.get(Cell::on(TOP)).map(|e| e.item) == Some(item::TEE) && s.bag.get(Cell::on(LEGS)).map(|e| e.item) == Some(item::JEANS), "a life starts in a T-shirt and jeans, with nothing in them");

    // a jacket with things in it: dropped, picked up, worn again
    let mut g = game(Bag::new());
    give(&mut g, item::JACKET, 1);
    let in_hand = on(&g, HANDS) == Some(item::JACKET);
    act(&mut g, Action::Use(Cell::on(HANDS)));
    c.line(in_hand && on(&g, TOP) == Some(item::JACKET) && on(&g, HANDS) == Some(item::TEE), "a jacket is put on, and the T-shirt goes into the free hands");
    act(&mut g, Action::Drop(Cell::on(HANDS)));
    survival_mut(&mut g).loot.ground.clear();
    give(&mut g, item::BEANS, 1);
    give(&mut g, item::BANDAGE, 3);
    let inside = place_of(&g, item::BEANS) == Some(INSIDE + TOP) && place_of(&g, item::BANDAGE) == Some(INSIDE + TOP);
    act(&mut g, Action::Drop(Cell::on(TOP)));
    let gone = on(&g, TOP).is_none() && count(&g, item::BEANS) == 0 && lying_holds(&g, item::JACKET, item::BEANS) == 1 && lying_holds(&g, item::JACKET, item::BANDAGE) == 3;
    c.line(inside && gone, "dropped, the jacket takes its things with it");
    c.line(g.ch.outfit.top == people::TOP_NONE, "and the figure is seen without it, in its undershirt");
    tap(&mut g, KEY_E);
    let back = on(&g, TOP) == Some(item::JACKET) && count(&g, item::BEANS) == 1 && count(&g, item::BANDAGE) == 3 && survival(&g).loot.ground.is_empty();
    c.line(back && g.ch.outfit.top == people::TOP_JACKET, "E picks it up and puts it on, with all that is in it");

    // open where it lies
    act(&mut g, Action::Drop(Cell::on(TOP)));
    tap(&mut g, KEY_I);
    let open = survival(&g).lying().map_or(false, |t| t.stack.item == item::JACKET && t.cargo.len() == 2);
    c.line(open && survival(&g).ui_open(), "I opens the bag and, beside it, the jacket that lies there");
    let at = survival(&g).covering(LYING, 0, 0);
    if let Some(cell) = at {
        act(&mut g, Action::Move { from: cell, to: Cell::new(INSIDE + LEGS, 0, 0), turned: false, count: 1 });
    }
    c.line(at.is_some() && count(&g, item::BEANS) == 1 && lying_holds(&g, item::JACKET, item::BEANS) == 0, "a thing is dragged out of it");
    act(&mut g, Action::TakeAll);
    c.line(count(&g, item::BANDAGE) == 3 && survival(&g).lying().map_or(false, |t| t.cargo.len() == 0), "and take all empties it");
    tap(&mut g, KEY_E);
    c.line(survival(&g).lying().is_none(), "E shuts an empty one");

    // changing a hoodie and a jacket
    let mut g = game(Bag::empty());
    give(&mut g, item::JACKET, 1);
    give(&mut g, item::BEANS, 1);
    give(&mut g, item::HOODIE, 1);
    let hoodie = survival(&g).bag.find(item::HOODIE).unwrap_or(Cell::on(HANDS));
    let before = hoodie.place == INSIDE + TOP;
    act(&mut g, Action::Use(hoodie));
    let swapped = on(&g, TOP) == Some(item::HOODIE) && on(&g, HANDS) == Some(item::JACKET) && place_of(&g, item::BEANS) == Some(INSIDE + HANDS);
    c.line(before && swapped, "changing into a hoodie, the jacket goes into the hands with its things");
    let jacket = Cell::on(HANDS);
    act(&mut g, Action::Move { from: jacket, to: Cell::on(TOP), turned: false, count: 1 });
    c.line(on(&g, TOP) == Some(item::JACKET) && on(&g, HANDS) == Some(item::HOODIE) && place_of(&g, item::BEANS) == Some(INSIDE + TOP), "dragged back onto the body they change again");
    let _ = survival_mut(&mut g).bag.lift(Cell::on(HANDS));
    give(&mut g, item::BAT, 1);
    give(&mut g, item::HOODIE, 1);
    let hoodie = survival(&g).bag.find(item::HOODIE).unwrap_or(Cell::on(HANDS));
    act(&mut g, Action::Use(hoodie));
    let fell = on(&g, TOP) == Some(item::HOODIE) && on(&g, HANDS) == Some(item::BAT) && lying_holds(&g, item::JACKET, item::BEANS) == 1;
    c.line(fell && count(&g, item::BEANS) == 0, "with the hands full the old one falls to the ground with its things");

    // a full pack goes into no other
    let mut g = game(Bag::empty());
    give(&mut g, item::DAYPACK, 1);
    give(&mut g, item::BEANS, 1);
    give(&mut g, item::TACTICAL_PACK, 1);
    let ready = on(&g, BACK) == Some(item::DAYPACK) && on(&g, HANDS) == Some(item::TACTICAL_PACK) && place_of(&g, item::BEANS) == Some(INSIDE + BACK);
    act(&mut g, Action::Move { from: Cell::on(BACK), to: Cell::new(INSIDE + HANDS, 0, 0), turned: false, count: 1 });
    let stayed = on(&g, BACK) == Some(item::DAYPACK) && place_of(&g, item::BEANS) == Some(INSIDE + BACK) && survival(&g).bag.count(item::DAYPACK) == 1;
    c.line(ready && stayed, "a pack with things in it does not go into another");

    // a bigger pack holds more, and changing packs keeps what was in the old one
    let cans_in = |g: &Game, place: u8| survival(g).bag.list.iter().filter(|e| e.item == item::BEANS && e.place == place).count();
    let mut g = game(Bag::empty());
    give(&mut g, item::DAYPACK, 1);
    give(&mut g, item::BEANS, 6);
    give(&mut g, item::TACTICAL_PACK, 1);
    let small = cans_in(&g, INSIDE + BACK) == 6 && on(&g, HANDS) == Some(item::TACTICAL_PACK);
    act(&mut g, Action::Use(Cell::on(HANDS)));
    let swapped = on(&g, BACK) == Some(item::TACTICAL_PACK) && on(&g, HANDS) == Some(item::DAYPACK) && cans_in(&g, INSIDE + HANDS) == 6;
    give(&mut g, item::BEANS, 40);
    c.line(small && swapped && cans_in(&g, INSIDE + BACK) == 12, "a tactical pack holds twice the daypack's cans, and the daypack goes into the hands with its own");

    // the clothes are the figure's looks
    let mut g = game(Bag::empty());
    let o = g.ch.outfit;
    c.line(o.pack == people::PACK_NONE && o.hat == people::HAT_NONE && o.vest == people::VEST_NONE && o.top == people::TOP_NONE && o.pants == people::PANTS_NONE, "bare, the figure is in undershirt and shorts, with no vest, pack or hat");
    for what in [item::DAYPACK, item::BEANIE, item::HOODIE, item::CARGO_PANTS] {
        give(&mut g, what, 1);
    }
    frame(&mut g, &input(0, 0));
    let o = g.ch.outfit;
    c.line(o.pack == people::PACK_DAYPACK && o.hat == people::HAT_BEANIE && o.top == people::TOP_HOODIE && o.pants == people::PANTS_CARGO && on(&g, HEAD) == Some(item::BEANIE), "it wears what is found and put on: pack, hat, hoodie, cargo trousers");
    give(&mut g, item::VEST, 1);
    frame(&mut g, &input(0, 0));
    c.line(on(&g, VEST) == Some(item::VEST) && g.ch.outfit.vest == people::VEST_ON && g.ch.outfit.top == people::TOP_HOODIE, "a vest is seen over the top");
}

fn hands(c: &mut Check) {
    // no room
    let mut g = game(Bag::empty());
    give(&mut g, item::BAT, 1);
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).drop_stack(Stack { item: item::WATER, count: 1 }, x, y, z);
    frame(&mut g, &input(0, 0));
    frame(&mut g, &input(KEY_E, 0));
    let told = seen(&g, EventKind::NoRoom) == 1;
    c.line(told && count(&g, item::WATER) == 0 && survival(&g).loot.ground.len() == 1 && on(&g, HANDS) == Some(item::BAT), "with no room E says so, and the thing stays where it lies");

    let mut g = game(Bag::new());
    give(&mut g, item::NAILS, 500);
    give(&mut g, item::PISTOL, 1);
    give(&mut g, item::BAT, 1);
    act(&mut g, Action::Bind(1, Cell::on(SIDE)));
    let n = survival(&g).bag.list.len();
    frame(&mut g, &input(KEYS[1], 0));
    let told = seen(&g, EventKind::NoRoom) == 1;
    c.line(told && on(&g, HANDS) == Some(item::PISTOL) && on(&g, SIDE) == Some(item::BAT) && survival(&g).bag.list.len() == n && count(&g, item::NAILS) == 500, "with no room to put the pistol away the bat's key says so, and nothing moves");

    // a rifle: on the shoulder, by its key into the hands and back
    let mut g = game(Bag::new());
    give(&mut g, item::PISTOL, 1);
    let mut home = None;
    let _ = survival_mut(&mut g).bag.put_away(&mut home);
    give(&mut g, item::RIFLE, 1);
    let shouldered = on(&g, SHOULDER) == Some(item::RIFLE) && on(&g, HANDS).is_none();
    act(&mut g, Action::Bind(4, Cell::on(SHOULDER)));
    tap(&mut g, KEYS[4]);
    let held = on(&g, HANDS) == Some(item::RIFLE) && survival(&g).weapon() == survival::weapon::RIFLE;
    tap(&mut g, KEYS[4]);
    c.line(shouldered && held && on(&g, SHOULDER) == Some(item::RIFLE) && on(&g, HANDS).is_none(), "a rifle goes to the shoulder, by its key into the hands and back");
    tap(&mut g, KEYS[0]);
    let pistol = on(&g, HANDS) == Some(item::PISTOL);
    tap(&mut g, KEYS[4]);
    c.line(pistol && on(&g, HANDS) == Some(item::RIFLE) && place_of(&g, item::PISTOL) == Some(INSIDE + LEGS), "from the pistol to the rifle: the pistol goes back where it was");

    // a key follows the thing
    let mut g = game(Bag::new());
    give(&mut g, item::BANDAGE, 2);
    act(&mut g, Action::Move { from: Cell::new(INSIDE + LEGS, 0, 0), to: Cell::new(INSIDE + LEGS, 4, 1), turned: false, count: 2 });
    let moved = survival(&g).bag.find(item::BANDAGE) == Some(Cell::new(INSIDE + LEGS, 4, 1));
    survival_mut(&mut g).needs.bleed();
    frame(&mut g, &input(KEYS[0], 0));
    c.line(moved && survival(&g).needs.bleeding == 0 && count(&g, item::BANDAGE) == 1, "a key finds its thing wherever it has been moved");
}

// How many of each item there are: on the body and in its clothes, on the ground and in what lies there.
fn totals(s: &Survival) -> Vec<u32> {
    let mut n: Vec<u32> = Vec::new();
    for _i in 0..item::COUNT {
        n.push(0);
    }
    for e in s.bag.list.iter() {
        n[e.item as usize] += e.count as u32;
    }
    for t in s.loot.ground.iter() {
        n[t.stack.item as usize] += t.stack.count as u32;
        for e in t.cargo.iter() {
            n[e.item as usize] += e.count as u32;
        }
    }
    n
}

fn below(rng: &mut Rng, n: u32) -> u32 {
    ((rng.next_f32() * (n as f32)) as u32).min(n - 1)
}

// A cell: mostly one that has something, else anywhere (also where nothing can be).
fn some_cell(rng: &mut Rng, s: &Survival) -> Cell {
    let pick = below(rng, 10);
    if pick < 5 && s.bag.list.len() > 0 {
        let e = s.bag.list[below(rng, s.bag.list.len() as u32) as usize];
        return Cell::of(&e);
    }
    if pick < 7 {
        if let Some(t) = s.lying() {
            if t.cargo.len() > 0 {
                let e = t.cargo[below(rng, t.cargo.len() as u32) as usize];
                return Cell::new(LYING, e.x, e.y);
            }
        }
    }
    let place = below(rng, 17) as u8;
    if place < 8 {
        return Cell::on(place);
    }
    let place = if place < 16 { INSIDE + place - 8 } else { LYING };
    Cell::new(place, below(rng, 8) as u8, below(rng, 10) as u8)
}

// Where one's things are, as one number.
fn layout(s: &Survival) -> u32 {
    let mut n = s.bag.list.len() as u32;
    for e in s.bag.list.iter() {
        n = n.wrapping_mul(1000003).wrapping_add((e.place as u32) * 4096 + (e.x as u32) * 256 + (e.y as u32) * 16 + (e.item as u32) * 65536);
    }
    n
}

fn many(c: &mut Check) {
    let mut g = game(Bag::empty());
    for what in [item::TACTICAL_PACK, item::JACKET, item::CARGO_PANTS, item::VEST, item::CAP, item::PISTOL, item::RIFLE, item::BAT, item::HOODIE, item::KNIFE] {
        give(&mut g, what, 1);
    }
    give(&mut g, item::BEANS, 3);
    give(&mut g, item::WATER, 3);
    give(&mut g, item::BANDAGE, 10);
    give(&mut g, item::MEDKIT, 1);
    give(&mut g, item::AMMO_9, 90);
    give(&mut g, item::NAILS, 120);
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).drop_parted(&filled(item::DAYPACK, &[(item::BEANS, 1), (item::AMMO_9, 20), (item::MEDKIT, 1)]), x, y, z);
    survival_mut(&mut g).drop_parted(&filled(item::CARGO_PANTS, &[(item::BANDAGE, 2)]), x, y, z);
    frame(&mut g, &input(0, 0));

    let mut want = totals(survival(&g));
    let mut rng = Rng::new(0x1ee7);
    let (mut moved, mut refused, mut picked, mut dropped, mut used, mut bad) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for k in 0..2000u32 {
        // hungry, thirsty and hurt, so that eating and mending can happen; no wound, which would make rags of clothes
        {
            let s = survival_mut(&mut g);
            s.needs.food = 20.0;
            s.needs.water = 20.0;
            s.needs.health = 60.0;
            s.needs.bleeding = 0;
            s.foes.list.clear();
        }
        let what = below(&mut rng, 20);
        let mut key = 0;
        let mut wheel = 0;
        let mut a: Option<Action> = None;
        {
            let s = survival(&g);
            let from = some_cell(&mut rng, s);
            let to = some_cell(&mut rng, s);
            if what < 7 {
                let n = s.thing_in(from).map_or(1, |e| e.count);
                let n = if below(&mut rng, 3) == 0 { 1 + below(&mut rng, n as u32) as u16 } else { n };
                a = Some(Action::Move { from: from, to: to, turned: below(&mut rng, 2) == 0, count: n });
            } else if what == 7 {
                a = Some(Action::Use(from));
            } else if what == 8 {
                a = Some(Action::Hold(from));
            } else if what < 11 {
                a = Some(Action::Drop(from));
            } else if what == 11 {
                a = Some(Action::Bind(below(&mut rng, 9) as usize, from));
            } else if what == 12 {
                if s.loot.ground.len() > 0 {
                    a = Some(Action::Open(s.loot.ground[below(&mut rng, s.loot.ground.len() as u32) as usize].id));
                }
            } else if what == 13 {
                a = Some(Action::TakeAll);
            } else if what == 14 {
                key = KEYS[below(&mut rng, 9) as usize];
            } else if what < 18 {
                key = KEY_E;
            } else if what == 18 {
                key = KEY_I;
            } else {
                wheel = if below(&mut rng, 2) == 0 { 1 } else { -1 };
            }
        }
        let before = layout(survival(&g));
        if let Some(a) = a {
            survival_mut(&mut g).act(a);
        }
        let mut i = input(key, 0);
        i.wheel = wheel;
        frame(&mut g, &i);
        let s = survival(&g);
        if layout(s) != before {
            moved += 1;
        }
        for e in s.events.iter() {
            if e.kind == EventKind::NoRoom {
                refused += 1;
            } else if e.kind == EventKind::PickedUp {
                picked += 1;
            } else if e.kind == EventKind::Dropped {
                dropped += 1;
            } else if e.kind == EventKind::Used {
                let kind = item::def(e.amount as u8).kind;
                if kind == Kind::Food || kind == Kind::Drink || kind == Kind::Heal {
                    used += 1;
                    let at = e.amount as usize;
                    want[at] = want[at].max(1) - 1;
                }
            }
        }
        if totals(s) != want {
            bad += 1;
            if bad == 1 {
                println!("      the count changed at action {} (kind {}, key {})", k, what, key);
            }
            want = totals(s);
        }
        frame(&mut g, &input(0, 0));
    }
    println!("      2000 actions: {} changed what is where, {} had no room, {} picked up, {} dropped, {} used up", moved, refused, picked, dropped, used);
    c.line(bad == 0, "no thing is made or lost by 2000 random actions");
    c.line(moved > 200 && refused > 0 && picked > 50 && dropped > 50 && used > 3, "which moved, refused, picked up, dropped and used");
}

pub fn run(c: &mut Check) {
    garments(c);
    hands(c);
    many(c);
}
