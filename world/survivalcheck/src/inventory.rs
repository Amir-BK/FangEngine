// The inventory of single player (docs/design/inventory.md), in a game: clothes put on and taken off with what is in them, the hands,
// the keys, things dragged from the ground and from a container, the window (worldlib's invwin) by keys, mouse and pad, and that
// nothing is made or lost by any of it.

use fang::host::{Input, BUTTON_LEFT, KEY_1, KEY_BRAKE, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9, KEY_CTRL, KEY_E, KEY_I, KEY_M, KEY_R, KEY_RIGHT, KEY_UP};
use fang::pad::{Pad, PAD_LB, PAD_LT, PAD_NORTH, PAD_RB, PAD_RIGHT, PAD_SOUTH};
use fang::rng::Rng;
use survival::bag::{self, Bag, Cell, Entry, Stack, Verdict, BACK, HANDS, HEAD, HOLSTER, INSIDE, LEGS, LYING, PLACES, SECOND, SHOULDER, SHOWN, SIDE, TOP, VEST};
use survival::item::{self, ItemId, Kind};
use worldlib::game::Game;
use worldlib::invwin::{self, Held, Layout, Rect, Spot, Window};
use worldlib::padkeys::Hands;
use worldlib::people;
use worldlib::survive::{Action, EventKind, Survival};
use worldlib::survive_loot::Container;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

const KEYS: [u64; 9] = [KEY_1, KEY_1 << 1, KEY_1 << 2, KEY_1 << 3, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9];

// A game with nobody about and nothing lying, and one's things as `bag` says.
pub(crate) fn game(bag: Bag) -> Game {
    let mut g = new_game();
    frame(&mut g, &input(0, 0));
    let s = survival_mut(&mut g);
    s.foes.list.clear();
    s.loot.ground.clear();
    s.bag = bag;
    frame(&mut g, &input(0, 0));
    g
}

pub(crate) fn give(g: &mut Game, what: ItemId, n: u16) {
    survival_mut(g).bag.add(what, n);
}

pub(crate) fn act(g: &mut Game, a: Action) {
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

    // a look that is chosen in the menu meanwhile is the next one's, not this one's
    let mut g = game(Bag::new());
    let (was, mut other) = (g.ch.outfit, g.ch.chosen);
    other.hair = people::HAIR_LONG;
    other.skin = 4;
    g.ch.choose_for_next(other);
    tap(&mut g, KEY_E);
    let same = g.ch.outfit == was;
    survival_mut(&mut g).dead = true;
    tap(&mut g, fang::host::KEY_RESTART);
    tap(&mut g, KEY_E);
    c.line(same && !survival(&g).dead && g.ch.outfit.hair == people::HAIR_LONG && g.ch.outfit.skin == 4, "a look chosen in the menu waits for the next life");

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

    // shown with its grid where it lies
    act(&mut g, Action::Drop(Cell::on(TOP)));
    let shut = survival(&g).lying(0).is_none() && !survival(&g).ui_open();
    tap(&mut g, KEY_I);
    let open = survival(&g).lying(0).map_or(false, |t| t.stack.item == item::JACKET && t.cargo.len() == 2);
    c.line(shut && open && survival(&g).ui_open(), "I opens the bag, and beside it the jacket that lies there shows what is in it");
    let id = survival(&g).loot.shown[0];
    let at = survival(&g).covering(LYING, 0, 0);
    if let Some(cell) = at {
        act(&mut g, Action::Move { from: cell, to: Cell::new(INSIDE + LEGS, 0, 0), turned: false, count: 1 });
    }
    c.line(at.is_some() && count(&g, item::BEANS) == 1 && lying_holds(&g, item::JACKET, item::BEANS) == 0, "a thing is dragged out of it");
    act(&mut g, Action::TakeLying(id));
    c.line(count(&g, item::BANDAGE) == 3 && survival(&g).lying(0).map_or(false, |t| t.cargo.len() == 0), "take all empties it, and its section stays");
    tap(&mut g, KEY_I);
    c.line(survival(&g).lying(0).is_none() && !survival(&g).ui_open(), "I shuts the window, and with it the section");
    tap(&mut g, KEY_I);
    c.line(survival(&g).lying(0).is_none() && survival(&g).ui_open(), "an empty one is a thing like any other: it has none");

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
    give(&mut g, item::REVOLVER, 1); // in the sidearm's place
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
    c.line(pistol && on(&g, HANDS) == Some(item::RIFLE) && place_of(&g, item::PISTOL) == Some(HOLSTER), "from the pistol to the rifle: the pistol goes back where it was");

    // a key follows the thing
    let mut g = game(Bag::new());
    give(&mut g, item::BANDAGE, 2);
    act(&mut g, Action::Move { from: Cell::new(INSIDE + LEGS, 0, 0), to: Cell::new(INSIDE + LEGS, 4, 1), turned: false, count: 2 });
    let moved = survival(&g).bag.find(item::BANDAGE) == Some(Cell::new(INSIDE + LEGS, 4, 1));
    survival_mut(&mut g).needs.bleed();
    frame(&mut g, &input(KEYS[0], 0));
    c.line(moved && survival(&g).needs.bleeding == 0 && count(&g, item::BANDAGE) == 1, "a key finds its thing wherever it has been moved");
}

// The places for weapons outside the grids: two long guns, a sidearm and a blade or a bat, whatever else one carries.
fn slung(c: &mut Check) {
    let long = [item::SHOTGUN, item::RIFLE, item::MOSIN, item::GARAND, item::WINCHESTER, item::SMG, item::AK, item::CARBINE, item::CROSSBOW];
    let short = [item::PISTOL, item::REVOLVER, item::SAWN_OFF];
    // with a sidearm in the hands and every pocket full, any two long guns are picked up off the ground with E
    let mut refused: Vec<String> = Vec::new();
    for s in short {
        for a in long {
            for b in long {
                let mut g = game(Bag::new());
                give(&mut g, s, 1);
                give(&mut g, item::NAILS, 500);
                for what in [a, b] {
                    let before = count(&g, what);
                    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
                    survival_mut(&mut g).drop_stack(Stack { item: what, count: 1 }, x, y, z);
                    frame(&mut g, &input(0, 0));
                    tap(&mut g, KEY_E);
                    if count(&g, what) != before + 1 || on(&g, HANDS) != Some(s) {
                        refused.push(format!("{} with {} in hand{}", item::def(what).name, item::def(s).name, if what == b { format!(" and {}", item::def(a).name) } else { String::new() }));
                    }
                }
            }
        }
    }
    refused.dedup();
    if refused.len() > 0 {
        println!("      {} refused, first: {}", refused.len(), refused[0]);
    }
    c.line(refused.is_empty(), "with a sidearm in hand and the pockets full, any two long guns are picked up");

    // and then one goes from each to each by the wheel and back, with no room anywhere but in the places
    let mut g = game(Bag::new());
    for what in [item::PISTOL, item::AK, item::SMG, item::BAT] {
        give(&mut g, what, 1);
    }
    give(&mut g, item::NAILS, 500);
    let mut held: Vec<ItemId> = Vec::new();
    for dir in [1, 1, 1, 1, 1, -1, -1, -1, -1, -1] {
        survival_mut(&mut g).cycle_weapon(dir);
        held.push(on(&g, HANDS).unwrap_or(255));
    }
    let all = [item::PISTOL, item::AK, item::SMG, item::BAT, 255].iter().all(|w| held.iter().filter(|h| *h == w).count() == 2);
    c.line(all && count(&g, item::PISTOL) == 1 && count(&g, item::AK) == 1 && count(&g, item::SMG) == 1 && count(&g, item::BAT) == 1, "the wheel takes each of four weapons in hand and puts it back, with the pockets full");

    // what is on the back is what is in the two places, wherever the wheel is and wherever he goes
    let mut wrong = 0;
    let mut most = 0;
    for i in 0..60 {
        if i % 6 == 0 {
            survival_mut(&mut g).cycle_weapon(1);
        }
        frame(&mut g, &input(if i % 20 < 12 { KEY_UP } else { 0 }, 0));
        let mut want: Vec<u8> = Vec::new();
        for place in [SHOULDER, SECOND] {
            if let Some(what) = on(&g, place) {
                want.push(item::def(what).weapon);
            }
        }
        let back = &survival(&g).fight.slung;
        let is: Vec<u8> = back.iter().map(|h| h.weapon).collect();
        let near = back.iter().all(|h| (h.at[0] - g.ch.x).abs() < 40.0 && (h.at[1] - g.ch.y).abs() < 40.0 && h.at[2] - g.ch.z > 5.0 && h.at[2] - g.ch.z < 70.0);
        most = most.max(is.len());
        if is != want || !near {
            wrong += 1;
        }
    }
    c.line(wrong == 0 && most == 2, "the long guns that are not in the hands are on his back, there and nowhere else");
}

// ---- things from the ground and from a container, to where they are dragged ------------------------------------------

fn lay(g: &mut Game, what: ItemId, n: u16) -> u32 {
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(g).drop_stack(Stack { item: what, count: n }, x, y, z);
    let s = survival(g);
    s.loot.ground[s.loot.ground.len() - 1].id
}

fn on_ground(s: &Survival, id: u32) -> u16 {
    for t in s.loot.ground.iter() {
        if t.id == id {
            return t.stack.count;
        }
    }
    0
}

fn at(g: &Game, cell: Cell) -> Option<(ItemId, u16)> {
    survival(g).thing_in(cell).map(|e| (e.item, e.count))
}

fn taking(c: &mut Check) {
    let legs = INSIDE + LEGS;
    let mut g = game(Bag::new());
    let rounds = lay(&mut g, item::AMMO_9, 40);
    act(&mut g, Action::TakeGround { id: rounds, to: Cell::new(legs, 3, 1), turned: false, count: 15 });
    c.line(at(&g, Cell::new(legs, 3, 1)) == Some((item::AMMO_9, 15)) && on_ground(survival(&g), rounds) == 25, "part of a stack on the ground goes into the very cell, the rest stays lying");
    act(&mut g, Action::TakeGround { id: rounds, to: Cell::new(legs, 3, 1), turned: false, count: 25 });
    c.line(at(&g, Cell::new(legs, 3, 1)) == Some((item::AMMO_9, 40)) && survival(&g).loot.ground.is_empty(), "the rest joins it, and nothing is left on the ground");

    let bat = lay(&mut g, item::BAT, 1);
    let before = (layout(survival(&g)), survival(&g).loot.ground.len());
    act(&mut g, Action::TakeGround { id: bat, to: Cell::new(legs, 0, 0), turned: false, count: 1 });
    c.line((layout(survival(&g)), survival(&g).loot.ground.len()) == before && seen(&g, EventKind::NoRoom) == 1, "a bat does not go into jeans: nothing moves, and it says so");
    act(&mut g, Action::TakeGround { id: bat, to: Cell::on(SIDE), turned: false, count: 1 });
    c.line(on(&g, SIDE) == Some(item::BAT) && survival(&g).loot.ground.is_empty(), "it goes onto the side");

    // out of reach: nothing happens
    let (x, y, z) = (g.ch.x + 100000.0, g.ch.y, g.ch.z);
    survival_mut(&mut g).drop_stack(Stack { item: item::BEANS, count: 1 }, x, y, z);
    let far = survival(&g).loot.ground[0].id;
    act(&mut g, Action::TakeGround { id: far, to: Cell::on(HANDS), turned: false, count: 1 });
    act(&mut g, Action::KeyGround { id: far, key: 5 });
    c.line(on(&g, HANDS).is_none() && on_ground(survival(&g), far) == 1 && survival(&g).bag.hot[5].is_none(), "what is out of reach stays, however it is asked for");

    // a key takes it and binds it
    let water = lay(&mut g, item::WATER, 1);
    act(&mut g, Action::KeyGround { id: water, key: 6 });
    c.line(count(&g, item::WATER) == 1 && survival(&g).bag.hot[6] == Some(item::WATER) && on_ground(survival(&g), water) == 0, "dragged onto a key, it is picked up and bound");

    // a garment from the ground onto the body: the one worn there falls to the ground if the hands are full
    let mut g = game(Bag::new());
    survival_mut(&mut g).drop_parted(&filled(item::JACKET, &[(item::BEANS, 1)]), 0.0, 0.0, 0.0);
    survival_mut(&mut g).loot.ground.clear();
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).drop_parted(&filled(item::JACKET, &[(item::BEANS, 1)]), x, y, z);
    let jacket = survival(&g).loot.ground[0].id;
    act(&mut g, Action::TakeGround { id: jacket, to: Cell::on(TOP), turned: false, count: 1 });
    c.line(on(&g, TOP) == Some(item::JACKET) && count(&g, item::BEANS) == 1 && on(&g, HANDS) == Some(item::TEE) && survival(&g).loot.ground.is_empty(), "a jacket is dragged from the ground onto the body with what is in it, the T-shirt into the hands");

    // with something in the hands: the jacket for the T-shirt, which holds nothing; not a T-shirt for a jacket, nor for one that is in use
    let mut g = game(Bag::new());
    give(&mut g, item::BAT, 1);
    let jacket = lay(&mut g, item::JACKET, 1);
    act(&mut g, Action::PickUp(jacket));
    let s = survival(&g);
    let shirt = s.loot.ground.len() == 1 && s.loot.ground[0].stack.item == item::TEE;
    c.line(on(&g, TOP) == Some(item::JACKET) && on(&g, HANDS) == Some(item::BAT) && shirt, "a jacket that is picked up with a bat in hand is put on, and the empty T-shirt lies on the ground");
    let tee = survival(&g).loot.ground[0].id;
    act(&mut g, Action::PickUp(tee));
    c.line(on(&g, TOP) == Some(item::JACKET), "nobody changes a jacket for a T-shirt that way");
    let mut g = game(Bag::new());
    give(&mut g, item::BAT, 1);
    give(&mut g, item::BEANS, 1);
    let trousers = lay(&mut g, item::CARGO_PANTS, 1);
    act(&mut g, Action::PickUp(trousers));
    c.line(on(&g, LEGS) == Some(item::JEANS) && count(&g, item::BEANS) == 1 && on_ground(survival(&g), trousers) == 1, "nor the jeans that have something in them");

    // dropping part of a stack
    let mut g = game(Bag::new());
    give(&mut g, item::NAILS, 30);
    let nails = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    act(&mut g, Action::DropPart(nails, 12));
    let lies = survival(&g).loot.ground.len() == 1 && survival(&g).loot.ground[0].stack.count == 12;
    c.line(lies && count(&g, item::NAILS) == 18, "half of a stack falls, the rest is kept");

    // a container's things
    let mut g = game(Bag::new());
    let mut items: Vec<Stack> = Vec::new();
    items.push(Stack { item: item::BEANS, count: 1 });
    items.push(Stack { item: item::NAILS, count: 30 });
    survival_mut(&mut g).loot.container = Some(Container { title: "a box", items: items });
    frame(&mut g, &input(0, 0));
    act(&mut g, Action::TakeFound { index: 1, to: Cell::new(legs, 2, 0), turned: false, count: 10 });
    let rest = survival(&g).loot.container.as_ref().map_or(0, |b| b.items[1].count);
    c.line(at(&g, Cell::new(legs, 2, 0)) == Some((item::NAILS, 10)) && rest == 20, "part of a stack in a container goes into the very cell");
    act(&mut g, Action::TakeFound { index: 0, to: Cell::new(legs, 4, 1), turned: false, count: 1 });
    c.line(at(&g, Cell::new(legs, 4, 1)).is_none() && survival(&g).loot.container.as_ref().map_or(0, |b| b.items.len()) == 2, "cans do not fit where there is no room: they stay in the container");
    act(&mut g, Action::KeyFound { index: 0, key: 8 });
    c.line(count(&g, item::BEANS) == 1 && survival(&g).bag.hot[8] == Some(item::BEANS), "a found thing dragged onto a key is taken and bound");
}

// ---- the window (invwin.rs), by keys, mouse and pad -------------------------------------------------------------------

pub(crate) const FRAME: (i32, i32) = (1280, 720);

pub(crate) fn hot_keys() -> [Rect; 9] {
    let mut keys = [Rect::new(0, 0, 0, 0); 9];
    for i in 0..9 {
        keys[i] = Rect::new(453 + i as i32 * 42, 636, 38, 38);
    }
    keys
}

// One frame of the window and the game with this input, as worldvk does it.
pub(crate) fn drive(g: &mut Game, win: &mut Window, i: &Input) {
    frame(g, i);
    let mut asks: Vec<Action> = Vec::new();
    {
        let s = survival(g);
        if s.ui_open() {
            let view = s.window_view(people::Outfit::default());
            win.update(i, &view, FRAME.0, FRAME.1, hot_keys(), &mut asks);
        } else {
            win.shut(i);
        }
    }
    for a in asks {
        survival_mut(g).act(a);
    }
}

pub(crate) fn press(g: &mut Game, win: &mut Window, key: u64) {
    drive(g, win, &input(key, 0));
    drive(g, win, &input(0, 0));
    drive(g, win, &input(0, 0));
}

// The pointer to the middle of a spot, with the button as `buttons` says.
pub(crate) fn point(g: &mut Game, win: &mut Window, spot: Spot, buttons: u8) {
    let to = {
        let s = survival(g);
        let view = s.window_view(people::Outfit::default());
        let l = win.layout(&view, FRAME.0, FRAME.1, hot_keys());
        let r = match spot {
            Spot::Cell(c) => match l.pane(c.place) {
                Some(p) => p.cells(if p.body() { 0 } else { c.x }, if p.body() { 0 } else { c.y }, 1, 1),
                None => Rect::new(0, 0, 0, 0),
            },
            _ => l.rect_of(&view, spot).unwrap_or(Rect::new(0, 0, 0, 0)),
        };
        r.middle()
    };
    let mut i = input(0, 0);
    i.buttons = buttons;
    i.dx = to.0 - win.px;
    i.dy = to.1 - win.py;
    drive(g, win, &i);
}

pub(crate) fn drag(g: &mut Game, win: &mut Window, from: Spot, to: Spot, key: u64) {
    point(g, win, from, 0);
    point(g, win, from, BUTTON_LEFT);
    let mut i = input(key, 0);
    i.buttons = BUTTON_LEFT;
    drive(g, win, &i);
    point(g, win, to, BUTTON_LEFT);
    drive(g, win, &input(key, 0));
    drive(g, win, &input(0, 0));
    drive(g, win, &input(0, 0));
}

fn window(c: &mut Check) {
    let legs = INSIDE + LEGS;
    // by keys alone: from the hands to the jeans and back, to the ground and back
    let mut g = game(Bag::new());
    let can = lay(&mut g, item::BEANS, 1);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    c.line(win.open && win.mark == Spot::Cell(Cell::on(HANDS)), "window: I opens it, the mark on the hands");
    for _n in 0..12 {
        if win.mark != Spot::Near(can) {
            press(&mut g, &mut win, fang::host::KEY_LEFT);
        }
    }
    let there = win.mark == Spot::Near(can);
    press(&mut g, &mut win, KEY_M);
    for _n in 0..16 {
        if win.mark != Spot::Cell(Cell::new(legs, 0, 0)) {
            press(&mut g, &mut win, KEY_RIGHT);
        }
    }
    press(&mut g, &mut win, KEY_M);
    c.line(there && count(&g, item::BEANS) == 1 && survival(&g).loot.ground.is_empty(), "window: the arrows go to a thing on the ground, M picks it up and puts it into the jeans");
    press(&mut g, &mut win, KEY_M);
    for _n in 0..16 {
        if win.mark != Spot::Ground {
            press(&mut g, &mut win, fang::host::KEY_LEFT);
        }
    }
    press(&mut g, &mut win, KEY_M);
    c.line(count(&g, item::BEANS) == 0 && survival(&g).loot.ground.len() == 1, "window: and carried left onto the ground it falls there");

    // M and then the mouse: a click puts down what M took up; on a place that does not take it, it stays in the hand
    let mut g = game(Bag::new());
    give(&mut g, item::NAILS, 30);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let from = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    let to = Cell::new(legs, if from.x == 0 { 3 } else { 0 }, from.y);
    let click = |g: &mut Game, win: &mut Window, at: Spot| {
        point(g, win, at, 0);
        point(g, win, at, BUTTON_LEFT);
        drive(g, win, &input(0, 0));
        drive(g, win, &input(0, 0));
    };
    point(&mut g, &mut win, Spot::Cell(from), 0);
    press(&mut g, &mut win, KEY_M);
    let up = win.carry.is_some();
    click(&mut g, &mut win, Spot::Cell(Cell::on(HEAD)));
    c.line(up && win.carry.is_some() && survival(&g).bag.find(item::NAILS) == Some(from), "window: what M took up stays in the hand at a click where it cannot go");
    click(&mut g, &mut win, Spot::Cell(to));
    c.line(win.carry.is_none() && survival(&g).bag.find(item::NAILS) == Some(to) && count(&g, item::NAILS) == 30, "window: and a click on a free cell puts it down there");
    point(&mut g, &mut win, Spot::Cell(to), 0);
    press(&mut g, &mut win, KEY_M);
    click(&mut g, &mut win, Spot::Ground);
    c.line(win.carry.is_none() && count(&g, item::NAILS) == 0 && survival(&g).loot.ground.len() == 1, "window: on the vicinity it falls to the ground");

    // by mouse: from the ground into a cell, turned on the way; a drag that cannot be changes nothing
    let mut g = game(Bag::new());
    let bottle = lay(&mut g, item::WATER, 1);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let before = (layout(survival(&g)), survival(&g).loot.ground.len());
    drag(&mut g, &mut win, Spot::Near(bottle), Spot::Cell(Cell::new(legs, 0, 0)), 0);
    c.line((layout(survival(&g)), survival(&g).loot.ground.len()) == before, "window: a bottle does not stand in jeans, and letting go there changes nothing");
    point(&mut g, &mut win, Spot::Near(bottle), 0);
    point(&mut g, &mut win, Spot::Near(bottle), BUTTON_LEFT);
    let mut i = input(KEY_R, 0);
    i.buttons = BUTTON_LEFT;
    drive(&mut g, &mut win, &i);
    point(&mut g, &mut win, Spot::Cell(Cell::new(legs, 1, 1)), BUTTON_LEFT);
    drive(&mut g, &mut win, &input(0, 0));
    drive(&mut g, &mut win, &input(0, 0));
    let lies = survival(&g).bag.find(item::WATER) == Some(Cell::new(legs, 1, 1)) && survival(&g).thing_in(Cell::new(legs, 1, 1)).map_or(false, |e| e.turned);
    c.line(lies, "window: turned with R on the way it lies in the cell it was let go on");
    drag(&mut g, &mut win, Spot::Cell(Cell::new(legs, 1, 1)), Spot::Key(3), 0);
    c.line(survival(&g).bag.hot[3] == Some(item::WATER), "window: dragged onto a key it is bound");

    // X with the mark on a thing that lies there drops nothing of one's own
    let mut g = game(Bag::new());
    let can = lay(&mut g, item::BEANS, 1);
    give(&mut g, item::NAILS, 30);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let nails = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    point(&mut g, &mut win, Spot::Cell(nails), 0);
    point(&mut g, &mut win, Spot::Near(can), 0);
    press(&mut g, &mut win, KEY_BRAKE);
    c.line(survival(&g).selected == invwin::NOWHERE && count(&g, item::NAILS) == 30 && survival(&g).loot.ground.len() == 1, "window: with the mark in the vicinity X drops nothing");

    // the pad: its presses are the keys'
    let mut g = game(Bag::new());
    let can = lay(&mut g, item::BEANS, 1);
    give(&mut g, item::NAILS, 30);
    let mut win = Window::new();
    let mut hands = Hands::new();
    press(&mut g, &mut win, KEY_I);
    let mut pad = |g: &mut Game, win: &mut Window, buttons: u32| {
        let mut p = Pad::idle();
        p.buttons = buttons;
        for n in 0..6 {
            if n == 3 {
                p.buttons = buttons & PAD_LT;
            }
            let a = hands.step(&p, g, 1.0 / 60.0);
            let i = Input { keys: a.keys, dt: 1.0 / 60.0, buttons: a.buttons, dx: a.dx, dy: a.dy, wheel: a.wheel };
            drive(g, win, &i);
        }
        // (all let go)
        let a = hands.step(&Pad::idle(), g, 1.0 / 60.0);
        drive(g, win, &Input { keys: a.keys, dt: 1.0 / 60.0, buttons: a.buttons, dx: a.dx, dy: a.dy, wheel: a.wheel });
    };
    pad(&mut g, &mut win, 0);
    win.mark = Spot::Near(can);
    pad(&mut g, &mut win, PAD_SOUTH);
    c.line(count(&g, item::BEANS) == 1 && survival(&g).loot.ground.is_empty(), "window: the pad's A takes what is marked");
    let nails = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    win.mark = Spot::Cell(nails);
    pad(&mut g, &mut win, PAD_NORTH);
    let carried = win.carry.is_some();
    win.mark = Spot::Ground;
    pad(&mut g, &mut win, PAD_LT | PAD_NORTH);
    c.line(carried && count(&g, item::NAILS) == 15 && survival(&g).loot.ground.len() == 1, "window: Y carries, and with the left trigger held it puts down half");
    // the cross moves the mark, LB turns what is carried, RB drops
    let nails = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    win.mark = Spot::Cell(nails);
    pad(&mut g, &mut win, PAD_NORTH);
    let flat = win.carry.map_or(true, |h| h.turned);
    pad(&mut g, &mut win, PAD_LB);
    let turned = win.carry.map_or(false, |h| h.turned) != flat;
    pad(&mut g, &mut win, PAD_NORTH);
    let marked = win.mark;
    pad(&mut g, &mut win, PAD_RIGHT);
    let stepped = win.mark != marked;
    win.mark = Spot::Cell(survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS)));
    pad(&mut g, &mut win, 0);
    pad(&mut g, &mut win, PAD_RB);
    c.line(turned && stepped && count(&g, item::NAILS) == 0, "window: the pad's cross moves the mark, LB turns and RB drops");

    // a garment on the ground: a click opens it, a double click takes it, though the first of the two moves it down the column
    let mut g = game(Bag::empty());
    let jacket = lay(&mut g, item::JACKET, 1);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let shut = survival(&g).loot.shown == [0; SHOWN];
    point(&mut g, &mut win, Spot::Near(jacket), 0);
    point(&mut g, &mut win, Spot::Near(jacket), BUTTON_LEFT);
    drive(&mut g, &mut win, &input(0, 0));
    drive(&mut g, &mut win, &input(0, 0));
    let opened = survival(&g).loot.shown[0] == jacket;
    let mut i = input(0, 0);
    i.buttons = BUTTON_LEFT;
    drive(&mut g, &mut win, &i);
    drive(&mut g, &mut win, &input(0, 0));
    drive(&mut g, &mut win, &input(0, 0));
    c.line(shut && opened && on_ground(survival(&g), jacket) == 0 && count(&g, item::JACKET) == 1, "window: a click on an empty garment on the ground makes a section of it, a double click takes it");

    // a loose thing: the click takes it, and a second one on its heels takes nothing that moved under the pointer
    let mut g = game(Bag::new());
    let first = lay(&mut g, item::BEANS, 1);
    let next = lay(&mut g, item::BEANS, 1);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    point(&mut g, &mut win, Spot::Near(first), 0);
    point(&mut g, &mut win, Spot::Near(first), BUTTON_LEFT);
    drive(&mut g, &mut win, &input(0, 0));
    drive(&mut g, &mut win, &input(0, 0));
    let mut i = input(0, 0);
    i.buttons = BUTTON_LEFT;
    drive(&mut g, &mut win, &i);
    drive(&mut g, &mut win, &input(0, 0));
    drive(&mut g, &mut win, &input(0, 0));
    c.line(count(&g, item::BEANS) == 1 && on_ground(survival(&g), next) == 1, "window: a double click on a loose thing takes that one and no other");

    // yellow: it would join a stack or change places; green: it goes there
    let mut g = game(Bag::new());
    give(&mut g, item::NAILS, 30);
    let rounds = lay(&mut g, item::NAILS, 10);
    let jacket = lay(&mut g, item::JACKET, 1);
    let at_nails = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    let asked = |g: &Game, from: Spot, to: Cell, n: u16| told(survival(g), from, to, false, n);
    let onto_stack = asked(&g, Spot::Near(rounds), at_nails, 10) == Some(Verdict::Changes);
    let onto_worn = asked(&g, Spot::Near(jacket), Cell::on(TOP), 1) == Some(Verdict::Changes);
    let onto_free = asked(&g, Spot::Near(rounds), Cell::new(legs, 4, 1), 10) == Some(Verdict::Fits);
    c.line(onto_stack && onto_worn && onto_free, "window: yellow onto a stack and onto a worn garment, green onto a free cell");

    // Ctrl on the way: half a stack
    let mut g = game(Bag::new());
    give(&mut g, item::NAILS, 30);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let nails = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    drag(&mut g, &mut win, Spot::Cell(nails), Spot::Cell(Cell::new(legs, 4, 1)), KEY_CTRL);
    c.line(at(&g, Cell::new(legs, 4, 1)) == Some((item::NAILS, 15)) && count(&g, item::NAILS) == 30, "window: with Ctrl half a stack is dragged");

    // a long column scrolls, by the wheel and as the mark moves
    let mut g = game(Bag::new());
    give(&mut g, item::PISTOL, 1);
    for _n in 0..30 {
        let _ = lay(&mut g, item::MEDKIT, 1);
    }
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let most = {
        let view = survival(&g).window_view(people::Outfit::default());
        win.layout(&view, FRAME.0, FRAME.1, hot_keys()).most(0)
    };
    for _n in 0..16 {
        press(&mut g, &mut win, fang::host::KEY_LEFT);
    }
    for _n in 0..20 {
        press(&mut g, &mut win, fang::host::KEY_DOWN);
    }
    c.line(most > 0 && win.scroll[0] > 0 && win.scroll[0] <= most, "window: the arrows bring what is below into view");
    let mut i = input(0, 0);
    i.wheel = 30;
    drive(&mut g, &mut win, &i);
    let up = win.scroll[0] == 0;
    i.wheel = -30;
    drive(&mut g, &mut win, &i);
    c.line(up && win.scroll[0] == most && on(&g, HANDS) == Some(item::PISTOL), "window: and the wheel over it scrolls it, no further than its ends, and leaves the hands alone");

    // the window fits into any frame
    let mut g = game(Bag::empty());
    for what in [item::HIKING_PACK, item::JACKET, item::VEST, item::CARGO_PANTS] {
        give(&mut g, what, 1);
    }
    lay(&mut g, item::MOSIN, 1);
    let mut fits = true;
    for size in [(1280, 720), (1920, 1080), (500, 900), (800, 600), (2560, 1080), (640, 360)] {
        let view = survival(&g).window_view(people::Outfit::default());
        let mut keys = hot_keys();
        for i in 0..9 {
            keys[i].y = size.1 - 80;
        }
        let l = Layout::new(&view, size.0, size.1, keys, [0, 0]);
        let inside = |r: Rect| r.x >= 0 && r.y >= 0 && r.x + r.w <= size.0 && r.y + r.h <= size.1;
        fits = fits && inside(l.panel) && inside(l.figure) && inside(l.foot) && inside(l.views[1]) && inside(l.views[2]);
        for p in l.panes.iter() {
            // (across always; down, the columns scroll)
            fits = fits && p.at.x >= 0 && p.at.x + p.at.w <= size.0 && (p.column != invwin::MIDDLE || inside(p.at));
        }
        for i in 0..l.panes.len() {
            for j in i + 1..l.panes.len() {
                let (a, b) = (l.panes[i].at, l.panes[j].at);
                fits = fits && (a.x >= b.x + b.w || b.x >= a.x + a.w || a.y >= b.y + b.h || b.y >= a.y + a.h);
            }
        }
        if !fits {
            println!("      does not fit: {} x {}", size.0, size.1);
            break;
        }
    }
    c.line(fits, "window: in frames from 640 x 360 to 2560 x 1080, and in a narrow one, nothing overlaps or leaves the frame");
}

// The thing of a kind that lies there: its id and how many of `what` are in it.
fn lies_as(g: &Game, garment: ItemId, what: ItemId) -> (u32, u32) {
    let id = survival(g).loot.ground.iter().find(|t| t.stack.item == garment).map_or(0, |t| t.id);
    (id, lying_holds(g, garment, what))
}

// The cell of the first of a kind in the section of a garment, and a free one of its grid for a thing of one cell.
fn in_section(g: &Game, id: u32, what: ItemId) -> Cell {
    let s = survival(g);
    let k = s.loot.shown.iter().position(|&i| i == id).unwrap_or(0);
    s.lying(k).and_then(|t| t.cargo.iter().find(|e| e.item == what).map(|e| Cell::new(LYING + k as u8, e.x, e.y))).unwrap_or(Cell::on(HANDS))
}

fn free_in(g: &Game, id: u32) -> Cell {
    let s = survival(g);
    let k = s.loot.shown.iter().position(|&i| i == id).unwrap_or(0);
    let place = LYING + k as u8;
    let (w, h) = s.lying(k).map_or((0, 0), |t| bag::grid(t.stack.item));
    for y in 0..h {
        for x in 0..w {
            if s.covering(place, x, y).is_none() {
                return Cell::new(place, x, y);
            }
        }
    }
    Cell::on(HANDS)
}

fn sections(c: &mut Check) {
    let mut g = game(Bag::new());
    give(&mut g, item::NAILS, 7);
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    survival_mut(&mut g).drop_parted(&filled(item::HIKING_PACK, &[(item::BEANS, 2), (item::WATER, 1)]), x, y, z);
    survival_mut(&mut g).drop_parted(&filled(item::DAYPACK, &[(item::BANDAGE, 3), (item::CEREAL, 1)]), x, y, z);
    frame(&mut g, &input(0, 0));
    let (hiking, _) = lies_as(&g, item::HIKING_PACK, item::BEANS);
    let (day, _) = lies_as(&g, item::DAYPACK, item::BANDAGE);
    c.line(!survival(&g).ui_open() && survival(&g).loot.shown == [0; SHOWN], "full packs that lie there change nothing while the window is shut");
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let both = {
        let view = survival(&g).window_view(people::Outfit::default());
        let l = win.layout(&view, FRAME.0, FRAME.1, hot_keys());
        let heads = l.tiles.iter().filter(|t| t.head).count();
        let tiles = l.tiles.iter().filter(|t| !t.head).count();
        view.shown.len() == 2 && l.pane(LYING).is_some() && l.pane(LYING + 1).is_some() && heads == 2 && tiles == 0 && l.all.len() == 2 && l.all.iter().all(|a| l.spot_at(a.1.x + 2, a.1.y + 2, false) == Some(Spot::All(a.0)))
    };
    c.line(both, "window: two full packs show what is in them without a click, each with a head and a \"take all\"");

    // from one into the other and back
    let from = in_section(&g, hiking, item::WATER);
    let to = free_in(&g, day);
    drag(&mut g, &mut win, Spot::Cell(from), Spot::Cell(to), 0);
    let over = lying_holds(&g, item::DAYPACK, item::WATER) == 1 && lying_holds(&g, item::HIKING_PACK, item::WATER) == 0;
    let from = in_section(&g, day, item::WATER);
    let to = free_in(&g, hiking);
    drag(&mut g, &mut win, Spot::Cell(from), Spot::Cell(to), 0);
    let back = lying_holds(&g, item::DAYPACK, item::WATER) == 0 && lying_holds(&g, item::HIKING_PACK, item::WATER) == 1;
    c.line(over && back && count(&g, item::WATER) == 0, "window: a thing is dragged from one into the other and back");

    // a container's thing goes into a section
    let mut items: Vec<Stack> = Vec::new();
    items.push(Stack { item: item::BATTERIES, count: 1 });
    survival_mut(&mut g).loot.container = Some(Container { title: "a box", items: items });
    frame(&mut g, &input(0, 0));
    let to = free_in(&g, day);
    drag(&mut g, &mut win, Spot::Found(0), Spot::Cell(to), 0);
    let empty = survival(&g).loot.container.as_ref().map_or(false, |b| b.items.is_empty());
    c.line(empty && lying_holds(&g, item::DAYPACK, item::BATTERIES) == 1 && count(&g, item::BATTERIES) == 0, "window: and one of a container into a section, both open beside each other");
    survival_mut(&mut g).loot.container = None;
    survival_mut(&mut g).bag_open = true;
    frame(&mut g, &input(0, 0));

    // E on a thing of one's own uses it, though full packs lie there
    let nails = survival(&g).bag.find(item::NAILS).unwrap_or(Cell::on(HANDS));
    let lay = state(survival(&g));
    win.mark = Spot::Cell(nails);
    press(&mut g, &mut win, KEY_E);
    c.line(on(&g, HANDS) == Some(item::NAILS) && lying_holds(&g, item::DAYPACK, item::BANDAGE) == 3 && lying_holds(&g, item::HIKING_PACK, item::BEANS) == 2 && lay != state(survival(&g)), "window: E on a marked thing of one's own uses it, and takes nothing from the ground");
    // and in a section takes all of that one
    win.mark = Spot::Cell(in_section(&g, day, item::CEREAL));
    press(&mut g, &mut win, KEY_E);
    let taken = count(&g, item::BANDAGE) == 3 && count(&g, item::CEREAL) == 1 && lying_holds(&g, item::HIKING_PACK, item::BEANS) == 2 && count(&g, item::BEANS) == 0;
    c.line(taken, "window: E in a section takes all of that one and nothing of the other");
    let emptied = {
        let view = survival(&g).window_view(people::Outfit::default());
        let l = win.layout(&view, FRAME.0, FRAME.1, hot_keys());
        view.shown.len() == 2 && l.all.len() == 1
    };
    c.line(emptied, "window: an emptied section stays, without a \"take all\"");

    // slots stay when the first is taken
    let before = survival(&g).loot.shown;
    let first = before[0];
    let kept = before[1];
    act(&mut g, Action::PickUp(first));
    let s = survival(&g);
    c.line(s.loot.shown[0] == 0 && s.loot.shown[1] == kept && s.loot.ground.iter().all(|t| t.id != first), "a garment keeps its slot when the one before it is taken");

    // one that is let fall with things in it is a section at once
    let worn = survival(&g).bag.find(item::HIKING_PACK).or(survival(&g).bag.find(item::DAYPACK));
    if let Some(cell) = worn {
        act(&mut g, Action::Drop(cell));
    }
    let s = survival(&g);
    let fallen = s.loot.ground.iter().any(|t| t.cargo.len() > 0 && s.loot.shown[0] == t.id);
    c.line(worn.is_some() && fallen, "one that is let fall with things in it has a section at once");
    press(&mut g, &mut win, KEY_I);
    c.line(!survival(&g).ui_open() && survival(&g).loot.shown == [0; SHOWN], "and I shuts the window as ever");

    // nine within reach that have things: eight sections, and a click takes the last slot for the ninth
    let mut g = game(Bag::new());
    let (x, y, z) = (g.ch.x, g.ch.y, g.ch.z);
    for _n in 0..SHOWN + 1 {
        survival_mut(&mut g).drop_parted(&filled(item::DAYPACK, &[(item::BEANS, 1)]), x, y, z);
    }
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let s = survival(&g);
    let rest = s.loot.ground.iter().map(|t| t.id).find(|id| !s.loot.shown.contains(id)).unwrap_or(0);
    let full = s.loot.shown.iter().all(|&i| i != 0);
    act(&mut g, Action::Open(rest));
    frame(&mut g, &input(0, 0));
    c.line(full && rest != 0 && survival(&g).loot.shown[SHOWN - 1] == rest, "with eight sections a click on a ninth takes the last slot");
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
    if let Some(c) = &s.loot.container {
        for t in c.items.iter() {
            n[t.item as usize] += t.count as u32;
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
        let k = below(rng, 4) as usize;
        if let Some(t) = s.lying(k) {
            if t.cargo.len() > 0 {
                let e = t.cargo[below(rng, t.cargo.len() as u32) as usize];
                return Cell::new(LYING + k as u8, e.x, e.y);
            }
        }
    }
    let place = below(rng, 19) as u8;
    if place < PLACES {
        return Cell::on(place);
    }
    let place = if place < PLACES + 8 { INSIDE + place - PLACES } else { LYING + below(rng, 4) as u8 };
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

// Everything that can change hands, as one number: one's own, what lies about and what is in it, and the open container.
fn state(s: &Survival) -> u32 {
    let mut n = layout(s);
    let mut add = |v: u32| n = n.wrapping_mul(1000003).wrapping_add(v);
    for e in s.bag.list.iter() {
        add((e.count as u32) * 2 + if e.turned { 1 } else { 0 });
    }
    for t in s.loot.ground.iter() {
        add(t.id);
        add((t.stack.item as u32) * 65536 + t.stack.count as u32);
        for e in t.cargo.iter() {
            add((e.item as u32) * 65536 + (e.count as u32) * 256 + (e.x as u32) * 16 + e.y as u32);
        }
    }
    if let Some(b) = &s.loot.container {
        for t in b.items.iter() {
            add((t.item as u32) * 65536 + t.count as u32);
        }
    }
    n
}

// What the window says of putting `n` of the thing at `from` down at `to`; None: there is nothing to say it of.
fn told(s: &Survival, from: Spot, to: Cell, turned: bool, n: u16) -> Option<Verdict> {
    let view = s.window_view(people::Outfit::default());
    let (item, count, was) = match from {
        Spot::Cell(cell) => {
            if view.named(cell) != cell || (cell == to) {
                return None;
            }
            let e = view.thing(cell)?;
            // (two alike that change places cannot be told from nothing)
            if to.place != 255 && item::def(e.item).stack == 1 && view.thing(view.named(to)).map_or(false, |o| o.item == e.item) {
                return None;
            }
            (e.item, e.count, e.turned)
        }
        Spot::Near(id) => {
            let mut found = None;
            for t in s.loot.ground.iter() {
                if t.id == id {
                    found = Some((t.stack.item, t.stack.count, false));
                }
            }
            found?
        }
        Spot::Found(i) => {
            let f = view.found?;
            if i >= f.items.len() {
                return None;
            }
            (f.items[i].item, f.items[i].count, false)
        }
        _ => return None,
    };
    let held = Held { from: from, item: item, count: count, turned: turned, was: was, grab: (0, 0) };
    if to == invwin::NOWHERE {
        // (a key of the hotbar)
        return Some(invwin::key_verdict(&view, &held));
    }
    Some(invwin::verdict(&view, &held, to, n))
}

// No stack is larger than a stack of its kind.
fn stacked(s: &Survival) -> bool {
    let mut ok = true;
    for e in s.bag.list.iter() {
        ok = ok && e.count <= item::def(e.item).stack;
    }
    for t in s.loot.ground.iter() {
        for e in t.cargo.iter() {
            ok = ok && e.count <= item::def(e.item).stack;
        }
    }
    ok
}

fn a_box(rng: &mut Rng) -> Container {
    let kinds = [(item::BEANS, 1), (item::NAILS, 40), (item::AMMO_9, 30), (item::BANDAGE, 3), (item::BAT, 1), (item::JACKET, 1), (item::WATER, 1), (item::MOSIN, 1)];
    let mut items: Vec<Stack> = Vec::new();
    for _n in 0..1 + below(rng, 4) {
        let k = kinds[below(rng, kinds.len() as u32) as usize];
        items.push(Stack { item: k.0, count: k.1 });
    }
    Container { title: "a box", items: items }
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
    survival_mut(&mut g).drop_parted(&filled(item::HIKING_PACK, &[(item::NAILS, 40), (item::WATER, 1)]), x, y, z);
    frame(&mut g, &input(0, 0));

    let mut want = totals(survival(&g));
    let mut rng = Rng::new(0x1ee7);
    let (mut moved, mut refused, mut picked, mut dropped, mut used, mut bad) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut asked, mut wrong, mut boxed, mut heaped) = (0u32, 0u32, 0u32, 0u32);
    let (mut across, mut most_shown) = (0u32, 0usize);
    for k in 0..6000u32 {
        // hungry, thirsty and hurt, so that eating and mending can happen; no wound, which would make rags of clothes
        {
            let s = survival_mut(&mut g);
            s.needs.food = 20.0;
            s.needs.water = 20.0;
            s.needs.health = 60.0;
            s.needs.bleeding = 0;
            s.foes.list.clear();
        }
        let what = below(&mut rng, 36);
        let mut key = 0;
        let mut wheel = 0;
        let mut a: Option<Action> = None;
        // now and then there is a container to take from
        if what == 33 && survival(&g).loot.container.is_none() {
            let b = a_box(&mut rng);
            for t in b.items.iter() {
                want[t.item as usize] += t.count as u32;
            }
            survival_mut(&mut g).loot.container = Some(b);
        }
        let mut said: Option<Verdict> = None;
        {
            let s = survival(&g);
            let from = some_cell(&mut rng, s);
            let to = some_cell(&mut rng, s);
            if what < 7 {
                // (with two sections or more, often from one into another)
                let held: Vec<usize> = (0..SHOWN).filter(|&k| s.lying(k).is_some()).collect();
                let (mut from, mut to) = (from, to);
                if held.len() > 1 && below(&mut rng, 3) == 0 {
                    let a = held[below(&mut rng, held.len() as u32) as usize];
                    let b = held[below(&mut rng, held.len() as u32) as usize];
                    if let Some(t) = s.lying(a) {
                        if t.cargo.len() > 0 {
                            let e = t.cargo[below(&mut rng, t.cargo.len() as u32) as usize];
                            from = Cell::new(LYING + a as u8, e.x, e.y);
                            to = Cell::new(LYING + b as u8, below(&mut rng, 4) as u8, below(&mut rng, 4) as u8);
                        }
                    }
                }
                let n = s.thing_in(from).map_or(1, |e| e.count);
                let n = if below(&mut rng, 3) == 0 { 1 + below(&mut rng, n as u32) as u16 } else { n };
                let turned = below(&mut rng, 2) == 0;
                said = told(s, Spot::Cell(from), to, turned, n);
                a = Some(Action::Move { from: from, to: to, turned: turned, count: n });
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
            } else if what == 20 {
                let n = s.thing_in(from).map_or(1, |e| e.count);
                a = Some(Action::DropPart(from, 1 + below(&mut rng, n as u32) as u16));
            } else if what == 34 {
                a = Some(Action::Select(invwin::NOWHERE));
            } else if what == 35 {
                key = KEY_BRAKE;
            } else if what >= 21 && what < 27 {
                if s.loot.ground.len() > 0 {
                    let t = &s.loot.ground[below(&mut rng, s.loot.ground.len() as u32) as usize];
                    let n = if below(&mut rng, 3) == 0 { 1 + below(&mut rng, t.stack.count as u32) as u16 } else { t.stack.count };
                    let turned = below(&mut rng, 2) == 0;
                    if what == 26 {
                        said = told(s, Spot::Near(t.id), invwin::NOWHERE, false, t.stack.count);
                        a = Some(Action::KeyGround { id: t.id, key: below(&mut rng, 9) as usize });
                    } else {
                        said = told(s, Spot::Near(t.id), to, turned, n);
                        a = Some(Action::TakeGround { id: t.id, to: to, turned: turned, count: n });
                    }
                }
            } else if what >= 27 && what < 33 {
                if let Some(b) = &s.loot.container {
                    if b.items.len() > 0 {
                        let i = below(&mut rng, b.items.len() as u32) as usize;
                        let n = if below(&mut rng, 3) == 0 { 1 + below(&mut rng, b.items[i].count as u32) as u16 } else { b.items[i].count };
                        let turned = below(&mut rng, 2) == 0;
                        if what == 32 {
                            said = told(s, Spot::Found(i), invwin::NOWHERE, false, b.items[i].count);
                            a = Some(Action::KeyFound { index: i, key: below(&mut rng, 9) as usize });
                        } else {
                            said = told(s, Spot::Found(i), to, turned, n);
                            a = Some(Action::TakeFound { index: i, to: to, turned: turned, count: n });
                        }
                    }
                }
            } else {
                wheel = if below(&mut rng, 2) == 0 { 1 } else { -1 };
            }
        }
        let before = layout(survival(&g));
        let was = state(survival(&g));
        // (what is left in a container that shuts stays with it: these have nowhere to keep it)
        let mut inside: Vec<Stack> = Vec::new();
        if let Some(b) = &survival(&g).loot.container {
            for t in b.items.iter() {
                inside.push(*t);
            }
        }
        let taking = match a {
            Some(Action::TakeAll) | Some(Action::TakeFound { .. }) | Some(Action::KeyFound { .. }) => true,
            _ => false,
        };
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
        most_shown = most_shown.max((0..SHOWN).filter(|&k| s.lying(k).is_some()).count());
        if let Some(Action::Move { from, to, .. }) = a {
            if from.place >= LYING && to.place >= LYING && from.place != to.place && state(s) != was {
                across += 1;
            }
        }
        if s.loot.container.is_some() {
            boxed += 1;
        } else if !taking {
            for t in inside.iter() {
                want[t.item as usize] -= (t.count as u32).min(want[t.item as usize]);
            }
        }
        if let Some(v) = said {
            asked += 1;
            if (v == Verdict::No) != (state(s) == was) {
                wrong += 1;
                if wrong == 1 {
                    println!("      the window's answer was wrong at action {} (kind {}): it said {}", k, what, if v == Verdict::No { "no" } else { "yes" });
                }
            }
        }
        if !stacked(s) {
            heaped += 1;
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
                    // (a bottle stays, empty)
                    if let Some(rest) = item::leaves(e.amount as u8) {
                        want[rest as usize] += 1;
                    }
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
    println!("      6000 actions: {} changed what is where, {} had no room, {} picked up, {} dropped, {} used up", moved, refused, picked, dropped, used);
    println!("      the window was asked {} times; a container was open after {}", asked, boxed);
    println!("      as many as {} garments showed their things; {} moves went from one into another", most_shown, across);
    c.line(bad == 0, "no thing is made or lost by 6000 random actions, on the body, on the ground and in containers");
    c.line(heaped == 0, "and no stack grows past a stack");
    c.line(asked > 1000 && wrong == 0, "the window says no exactly when doing it would change nothing");
    c.line(moved > 200 && refused > 0 && picked > 50 && dropped > 50 && used > 3 && boxed > 200, "which moved, refused, picked up, dropped and used");
    c.line(most_shown > 2 && across > 10, "also between garments that lie there");
}

pub fn run(c: &mut Check) {
    garments(c);
    hands(c);
    slung(c);
    taking(c);
    window(c);
    sections(c);
    many(c);
}
