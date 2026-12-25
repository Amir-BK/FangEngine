// What is fitted to the guns (docs/design/arms.md): the table of what fits, the numbers of a fitted gun, that nothing is made or lost by any
// of the moves, what the parts do to a shot, a reload and its noise, and the window's row of places under the gun, by mouse and keys.

use fang::batch::Batch;
use fang::host::{BUTTON_LEFT, KEY_1, KEY_BRAKE, KEY_E, KEY_I, KEY_M, KEY_R};
use fang::rng::Rng;
use survival::bag::{self, Bag, Cell, Stack, Verdict, FITTED, HANDS, INSIDE, LEGS};
use survival::craft;
use survival::fit::{self, Dest, Done, Fitted, Loaded};
use survival::item::{self, ItemId};
use survival::senses::NOISE_SHOT;
use survival::weapon;
use worldlib::game::Game;
use worldlib::invwin::{self, Held, Layout, Rect, Spot, Window};
use worldlib::people;
use worldlib::survive::{Action, EventKind, Survival};
use worldlib::survive_loot::Container;

use crate::harness::{frame, input, seen, survival, survival_mut, take_in_hand, Check};
use crate::inventory::{self, act, drag, drive, give, hot_keys, point, press, FRAME};

const PARTS: [ItemId; 7] = [item::SUPPRESSOR, item::MUFFLER, item::RED_DOT, item::SCOPE, item::FOREGRIP, item::BIPOD, item::BIG_MAGAZINE];
const GUNS: [ItemId; 10] = [item::PISTOL, item::SMG, item::AK, item::CARBINE, item::RIFLE, item::MOSIN, item::GARAND, item::SHOTGUN, item::CROSSBOW, item::REVOLVER];
const ROUNDS: [ItemId; 6] = [item::AMMO_9, item::AMMO_762, item::AMMO_556, item::AMMO_308, item::SHELLS, item::BOLTS];

fn below(rng: &mut Rng, n: u32) -> u32 {
    ((rng.next_f32() * (n as f32)) as u32).min(n - 1)
}

// ---- the rules ------------------------------------------------------------------------------------------------------

// The design's table, written again by the parts' places: (weapon, suppressor, homemade, red dot, scope, foregrip, bipod, magazine).
const TABLE: [(u8, [u8; 7]); 9] = [
    (weapon::PISTOL, [1, 1, 1, 0, 0, 0, 1]),
    (weapon::SMG, [1, 1, 1, 0, 1, 0, 1]),
    (weapon::AK, [1, 1, 1, 1, 1, 1, 1]),
    (weapon::CARBINE, [1, 1, 1, 1, 1, 1, 1]),
    (weapon::RIFLE, [1, 0, 0, 0, 0, 1, 0]),
    (weapon::MOSIN, [1, 0, 0, 1, 0, 1, 0]),
    (weapon::GARAND, [0, 0, 1, 0, 0, 1, 0]),
    (weapon::SHOTGUN, [0, 0, 1, 0, 0, 0, 0]),
    (weapon::CROSSBOW, [0, 0, 1, 1, 0, 0, 0]),
];

fn same(a: fit::Tuned, b: fit::Tuned) -> bool {
    a.noise.to_bits() == b.noise.to_bits() && a.flash == b.flash && a.magazine == b.magazine && a.reload.to_bits() == b.reload.to_bits() && a.sway.to_bits() == b.sway.to_bits() && a.climb.to_bits() == b.climb.to_bits() && a.bloom.to_bits() == b.bloom.to_bits() && a.stray.to_bits() == b.stray.to_bits() && a.scope == b.scope && a.dot == b.dot
}

fn with(part: ItemId) -> [Option<ItemId>; 4] {
    let mut on = [None; 4];
    on[fit::slot_of(part).unwrap_or(0)] = Some(part);
    on
}

fn rules(c: &mut Check) {
    let mut table = true;
    let mut plain = true;
    let mut words = true;
    for w in 0..weapon::COUNT as u8 {
        let mut row = [0u8; 7];
        for t in TABLE.iter() {
            if t.0 == w {
                row = t.1;
            }
        }
        for k in 0..PARTS.len() {
            table = table && fit::fits(w, PARTS[k]) == (row[k] == 1);
            table = table && (!fit::fits(w, PARTS[k]) || fit::has(w, fit::slot_of(PARTS[k]).unwrap_or(9)));
        }
        table = table && fit::takes_parts(w) == row.iter().any(|x| *x == 1);
        plain = plain && same(fit::tuned(w, [None; 4], false), fit::plain(w)) && same(fit::tuned(w, [None; 4], true), fit::plain(w));
        words = words && fit::no_fit_words(w).ends_with(match w { weapon::FISTS => "fists", weapon::NAIL_BAT => "nail bat", weapon::RIFLE => "hunting rifle", weapon::MOSIN => "Mosin-Nagant", weapon::GARAND => "Garand", weapon::WINCHESTER => "Winchester", weapon::SAWN_OFF => "sawn-off", weapon::SPEAR => "spear", _ => weapon::def(w).name });
    }
    let other = !fit::fits(weapon::PISTOL, item::BEANS) && fit::slot_of(item::BEANS).is_none() && PARTS.iter().all(|p| item::def(*p).kind == item::Kind::Part && fit::slot_of(*p).is_some());
    c.line(table && other, "fit: what goes on which gun is the design's table; revolver, Winchester, sawn-off and blades take nothing");
    c.line(plain && words, "fit: with nothing fitted every gun is what it was, to the bit; and each has its own words");

    let p = fit::plain(weapon::PISTOL);
    let a = fit::plain(weapon::AK);
    let s = fit::tuned(weapon::PISTOL, with(item::SUPPRESSOR), false);
    let r = fit::tuned(weapon::AK, with(item::SUPPRESSOR), false);
    let m = fit::tuned(weapon::PISTOL, with(item::MUFFLER), false);
    c.line(s.noise == p.noise * 0.35 && r.noise == a.noise * 0.5 && !s.flash && !r.flash && s.stray == 0.0 && m.noise == p.noise * 0.6 && !m.flash && m.stray == 0.004, "fit: a suppressor is heard 0.35 as far (rifles 0.5), the homemade one 0.6 and strays; neither flashes");
    let dot = fit::tuned(weapon::AK, with(item::RED_DOT), false);
    let scope = fit::tuned(weapon::AK, with(item::SCOPE), false);
    let grip = fit::tuned(weapon::AK, with(item::FOREGRIP), false);
    let up = fit::tuned(weapon::AK, with(item::BIPOD), false);
    let down = fit::tuned(weapon::AK, with(item::BIPOD), true);
    let big = fit::tuned(weapon::PISTOL, with(item::BIG_MAGAZINE), false);
    c.line(dot.dot && !dot.scope && dot.sway == 0.8 && scope.scope && !scope.dot && fit::plain(weapon::RIFLE).scope, "fit: the red dot sways 0.8 as much; the scope is a scope");
    c.line(grip.climb == a.climb * 0.7 && grip.bloom == 0.7 && grip.sway == 0.9 && same(up, a) && down.sway == 0.35 && down.climb == a.climb * 0.4, "fit: the foregrip climbs and blooms 0.7 as much; the bipod does its work only lying");
    c.line(big.magazine == p.magazine + p.magazine / 2 && big.reload == p.reload * 1.15, "fit: the extended magazine holds half as many again and takes 1.15 as long");
    c.line(fit::reload_amount(12, 18, 50) == 0 && fit::reload_amount(18, 12, 50) == 6 && fit::reload_amount(18, 0, 7) == 7 && fit::bloom_after(0.02, 1.0) == weapon::bloom_after_shot(0.02) && fit::bloom_after(0.18, 1.0) == weapon::BLOOM_MAX, "fit: a reload of more than fits puts in nothing, and the bloom grows as before");
}

// ---- nothing is made or lost ----------------------------------------------------------------------------------------

// Every item there is, wherever it is: in the bag, on a gun, on the ground, in the cupboard, loaded, shot.
struct Pure {
    fitted: Fitted,
    bag: Bag,
    loaded: Loaded,
    ground: [u32; item::COUNT],
    cupboard: [u32; item::COUNT],
    shot: [u32; item::COUNT],
}

impl Pure {
    fn totals(&self) -> [u32; item::COUNT] {
        let mut n = [0u32; item::COUNT];
        for i in 0..item::COUNT {
            n[i] = self.ground[i] + self.cupboard[i] + self.shot[i];
        }
        for e in self.bag.list.iter() {
            n[e.item as usize] += e.count as u32;
        }
        for w in 0..weapon::COUNT as u8 {
            for part in self.fitted.on(w) {
                if let Some(p) = part {
                    n[p as usize] += 1;
                }
            }
            if self.loaded[w as usize] > 0 {
                n[weapon::def(w).ammo as usize] += self.loaded[w as usize] as u32;
            }
        }
        n
    }
}

// The gun in the hands; None: none there.
fn held_gun(bag: &Bag) -> Option<u8> {
    let w = weapon::of_item(bag.hand().map(|e| e.item));
    if weapon::def(w).gun { Some(w) } else { None }
}

fn some_cell(rng: &mut Rng, bag: &Bag) -> Cell {
    if below(rng, 3) > 0 && bag.list.len() > 0 {
        return Cell::of(&bag.list[below(rng, bag.list.len() as u32) as usize]);
    }
    let place = below(rng, 16) as u8;
    if place < 8 { Cell::on(place) } else { Cell::new(place, below(rng, 8) as u8, below(rng, 10) as u8) }
}

fn pick(rng: &mut Rng, of: &[u32; item::COUNT]) -> Option<ItemId> {
    let mut there: Vec<ItemId> = Vec::new();
    for i in 0..item::COUNT {
        if of[i] > 0 {
            there.push(i as ItemId);
        }
    }
    if there.len() == 0 { None } else { Some(there[below(rng, there.len() as u32) as usize]) }
}

fn conserved(c: &mut Check) {
    let mut s = Pure { fitted: Fitted::new(), bag: Bag::new(), loaded: [0; weapon::COUNT], ground: [0; item::COUNT], cupboard: [0; item::COUNT], shot: [0; item::COUNT] };
    for what in [item::DAYPACK, item::VEST] {
        let _ = s.bag.add(what, 1);
    }
    for g in GUNS {
        s.ground[g as usize] += 1;
    }
    for p in PARTS {
        s.ground[p as usize] += 2;
    }
    for r in ROUNDS {
        s.ground[r as usize] += 120;
    }
    for junk in [item::BEANS, item::NAILS, item::MEDKIT, item::BANDAGE] {
        s.ground[junk as usize] += 12;
    }
    let want = s.totals();
    let mut rng = Rng::new(0x51f7);
    let (mut on, mut off, mut no_room, mut no_fit, mut fell, mut spilled, mut surplus) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut bad, mut changed, mut over, mut orphan) = (0u32, 0u32, 0u32, 0u32);
    for k in 0..100000u32 {
        let what = below(&mut rng, 24);
        let before = (s.fitted, s.bag.list.len(), s.loaded);
        let mut done = None;
        if what < 4 {
            // a part of the bag onto the gun in the hands, or anything onto it
            if let Some(w) = held_gun(&s.bag) {
                let mut from = some_cell(&mut rng, &s.bag);
                if below(&mut rng, 4) > 0 {
                    for i in 0..s.bag.list.len() {
                        let e = s.bag.list[(i + k as usize) % s.bag.list.len()];
                        if fit::slot_of(e.item).is_some() {
                            from = Cell::of(&e);
                            break;
                        }
                    }
                }
                done = Some(fit::put_on(&mut s.fitted, &mut s.bag, w, from));
                if done == Some(Done::Yes(None)) {
                    on += 1;
                }
            }
        } else if what < 6 {
            if let Some(w) = held_gun(&s.bag) {
                // (the magazine more often: its rounds come with it)
                let slot = if below(&mut rng, 2) == 0 { fit::MAGAZINE } else { below(&mut rng, 4) as usize };
                let to = match below(&mut rng, 3) {
                    0 => Dest::Room,
                    1 => Dest::Cell(some_cell(&mut rng, &s.bag), below(&mut rng, 2) == 0),
                    _ => Dest::Ground,
                };
                let rounds = s.loaded[w as usize];
                let d = fit::take_off(&mut s.fitted, &mut s.bag, &mut s.loaded, w, slot, to);
                done = Some(d);
                if let Done::Yes(fall) = d {
                    off += 1;
                    surplus += if s.loaded[w as usize] < rounds { 1 } else { 0 };
                    if let Some(p) = fall {
                        s.ground[p as usize] += 1;
                    }
                }
            }
        } else if what < 8 {
            // a gun into the hands
            let cell = some_cell(&mut rng, &s.bag);
            if s.bag.get(cell).map_or(false, |e| weapon::def(item::def(e.item).weapon).gun) {
                let mut home = None;
                let _ = s.bag.hold(cell, &mut home);
            }
        } else if what < 10 {
            // dropped, or put into the cupboard, with what is in it left where it is
            let cell = some_cell(&mut rng, &s.bag);
            if let Some(e) = s.bag.get(cell) {
                if !bag::is_clothing(e.item) {
                    let gun = weapon::def(item::def(e.item).weapon).gun;
                    // (guns stay a while, so that something gets fitted to them)
                    if !gun || below(&mut rng, 6) == 0 {
                        let n = s.bag.take(cell, 1 + below(&mut rng, e.count as u32) as u16);
                        if what == 8 {
                            s.ground[e.item as usize] += n as u32;
                        } else {
                            s.cupboard[e.item as usize] += n as u32;
                        }
                    }
                }
            }
        } else if what < 17 {
            // picked up, or taken from the cupboard
            let from_ground = what < 14;
            let got = pick(&mut rng, if from_ground { &s.ground } else { &s.cupboard });
            if let Some(i) = got {
                let have = if from_ground { s.ground[i as usize] } else { s.cupboard[i as usize] };
                let n = 1 + below(&mut rng, have.min(40));
                let n = s.bag.add(i, n as u16) as u32;
                if from_ground {
                    s.ground[i as usize] -= n;
                } else {
                    s.cupboard[i as usize] -= n;
                }
            }
        } else if what < 20 {
            if let Some(w) = held_gun(&s.bag) {
                let def = weapon::def(w);
                let n = fit::reload_amount(fit::tuned(w, s.fitted.on(w), false).magazine, s.loaded[w as usize], s.bag.count(def.ammo));
                s.bag.spend(def.ammo, n as u32);
                s.loaded[w as usize] += n;
            }
        } else if what < 22 {
            if let Some(w) = held_gun(&s.bag) {
                if s.loaded[w as usize] > 0 {
                    s.loaded[w as usize] -= 1;
                    s.shot[weapon::def(w).ammo as usize] += 1;
                }
            }
        } else if what == 22 {
            // every pocket full
            let junk = [item::BEANS, item::NAILS, item::BANDAGE][below(&mut rng, 3) as usize];
            let n = s.ground[junk as usize].min(200);
            let n = s.bag.add(junk, n as u16) as u32;
            s.ground[junk as usize] -= n;
        } else {
            // emptied again
            for junk in [item::BEANS, item::NAILS, item::BANDAGE] {
                s.ground[junk as usize] += s.bag.spend(junk, 60000);
            }
        }
        match done {
            Some(Done::NoRoom) => no_room += 1,
            Some(Done::NoFit) => no_fit += 1,
            _ => {}
        }
        if done.map_or(false, |d| !matches_yes(d)) && !(before.0 == s.fitted && before.1 == s.bag.list.len() && before.2 == s.loaded) {
            changed += 1;
        }
        let mut left: Vec<Stack> = Vec::new();
        let was = s.fitted;
        fit::let_go(&mut s.fitted, &mut s.bag, &mut s.loaded, &mut left);
        if was != s.fitted {
            fell += 1;
        }
        for t in left.iter() {
            spilled += 1;
            s.ground[t.item as usize] += t.count as u32;
        }
        if s.totals() != want {
            bad += 1;
            if bad == 1 {
                println!("      the count changed at move {} (kind {})", k, what);
            }
        }
        for w in 0..weapon::COUNT as u8 {
            // never more loaded than the gun holds; nothing on a gun nobody has
            if s.loaded[w as usize] > fit::tuned(w, s.fitted.on(w), false).magazine {
                over += 1;
            }
            if s.fitted.on(w).iter().any(|p| p.is_some()) && !s.bag.list.iter().any(|e| item::def(e.item).weapon == w) {
                orphan += 1;
            }
        }
    }
    println!("      100000 moves: {} put on, {} taken off ({} with rounds), {} no room, {} do not fit; {} let go, {} to the ground", on, off, surplus, no_room, no_fit, fell, spilled);
    c.line(bad == 0, "fit: no item is made or lost by 100000 random moves, in the bag, on the guns, loaded, on the ground and in a cupboard");
    c.line(changed == 0 && over == 0 && orphan == 0, "fit: a refused move changes nothing, no gun holds more than its magazine, and no part is on a gun nobody has");
    c.line(on > 500 && off > 200 && surplus > 5 && no_room > 20 && no_fit > 100 && fell > 50 && spilled > 5, "fit: which fitted, took off, gave back rounds, refused and let go");
}

fn matches_yes(d: Done) -> bool {
    match d {
        Done::Yes(_) => true,
        _ => false,
    }
}

// ---- in the game ----------------------------------------------------------------------------------------------------

// A game with the switch on, nobody about, and these things, a daypack on the back for them.
fn armed(things: &[(ItemId, u16)]) -> Game {
    let mut g = inventory::game(Bag::new());
    g.arms_on = true;
    frame(&mut g, &input(0, 0));
    give(&mut g, item::DAYPACK, 1);
    for t in things.iter() {
        give(&mut g, t.0, t.1);
    }
    frame(&mut g, &input(0, 0));
    g
}

fn cell_of(g: &Game, what: ItemId) -> Cell {
    survival(g).bag.find(what).unwrap_or(Cell::on(HANDS))
}

fn on_gun(g: &Game, w: u8, slot: usize) -> Option<ItemId> {
    survival(g).fitted.on(w)[slot]
}

fn has(g: &Game, what: ItemId) -> u32 {
    survival(g).bag.count(what)
}

fn idle(g: &mut Game, frames: u32) {
    for _i in 0..frames {
        survival_mut(g).foes.list.clear();
        frame(g, &input(0, 0));
    }
}

// One pull of the trigger; then: how far it was heard, and the spread of that step.
fn shot(g: &mut Game) -> (f64, f64) {
    idle(g, 260);
    survival_mut(g).heard = 0.0;
    frame(g, &input(0, BUTTON_LEFT));
    let s = survival(g);
    let out = (s.heard, s.fight.spread);
    frame(g, &input(0, 0));
    out
}

// The triangles of the flash: what is more in the step a shot leaves the gun in the hands than just before (the gun and its parts).
fn drawn_at_shot(g: &mut Game) -> usize {
    idle(g, 260);
    survival_mut(g).fight.marks.clear();
    let mut bare = Batch::new();
    survival(g).fight_props(g.ox, g.oy, &mut bare);
    frame(g, &input(0, BUTTON_LEFT));
    let s = survival_mut(g);
    s.fight.marks.clear();
    let mut out = Batch::new();
    survival(g).fight_props(g.ox, g.oy, &mut out);
    frame(g, &input(0, 0));
    out.triangle_count().saturating_sub(bare.triangle_count())
}

// Frames a reload takes, from R to the rounds being in.
fn reload_frames(g: &mut Game) -> u32 {
    idle(g, 30);
    frame(g, &input(KEY_R, 0));
    for n in 1..400 {
        frame(g, &input(0, 0));
        if seen(g, EventKind::Reloaded) > 0 {
            return n;
        }
    }
    0
}

fn effects(c: &mut Check) {
    let mut g = armed(&[(item::PISTOL, 1), (item::SUPPRESSOR, 1), (item::MUFFLER, 1), (item::BIG_MAGAZINE, 1), (item::AMMO_9, 60)]);
    let w = weapon::PISTOL;
    survival_mut(&mut g).fight.loaded[w as usize] = 12;
    let loud = shot(&mut g);
    let flashing = drawn_at_shot(&mut g);
    let at = cell_of(&g, item::SUPPRESSOR);
    act(&mut g, Action::Use(at));
    let fitted = on_gun(&g, w, fit::MUZZLE) == Some(item::SUPPRESSOR) && has(&g, item::SUPPRESSOR) == 0 && seen(&g, EventKind::PartOn) == 1;
    let quiet = shot(&mut g);
    let dark = drawn_at_shot(&mut g);
    c.line(dark == 0 && flashing > 0, "fit: the bare pistol's shot draws a flash, through the suppressor none");
    let at = cell_of(&g, item::MUFFLER);
    act(&mut g, Action::Use(at));
    let swapped = on_gun(&g, w, fit::MUZZLE) == Some(item::MUFFLER) && has(&g, item::SUPPRESSOR) == 1 && has(&g, item::MUFFLER) == 0;
    let home = shot(&mut g);
    c.line(fitted && swapped, "fit: used, a part goes onto the gun in the hands and what was there comes into the bag");
    c.line(loud.0 == NOISE_SHOT && quiet.0 == NOISE_SHOT * 0.35 && home.0 == NOISE_SHOT * 0.6, "fit: a shot is heard 950, 332 and 570 far");
    c.line((home.1 - loud.1 - 0.004).abs() < 1.0e-9 && quiet.1 == loud.1 && !survival(&g).tuned(w).flash, "fit: the homemade suppressor strays by 0.004 more, and there is no flash");

    survival_mut(&mut g).fight.loaded[w as usize] = 0;
    let short = reload_frames(&mut g);
    let at = cell_of(&g, item::BIG_MAGAZINE);
    act(&mut g, Action::Use(at));
    survival_mut(&mut g).fight.loaded[w as usize] = 0;
    let spare = has(&g, item::AMMO_9);
    let long = reload_frames(&mut g);
    let held = survival(&g).fight.loaded[w as usize] == 18 && spare - has(&g, item::AMMO_9) == 18;
    c.line(held && short >= 89 && short <= 92 && long >= 103 && long <= 106, &format!("fit: with the extended magazine 18 rounds go in, in {} frames for {}", long, short));
    let had = has(&g, item::AMMO_9);
    act(&mut g, Action::Use(Cell::new(FITTED, fit::MAGAZINE as u8, 0)));
    c.line(survival(&g).fight.loaded[w as usize] == 12 && has(&g, item::AMMO_9) == had + 6 && has(&g, item::BIG_MAGAZINE) == 1, "fit: taken off, its six surplus rounds come into the bag");
    // more loaded than it holds: a reload does nothing
    survival_mut(&mut g).fight.loaded[w as usize] = 18;
    idle(&mut g, 5);
    frame(&mut g, &input(KEY_R, 0));
    idle(&mut g, 120);
    c.line(survival(&g).fight.loaded[w as usize] == 18 && survival(&g).fight.reload_left == 0.0, "fit: a gun with more loaded than it holds is not reloaded, and nothing underflows");
    // a change in the middle of a reload breaks it off
    survival_mut(&mut g).fight.loaded[w as usize] = 0;
    idle(&mut g, 5);
    frame(&mut g, &input(KEY_R, 0));
    let going = survival(&g).fight.reload_left > 0.0;
    let at = cell_of(&g, item::BIG_MAGAZINE);
    act(&mut g, Action::Use(at));
    c.line(going && survival(&g).fight.reload_left == 0.0 && on_gun(&g, w, fit::MAGAZINE).is_some(), "fit: a reload under way starts over when a part goes on");

    // the foregrip and the bloom
    let mut g = armed(&[(item::SMG, 1), (item::FOREGRIP, 1), (item::AMMO_9, 30)]);
    let _ = take_in_hand(survival_mut(&mut g), item::SMG);
    survival_mut(&mut g).fight.loaded[weapon::SMG as usize] = 30;
    let _ = shot(&mut g);
    let bare = survival(&g).fight.bloom;
    let at = cell_of(&g, item::FOREGRIP);
    act(&mut g, Action::Use(at));
    let _ = shot(&mut g);
    let gripped = survival(&g).fight.bloom;
    c.line((bare - weapon::BLOOM_BASE - weapon::BLOOM_STEP).abs() < 1.0e-12 && (gripped - weapon::BLOOM_BASE - 0.7 * weapon::BLOOM_STEP).abs() < 1.0e-12, "fit: with a foregrip a shot blooms 0.7 as much");

    // the switch: off, nothing is fitted
    let mut g = inventory::game(Bag::new());
    give(&mut g, item::PISTOL, 1);
    give(&mut g, item::RED_DOT, 1);
    let at = cell_of(&g, item::RED_DOT);
    act(&mut g, Action::Use(at));
    let off = survival(&g).fitted.is_empty() && survival(&g).bag.hand().map(|e| e.item) == Some(item::RED_DOT);
    c.line(off && survival(&g).gun_in_hands().is_none() && survival(&g).window_view(people::Outfit::default()).gun.is_none() && survival(&g).craft_unlocked(12), "fit: without the arms switch a part is only taken in hand");

    // the fingerprint: the same with nothing on, another with something
    let same_as = |things: bool| {
        let mut g = armed(&[(item::PISTOL, 1), (item::RED_DOT, 1)]);
        if things {
            let at = cell_of(&g, item::RED_DOT);
            act(&mut g, Action::Use(at));
        } else {
            idle(&mut g, 1);
        }
        idle(&mut g, 2);
        g.fingerprint()[4]
    };
    c.line(same_as(false) == same_as(false) && same_as(false) != same_as(true), "fit: the fingerprint sees what is fitted");
}

// The last gun of a kind, gone: its parts come off.
fn letting_go(c: &mut Check) {
    let w = weapon::PISTOL;
    let fitted = |things: &[(ItemId, u16)]| {
        let mut g = armed(&[(item::PISTOL, 1), (item::RED_DOT, 1), (item::BIG_MAGAZINE, 1)]);
        for part in [item::RED_DOT, item::BIG_MAGAZINE] {
            let at = cell_of(&g, part);
            act(&mut g, Action::Use(at));
        }
        for t in things.iter() {
            give(&mut g, t.0, t.1);
        }
        survival_mut(&mut g).fight.loaded[w as usize] = 18;
        g
    };
    let mut g = fitted(&[]);
    frame(&mut g, &input(KEY_I, 0));
    act(&mut g, Action::Drop(Cell::on(HANDS)));
    let s = survival(&g);
    c.line(s.fitted.is_empty() && has(&g, item::RED_DOT) == 1 && has(&g, item::BIG_MAGAZINE) == 1 && has(&g, item::AMMO_9) == 6 && s.fight.loaded[w as usize] == 12 && s.bag.hand().is_none(), "fit: the gun dropped, its parts and surplus rounds are in the bag, not in the hands it left");
    let mut g = fitted(&[(item::NAILS, 2000)]);
    act(&mut g, Action::Drop(Cell::on(HANDS)));
    let s = survival(&g);
    let lies = |what: ItemId| s.loot.ground.iter().filter(|t| t.stack.item == what).map(|t| t.stack.count as u32).sum::<u32>();
    c.line(s.fitted.is_empty() && lies(item::RED_DOT) == 1 && lies(item::BIG_MAGAZINE) == 1 && lies(item::AMMO_9) == 6 && s.bag.hand().is_none(), "fit: with every pocket full they lie at the player's feet");
    // a second gun of the kind keeps them on
    let mut g = fitted(&[(item::PISTOL, 1)]);
    act(&mut g, Action::Drop(Cell::on(HANDS)));
    c.line(on_gun(&g, w, fit::SIGHT) == Some(item::RED_DOT), "fit: with another pistol in the bag they stay on");
    // no room for the rounds: the magazine stays on
    let mut g = fitted(&[(item::NAILS, 2000)]);
    act(&mut g, Action::Use(Cell::new(FITTED, fit::MAGAZINE as u8, 0)));
    let kept = on_gun(&g, w, fit::MAGAZINE).is_some() && survival(&g).fight.loaded[w as usize] == 18 && seen(&g, EventKind::NoRoom) == 1;
    c.line(kept, "fit: with no room for its rounds the extended magazine stays on");
    g.enable_survival();
    frame(&mut g, &input(0, 0));
    c.line(survival(&g).fitted.is_empty(), "fit: a new life starts with nothing fitted");
}

// What can change hands, one number: the bag, what is on the guns, what lies about, the open container, the loaded rounds.
fn state(s: &Survival) -> u64 {
    let mut n = 0u64;
    let mut add = |v: u64| n = n.wrapping_mul(1000003).wrapping_add(v);
    for e in s.bag.list.iter() {
        add((e.item as u64) << 40 | (e.count as u64) << 24 | (e.place as u64) << 16 | (e.x as u64) << 8 | (e.y as u64) << 1 | e.turned as u64);
    }
    for w in 0..weapon::COUNT as u8 {
        for part in s.fitted.on(w) {
            add(part.map_or(99, |p| p as u64));
        }
        add(s.fight.loaded[w as usize] as u64);
    }
    for t in s.loot.ground.iter() {
        add((t.id as u64) << 32 | (t.stack.item as u64) << 16 | t.stack.count as u64);
    }
    if let Some(b) = &s.loot.container {
        for t in b.items.iter() {
            add((t.item as u64) << 16 | t.count as u64);
        }
    }
    n
}

fn totals(s: &Survival) -> [u32; item::COUNT] {
    let mut n = [0u32; item::COUNT];
    for e in s.bag.list.iter() {
        n[e.item as usize] += e.count as u32;
    }
    for t in s.loot.ground.iter() {
        n[t.stack.item as usize] += t.stack.count as u32;
        for e in t.cargo.iter() {
            n[e.item as usize] += e.count as u32;
        }
    }
    if let Some(b) = &s.loot.container {
        for t in b.items.iter() {
            n[t.item as usize] += t.count as u32;
        }
    }
    for w in 0..weapon::COUNT as u8 {
        for part in s.fitted.on(w) {
            if let Some(p) = part {
                n[p as usize] += 1;
            }
        }
        if s.fight.loaded[w as usize] > 0 {
            n[weapon::def(w).ammo as usize] += s.fight.loaded[w as usize] as u32;
        }
    }
    n
}

// A cell of one's own, or a place of the gun.
fn any_cell(rng: &mut Rng, s: &Survival) -> Cell {
    let pick = below(rng, 10);
    if pick < 3 {
        Cell::new(FITTED, below(rng, 4) as u8, 0)
    } else if pick == 3 {
        Cell::on(HANDS)
    } else {
        some_cell(rng, &s.bag)
    }
}

// What the window says of letting the thing at `from` go on `to`.
fn told(s: &Survival, from: Spot, to: Cell, turned: bool) -> Option<Verdict> {
    let view = s.window_view(people::Outfit::default());
    let (what, count, was) = match from {
        Spot::Cell(cell) => {
            if view.named(cell) != cell || cell == to {
                return None;
            }
            let e = view.thing(cell)?;
            (e.item, e.count, e.turned)
        }
        Spot::Near(id) => {
            let t = view.near_of(id)?;
            (t.item, t.count, false)
        }
        _ => return None,
    };
    Some(invwin::verdict(&view, &Held { from: from, item: what, count: count, turned: turned, was: was, grab: (0, 0) }, to, count))
}

// Thousands of the game's own actions and frames, shots and reloads among them.
fn played(c: &mut Check) {
    let mut g = armed(&[(item::PISTOL, 1), (item::AK, 1), (item::MOSIN, 1), (item::REVOLVER, 1), (item::AMMO_9, 60), (item::AMMO_762, 60), (item::AMMO_308, 20)]);
    give(&mut g, item::TACTICAL_PACK, 1);
    for p in PARTS {
        give(&mut g, p, 1);
    }
    give(&mut g, item::NAILS, 60);
    frame(&mut g, &input(0, 0));
    let mut want = totals(survival(&g));
    let mut rng = Rng::new(0xf17);
    let (mut asked, mut wrong, mut bad, mut shots, mut on, mut off, mut refused) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for k in 0..6000u32 {
        {
            let s = survival_mut(&mut g);
            s.foes.list.clear();
            s.needs.health = 100.0;
            s.needs.stamina = 100.0;
        }
        let what = below(&mut rng, 32);
        let mut key = 0;
        let mut buttons = 0;
        let mut a: Option<Action> = None;
        let mut said = None;
        {
            let s = survival(&g);
            let mut from = any_cell(&mut rng, s);
            let mut to = any_cell(&mut rng, s);
            // more often than chance would have it: a part to its place, or what is on the gun somewhere
            let part = s.bag.list.iter().skip(below(&mut rng, s.bag.list.len().max(1) as u32) as usize).find(|e| fit::slot_of(e.item).is_some()).copied();
            if below(&mut rng, 3) == 0 {
                if let Some(e) = part {
                    from = Cell::of(&e);
                    to = if below(&mut rng, 3) == 0 { Cell::on(HANDS) } else { Cell::new(FITTED, fit::slot_of(e.item).unwrap_or(0) as u8, 0) };
                }
            }
            if what < 6 {
                let n = s.thing_in(from).map_or(1, |e| e.count);
                let turned = below(&mut rng, 2) == 0;
                // (two things alike change places without anything changing)
                let alike = match (s.thing_in(from), s.thing_in(to)) {
                    (Some(a), Some(b)) => a.item == b.item && a.count == b.count,
                    _ => false,
                };
                said = if alike { None } else { told(s, Spot::Cell(from), to, turned) };
                a = Some(Action::Move { from: from, to: to, turned: turned, count: n });
            } else if what < 9 {
                a = Some(Action::Use(from));
            } else if what == 9 {
                a = Some(if below(&mut rng, 2) == 0 { Action::Hold(from) } else { Action::Bind(below(&mut rng, 9) as usize, from) });
            } else if what == 10 {
                a = Some(if below(&mut rng, 2) == 0 { Action::Drop(from) } else { Action::DropPart(from, 1) });
            } else if what < 15 {
                if s.loot.ground.len() > 0 {
                    let t = &s.loot.ground[below(&mut rng, s.loot.ground.len() as u32) as usize];
                    if what < 13 {
                        a = Some(Action::PickUp(t.id));
                    } else {
                        said = told(s, Spot::Near(t.id), to, false);
                        a = Some(Action::TakeGround { id: t.id, to: to, turned: false, count: t.stack.count });
                    }
                }
            } else if what == 15 {
                key = KEY_1 << below(&mut rng, 4);
            } else if what == 16 {
                key = KEY_I;
            } else if what == 17 {
                key = KEY_R;
            } else if what < 22 {
                buttons = BUTTON_LEFT;
            } else if what == 22 {
                key = KEY_E;
            } else if what == 23 {
                key = KEY_BRAKE;
            } else if what == 24 {
                if let Some(b) = &s.loot.container {
                    if b.items.len() > 0 {
                        let i = below(&mut rng, b.items.len() as u32) as usize;
                        a = Some(Action::TakeFound { index: i, to: to, turned: false, count: b.items[i].count });
                    }
                }
            }
        }
        if what >= 25 {
            // a gun of the bag into the hands; now and then rounds found in it and a container with parts in it
            let s = survival_mut(&mut g);
            let gun = [item::PISTOL, item::AK, item::MOSIN, item::REVOLVER][below(&mut rng, 4) as usize];
            let _ = take_in_hand(s, gun);
            let w = s.weapon();
            if weapon::def(w).gun && s.fight.loaded[w as usize] == 0 {
                s.fight.loaded[w as usize] = 4;
                want[weapon::def(w).ammo as usize] += 4;
            }
            if s.loot.container.is_none() && below(&mut rng, 4) == 0 {
                let items = vec![Stack { item: PARTS[below(&mut rng, 7) as usize], count: 1 }, Stack { item: item::AMMO_762, count: 10 }];
                for t in items.iter() {
                    want[t.item as usize] += t.count as u32;
                }
                s.loot.container = Some(Container { title: "a box", items: items });
            }
        }
        let mut inside = [0u32; item::COUNT];
        if let Some(b) = &survival(&g).loot.container {
            for t in b.items.iter() {
                inside[t.item as usize] += t.count as u32;
            }
        }
        let was = state(survival(&g));
        let taking = match a {
            Some(Action::TakeFound { .. }) => true,
            _ => key == KEY_E,
        };
        if let Some(a) = a {
            survival_mut(&mut g).act(a);
        }
        frame(&mut g, &input(key, buttons));
        let s = survival(&g);
        // (what is left in a container that shuts stays with it: these have nowhere to keep it)
        if s.loot.container.is_none() && !taking {
            for i in 0..item::COUNT {
                want[i] -= inside[i].min(want[i]);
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
        for e in s.events.iter() {
            if e.kind == EventKind::Shot {
                shots += 1;
                let ammo = weapon::def(e.amount as u8).ammo as usize;
                want[ammo] -= 1.min(want[ammo]);
            } else if e.kind == EventKind::PartOn {
                on += 1;
            } else if e.kind == EventKind::PartOff {
                off += 1;
            } else if e.kind == EventKind::NoRoom || e.kind == EventKind::NoFit {
                refused += 1;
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
        for e in survival(&g).events.iter() {
            if e.kind == EventKind::Shot {
                let ammo = weapon::def(e.amount as u8).ammo as usize;
                want[ammo] -= 1.min(want[ammo]);
            }
        }
    }
    println!("      6000 actions: {} put on, {} taken off, {} shots, {} refused; the window was asked {} times", on, off, shots, refused, asked);
    c.line(bad == 0, "fit: no item is made or lost by 6000 actions of the game, shots and reloads among them");
    c.line(asked > 500 && wrong == 0, "fit: the window says no exactly when doing it would change nothing");
    c.line(on > 30 && off > 10 && shots > 20 && refused > 30, "fit: which fitted, took off, shot and refused");
}

// ---- the window -----------------------------------------------------------------------------------------------------

fn place(slot: usize) -> Spot {
    Spot::Cell(Cell::new(FITTED, slot as u8, 0))
}

fn double(g: &mut Game, win: &mut Window, spot: Spot) {
    point(g, win, spot, 0);
    for _n in 0..2 {
        drive(g, win, &input(0, BUTTON_LEFT));
        drive(g, win, &input(0, 0));
    }
    drive(g, win, &input(0, 0));
    drive(g, win, &input(0, 0));
}

fn click(g: &mut Game, win: &mut Window, spot: Spot) {
    point(g, win, spot, 0);
    point(g, win, spot, BUTTON_LEFT);
    drive(g, win, &input(0, 0));
    drive(g, win, &input(0, 0));
    drive(g, win, &input(0, 0));
}

fn layout(g: &Game, size: (i32, i32)) -> Layout {
    let view = survival(g).window_view(people::Outfit::default());
    let mut keys = hot_keys();
    for i in 0..9 {
        keys[i].y = size.1 - 80;
    }
    Layout::new(&view, size.0, size.1, keys, [0, 0])
}

fn window(c: &mut Check) {
    let w = weapon::PISTOL;
    let mut g = armed(&[(item::PISTOL, 1), (item::SUPPRESSOR, 1), (item::RED_DOT, 1), (item::SCOPE, 1)]);
    let mut win = Window::new();
    press(&mut g, &mut win, KEY_I);
    let row = layout(&g, FRAME).pane(FITTED).map_or(false, |p| p.cols == 4 && p.rows == 1);
    let at = cell_of(&g, item::RED_DOT);
    drag(&mut g, &mut win, Spot::Cell(at), place(fit::SIGHT), 0);
    let dragged = on_gun(&g, w, fit::SIGHT) == Some(item::RED_DOT) && has(&g, item::RED_DOT) == 0;
    c.line(row && dragged, "fit window: under a pistol in the hands are four places, and a part dragged to one goes on");
    let at = cell_of(&g, item::SUPPRESSOR);
    let view = |g: &Game, from: Spot, to: Cell| told(survival(g), from, to, false);
    let wrong_place = view(&g, Spot::Cell(at), Cell::new(FITTED, fit::RAIL as u8, 0)) == Some(Verdict::No);
    let right_place = view(&g, Spot::Cell(at), Cell::new(FITTED, fit::MUZZLE as u8, 0)) == Some(Verdict::Fits);
    let onto_gun = view(&g, Spot::Cell(at), Cell::on(HANDS)) == Some(Verdict::Fits);
    c.line(wrong_place && right_place && onto_gun, "fit window: green on its place and on the gun, red elsewhere");
    drag(&mut g, &mut win, Spot::Cell(at), Spot::Cell(Cell::on(HANDS)), 0);
    c.line(on_gun(&g, w, fit::MUZZLE) == Some(item::SUPPRESSOR) && survival(&g).weapon() == w, "fit window: dragged onto the gun itself it goes on, and the gun stays in the hands");
    click(&mut g, &mut win, place(fit::MUZZLE));
    c.line(on_gun(&g, w, fit::MUZZLE).is_none() && has(&g, item::SUPPRESSOR) == 1, "fit window: a click on what is on the gun takes it off");
    let free = Cell::new(INSIDE + LEGS, 4, 1);
    drag(&mut g, &mut win, place(fit::SIGHT), Spot::Cell(free), 0);
    c.line(on_gun(&g, w, fit::SIGHT).is_none() && survival(&g).bag.find(item::RED_DOT) == Some(free), "fit window: dragged off it comes off into the cell it was let go on");
    double(&mut g, &mut win, Spot::Cell(free));
    let again = on_gun(&g, w, fit::SIGHT) == Some(item::RED_DOT);
    let scope = cell_of(&g, item::SCOPE);
    let before = state(survival(&g));
    act(&mut g, Action::Use(scope));
    c.line(again && seen(&g, EventKind::NoFit) == 1 && state(survival(&g)) == before, "fit window: a double click fits; a scope does not go on a pistol, and the game says so");
    drag(&mut g, &mut win, place(fit::SIGHT), Spot::Near(u32::MAX), 0);
    drag(&mut g, &mut win, place(fit::SIGHT), Spot::Ground, 0);
    let lies = survival(&g).loot.ground.iter().any(|t| t.stack.item == item::RED_DOT);
    c.line(on_gun(&g, w, fit::SIGHT).is_none() && lies, "fit window: dragged to the ground it falls there");

    // by keys: the arrows reach the places, Enter takes off, X drops
    let at = cell_of(&g, item::SUPPRESSOR);
    act(&mut g, Action::Use(at));
    win.mark = place(fit::MUZZLE);
    press(&mut g, &mut win, KEY_E);
    let enter = on_gun(&g, w, fit::MUZZLE).is_none() && has(&g, item::SUPPRESSOR) == 1;
    let at = cell_of(&g, item::SUPPRESSOR);
    act(&mut g, Action::Use(at));
    win.mark = place(fit::MUZZLE);
    press(&mut g, &mut win, KEY_BRAKE);
    let x = on_gun(&g, w, fit::MUZZLE).is_none() && survival(&g).loot.ground.iter().any(|t| t.stack.item == item::SUPPRESSOR);
    win.mark = Spot::Cell(Cell::on(HANDS));
    press(&mut g, &mut win, fang::host::KEY_DOWN);
    let reached = match win.mark {
        Spot::Cell(cell) => cell.place == FITTED,
        _ => false,
    };
    c.line(enter && x && reached, "fit window: by keys the arrows reach the places, Enter takes a part off and X drops it");

    // carried with M, off a place and onto one
    let mut g2 = armed(&[(item::PISTOL, 1), (item::RED_DOT, 1)]);
    let mut win2 = Window::new();
    press(&mut g2, &mut win2, KEY_I);
    let free = Cell::new(INSIDE + LEGS, 3, 1);
    win2.mark = Spot::Cell(cell_of(&g2, item::RED_DOT));
    press(&mut g2, &mut win2, KEY_M);
    win2.mark = place(fit::SIGHT);
    press(&mut g2, &mut win2, KEY_M);
    let by_m = on_gun(&g2, w, fit::SIGHT) == Some(item::RED_DOT);
    press(&mut g2, &mut win2, KEY_M);
    win2.mark = Spot::Cell(free);
    press(&mut g2, &mut win2, KEY_M);
    c.line(by_m && on_gun(&g2, w, fit::SIGHT).is_none() && survival(&g2).bag.find(item::RED_DOT) == Some(free), "fit window: M carries a part onto a place and off it");

    // what lies on the ground goes onto no gun
    let id = survival(&g).loot.ground.iter().find(|t| t.stack.item == item::SUPPRESSOR).map_or(0, |t| t.id);
    let before = state(survival(&g));
    let red = view(&g, Spot::Near(id), Cell::new(FITTED, 0, 0)) == Some(Verdict::No);
    act(&mut g, Action::TakeGround { id: id, to: Cell::new(FITTED, 0, 0), turned: false, count: 1 });
    c.line(red && state(survival(&g)) == before, "fit window: a part on the ground is picked up first");

    // a gun that takes nothing has no places, and says no
    let mut g = armed(&[(item::REVOLVER, 1), (item::RED_DOT, 1)]);
    let none = layout(&g, FRAME).pane(FITTED).is_none();
    let at = cell_of(&g, item::RED_DOT);
    let before = state(survival(&g));
    act(&mut g, Action::Move { from: at, to: Cell::on(HANDS), turned: false, count: 1 });
    c.line(none && seen(&g, EventKind::NoFit) == 1 && state(survival(&g)) == before, "fit window: a revolver has no places, and a red dot dragged onto it stays");

    // in any frame, with an AK in the hands
    let mut g = armed(&[(item::AK, 1), (item::SUPPRESSOR, 1)]);
    let _ = take_in_hand(survival_mut(&mut g), item::AK);
    give(&mut g, item::HIKING_PACK, 1);
    let mut fits = true;
    for size in [(1280, 720), (1920, 1080), (500, 900), (800, 600), (2560, 1080), (640, 360)] {
        let l = layout(&g, size);
        let inside = |r: Rect| r.x >= 0 && r.y >= 0 && r.x + r.w <= size.0 && r.y + r.h <= size.1;
        fits = fits && l.pane(FITTED).map_or(false, |p| inside(p.at)) && inside(l.info);
        let apart = |a: Rect, b: Rect| a.x >= b.x + b.w || b.x >= a.x + a.w || a.y >= b.y + b.h || b.y >= a.y + a.h;
        if let Some(mine) = l.pane(FITTED) {
            for p in l.panes.iter() {
                fits = fits && (p.place == FITTED || p.column != invwin::MIDDLE || apart(p.at, mine.at));
            }
            fits = fits && apart(mine.at, l.info) && apart(mine.at, l.foot);
        }
        if !fits {
            println!("      does not fit: {} x {}", size.0, size.1);
            break;
        }
    }
    c.line(fits, "fit window: in frames from 640 x 360 to 2560 x 1080 the places overlap nothing");
}

// The homemade suppressor: the thirteenth recipe, at a bench.
fn recipe(c: &mut Check) {
    let r = craft::def(12);
    let parts = r.part_count == 2 && r.parts[0].item == item::SCRAP && r.parts[0].count == 2 && r.parts[1].item == item::TAPE && r.parts[1].count == 1;
    c.line(parts && r.surface == craft::SURFACE_BENCH && r.out == craft::Output::Item(item::MUFFLER, 1) && craft::find("muffler") == Some(12) && craft::def(11).key == "scrap_hatchet", "fit: the homemade suppressor is made at a bench from 2 scrap and 1 tape");
}

pub fn run(c: &mut Check) {
    rules(c);
    conserved(c);
    effects(c);
    letting_go(c);
    played(c);
    window(c);
    recipe(c);
}
