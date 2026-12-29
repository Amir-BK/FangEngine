// The newer weapons (docs/design/arms.md): that no weapon and no item falls through to somebody else's numbers or shape, that with the switch off every
// room and every body gives what it gave before them, and that with it on each new thing turns up about as often as the table says.

use fang::batch::{Batch, MAT_PLAIN};
use fang::math::Vec3;
use survival::fit;
use survival::item;
use survival::loot::{self, Rolled};
use survival::{ballistics, breaking, weapon};
use worldlib::strikes;
use worldlib::survive_held::{bipod_place, build_weapon, grip_place, gun_hold, muzzle_of, sight_place};
use worldlib::survive_loot::{place_arms, roll_for, roll_with, shaped};
use worldlib::survive_sights::gun_of;
use worldlib::survive_sounds::{shot_name, swing_name};

use crate::harness::{survival, survival_mut, Check};
use crate::sights::fresh;

// What `rooms` and `bodies` give on a tree without any of these. (The rooms' is that of 926e0908, with more packs in homes and places. Whoever changes
// what rooms hold has it printed below, and takes it once the same comes out with the change alone.)
const ROOMS_BEFORE: u64 = 0xe76ea7a704afbf59;
const BODIES_BEFORE: u64 = 0xb82f22771715818d;

fn fold(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(0x100000001b3)
}

fn pieces() -> Vec<u8> {
    vec![loot::WARDROBE, loot::DRESSER, loot::DESK, loot::TABLE, loot::COUNTER, loot::FRIDGE, loot::TV, loot::NIGHTSTAND, loot::BASIN]
}

fn room_seed(n: u32) -> u32 {
    n.wrapping_mul(0x9E3779B1) ^ 0x41ace
}

fn rooms() -> u64 {
    let kinds = pieces();
    let mut out: Vec<Rolled> = Vec::new();
    let mut h = 0xcbf29ce484222325u64;
    for kind in 0..128u8 {
        for n in 0..600u32 {
            roll_for(room_seed(n), kind, &kinds, &mut out);
            if kind >= worldlib::bunker::HUT && kind <= worldlib::bunker::PUMPS || kind >= worldlib::church::NAVE && kind <= worldlib::church::BELFRY {
                out.clear(); // (rooms that there were none of then)
            }
            h = fold(h, out.len() as u64);
            for r in out.iter() {
                h = fold(h, ((r.stack.item as u64) << 40) | ((r.stack.count as u64) << 16) | (r.at as u64 & 0xffff));
            }
        }
    }
    h
}

fn bodies() -> u64 {
    let mut out = Vec::new();
    let mut h = 0xcbf29ce484222325u64;
    for kind in 0..8u8 {
        for n in 0..4000u32 {
            loot::body_contents(n.wrapping_mul(0x9E3779B1) ^ 0xb0d7, kind, false, &mut out);
            h = fold(h, out.len() as u64);
            for s in out.iter() {
                h = fold(h, ((s.item as u64) << 16) | s.count as u64);
            }
        }
    }
    h
}

// ---- every one has a line of its own --------------------------------------------------------------------------------------

// What of weapon `w` falls through to "anything else".
fn missing(w: u8) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    let d = weapon::def(w);
    if w != weapon::RIFLE && d.name == "rifle" {
        out.push("numbers");
    }
    if d.gun {
        for (there, what) in [(ballistics::load_of(w).is_some(), "load"), (ballistics::zeros_of(w).is_some(), "zeros"), (ballistics::climb_of(w).is_some(), "climb"), (muzzle_of(w).is_some(), "muzzle"), (gun_hold(w).is_some(), "stance"), (gun_of(w).is_some(), "sights"), (shot_name(w).is_some(), "sound")] {
            if !there {
                out.push(what);
            }
        }
    } else {
        if breaking::row_of(w).is_none() {
            out.push("blows");
        }
        // (the fists' blows are clips)
        if w != weapon::FISTS && strikes::keys_of(w, 0).is_none() {
            out.push("stance");
        }
        if swing_name(w).is_none() {
            out.push("sound");
        }
    }
    out
}

// A gun that takes a part has a place for it.
fn places(w: u8) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for (takes, there, what) in [
        (fit::has(w, fit::SIGHT), sight_place(w).is_some(), "place for a sight"),
        (fit::fits(w, item::FOREGRIP), grip_place(w).is_some(), "place for a foregrip"),
        (fit::fits(w, item::BIPOD), bipod_place(w).is_some(), "place for a bipod"),
    ] {
        if takes && !there {
            out.push(what);
        }
    }
    out
}

fn points(w: u8) -> Vec<u32> {
    let mut b = Batch::new();
    build_weapon(&mut b, w, Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
    let mut out = Vec::new();
    for v in b.positions.iter() {
        out.push(v.x.to_bits());
        out.push(v.y.to_bits());
        out.push(v.z.to_bits());
    }
    out
}

fn own_lines(c: &mut Check) {
    let mut bare: Vec<String> = Vec::new();
    for w in 0..weapon::COUNT as u8 {
        for what in missing(w).into_iter().chain(places(w)) {
            bare.push(format!("{} {}", weapon::def(w).name, what));
        }
    }
    c.line(bare.is_empty(), &format!("every weapon has numbers, a load, sights, blows, a stance and a sound of its own ({})", bare.join(", ")));
    let shots = std::fs::read_to_string("sounds/gun.presets").unwrap_or(String::new());
    let swings = std::fs::read_to_string("sounds/blow.presets").unwrap_or(String::new());
    let mut unheard: Vec<&str> = Vec::new();
    for w in 0..weapon::COUNT as u8 {
        let (name, file) = if weapon::def(w).gun { (shot_name(w), &shots) } else { (swing_name(w), &swings) };
        if !name.map_or(false, |n| file.lines().any(|l| l.trim_end() == format!("preset {}", n))) {
            unheard.push(weapon::def(w).name);
        }
    }
    c.line(unheard.is_empty(), &format!("and its sound is in sounds/ ({})", unheard.join(", ")));
    let all: Vec<Vec<u32>> = (1..weapon::COUNT as u8).map(points).collect();
    let mut alike: Vec<String> = Vec::new();
    for i in 0..all.len() {
        if all[i].is_empty() {
            alike.push(format!("{} is not drawn", weapon::def(i as u8 + 1).name));
        }
        for k in 0..i {
            if all[i] == all[k] {
                alike.push(format!("{} as {}", weapon::def(i as u8 + 1).name, weapon::def(k as u8 + 1).name));
            }
        }
    }
    c.line(alike.is_empty(), &format!("every weapon is drawn, each unlike the others ({})", alike.join(", ")));
    let mut slabs: Vec<&str> = Vec::new();
    let mut nameless = 0;
    for id in 0..item::COUNT as u8 {
        let mut b = Batch::new();
        if !shaped(&mut b, 0.0, 0.0, 0.0, 0.0, id) || b.positions.is_empty() {
            slabs.push(item::def(id).name);
        }
        if id != item::DIRTY_CLOTHES && item::def(id).name == "Dirty clothes" {
            nameless += 1;
        }
    }
    c.line(slabs.is_empty() && nameless == 0, &format!("every item has a name and a shape of its own on the ground ({})", slabs.join(", ")));
    let mut of: Vec<u8> = (0..item::COUNT as u8).map(|id| item::def(id).weapon).filter(|w| *w != weapon::FISTS).collect();
    of.sort();
    c.line(of == (1..weapon::COUNT as u8).collect::<Vec<u8>>(), "and every weapon is one item");
}

// The look thins out what is plain between the camera and the player (look.frag). It leaves what one holds alone: outdoors no triangle of that is
// plain. Indoors, where another rule clears the view, it is as it was made.
fn whole(c: &mut Check) {
    let mut thinned: Vec<&str> = Vec::new();
    for w in [weapon::BAT, weapon::MACHETE, weapon::FIRE_AXE, weapon::CROWBAR, weapon::SLEDGE, weapon::AK] {
        let mut g = fresh(w);
        let mut plain = [0usize; 2];
        for i in 0..2 {
            survival_mut(&mut g).player.indoors = i == 1;
            let mut b = Batch::new();
            survival(&g).fight_props(g.ox, g.oy, &mut b);
            plain[i] = b.mats.iter().filter(|m| **m == MAT_PLAIN).count();
        }
        if plain[0] > 0 || plain[1] == 0 {
            thinned.push(weapon::def(w).name);
        }
    }
    c.line(thinned.is_empty(), &format!("outdoors what one holds is drawn whole, whatever way the camera looks at it ({})", thinned.join(", ")));
}

// ---- where they are found -------------------------------------------------------------------------------------------------

const ROOMS: u32 = 20000;

fn same(a: &Rolled, b: &Rolled) -> bool {
    a.stack.item == b.stack.item && a.stack.count == b.stack.count && a.at == b.at
}

fn found(c: &mut Check) {
    let kinds = pieces();
    let (mut plain, mut with): (Vec<Rolled>, Vec<Rolled>) = (Vec::new(), Vec::new());
    let (mut moved, mut two, mut empty_gun, mut off) = (0, 0, 0, Vec::new());
    let mut there = [false; item::COUNT];
    for kind in 0..128u8 {
        let list = place_arms(kind);
        let mut count = [0u32; item::COUNT];
        for n in 0..ROOMS {
            roll_for(room_seed(n), kind, &kinds, &mut plain);
            roll_with(room_seed(n), kind, &kinds, true, &mut with);
            if with.len() < plain.len() || (0..plain.len()).any(|i| !same(&plain[i], &with[i])) {
                moved += 1;
                continue;
            }
            let more = &with[plain.len()..];
            if more.is_empty() {
                continue;
            }
            let first = item::def(more[0].stack.item);
            let gun = first.kind == item::Kind::Weapon && weapon::def(first.weapon).gun;
            if more.len() > if gun { 2 } else { 1 } {
                two += 1;
            }
            if gun && (more.len() != 2 || more[1].stack.item != weapon::def(first.weapon).ammo || more[1].stack.count == 0) {
                empty_gun += 1;
            }
            count[more[0].stack.item as usize] += 1;
        }
        for id in 0..item::COUNT {
            let want = list.iter().filter(|e| e.0 as usize == id).map(|e| e.1).sum::<u32>() * (ROOMS / 1000);
            let slack = want / 5 + 15;
            if (want == 0 && count[id] != 0) || (want > 0 && (count[id] + slack < want || count[id] > want + slack)) {
                off.push(format!("kind {}: {} in {} of {}, not {}", kind, item::def(id as u8).name, count[id], ROOMS, want));
            }
            there[id] = there[id] || count[id] > 0;
        }
    }
    c.line(moved == 0, "with the newer weapons on, what a room holds besides is where it was and what it was");
    c.line(two == 0 && empty_gun == 0, "at most one of them in a room, a gun with a pile of its rounds");
    if !off.is_empty() {
        println!("      {}", off.join("; "));
    }
    c.line(off.is_empty(), "each turns up about as often as the table says, and nowhere else");
    let never: Vec<&str> = (item::AK..=item::BIG_MAGAZINE).filter(|id| !there[*id as usize] && *id != item::MUFFLER).map(|id| item::def(id).name).collect();
    c.line(never.is_empty() && !there[item::MUFFLER as usize], &format!("every one can be found, but the scrap suppressor, which is made ({})", never.join(", ")));
}

fn carried(c: &mut Check) {
    let (mut plain, mut with) = (Vec::new(), Vec::new());
    let mut moved = 0;
    let mut got = [[0u32; 2]; 8];
    for kind in 0..8u8 {
        for n in 0..4000u32 {
            let seed = n.wrapping_mul(0x9E3779B1) ^ 0xb0d7;
            loot::body_contents(seed, kind, false, &mut plain);
            loot::body_contents(seed, kind, true, &mut with);
            let old: Vec<(u8, u16)> = plain.iter().map(|s| (s.item, s.count)).collect();
            let rest: Vec<(u8, u16)> = with.iter().filter(|s| s.item != item::AMMO_556 && s.item != item::AMMO_762).map(|s| (s.item, s.count)).collect();
            if old != rest {
                moved += 1;
            }
            got[kind as usize][0] += with.iter().any(|s| s.item == item::AMMO_556) as u32;
            got[kind as usize][1] += with.iter().any(|s| s.item == item::AMMO_762) as u32;
        }
    }
    let police = got[survival::foe::POLICE as usize];
    let soldier = got[survival::foe::SOLDIER as usize];
    c.line(moved == 0, "a body carries what it did, and the newer rounds beside it");
    c.line(soldier[0] > 1450 && soldier[0] < 1750 && soldier[1] == 0 && police[0] == 0 && police[1] > 320 && police[1] < 480, &format!("5.56 on 4 soldiers in 10, 7.62 on 1 policeman in 10 ({} and {} of 4000)", soldier[0], police[1]));
}

pub fn run(c: &mut Check) {
    let (r, b) = (rooms(), bodies());
    if r != ROOMS_BEFORE || b != BODIES_BEFORE {
        println!("      rooms {:#018x}, bodies {:#018x}", r, b);
    }
    c.line(r == ROOMS_BEFORE, "with the switch off every room holds what it did before the newer weapons");
    c.line(b == BODIES_BEFORE, "and every body");
    own_lines(c);
    whole(c);
    found(c);
    carried(c);
}
