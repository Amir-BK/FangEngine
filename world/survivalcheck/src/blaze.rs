// blaze - checks of fire that goes from thing to thing (worldlib survive_blaze.rs, survival blaze.rs): what catches, how long it takes, who is harmed by it, what
// is left.

use fang::host::KEY_E;
use survival::bag::Stack;
use survival::blaze;
use survival::blast;
use survival::breaking;
use survival::building;
use survival::craft;
use survival::foe;
use survival::item;
use survival::mode::ROYALE;
use survival::needs::Needs;
use survival::npc::{Level, Nature, Role};
use survival::senses::Mind;
use worldgen::edits;
use worldgen::furnish;
use worldgen::island;
use worldlib::blocks::{self, Built};
use worldlib::breakwall;
use worldlib::housewalk;
use worldlib::game::Game;
use worldlib::housewalk::to_world;
use worldlib::obstacle::{Obstacle, KIND_CAR};
use worldlib::roofs::RoofHole;
use worldlib::shelves::house_key;
use worldlib::survive::EventKind;
use worldlib::survive_blaze::{Part, What};
use worldlib::survive_craft::CraftProp;
use worldlib::survive_npcs::Newcomer;
use worldlib::wreck;
use worldlib::town::HouseSpec;

use crate::harness::{frame, input, new_game, seen, survival, survival_mut, Check};

// A frame with nobody about and a player who neither tires, starves nor burns.
fn quiet(g: &mut Game) {
    survival_mut(g).needs = Needs::new();
    frame(g, &input(0, 0));
}

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        quiet(g);
    }
}

fn game() -> Game {
    let mut g = new_game();
    g.world.set_rich(true); // the towns have no fences without it
    survival_mut(&mut g).foes.nobody = true;
    survival_mut(&mut g).newcomer = false;
    survival_mut(&mut g).director.on = false;
    wait(&mut g, 60);
    survival_mut(&mut g).foes.list.clear();
    g
}

fn alight(g: &Game) -> usize {
    survival(g).blaze.alight()
}

// Sets alight what is within `wide` of a place.
fn light(g: &mut Game, at: [f64; 3], wide: f64) {
    let s = g.survival.as_mut().unwrap();
    s.warm(&g.world, at, wide, 10.0);
}

fn rules(c: &mut Check) {
    let mut ok = true;
    for along in [-0.9, -0.3, 0.0, 0.3, 0.9] {
        let r = blaze::reach(along);
        ok = ok && blaze::across(r * 0.99, along, false) > 0.0 && blaze::across(r * 1.01, along, false) == 0.0;
        let mut was = 1.0e9;
        for d in 0..60 {
            let g = blaze::across(d as f64 * 10.0, along, false);
            ok = ok && g <= was && g >= blaze::across(d as f64 * 10.0, along, true);
            was = g;
        }
    }
    ok = ok && blaze::across(100.0, 0.5, false) > blaze::across(100.0, 0.0, false) && blaze::across(100.0, 0.0, false) > blaze::across(100.0, -0.5, false);
    c.line(ok, "the farther the less warmth, more of it down the wind and less against it, and nothing beyond its reach");
    let mut high = 0.0f64;
    for k in 0..200 {
        let v = blaze::vigour(k as f64, 170.0);
        ok = ok && v >= 0.0 && v <= 1.0;
        high = high.max(v);
    }
    c.line(ok && high == 1.0 && blaze::vigour(170.0, 170.0) == 0.0 && blaze::vigour(-1.0, 170.0) == 0.0, "a part flares up, burns, burns low and is out");
}

// A fence burns for its time and is gone, by one change of the world, and leaves nothing to pick up.
fn a_fence(c: &mut Check) {
    let mut g = game();
    let o = match crate::breaking::find(&g, breaking::PLANKS, 0) {
        Some(f) => f.0,
        None => return c.line(false, "there is a fence"),
    };
    g.teleport(o.x + 300.0, o.y + 300.0, 0.0);
    wait(&mut g, 60);
    survival_mut(&mut g).loot.ground.clear();
    let lies = survival(&g).loot.ground.len();
    let edits = g.world.edits.removals.len();
    light(&mut g, [o.x, o.y, o.z0 + 5.0], 4.0);
    quiet(&mut g);
    let caught = alight(&g) >= 1 && seen(&g, EventKind::Catches) >= 1;
    let there = |g: &Game| {
        let mut near: Vec<Obstacle> = Vec::new();
        g.world.obstacles_near(o.x, o.y, 5.0, &mut near);
        near.iter().any(|q| q.x == o.x && q.y == o.y && q.kind == o.kind)
    };
    let mut gone = 0.0;
    for n in 0..1800 {
        quiet(&mut g);
        if gone == 0.0 && !there(&g) {
            gone = n as f64 / 60.0;
        }
    }
    c.line(caught && gone > 18.0 && gone < 22.0, &format!("a fence that is lit burns for twenty seconds and is gone ({:.1} s)", gone));
    c.line(g.world.edits.removals.len() > edits && survival(&g).loot.ground.len() == lies, "the world has changed for it, and nothing of it is left to pick up");
}

fn homes(g: &Game, what: u8) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for h in g.world.slots[i].open.iter() {
            if g.world.slots[i].live && h.spec.civic == 0 && worldlib::ruins::stuff_of(&h.spec) == Some(what) {
                out.push(h.spec);
            }
        }
    }
    out.sort_by(|a, b| (a.w * a.d).partial_cmp(&(b.w * b.d)).unwrap_or(std::cmp::Ordering::Equal));
    out
}

// A home with walls of this stuff, the player some way before its front.
fn home(g: &mut Game, what: u8, storeys: i32) -> Option<HouseSpec> {
    let (hx, hy) = (g.ch.x, g.ch.y);
    for n in 0..30 {
        if n > 0 {
            g.teleport(hx + ((n % 5) as f64 - 2.0) * 5000.0, hy + ((n / 5) as f64 - 2.0) * 5000.0, 0.0);
            wait(g, 60);
        }
        let list: Vec<HouseSpec> = homes(g, what).into_iter().filter(|s| storeys == 0 || s.storeys == storeys).collect();
        if list.len() > 0 {
            let s = list[list.len() / 2];
            g.teleport(s.lcx + s.fx * (s.front_b + 400.0), s.lcy + s.fy * (s.front_b + 400.0), 0.0);
            wait(g, 60);
            return Some(s);
        }
    }
    None
}

fn rooms(g: &Game, s: &HouseSpec) -> (usize, usize, usize) {
    let (mut all, mut on, mut out) = (0, 0, 0);
    for p in survival(g).blaze.parts.iter() {
        if let What::Room { lot_x, lot_y, .. } = p.what {
            if lot_x == s.lcx && lot_y == s.lcy {
                all += 1;
                on += if p.age >= 0.0 { 1 } else { 0 };
                out += if p.age >= p.lasts { 1 } else { 0 };
            }
        }
    }
    (all, on, out)
}

// The longest frames, with when they were.
fn longest(slow: &mut Vec<(f64, f64)>) -> Vec<String> {
    slow.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    slow.iter().take(6).map(|s| format!("{:.1} at {:.1}", s.0, s.1)).collect()
}

// A wooden house lit in one corner burns down; one of brick burns out.
fn a_house(c: &mut Check, what: u8, name: &str) {
    let mut g = game();
    let s = match home(&mut g, what, if what == breaking::SIDING { 2 } else { 0 }) {
        Some(s) => s,
        None => return c.line(false, &format!("there is a {} house", name)),
    };
    let (x, y) = to_world(&s, s.shift - s.w * 0.5 + 40.0, s.front_b - s.d + 40.0);
    let fp = g.world.doors.holes.len();
    light(&mut g, [x, y, s.base + 40.0], 10.0);
    let (mut all, mut groans, mut cracks, mut falls, mut most) = (0.0, 0.0, 0.0, 0.0, 0);
    let mut slow: Vec<(f64, f64)> = Vec::new();
    let mut sum = 0.0;
    let (mut heaps_from, mut heaps_till, mut near_caught, mut far_caught) = (0.0, 0.0, false, false);
    let mut crates: Vec<u32> = Vec::new();
    for n in 0..(300 * 60) {
        let t = std::time::Instant::now();
        quiet(&mut g);
        let took = t.elapsed().as_secs_f64() * 1000.0;
        let at = n as f64 / 60.0;
        sum += took;
        slow.push((took, at));
        let r = rooms(&g, &s);
        most = most.max(r.0);
        if all == 0.0 && r.0 > 0 && r.1 == r.0 {
            all = at;
        }
        if survival(&g).blaze.parts.iter().any(|p| matches!(p.what, What::Heap { lot_x, lot_y, .. } if lot_x == s.lcx && lot_y == s.lcy)) {
            if heaps_from == 0.0 {
                heaps_from = at;
                heaps(c, &mut g, &s);
                survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
                // a crate three metres beside them, and one fifteen
                for far in [100.0, 500.0] {
                    let (cx, cy) = to_world(&s, s.shift - s.w * 0.5 - far, s.front_b - s.d * 0.5);
                    let z = g.world.footing(cx, cy);
                    crates.push(survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: craft::PROP_CRATE, x: cx, y: cy, z: z, yaw: 0.0, age: 0.0, hp: 1.0, on: false }));
                }
            }
            heaps_till = at;
            // (the houses about have caught from it: here it is the heaps alone that light the crates)
            let sv = survival_mut(&mut g);
            sv.blaze.parts.retain(|p| matches!(p.what, What::Heap { .. } | What::Prop { .. }));
            sv.blaze.houses.clear();
        }
        for b in survival(&g).blaze.parts.iter() {
            if let What::Prop { id } = b.what {
                near_caught = near_caught || (b.alight() && crates.first() == Some(&id));
                far_caught = far_caught || (b.alight() && crates.get(1) == Some(&id));
            }
        }
        for (kind, when) in [(EventKind::HouseGroans, &mut groans), (EventKind::HouseCracks, &mut cracks), (EventKind::HouseFalls, &mut falls)] {
            if *when == 0.0 && seen(&g, kind) > 0 {
                *when = at;
            }
        }
        if survival(&g).blaze.parts.is_empty() {
            break;
        }
    }
    let holes = g.world.doors.holes.len() - fp.min(g.world.doors.holes.len());
    if what == breaking::SIDING {
        let lasted = heaps_till - heaps_from;
        c.line(lasted > 59.0 && lasted < 95.0 && near_caught && !far_caught, &format!("the heaps burn for {:.0} s, set alight a crate 3 m beside them ({}), and not one 15 m off ({})", lasted, near_caught, far_caught));
    }
    println!("  {}: {:.0} x {:.0}, {} parts, all alight after {:.0} s, groans at {:.0}, cracks at {:.0}, falls at {:.0}; {} holes, {} parts black; frames of {:.2} ms, the longest {:?}", name, s.w, s.d, most, all, groans, cracks, falls, holes, g.world.doors.burnt.len(), sum / slow.len() as f64, longest(&mut slow));
    if what == breaking::SIDING {
        c.line(all > 30.0 && all < 130.0, "a wooden house lit in one corner is alight all over within two minutes");
        c.line(cracks > 100.0 && cracks < 240.0 && falls > cracks, "and comes down in two to four minutes, by the rule that every house comes down by");
        c.line(g.world.ruins.list.iter().any(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy), "its rubble lies there");
    } else {
        c.line(all > 30.0 && cracks == 0.0 && !g.world.ruins.any() && holes > 0, "a house of brick burns out, loses what was inside and stands");
        c.line(g.world.doors.burnt.len() == most, "and all of it is black");
        light(&mut g, [x, y, s.base + 40.0], 10.0);
        wait(&mut g, 60);
        c.line(alight(&g) == 0, "what has burnt out does not burn again");
    }
}

// A wooden house that has come down while it burnt: what goes on burning, how long, and whom and what it burns. (The house is still in the list when
// this is called, so that its heaps are counted from the frame in which they are.)
fn heaps(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    let of = |p: &Part| matches!(p.what, What::Heap { lot_x, lot_y, .. } if lot_x == s.lcx && lot_y == s.lcy);
    let burnt = g.world.ruins.list.iter().find(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy).map_or(0.0, |r| r.burnt);
    let list: Vec<Part> = survival(g).blaze.parts.iter().filter(|p| of(p)).copied().collect();
    let smoulders = list.iter().all(|p| p.lasts >= 60.0 && p.lasts <= 90.0);
    c.line(list.len() >= 4 && list.len() <= 8 && smoulders && burnt > 0.5, &format!("it goes on burning in {} heaps over its footprint, and {:.0}% of it had burnt", list.len(), burnt * 100.0));
    let climbs = list.first().map_or(false, |p| p.sears(p.at[0], p.at[1], g.world.footing(p.at[0], p.at[1])));
    c.line(climbs, "and burns who climbs over it");
}

// Burning petrol outside a wall: a wooden house catches, one of brick does not.
fn a_bottle(c: &mut Check) {
    for (what, catches) in [(breaking::SIDING, true), (breaking::BRICK, false)] {
        let mut g = game();
        let s = match home(&mut g, what, 0) {
            Some(s) => s,
            None => return c.line(false, "there is a home"),
        };
        let (x, y) = to_world(&s, s.shift + s.w * 0.3, s.front_b + 30.0);
        let z = g.world.footing(x, y);
        survival_mut(&mut g).set_fire(x, y, z);
        let mut on = 0;
        for _n in 0..900 {
            quiet(&mut g);
            on = on.max(rooms(&g, &s).1);
        }
        c.line((on > 0) == catches, if catches { "burning petrol at the foot of a wooden wall sets the house alight" } else { "at the foot of a brick wall it does nothing" });
    }
}

// The thickest wood about here: its middle, and how many trees are within 400 units of it.
fn wood(g: &mut Game) -> (f64, f64, usize) {
    let mut best = (0.0, 0.0, 0);
    let mut near: Vec<Obstacle> = Vec::new();
    let (hx, hy) = (g.ch.x, g.ch.y);
    for n in 0..25 {
        let (x, y) = (hx + ((n % 5) as f64 - 2.0) * 4000.0, hy + ((n / 5) as f64 - 2.0) * 4000.0);
        g.teleport(x, y, 0.0);
        wait(g, 30);
        for k in 0..49 {
            let (px, py) = (x + ((k % 7) as f64 - 3.0) * 400.0, y + ((k / 7) as f64 - 3.0) * 400.0);
            g.world.obstacles_near(px, py, 400.0, &mut near);
            let m = near.iter().filter(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE)).count();
            if m > best.2 {
                best = (px, py, m);
            }
        }
    }
    best
}

// A few trees alight in a wood: how many follow, by the wind.
fn a_wood(c: &mut Check) {
    let mut after: Vec<usize> = Vec::new();
    for wind in [0.0, 0.4, 0.8] {
        let mut g = game();
        let (x, y, m) = wood(&mut g);
        g.teleport(x + 900.0, y, 0.0);
        wait(&mut g, 60);
        survival_mut(&mut g).blaze.held = Some(([-wind, 0.0], 0.0));
        let mut near: Vec<Obstacle> = Vec::new();
        g.world.obstacles_near(x, y, 400.0, &mut near);
        near.retain(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE));
        near.sort_by(|a, b| ((a.x - x).abs() + (a.y - y).abs()).partial_cmp(&((b.x - x).abs() + (b.y - y).abs())).unwrap_or(std::cmp::Ordering::Equal));
        let o = near[0];
        let z = g.world.footing(o.x, o.y);
        light(&mut g, [o.x, o.y, z + 5.0], 150.0);
        let (mut n, mut most, mut longest, mut first, mut trees) = (0, 0, 0.0f64, 0, 0);
        let mut last = 0.0;
        for k in 0..(180 * 60) {
            let t = std::time::Instant::now();
            quiet(&mut g);
            longest = longest.max(t.elapsed().as_secs_f64());
            n += seen(&g, EventKind::Catches) as usize;
            first = if k == 0 { n } else { first };
            most = most.max(alight(&g));
            trees = trees.max(survival(&g).blaze.trees_alight());
            if alight(&g) > 0 {
                last = k as f64 / 60.0;
            }
        }
        let crown = near.iter().map(|o| o.crown_r).sum::<f64>() / near.len() as f64;
        println!("  a wood with {} trees within 12 m, crowns of {:.0}, wind {:.1}: {} lit, {} more caught in three minutes, at most {} at once, the last out after {:.0} s; {} logs, {} changes; longest frame {:.1} ms", m, crown, wind, first, n - first, most, last, g.world.logs.list.len(), g.world.edits.removals.len(), longest * 1000.0);
        after.push(n - first);
    }
    c.line(after[0] <= 8, "in calm weather a few trees that burn take a few others with them at most");
    c.line(after[2] > after[0] + 10, "with a strong wind the wood burns");
}

// The part of this house's ground floor at (i, 0), as it is listed: its place in the list.
fn room(g: &Game, s: &HouseSpec, i: u8, j: u8, floor: u8) -> usize {
    survival(g).blaze.parts.iter().position(|p| p.what == What::Room { lot_x: s.lcx, lot_y: s.lcy, floor: floor, i: i, j: j }).unwrap_or(0)
}

// All of a house's parts listed, cold.
fn list_house(g: &mut Game, s: &HouseSpec) {
    let (x, y) = to_world(s, s.shift, s.front_b - s.d * 0.5);
    light(g, [x, y, s.base + 40.0], 1.0);
    for p in survival_mut(g).blaze.parts.iter_mut() {
        p.heat = 0.0;
        p.age = -1.0;
    }
}

// So many frames with the player at (x, y, z) and these parts held at that age: what of the player's health they took.
fn held_for(g: &mut Game, frames: u32, at: (f64, f64, f64), held: &[(usize, f64)]) -> f64 {
    let mut lost = 0.0;
    for _n in 0..frames {
        for &(k, age) in held {
            let p = &mut survival_mut(g).blaze.parts[k];
            p.age = age;
            p.heat = 1.0;
        }
        g.ch.x = at.0;
        g.ch.y = at.1;
        g.ch.z = at.2;
        quiet(g);
        lost += 100.0 - survival(g).needs.health;
    }
    lost
}

// A room burns from the corner that caught first: who is in the other one is not burnt yet while it burns low.
fn who_is_in_it(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    list_house(g, s);
    let k = room(g, s, 0, 0, 0);
    let p = survival(g).blaze.parts[k];
    let (hx, hy) = p.half;
    let corner = |a: f64, b: f64| (p.at[0] + a * hx * p.u.0 - b * hy * p.u.1, p.at[1] + a * hx * p.u.1 + b * hy * p.u.0);
    survival_mut(g).blaze.parts[k].from = corner(1.0, 1.0);
    let far = corner(-0.6, -0.6);
    let at = (far.0, far.1, p.at[2]);
    let low = held_for(g, 60, at, &[(k, 2.4)]);
    let high = held_for(g, 60, at, &[(k, 6.4)]);
    survival_mut(g).fires.player_burn = 0.0;
    let above = held_for(g, 60, (at.0, at.1, p.at[2] + p.high + 12.0), &[(k, 6.4)]);
    let stands = (g.ch.x - at.0).abs() < 8.0 && (g.ch.y - at.1).abs() < 8.0;
    c.line(stands && low == 0.0 && high >= 15.0, &format!("in the other corner of a room that burns: nothing while it burns at 0.3 of its height, {:.0} health in a second at 0.8", high));
    c.line(above == 0.0, "and nothing to who is on the floor above it");
    // a zombie and a person who stand in it
    let z = survival_mut(g).foes.spawn(foe::WALKER, far.0, far.1, p.at[2], 0.0, Mind::Idle, false);
    let who = Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Veteran, band: 0, number: 0, at: [p.at[0], p.at[1], p.at[2]], indoors: true, yaw: 0.0, kit: false };
    let npc = match g.survival.as_mut() {
        Some(sv) => sv.npc_spawn(&g.world, who),
        None => 0,
    };
    let (mx, my) = corner(-0.6, 0.6);
    held_for(g, 6, (mx + 2000.0, my + 2000.0, p.at[2]), &[(k, 6.4)]);
    let sv = survival(g);
    let burns = sv.foes.list.iter().find(|q| q.id == z).map_or(0.0, |q| q.burn);
    let hurt = sv.npcs.at(npc).map_or(0.0, |i| 100.0 - sv.npcs.list[i].needs.health);
    c.line(burns > 4.0 && hurt >= 4.9, &format!("a zombie that stands there burns on for {:.0} seconds, and a person who is not the player loses {:.0} health", burns, hurt));
    survival_mut(g).foes.list.clear();
    survival_mut(g).npcs.list.clear();
}

// Smoke, once three parts of a house burn: it takes health from who stands up in it, and none from who is low.
fn smoke(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    list_house(g, s);
    let along = survival(g).blaze.house((s.lcx, s.lcy)).map_or(2, |h| h.along);
    let held: Vec<(usize, f64)> = (0..3).map(|n| (room(g, s, along - 1, n, 0), 10.0)).collect();
    let p = survival(g).blaze.parts[room(g, s, 0, 0, 0)];
    let at = (p.at[0], p.at[1], p.at[2]);
    held_for(g, 400, at, &held);
    let thick = survival(g).blaze.house((s.lcx, s.lcy)).map_or(0.0, |h| h.smoke);
    let up = held_for(g, 600, at, &held);
    let told = survival(g).fort.notice == "smoke: get down";
    survival_mut(g).sneaking = true;
    let sneaks = held_for(g, 300, at, &held);
    survival_mut(g).sneaking = false;
    survival_mut(g).lying = true;
    let lies = held_for(g, 300, at, &held);
    survival_mut(g).lying = false;
    c.line(thick == 1.0 && told && (up - 20.0).abs() <= 2.0, &format!("a house with three parts alight fills with smoke: who stands up in it loses {:.0} health in ten seconds, and is told to get down", up));
    c.line(sneaks == 0.0 && lies == 0.0, "who sneaks or lies loses none");
    for n in 0..2 {
        let (x, y) = to_world(s, s.shift + (n as f64 - 0.5) * s.w * 0.4, s.front_b - s.d * 0.5);
        g.world.open_roof(s, RoofHole::new(s, x, y, 1.0, 0.0, 30.0, 20.0));
    }
    held_for(g, 1000, at, &held);
    let after = survival(g).blaze.house((s.lcx, s.lcy)).map_or(1.0, |h| h.smoke);
    let lost = held_for(g, 300, at, &held);
    c.line(after == 0.0 && lost == 0.0, "with two holes in the roof it gets out, and takes nothing");
    survival_mut(g).blaze.parts.clear();
    survival_mut(g).blaze.houses.clear();
}

// What is near enough to a tree or a fence that burns.
fn sears(c: &mut Check) {
    let mut g = game();
    let o = match crate::breaking::find(&g, breaking::PLANKS, 0) {
        Some(f) => f.0,
        None => return c.line(false, "there is a fence"),
    };
    g.teleport(o.x + 300.0, o.y + 300.0, 0.0);
    wait(&mut g, 60);
    light(&mut g, [o.x, o.y, o.z0 + 5.0], 4.0);
    let mut fence = None;
    for p in survival_mut(&mut g).blaze.parts.iter_mut() {
        if p.at[0] == o.x && p.at[1] == o.y {
            p.age = 10.0;
            fence = Some(*p);
        }
    }
    let by = |d: f64| (o.x - o.uy * (o.hv + d), o.y + o.ux * (o.hv + d));
    let ok = fence.map_or(false, |p| p.sears(by(8.0).0, by(8.0).1, p.at[2] + 1.0) && !p.sears(by(14.0).0, by(14.0).1, p.at[2] + 1.0));
    c.line(ok, "a fence that burns burns who is within ten units of it");
    let (x, y, _m) = wood(&mut g);
    let mut near: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(x, y, 400.0, &mut near);
    let t = match near.iter().find(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE)) {
        Some(t) => *t,
        None => return c.line(false, "there is a tree"),
    };
    let z = g.world.footing(t.x, t.y);
    light(&mut g, [t.x, t.y, z + 5.0], 1.0);
    let tree = survival(&g).blaze.parts.iter().find(|p| p.at[0] == t.x && p.at[1] == t.y).map(|p| {
        let mut q = *p;
        q.age = 10.0;
        q
    });
    c.line(tree.map_or(false, |p| p.sears(t.x + 36.0, t.y, z) && !p.sears(t.x + 46.0, t.y, z)), "and a tree who is within forty units of its trunk");
}

// A lit campfire beside a fence, and one two metres off it.
fn a_campfire(c: &mut Check) {
    let mut when: Vec<f64> = Vec::new();
    for far in [20.0, 66.0] {
        let mut g = game();
        let o = match crate::breaking::find(&g, breaking::PLANKS, 0) {
            Some(f) => f.0,
            None => return c.line(false, "there is a fence"),
        };
        g.teleport(o.x + 300.0, o.y + 300.0, 0.0);
        wait(&mut g, 60);
        let (x, y) = (o.x - o.uy * (o.hv + far), o.y + o.ux * (o.hv + far));
        let z = g.world.footing(x, y);
        survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: craft::PROP_CAMPFIRE, x: x, y: y, z: z, yaw: 0.0, age: 0.0, hp: 1.0, on: true });
        let mut at = 0.0;
        for n in 0..(100 * 60) {
            quiet(&mut g);
            if at == 0.0 && alight(&g) > 0 {
                at = n as f64 / 60.0;
            }
        }
        when.push(at);
    }
    c.line(when[0] > 45.0 && when[0] < 75.0 && when[1] == 0.0, &format!("a campfire within a metre of a fence lights it after about a minute ({:.0} s), one two metres off never", when[0]));
}

// A zombie that burns at a wooden wall, what an explosion sets alight, and water that puts a burning zombie out.
fn hot_things(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    survival_mut(g).blaze.parts.clear();
    survival_mut(g).blaze.houses.clear();
    let (x, y) = to_world(s, s.shift + s.w * 0.3, s.front_b + 14.0);
    let z = g.world.footing(x, y);
    let id = survival_mut(g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
    let mut at = 0.0;
    for n in 0..(10 * 60) {
        for q in survival_mut(g).foes.list.iter_mut() {
            if q.id == id {
                (q.x, q.y, q.hp, q.burn, q.mind) = (x, y, foe::def(foe::WALKER).hp, 5.0, Mind::Idle);
                (q.face_x, q.face_y) = (-s.fx, -s.fy);
            }
        }
        quiet(g);
        if at == 0.0 && alight(g) > 0 {
            at = n as f64 / 60.0;
        }
    }
    c.line(at > 2.5 && at < 6.0, &format!("a zombie that burns sets a wooden wall alight that it stands at ({:.1} s)", at));
    survival_mut(g).foes.list.clear();
    let mut hot = [0, 0];
    for (k, kind) in [blast::GRENADE, blast::FUEL].into_iter().enumerate() {
        survival_mut(g).blaze.parts.clear();
        survival_mut(g).blaze.houses.clear();
        if let Some(sv) = g.survival.as_mut() {
            sv.blast(&mut g.world, kind, [x, y, z + 20.0], 0);
        }
        hot[k] = survival(g).blaze.parts.iter().filter(|p| p.heat >= 1.0).count();
        survival_mut(g).fires.burning.clear();
    }
    c.line(hot[0] == 0 && hot[1] > 0, &format!("petrol that goes up sets alight what it reaches at once ({} parts), a grenade does not", hot[1]));
    survival_mut(g).blaze.parts.clear();
    survival_mut(g).blaze.houses.clear();
}

// Water over one's feet puts out who burns.
fn water(c: &mut Check) {
    let mut g = game();
    // off the east shore, where the sea is shallow
    let mut x = island::shore_on_ray(&g.world.seed, 1.0, 0.0) - 200.0;
    g.world.stream((x / 1000.0).floor() as i32, 0, 2, 0);
    while g.world.water_over(x, 0.0) < 15.0 {
        x += 10.0;
        g.world.stream((x / 1000.0).floor() as i32, 0, 2, 0);
    }
    let y = 0.0;
    g.teleport(x, y, 0.0);
    wait(&mut g, 30);
    let z = g.world.footing(x, y);
    let id = survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
    for q in survival_mut(&mut g).foes.list.iter_mut() {
        if q.id == id {
            q.burn = 5.0;
        }
    }
    quiet(&mut g);
    let out = survival(&g).foes.list.iter().find(|q| q.id == id).map_or(false, |q| q.burn == 0.0 && q.alive());
    c.line(out, "who burns and stands in water is put out");
}

// What burns harms a car beside it and sets off a gas bottle; a car that burns lights what is beside it.
fn cars_and_bottles(c: &mut Check) {
    let mut g = game();
    if !g.teleport_car() {
        return c.line(false, "there is a car");
    }
    wait(&mut g, 90);
    let mut near: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(g.ch.x, g.ch.y, 600.0, &mut near);
    let o = match near.iter().find(|o| o.kind == KIND_CAR) {
        Some(o) => *o,
        None => return c.line(false, "there is a car"),
    };
    g.teleport(o.x + 400.0, o.y + 400.0, 0.0);
    wait(&mut g, 60);
    // a crate beside it, lit
    let (x, y) = (o.x - o.uy * (o.hv + 25.0), o.y + o.ux * (o.hv + 25.0));
    let z = g.world.footing(x, y);
    let crate_at = |g: &mut Game| {
        survival_mut(g).craft.put_prop(CraftProp { id: 0, kind: craft::PROP_CRATE, x: x, y: y, z: z, yaw: 0.0, age: 0.0, hp: 1.0, on: false });
    };
    crate_at(&mut g);
    light(&mut g, [x, y, z + 10.0], 4.0);
    let dead = |g: &Game| g.cars.as_ref().map_or(false, |cs| cs.harmed(o.x, o.y, 50.0).iter().any(|h| h.dead >= 0.0));
    let mut at = 0.0;
    for n in 0..(34 * 60) {
        quiet(&mut g);
        if at == 0.0 && dead(&g) {
            at = n as f64 / 60.0;
        }
    }
    c.line(at > 20.0 && at < 33.0, &format!("a car beside a crate that burns: its engine is dead after {:.0} s", at));
    // the car burns on: another crate there catches from it
    survival_mut(&mut g).craft.props.clear();
    survival_mut(&mut g).blaze.parts.clear();
    survival_mut(&mut g).blaze.houses.clear();
    if let Some(cs) = g.cars.as_mut() {
        cs.set_whole(&mut g.world, o.x, o.y, 0.0, 0.1);
    }
    crate_at(&mut g);
    let mut lit = false;
    for _n in 0..(12 * 60) {
        quiet(&mut g);
        lit = lit || survival(&g).blaze.parts.iter().any(|p| p.alight() && matches!(p.what, What::Prop { .. }));
    }
    c.line(lit, "a car that burns sets alight what stands beside it");
    // a gas bottle by a crate that burns
    survival_mut(&mut g).craft.props.clear();
    survival_mut(&mut g).blaze.parts.clear();
    survival_mut(&mut g).blaze.houses.clear();
    let (bx, by) = (x + 30.0 * o.ux, y + 30.0 * o.uy);
    let bz = g.world.footing(bx, by);
    survival_mut(&mut g).loot.ground.clear();
    let _ = survival_mut(&mut g).loot.lay(bx, by, bz, Stack { item: item::GAS_BOTTLE, count: 1 }, Vec::new());
    survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: craft::PROP_CRATE, x: bx + 16.0 * o.ux, y: by + 16.0 * o.uy, z: bz, yaw: 0.0, age: 0.0, hp: 1.0, on: false });
    light(&mut g, [bx + 16.0 * o.ux, by + 16.0 * o.uy, bz + 10.0], 4.0);
    let mut booms = 0;
    for _n in 0..(14 * 60) {
        quiet(&mut g);
        booms += seen(&g, EventKind::Explodes);
    }
    c.line(booms > 0, "a gas bottle that the flames reach goes up");
}

// What becomes of trees that burn out: black logs of the nearest, stumps of the others, no wood of them, and they do not burn again. So many an hour.
fn black_trees(c: &mut Check) {
    let mut g = game();
    let (x, y, _m) = wood(&mut g);
    g.teleport(x, y, 0.0);
    wait(&mut g, 60);
    survival_mut(&mut g).loot.ground.clear();
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
    let z = g.world.footing(x, y);
    let mut near: Vec<Obstacle> = Vec::new();
    let (mut caught, mut changes, mut felled, mut most, mut longest) = (0, 0, 0, 0, 0.0f64);
    let mut was = 0;
    for n in 0..(380 * 60) {
        // (the player goes on to another wood every forty seconds, and all the trees about it are lit, each at its own foot)
        if n % 2400 == 0 {
            let k = n / 2400;
            let (x, y) = (x + ((k % 3) as f64 - 1.0) * 5000.0, y + ((k / 3) as f64 - 1.0) * 5000.0);
            g.teleport(x, y, 0.0);
            wait(&mut g, 60);
            g.world.obstacles_near(x, y, 2500.0, &mut near);
            for o in near.iter().filter(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE)) {
                let z = g.world.footing(o.x, o.y);
                light(&mut g, [o.x, o.y, z + 5.0], 2.0);
            }
        }
        let t = std::time::Instant::now();
        quiet(&mut g);
        longest = longest.max(t.elapsed().as_secs_f64());
        caught += survival(&g).events.iter().filter(|e| e.kind == EventKind::Catches && e.amount == breaking::TREE as f64).count();
        most = most.max(survival(&g).blaze.trees_alight());
        let now = g.world.edits.removals.iter().filter(|r| r.kind == edits::TREE).count();
        changes += if now > was { 1 } else { 0 };
        felled += now.saturating_sub(was);
        was = now;
    }
    let lie = g.world.logs.list.iter().filter(|l| l.burnt && l.part == 0 && !l.is_stump()).count();
    let stumps = g.world.logs.list.iter().filter(|l| l.burnt && l.part == 0 && l.is_stump()).count();
    println!("  {} trees caught, {} at once at most; {} gave way in {} changes of the world; {} black logs, {} stumps; longest frame {:.1} ms", caught, most, felled, changes, lie, stumps, longest * 1000.0);
    c.line(caught == 300 && most == 60, &format!("{} trees burn at once at most, and after {} in an hour no more catch", most, caught));
    c.line(changes * 2 < felled, &format!("trees that end within a second of one another go in one change of the world: {} in {}", felled, changes));
    c.line(lie > 0 && lie <= 24 && stumps > lie, &format!("{} of them lie as black logs, the nearest, and of the others {} black stumps stay", lie, stumps));
    let wood_lies = survival(&g).loot.ground.iter().filter(|t| t.stack.item == item::WOOD).count();
    let crowned = g.world.logs.list.iter().filter(|l| l.burnt && l.crown_r > 0.0).count();
    light(&mut g, [x, y, z + 5.0], 600.0);
    let again = survival(&g).blaze.parts.iter().filter(|p| matches!(p.what, What::Length { .. })).count();
    c.line(wood_lies == 0 && crowned == 0 && again == 0, &format!("a black log has no crown ({} have), gives no wood ({} lies) and does not catch again ({})", crowned, wood_lies, again));
}

// A house that the player leaves so far behind that it shuts: of wood and more than half alight it is rubble at once, else its fire goes out. And what
// has burnt is kept with a base.
fn left_behind(c: &mut Check) {
    let mut g = game();
    let s = match home(&mut g, breaking::SIDING, 2) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden house"),
    };
    let back = (g.ch.x, g.ch.y);
    let away = |g: &mut Game| {
        g.teleport(back.0 + 9000.0, back.1 + 4000.0, 0.0);
    };
    // a part or two: it goes out
    list_house(&mut g, &s);
    for k in [room(&g, &s, 0, 0, 0), room(&g, &s, 1, 0, 0)] {
        let p = &mut survival_mut(&mut g).blaze.parts[k];
        (p.heat, p.age) = (1.0, 8.0);
    }
    quiet(&mut g);
    away(&mut g);
    wait(&mut g, 120);
    let black = g.world.doors.burnt.iter().filter(|b| b.lot_x == s.lcx && b.lot_y == s.lcy).count();
    let out = survival(&g).blaze.parts.iter().all(|p| !matches!(p.what, What::Room { lot_x, lot_y, .. } if lot_x == s.lcx && lot_y == s.lcy));
    c.line(out && black == 2 && !g.world.ruins.list.iter().any(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy), "a house left far behind with two rooms alight stands, its fire out and those two black");
    // and alight for more than half of it
    g.teleport(back.0, back.1, 0.0);
    wait(&mut g, 90);
    list_house(&mut g, &s);
    let all: Vec<usize> = storey(&g, &s, 0, 0.0).into_iter().chain(storey(&g, &s, 1, 0.0)).map(|p| p.0).collect();
    for &k in all.iter().take(all.len() * 2 / 3) {
        let p = &mut survival_mut(&mut g).blaze.parts[k];
        if p.age < p.lasts {
            (p.heat, p.age) = (1.0, 8.0);
        }
    }
    quiet(&mut g);
    away(&mut g);
    let mut heard = 0;
    for _n in 0..120 {
        quiet(&mut g);
        heard += seen(&g, EventKind::HouseFalls) + seen(&g, EventKind::HouseCracks) + seen(&g, EventKind::HouseGroans);
    }
    let ruin = g.world.ruins.list.iter().find(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy).map(|r| (r.lies(), r.burnt));
    c.line(ruin.map_or(false, |r| r.0 && r.1 > 0.5) && heard == 0, &format!("with most of it alight it is rubble at once, without a sound ({:.0}% burnt)", ruin.map_or(0.0, |r| r.1 * 100.0)));
}

// What has burnt is kept with a base: black parts of houses, how much of a ruin had burnt, black logs.
fn kept_black(c: &mut Check) {
    let mut g = game();
    let (x, y, _m) = wood(&mut g);
    g.teleport(x, y, 0.0);
    wait(&mut g, 60);
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
    let z = g.world.footing(x, y);
    let b = Built { kind: building::WOOD, x: x + 100.0, y: y, ux: 1.0, uy: 0.0, z: z + 0.1, foot: z - 3.3, turn: blocks::WEST, over: false, left: 1.0, hid: 0 };
    let _ = g.world.blocks.add(b);
    let mut near: Vec<Obstacle> = Vec::new();
    g.world.obstacles_near(x, y, 400.0, &mut near);
    let trees: Vec<Obstacle> = near.iter().filter(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE)).take(2).copied().collect();
    for o in trees.iter() {
        let z = g.world.footing(o.x, o.y);
        light(&mut g, [o.x, o.y, z + 5.0], 2.0);
    }
    wait(&mut g, 75 * 60);
    let text = g.kept();
    let black = |g: &Game| g.world.logs.list.iter().filter(|l| l.burnt).count();
    let n = black(&g);
    let mut h = game();
    h.teleport(x, y, 0.0);
    let took = h.take_kept(&text);
    c.line(n >= 1 && took == 1 && black(&h) == n && h.kept() == text, &format!("a base keeps its {} black logs as they were", n));
    // a house by it: its black parts and its ruin
    let mut g = game();
    let s = match home(&mut g, breaking::SIDING, 2) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden house"),
    };
    let (bx, by) = to_world(&s, s.shift, s.front_b + 150.0);
    let z = g.world.footing(bx, by);
    let _ = g.world.blocks.add(Built { kind: building::WOOD, x: bx, y: by, ux: 1.0, uy: 0.0, z: z + 0.1, foot: z - 3.3, turn: blocks::WEST, over: false, left: 1.0, hid: 0 });
    list_house(&mut g, &s);
    let k = room(&g, &s, 0, 0, 0);
    let p = &mut survival_mut(&mut g).blaze.parts[k];
    (p.heat, p.age) = (1.0, 45.0);
    wait(&mut g, 150);
    let (before, plain) = (g.fingerprint(), g.kept());
    g.world.doors.burnt.clear();
    let without = g.fingerprint();
    let mut h = game();
    h.teleport(bx, by, 0.0);
    let _ = h.take_kept(&plain);
    c.line(plain.contains("\nburnt ") && h.world.doors.is_burnt(s.lcx, s.lcy, 0, 0, 0) && before != without, "and the black parts of a house, which the fingerprint knows of");
    let mut g = h;
    wait(&mut g, 60);
    let _ = g.world.crack(&s, 0.05);
    wait(&mut g, 600);
    let text = g.kept();
    let burnt = |g: &Game| g.world.ruins.list.iter().find(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy).map_or(0.0, |r| r.burnt);
    let mut h = game();
    h.teleport(bx, by, 0.0);
    let _ = h.take_kept(&text);
    c.line(burnt(&g) > 0.0 && (burnt(&h) - burnt(&g)).abs() < 1.0e-9, &format!("and how much of a ruin had burnt ({:.1}%)", burnt(&g) * 100.0));
}

// The dead hear a house that burns, and a person who is in it gets out.
fn others(c: &mut Check) {
    let mut g = game();
    let s = match home(&mut g, breaking::SIDING, 2) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden house"),
    };
    list_house(&mut g, &s);
    let held: Vec<(usize, f64)> = storey(&g, &s, 0, 10.0).into_iter().take(8).collect();
    let (mx, my) = to_world(&s, s.shift, s.front_b - s.d * 0.5);
    let far = (g.ch.x, g.ch.y, g.ch.z);
    let place = |d: f64| to_world(&s, s.shift, s.front_b + d);
    let mut ids = Vec::new();
    for d in [650.0, 1500.0] {
        let (x, y) = place(d);
        let z = g.world.footing(x, y);
        ids.push(survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false));
    }
    let came = |g: &Game, id: u32| survival(g).foes.list.iter().find(|q| q.id == id).map_or(0.0, |q| ((q.x - mx) * (q.x - mx) + (q.y - my) * (q.y - my)).sqrt());
    let was = (came(&g, ids[0]), came(&g, ids[1]));
    held_for(&mut g, 12 * 60, far, &held);
    let now = (came(&g, ids[0]), came(&g, ids[1]));
    c.line(was.0 - now.0 > 80.0 && (was.1 - now.1).abs() < 130.0, &format!("a zombie twenty metres from a house that burns comes ({:.0} units nearer), one forty-five off does not ({:.0})", was.0 - now.0, was.1 - now.1));
    survival_mut(&mut g).foes.list.clear();
    let floor = survival(&g).blaze.parts[room(&g, &s, 0, 0, 0)].at;
    {
        let sv = survival_mut(&mut g);
        sv.npcs.on = true;
        sv.npcs.ghost = true;
        sv.npcs.comes.on = false;
    }
    let who = Newcomer { role: Role::Fighter, nature: Nature::Friendly, level: Level::Veteran, band: 0, number: 0, at: floor, indoors: true, yaw: 0.0, kit: false };
    let npc = match g.survival.as_mut() {
        Some(sv) => sv.npc_spawn(&g.world, who),
        None => 0,
    };
    let inside = |g: &Game| survival(g).npcs.at(npc).map_or(false, |i| {
        let p = survival(g).npcs.list[i].place();
        worldlib::housechange::over(&s, p[0], p[1], 0.0)
    });
    let began = inside(&g);
    let burning: Vec<(usize, f64)> = vec![(room(&g, &s, 1, 0, 1), 10.0)];
    let mut out = 0.0;
    for n in 0..(20 * 60) {
        held_for(&mut g, 1, far, &burning);
        if out == 0.0 && !inside(&g) {
            out = n as f64 / 60.0;
        }
    }
    c.line(began && out > 0.0 && !inside(&g), &format!("a person who is in a house that catches gets out of it ({:.0} s)", out));
}

// Water on what burns: with E, from near, when E would do nothing else.
fn water_on_it(c: &mut Check) {
    let mut g = game();
    let (x, y) = (g.ch.x + 300.0, g.ch.y);
    let z = g.world.footing(x, y);
    survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: craft::PROP_CRATE, x: x, y: y, z: z, yaw: 0.0, age: 0.0, hp: 1.0, on: false });
    let at = (x - 55.0, y);
    g.teleport(at.0, at.1, 0.0);
    wait(&mut g, 30);
    survival_mut(&mut g).bag.add(item::WATER, 1);
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
    light(&mut g, [x, y, z + 10.0], 4.0);
    wait(&mut g, 120);
    let offered = survival(&g).blaze.douse.is_some() && survival(&g).use_prompt().is_none();
    // something to pick up comes first
    let z0 = g.world.footing(g.ch.x, g.ch.y);
    let (px, py) = (g.ch.x, g.ch.y);
    let _ = survival_mut(&mut g).loot.lay(px, py + 20.0, z0, Stack { item: item::BEANS, count: 1 }, Vec::new());
    wait(&mut g, 2);
    let held_back = survival(&g).blaze.douse.is_none();
    frame(&mut g, &input(KEY_E, 0));
    let burns = alight(&g);
    wait(&mut g, 2);
    c.line(offered && held_back && burns == 1 && survival(&g).bag.count(item::WATER) == 1, "beside a crate that burns E throws water on it, but picks a thing up first");
    survival_mut(&mut g).loot.ground.clear();
    wait(&mut g, 2);
    frame(&mut g, &input(KEY_E, 0));
    let out = alight(&g) == 0 && seen(&g, EventKind::Hisses) > 0;
    wait(&mut g, 2);
    let sv = survival(&g);
    c.line(out && sv.bag.count(item::WATER) == 0 && sv.bag.count(item::EMPTY_BOTTLE) == 1 && sv.craft.props.len() == 1, "which takes the water in the bottle, and the fire is out");
    light(&mut g, [x, y, z + 10.0], 4.0);
    quiet(&mut g);
    let early = alight(&g);
    wait(&mut g, 60 * 60);
    light(&mut g, [x, y, z + 10.0], 4.0);
    quiet(&mut g);
    c.line(early == 0 && alight(&g) == 1, "what was wetted does not catch for a minute, and then does");
}

// Rain on what burns in the open and under a roof.
fn rain(c: &mut Check) {
    let mut g = game();
    let (x, y) = (g.ch.x + 200.0, g.ch.y);
    let z = g.world.footing(x, y);
    survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: craft::PROP_CRATE, x: x, y: y, z: z, yaw: 0.0, age: 0.0, hp: 1.0, on: false });
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
    light(&mut g, [x, y, z + 10.0], 4.0);
    quiet(&mut g);
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.8));
    let (mut out, mut hissed) = (0.0, false);
    for n in 0..(60 * 60) {
        quiet(&mut g);
        hissed = hissed || seen(&g, EventKind::Hisses) > 0;
        if out == 0.0 && alight(&g) == 0 {
            out = n as f64 / 60.0;
        }
    }
    let stands = !survival(&g).craft.props.is_empty();
    c.line(out > 5.0 && out <= 30.0 && hissed && stands, &format!("rain puts out a crate that burns in the open after {:.0} s, and it stands", out));
    light(&mut g, [x, y, z + 10.0], 4.0);
    quiet(&mut g);
    let wet = alight(&g);
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
    light(&mut g, [x, y, z + 10.0], 4.0);
    quiet(&mut g);
    c.line(wet == 0 && alight(&g) > 0, "nothing catches in the open while it rains, and when it is dry it does again");
    // a house: two rooms at the top, one of them under a hole
    let s = match home(&mut g, breaking::SIDING, 2) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden house"),
    };
    survival_mut(&mut g).blaze.parts.clear();
    survival_mut(&mut g).blaze.houses.clear();
    list_house(&mut g, &s);
    let (a, b) = (room(&g, &s, 0, 0, 1), room(&g, &s, 1, 0, 1));
    let q = survival(&g).blaze.parts[a];
    g.world.open_roof(&s, RoofHole::new(&s, q.at[0], q.at[1], 1.0, 0.0, 30.0, 20.0));
    for k in [a, b] {
        let p = &mut survival_mut(&mut g).blaze.parts[k];
        (p.heat, p.age) = (1.0, 10.0);
    }
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.8));
    wait(&mut g, 35 * 60);
    let (p, r) = (survival(&g).blaze.parts[a], survival(&g).blaze.parts[b]);
    let black = g.world.doors.is_burnt(s.lcx, s.lcy, 1, 0, 0) && g.world.doors.is_doused(s.lcx, s.lcy, 1, 0, 0);
    c.line(!p.alight() && r.alight() && black, "under a hole in the roof the rain puts a room out, black, and under a whole one it burns on");
}

// What stands on a house's ground floor: pieces that burn, doors, and things on its shelves.
fn standing(g: &Game, s: &HouseSpec) -> (usize, usize, usize) {
    let plan = housewalk::find_plan(&g.world.plans, s).unwrap_or(0);
    let pieces = g.world.plans[plan].pieces.iter().filter(|p| p.floor == 0 && p.state != furnish::REMOVED && wreck::made_of(p.kind).map_or(false, |m| blaze::lasts(m.1, 1.0) > 0.0)).count();
    let mut doors = 0;
    for slot in g.world.slots.iter() {
        for h in slot.open.iter().filter(|h| h.spec.lcx == s.lcx && h.spec.lcy == s.lcy) {
            doors += h.doors.iter().filter(|d| h.cuts[d.cut].floor == 0 && d.hp > 0.0).count();
        }
    }
    let key = house_key(s);
    let things = survival(g).loot.shelves.houses.iter().find(|h| (h.hx, h.hy) == key).map_or(0, |h| h.things.len());
    (pieces, doors, things)
}

// The parts of this house's ground floor, or of its top one, at this age.
fn storey(g: &Game, s: &HouseSpec, floor: u8, age: f64) -> Vec<(usize, f64)> {
    let of = |p: &Part| matches!(p.what, What::Room { lot_x, lot_y, floor: f, .. } if lot_x == s.lcx && lot_y == s.lcy && f == floor);
    survival(g).blaze.parts.iter().enumerate().filter(|p| of(p.1)).map(|p| (p.0, age)).collect()
}

fn holes_of(g: &Game, s: &HouseSpec) -> usize {
    g.world.doors.roofs.iter().filter(|r| r.lot_x == s.lcx && r.lot_y == s.lcy).count()
}

// What a room loses: its furniture after twenty to fifty seconds, its doors after thirty-five, the roof over it after a minute.
fn loses(c: &mut Check) {
    let mut g = game();
    let s = match home(&mut g, breaking::SIDING, 2) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden house"),
    };
    let (x, y) = to_world(&s, s.shift, s.front_b + 220.0);
    let at = (x, y, g.world.footing(x, y));
    g.teleport(x, y, 0.0);
    wait(&mut g, 90);
    list_house(&mut g, &s);
    let wood_lies = |g: &Game| survival(g).loot.ground.iter().filter(|t| t.stack.item == item::WOOD).count();
    let (before, lay, wood0) = (standing(&g, &s), survival(&g).loot.ground.len(), wood_lies(&g));
    let held = storey(&g, &s, 0, 19.0);
    held_for(&mut g, 150, at, &held);
    let young = standing(&g, &s);
    let held = storey(&g, &s, 0, 34.0);
    held_for(&mut g, 150, at, &held);
    let older = standing(&g, &s);
    let held = storey(&g, &s, 0, 51.0);
    held_for(&mut g, 150, at, &held);
    let after = standing(&g, &s);
    let (fell, wood1) = (survival(&g).loot.ground.len() - lay, wood_lies(&g));
    c.line(before.0 > 3 && young.0 == before.0 && older.0 < before.0 && after.0 == 0, &format!("the {} pieces of furniture on a burning floor all stand after 19 s, {} after 34 s and none after 51 s", before.0, older.0));
    c.line(before.1 > 0 && young.1 == before.1 && older.1 == before.1 && after.1 == 0, &format!("its {} doors stand at 34 s and are gone at 51 s", before.1));
    let gone = before.2 - after.2;
    c.line(gone >= 6 && fell > 0 && fell * 2 < gone && wood1 == wood0, &format!("of {} things that lay in them {} are on the floor, and no wood is left of any of it", gone, fell));
    let held = storey(&g, &s, 1, 59.0);
    held_for(&mut g, 150, at, &held);
    let none = holes_of(&g, &s);
    let held = storey(&g, &s, 1, 70.0);
    held_for(&mut g, 600, at, &held);
    let holes = holes_of(&g, &s);
    c.line(held.len() > 4 && none == 0 && holes >= 2 && holes <= 4, &format!("the roof stands over a room that has burnt for 59 s, and after a minute has {} holes, of {} rooms under it", holes, held.len()));
}

// A crate with things in it burns: every third thing is left.
fn a_crate(c: &mut Check) {
    let mut g = game();
    let z = g.world.footing(g.ch.x + 200.0, g.ch.y);
    let (x, y) = (g.ch.x + 200.0, g.ch.y);
    survival_mut(&mut g).craft.put_prop(CraftProp { id: 0, kind: craft::PROP_CRATE, x: x, y: y, z: z, yaw: 0.0, age: 0.0, hp: 1.0, on: false });
    wait(&mut g, 4);
    for n in 0..9 {
        if let Some(k) = survival(&g).camp.stores.first().map(|_| 0) {
            survival_mut(&mut g).camp.stores[k].g.cargo.push(survival::bag::Entry { item: item::BEANS, count: 1, place: survival::bag::INSIDE, x: n, y: 0, turned: false });
        }
    }
    light(&mut g, [x, y, z + 10.0], 4.0);
    for _n in 0..(90 * 60) {
        quiet(&mut g);
        if survival(&g).craft.props.is_empty() {
            break;
        }
    }
    let left: u16 = survival(&g).loot.ground.iter().filter(|t| t.stack.item == item::BEANS && (t.x - x).abs() < 100.0 && (t.y - y).abs() < 100.0).map(|t| t.stack.count).sum();
    c.line(survival(&g).craft.props.is_empty() && left == 3, &format!("a crate with 9 things in it burns, and {} of them lie there", left));
}

// What needs a wooden house of two storeys with the player in it, or at it.
fn in_a_house(c: &mut Check) {
    let mut g = game();
    let s = match home(&mut g, breaking::SIDING, 2) {
        Some(s) => s,
        None => return c.line(false, "there is a wooden house"),
    };
    who_is_in_it(c, &mut g, &s);
    smoke(c, &mut g, &s);
    hot_things(c, &mut g, &s);
}

// In a round of battle royale nothing spreads.
fn a_round(c: &mut Check) {
    let mut g = Game::with_options(worldlib::royale::VIEW, true, true, true);
    g.world.set_detail(16);
    g.world.radius = 4;
    g.world.set_rich(true);
    g.enable_houses();
    g.mode = ROYALE;
    g.arms_on = true;
    g.newcomers = true;
    g.begin_royale(5);
    g.enable_survival();
    g.lay_royale();
    wait(&mut g, 60);
    // (at the foot of a tree: all of the small island is there, and the player still in the aeroplane)
    let mut near: Vec<Obstacle> = Vec::new();
    let mut tree = None;
    for k in 0..1600 {
        if tree.is_none() {
            g.world.obstacles_near(((k % 40) as f64 - 19.5) * 1000.0, ((k / 40) as f64 - 19.5) * 1000.0, 400.0, &mut near);
            tree = near.iter().find(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE)).map(|o| (o.x, o.y));
        }
    }
    let (x, y) = match tree {
        Some(at) => at,
        None => return c.line(false, "there is a tree on the island of a round"),
    };
    let z = g.world.footing(x, y);
    let lit = |g: &mut Game| {
        light(g, [x, y, z + 5.0], 150.0);
        survival_mut(g).set_fire(x + 60.0, y, z);
        // (at once: what is far from the player is soon forgotten, and he is up in the aeroplane)
        let caught = survival(g).blaze.any();
        wait(g, 120);
        caught || survival(g).blaze.any()
    };
    let round = lit(&mut g) || !g.world.doors.burnt.is_empty();
    // (the same fire at the same place, where a fire does spread)
    survival_mut(&mut g).mode.spreads = true;
    let otherwise = lit(&mut g);
    c.line(!round && otherwise, "in a round of battle royale nothing spreads, and the same fire does where it may");
}

// What three houses and sixty trees alight cost, with sixty zombies about.
fn costs(c: &mut Check) {
    let mut g = game();
    let trees_about = |g: &mut Game| {
        let mut near: Vec<Obstacle> = Vec::new();
        g.world.obstacles_near(g.ch.x, g.ch.y, 3000.0, &mut near);
        near.iter().filter(|o| breakwall::stuff_of(o).map_or(false, |s| s.0 == breaking::TREE)).take(60).copied().collect::<Vec<Obstacle>>()
    };
    // where there are three wooden houses and trees about them
    let (hx, hy) = (g.ch.x, g.ch.y);
    let (mut best, mut at) = (0, (hx, hy));
    for n in 0..49 {
        let (x, y) = (hx + ((n % 7) as f64 - 3.0) * 3000.0, hy + ((n / 7) as f64 - 3.0) * 3000.0);
        g.teleport(x, y, 0.0);
        wait(&mut g, 30);
        let score = homes(&g, breaking::SIDING).len().min(3) * 1000 + trees_about(&mut g).len();
        if score > best {
            (best, at) = (score, (g.ch.x, g.ch.y));
        }
        if best >= 3060 {
            break;
        }
    }
    g.teleport(at.0, at.1, 0.0);
    wait(&mut g, 90);
    survival_mut(&mut g).blaze.held = Some(([0.0, 0.0], 0.0));
    let houses: Vec<HouseSpec> = homes(&g, breaking::SIDING).into_iter().take(3).collect();
    for h in houses.iter() {
        let (x, y) = to_world(h, h.shift, h.front_b - h.d * 0.5);
        light(&mut g, [x, y, h.base + 40.0], 10.0);
    }
    let trees = trees_about(&mut g);
    for o in trees.iter() {
        let z = g.world.footing(o.x, o.y);
        light(&mut g, [o.x, o.y, z + 5.0], 2.0);
    }
    let (px, py) = (g.ch.x, g.ch.y);
    for k in 0..60 {
        let turn = k as f32 * 0.7;
        let far = 350.0 + 12.0 * k as f64;
        let (x, y) = (px + far * turn.cos() as f64, py + far * turn.sin() as f64);
        let z = g.world.footing(x, y);
        survival_mut(&mut g).foes.spawn(foe::WALKER, x, y, z, 0.0, Mind::Idle, false);
    }
    let (mut sum, mut longest, mut over, mut remade, mut most) = (0.0f64, 0.0f64, 0, 0, 0);
    let frames = 45 * 60;
    for _n in 0..frames {
        let was = g.world.interiors_built;
        let t = std::time::Instant::now();
        frame(&mut g, &input(0, 0));
        let took = t.elapsed().as_secs_f64() * 1000.0;
        survival_mut(&mut g).needs = Needs::new();
        let houses_made = g.world.interiors_built.wrapping_sub(was);
        remade += houses_made;
        most = most.max(houses_made);
        sum += took;
        longest = longest.max(took);
        over += if took > 3.0 && houses_made == 0 { 1 } else { 0 };
    }
    println!("  {} houses and {} trees lit, 60 zombies: a frame of {:.2} ms, the longest {:.1} ms; {} frames over 3 ms with no house made again, {} times one was", houses.len(), trees.len(), sum / frames as f64, longest, over, remade);
    c.line(houses.len() == 3 && trees.len() == 60 && most <= 1, "with three houses and sixty trees alight never two houses are made again in one frame");
}

// The same twice, to the bit.
fn twice(c: &mut Check) {
    let mut all: Vec<[u64; 14]> = Vec::new();
    for _k in 0..2 {
        let mut g = game();
        if let Some(s) = home(&mut g, breaking::SIDING, 2) {
            let (x, y) = to_world(&s, s.shift, s.front_b - 40.0);
            light(&mut g, [x, y, s.base + 40.0], 10.0);
        }
        wait(&mut g, 1800);
        all.push(g.fingerprint());
    }
    c.line(all[0] == all[1], "the same fire twice ends in the same world");
}

pub fn run(c: &mut Check) {
    rules(c);
    a_fence(c);
    a_house(c, breaking::SIDING, "wooden");
    a_house(c, breaking::BRICK, "brick");
    a_bottle(c);
    in_a_house(c);
    sears(c);
    a_campfire(c);
    water(c);
    cars_and_bottles(c);
    loses(c);
    a_crate(c);
    a_wood(c);
    black_trees(c);
    water_on_it(c);
    rain(c);
    others(c);
    left_behind(c);
    kept_black(c);
    a_round(c);
    costs(c);
    twice(c);
}
