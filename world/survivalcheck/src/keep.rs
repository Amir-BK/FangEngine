// Keeping a base: what is round something built is the same after the game was closed and begun again from the text, and in a new life;
// what is far from it is made anew; a text of another world, or one that makes no sense, does no harm; and with nothing built there is
// nothing to keep.

use survival::bag::{self, Entry, Stack, INSIDE};
use survival::building::{self, SIDE};
use survival::item;
use survival::needs::Needs;
use worldlib::blocks::{self, Built};
use worldlib::breakwall::stuff_of;
use worldlib::doors::DoorAt;
use worldlib::game::Game;
use worldlib::housewalk::{find_plan, piece_block, to_world};
use worldlib::obstacle::{KIND_FENCE, KIND_POLE, KIND_ROCK, KIND_TRUNK};
use worldlib::town::HouseSpec;
use worldlib::wreck::{made_of, PieceHit};

use crate::harness::{frame, input, new_game, survival, survival_mut, Check};

fn calm(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).foes.list.clear();
        survival_mut(g).needs = Needs::new();
        frame(g, &input(0, 0));
    }
}

fn homes(g: &Game) -> Vec<HouseSpec> {
    let mut out = Vec::new();
    for i in 0..g.world.slots.len() {
        for h in g.world.slots[i].open.iter() {
            if h.spec.civic == 0 && find_plan(&g.world.plans, &h.spec).map(|p| g.world.plans[p].ready()).unwrap_or(false) {
                out.push(h.spec);
            }
        }
    }
    out
}

fn house_at(g: &Game, s: &HouseSpec) -> Option<(usize, usize)> {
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

// Breaks a piece of the back wall, a door and three pieces of furniture of this house, and opens another door. False: it could not.
fn harm(g: &mut Game, s: &HouseSpec) -> bool {
    let (i, k) = match house_at(g, s) {
        Some(v) => v,
        None => return false,
    };
    let n = g.world.slots[i].open[k].doors.len();
    if n < 2 {
        return false;
    }
    g.world.hit_door(DoorAt { slot: i, house: k, n: n - 1 }, 1000.0);
    g.world.set_door(DoorAt { slot: i, house: k, n: 0 }, true);
    let p = match find_plan(&g.world.plans, s) {
        Some(p) => p,
        None => return false,
    };
    let mut broken = 0;
    for m in 0..g.world.plans[p].pieces.len() {
        let piece = g.world.plans[p].pieces[m];
        let b = piece_block(&g.world.plans[p].spec, &piece);
        if broken < 3 && piece.blocks && made_of(piece.kind).is_some() && b.a1 > b.a0 {
            g.world.hurt_piece(&PieceHit { t: 0.5, slot: i, house: k, plan: p, n: m, piece: piece }, if broken == 2 { 0.5 } else { 1.0 });
            broken += 1;
        }
    }
    // along the back wall, from outside
    let h = &g.world.slots[i].open[k];
    let floor = h.floor_z(0);
    let (a0, a1, f0) = (h.a0, h.a1, h.f0);
    let mut a = a0 + 30.0;
    while a < a1 - 30.0 {
        let (from, to) = (to_world(s, a, f0 - 30.0), to_world(s, a, f0 + 12.0));
        if let Some(m) = g.world.wall_met([from.0, from.1, floor + 45.0], [to.0, to.1, floor + 45.0], true) {
            g.world.hurt_wall(&m, 1.0);
            return broken == 3;
        }
        a += 10.0;
    }
    false
}

// Some blocks behind the house, one of each kind, one of them struck.
fn build(g: &mut Game, s: &HouseSpec) -> usize {
    let c = to_world(s, 0.0, -300.0);
    let z = g.world.footing(c.0, c.1);
    let mut n = 0;
    for kind in 0..building::KINDS {
        let b = Built { kind: kind, x: c.0 + 24.0 * (kind as f64), y: c.1 + 32.0 * (kind as f64), ux: 0.6, uy: 0.8, z: z + 0.1, foot: z - 3.3, turn: blocks::WEST, over: false, left: if kind == 1 { 0.7 } else { 1.0 }, hid: 0 };
        n += if g.world.blocks.add(b) { 1 } else { 0 };
    }
    n
}

fn lines(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    v.sort();
    v
}

// What lies in the packs on the ground, a word for each thing.
fn packed(g: &Game) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for t in survival(g).loot.ground.iter() {
        for e in t.cargo.iter() {
            v.push(format!("{} {} {} {} {} {}", t.stack.item, e.item, e.count, e.x, e.y, e.turned));
        }
    }
    v.sort();
    v
}

fn count(text: &str, what: &str) -> usize {
    text.lines().filter(|l| l.starts_with(what)).count()
}

// The house's walls, doors and furniture as they are met: holes, doors broken, doors open, pieces.
fn state(g: &Game, s: &HouseSpec) -> Option<(usize, usize, usize, usize)> {
    let (i, k) = house_at(g, s)?;
    let h = &g.world.slots[i].open[k];
    Some((h.holes.len(), h.doors.iter().filter(|d| d.hp <= 0.0).count(), h.doors.iter().filter(|d| d.open).count(), h.pieces.len()))
}

pub fn run(c: &mut Check) {
    println!("keep:");
    // the file has things by their names, word by word
    let mut same = 0;
    for a in 0..item::COUNT {
        let name = item::def(a as u8).name;
        let words: Vec<&str> = name.split_whitespace().collect();
        let first = (0..item::COUNT).find(|b| item::def(*b as u8).name == name);
        same += (words.join(" ") == name && name.len() > 0 && first == Some(a)) as usize;
    }
    c.line(same == item::COUNT, "every thing has a name of its own, which the file keeps as it is");
    let mut g = new_game();
    g.world.set_rich(true);
    calm(&mut g, 300);
    let list = homes(&g);
    let near = match list.first() {
        Some(s) => *s,
        None => {
            c.line(false, "there is an open home near the start");
            return;
        }
    };
    let whole = state(&g, &near);
    // with nothing built
    c.line(harm(&mut g, &near), "a wall, a door and furniture of a home are broken");
    c.line(g.kept().is_empty(), "with nothing built nothing is kept");
    survival_mut(&mut g).dead = true;
    frame(&mut g, &input(fang::host::KEY_RESTART, 0));
    calm(&mut g, 300);
    c.line(g.world.doors.holes.is_empty() && g.world.doors.list.is_empty() && g.world.doors.wrecks.is_empty() && state(&g, &near) == whole, "and a new life has all of it whole");
    // a base beside it
    let n = build(&mut g, &near);
    harm(&mut g, &near);
    let mut fell: Vec<(f64, f64, u8)> = Vec::new();
    let middle = to_world(&near, 0.0, 0.0);
    for i in 0..g.world.slots.len() {
        for o in g.world.slots[i].obs.iter() {
            if g.world.slots[i].live && fell.len() < 4 && (o.kind == KIND_TRUNK || o.kind == KIND_ROCK || o.kind == KIND_FENCE || o.kind == KIND_POLE) && stuff_of(o).is_some() && g.world.is_kept(o.x, o.y) {
                fell.push((o.x, o.y, o.kind));
            }
        }
    }
    let felled = g.world.break_things(&fell);
    survival_mut(&mut g).loot.ground.clear();
    survival_mut(&mut g).drop_stack(Stack { item: item::BEANS, count: 7 }, middle.0 + 20.0, middle.1, 30.25);
    // a pack with things in it, one of them turned
    let inside = |what: u8, count: u16, x: u8, turned: bool| Entry { item: what, count: count, place: INSIDE, x: x, y: 0, turned: turned };
    survival_mut(&mut g).drop_parted(&[bag::loose(item::FIELD_PACK, 1), inside(item::BEANS, 1, 0, false), inside(item::KNIFE, 1, 2, true)], middle.0 - 20.0, middle.1, 30.25);
    let stowed = packed(&g);
    // and things far from it: another house, a stack
    let other = match list.iter().find(|s| !g.world.is_kept(s.lcx, s.lcy)) {
        Some(s) => Some(*s),
        None => None,
    };
    if let Some(s) = &other {
        harm(&mut g, s);
    }
    survival_mut(&mut g).drop_stack(Stack { item: item::SOUP, count: 3 }, middle.0 + 5000.0, middle.1, 0.0);
    calm(&mut g, 200);
    let hurt = state(&g, &near);
    let text = g.kept();
    println!("      {} lines, {} bytes: {} blocks, {} doors, {} walls, {} pieces, {} felled, {} lying; a house far off: {}", text.lines().count(), text.len(), count(&text, "block"), count(&text, "door"), count(&text, "wall"), count(&text, "piece"), count(&text, "felled"), count(&text, "lies"), other.is_some());
    c.line(n == building::KINDS as usize && count(&text, "block") == n && count(&text, "door") == 2 && count(&text, "wall") == 1 && count(&text, "piece") == 3 && felled && count(&text, "felled") >= fell.len() && count(&text, "lies") == 2 && count(&text, "in ") == 2, "with something built beside it all of that is kept, and nothing from far off");
    c.line(hurt != whole && hurt.map(|h| h.0 == 1 && h.1 == 1 && h.2 >= 1).unwrap_or(false), &format!("the house is as it was left: {:?} of {:?}", hurt, whole));
    // the game is closed and begun again
    let mut h = new_game();
    h.world.set_rich(true);
    let took = h.take_kept(&text);
    c.line(took == n && lines(&h.kept()) == lines(&text), "a new game takes the text, and keeps exactly the same");
    calm(&mut h, 400);
    c.line(state(&h, &near) == hurt, &format!("the house there is the same: {:?}", state(&h, &near)));
    let mut scratch = Vec::new();
    let mut back = 0;
    for f in fell.iter() {
        h.world.obstacles_near(f.0, f.1, 3.0, &mut scratch);
        back += scratch.iter().filter(|o| o.kind == f.2 && (o.x - f.0).abs() < 0.01 && (o.y - f.1).abs() < 0.01).count();
    }
    c.line(fell.len() > 0 && back == 0, &format!("none of the {} trees, rocks, fences and poles that were felled is back", fell.len()));
    let beans: u32 = survival(&h).loot.ground.iter().filter(|t| t.stack.item == item::BEANS && t.stack.count == 7 && t.z == 30.25).map(|t| t.stack.count as u32).sum();
    c.line(beans == 7, "what lay there lies there");
    c.line(stowed.len() == 2 && packed(&h) == stowed, &format!("and the pack has in it what it had: {:?}", packed(&h)));
    // a new life in it
    if let Some(s) = &other {
        harm(&mut h, s);
    }
    let far = h.world.doors.list.iter().filter(|r| !h.world.is_kept(r.lot_x, r.lot_y)).count();
    for round in 0..2 {
        survival_mut(&mut h).dead = true;
        frame(&mut h, &input(fang::host::KEY_RESTART, 0));
        calm(&mut h, 400);
        let after = h.kept();
        let same = |t: &str| -> Vec<String> { lines(t).into_iter().filter(|l| !l.starts_with("lies") && !l.starts_with("in ")).collect() };
        let left = h.world.doors.list.iter().filter(|r| !h.world.is_kept(r.lot_x, r.lot_y)).count();
        c.line(!survival(&h).dead && same(&after) == same(&text) && after.contains("lies 7 ") && state(&h, &near) == hurt, &format!("new life {}: the base and the house beside it are as they were", round + 1));
        c.line(packed(&h) == stowed, "and so is the pack");
        if round == 0 {
            c.line(left == 0 && (far > 0 || other.is_none()), &format!("and the house far off is whole again ({} doors of it were not)", far));
            println!("      {} stacks lie near it", count(&after, "lies"));
        }
    }
    // the last block taken away: nothing is kept
    let mut bare = new_game();
    let before = bare.fingerprint();
    c.line(bare.take_kept("") == 0 && bare.take_kept(&text.replace("block ", "blocks ")) == 0 && bare.fingerprint() == before, "a text without blocks changes nothing");
    c.line(bare.take_kept(&text.replacen("world ", "world x", 1)) == 0 && bare.fingerprint() == before, "nor does one of another world");
    // broken lines are passed over
    let first = text.lines().find(|l| l.starts_with("block")).unwrap_or("").to_string();
    let mut bad = format!("world {}\n{}\n", bare.world.mark(), first);
    for l in ["block", "block 9 1 1 1 0 0 0 0 0 1 0", "block 0 nan 1 1 0 0 0 0 0 1 0", "block 0 inf 1 1 0 0 0 0 0 1 0", "block 0 900 900 5 5 0 0 0 0 1 0", "door 1 2", "wall 1 2 3", "wall 1 2 0 0 0 1 0 9 0 9 0 9 77 0", "piece", "felled 200 1 1 1", "felled 24 1 1 1", "lies 5 1 1 1 Nothing of the kind", "lies -5 1 1 1 Canned beans", "in 1 0 0 0 Canned beans", "\u{0}\u{1}", "world", "nonsense 1 2 3"] {
        bad.push_str(l);
        bad.push('\n');
    }
    let ground = survival(&bare).loot.ground.len();
    c.line(bare.take_kept(&bad) == 1 && bare.world.doors.list.is_empty() && bare.world.doors.holes.is_empty() && bare.world.edits_stamp == 0 && survival(&bare).loot.ground.len() == ground, "lines that make no sense are passed over");
    // a pack holds no more than goes in, whatever the lines say
    let pack = item::def(item::FIELD_PACK).name;
    let can = item::def(item::BEANS).name;
    let odd = format!("world {}\n{}\nlies 1 9 9 9 {}\nin 1 0 0 0 {}\nin 1 0 0 0 {}\nin 1 200 0 0 {}\nin 0 1 0 0 {}\nin 60000 1 0 0 {}\nin 1 1 0 0 {}\n", bare.world.mark(), first, pack, can, can, can, can, can, pack);
    let mut other = new_game();
    c.line(other.take_kept(&odd) == 1 && packed(&other).len() == 1, "a pack takes only what goes into it");
    calm(&mut bare, 30);
    // a large one
    let mut n = 0;
    let z = bare.world.footing(middle.0, middle.1);
    'all: for up in 0..10 {
        for i in 0..13 {
            for j in 0..13 {
                let b = Built { kind: building::WOOD, x: middle.0 + 900.0 + SIDE * (i as f64), y: middle.1 + SIDE * (j as f64), ux: 1.0, uy: 0.0, z: z + SIDE * (up as f64), foot: z, turn: 0, over: false, left: 1.0, hid: 0 };
                if !bare.world.blocks.add(b) {
                    break 'all;
                }
                n += 1;
            }
        }
    }
    let t = std::time::Instant::now();
    let big = bare.kept();
    let wrote = t.elapsed().as_secs_f64() * 1000.0;
    let mut again = new_game();
    let t = std::time::Instant::now();
    let took = again.take_kept(&big);
    let read = t.elapsed().as_secs_f64() * 1000.0;
    c.line(took == n + 1, &format!("{} blocks are written, {} kB, and taken in again", took, big.len() / 1024));
    c.time(wrote < 100.0 && read < 5000.0, &format!("written in {:.1} ms (bound 100), taken in {:.0} ms (bound 5000)", wrote, read));
}
