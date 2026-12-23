// Houses that an edit file removes or places while a life goes on (World::change_edits): a lived-in house taken away under everybody,
// the player upstairs, searching; and one put down on top of zombies and things. Then a few hundred steps of each.

use fang::host::{Input, KEY_E, KEY_F2, KEY_UP};
use fang::pad::{Pad, PAD_LB, PAD_RB, PAD_SOUTH, PAD_WEST};
use survival::bag::Stack;
use survival::item;
use survival::loot::{self, Rolled};
use survival::needs::Needs;
use survival::senses::Mind;
use worldgen::edits::{self, chunk_of, Edits};
use worldgen::furnish::{front_of, Piece, NO_ROOM, OF_SEED, PLACED, REMOVED};
use worldgen::organic_rng::js_atan2;
use worldgen::terrain::Ctx;
use worldlib::editfile;
use worldlib::editor;
use worldlib::game::Game;
use worldlib::housechange::over;
use worldlib::housewalk::{self, HouseWalk, PlanSlot};
use worldlib::padkeys::Hands;
use worldlib::pointer;
use worldlib::survive_foes::{Zombie, INDOORS, OUTDOORS};
use worldlib::sites;
use worldlib::survive_loot::{piece_key, placed_room_kind, placed_things, room_things, Ground};
use worldlib::town::{self, house_centre, placed_spec, HouseSpec};

use crate::doors::quiet;
use crate::foes::{find, spawn};
use crate::harness::{frame, input, new_grid_game, survival, survival_mut, Check, DT};
use crate::loot::{face, open_house, search, window};

fn parsed(text: &str) -> Edits {
    match editfile::parse(&format!("world dead-signal grid\n{}\n", text)) {
        Ok(e) => e,
        Err(errors) => {
            println!("FAIL  the check's own edits: {}", errors[0]);
            std::process::exit(1);
        }
    }
}

// Frames in which the player cannot die and nobody is taken away.
fn live(g: &mut Game, keys: u64, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).needs = Needs::new();
        survival_mut(g).dead = false;
        frame(g, &input(keys, 0));
    }
}

// The open home of two storeys or more in the chunk of the figure or beside it, in a town the figure is brought to.
fn home(g: &mut Game) -> Option<HouseSpec> {
    let towns = g.towns_near();
    for n in 0..towns.len() {
        g.teleport(towns[n].1, towns[n].2, 0.0);
        quiet(g, 0, 400);
        let (ccx, ccy) = (chunk_of(g.ch.x), chunk_of(g.ch.y));
        for i in 0..g.world.slots.len() {
            let c = &g.world.slots[i];
            for k in 0..c.open.len() {
                if c.live && (c.cx - ccx).abs() <= 1 && (c.cy - ccy).abs() <= 1 && c.open[k].spec.civic == 0 && c.open[k].storeys >= 2 {
                    return Some(c.open[k].spec);
                }
            }
        }
    }
    None
}

fn walk_of<'a>(g: &'a Game, s: &HouseSpec) -> Option<&'a HouseWalk> {
    for i in 0..g.world.slots.len() {
        for k in 0..g.world.slots[i].open.len() {
            let h = &g.world.slots[i].open[k];
            if g.world.slots[i].live && h.spec.lcx == s.lcx && h.spec.lcy == s.lcy {
                return Some(h);
            }
        }
    }
    None
}

// Places on a storey with no wall near, from one corner to the other: (x, y, floor height).
fn places(g: &Game, s: &HouseSpec, floor: usize) -> Vec<(f64, f64, f64)> {
    let mut out = Vec::new();
    if let Some(h) = walk_of(g, s) {
        let mut a = h.a0 + 30.0;
        while a < h.a1 - 30.0 {
            let mut f = h.f0 + 30.0;
            while f < h.f1 - 30.0 {
                let free = !h.wall_at(floor, a, f) && !h.wall_at(floor, a - 16.0, f) && !h.wall_at(floor, a + 16.0, f) && !h.wall_at(floor, a, f - 16.0) && !h.wall_at(floor, a, f + 16.0);
                if free {
                    let (x, y) = housewalk::to_world(&h.spec, a, f);
                    out.push((x, y, h.floor_z(floor)));
                }
                f += 37.0;
            }
            a += 41.0;
        }
    }
    out
}

fn stands_at(g: &mut Game, p: (f64, f64, f64)) -> bool {
    g.ch.place(p.0, p.1, 0.0);
    g.ch.z = p.2;
    quiet(g, 0, 2);
    (g.ch.z - p.2).abs() < 2.0
}

fn resident(g: &mut Game, s: &HouseSpec, p: (f64, f64, f64)) -> u32 {
    let id = spawn(g, p.0, p.1, 0.0, Mind::Idle, false);
    let list = &mut survival_mut(g).foes.list;
    for i in 0..list.len() {
        if list[i].id == id {
            let z = &mut list[i];
            z.z = p.2;
            z.resident = true;
            z.inside = INDOORS;
            z.lot_x = s.lcx;
            z.lot_y = s.lcy;
        }
    }
    id
}

fn kill(g: &mut Game, id: u32) {
    let w = &g.world;
    if let Some(sv) = &mut g.survival {
        for i in 0..sv.foes.list.len() {
            if sv.foes.list[i].id == id {
                let (x, y) = (sv.foes.list[i].x, sv.foes.list[i].y);
                sv.hurt_zombie(w, i, 100000.0, false, x + 30.0, y, 0.0, 0.0);
            }
        }
    }
}

fn drop_at(g: &mut Game, p: (f64, f64, f64), count: u16) {
    survival_mut(g).loot.ground.push(Ground { x: p.0, y: p.1, z: p.2, stack: Stack { item: item::SCRAP, count: count } });
}

fn things(g: &Game, count: u16) -> Option<(f64, f64, f64)> {
    let list = &survival(g).loot.ground;
    for i in 0..list.len() {
        if list[i].stack.item == item::SCRAP && list[i].stack.count == count {
            return Some((list[i].x, list[i].y, list[i].z));
        }
    }
    None
}

// Whoever is inside a house is inside one that stands.
fn homeless(g: &mut Game) -> usize {
    let mut all: Vec<Zombie> = Vec::new();
    survival(g).foes.waiting(&mut all);
    for i in 0..survival(g).foes.list.len() {
        all.push(survival(g).foes.list[i]);
    }
    let mut n = 0;
    for z in all.iter() {
        if z.inside == OUTDOORS {
            continue;
        }
        let (cx, cy) = (chunk_of(z.lot_x), chunk_of(z.lot_y));
        let seed = g.world.seed;
        let ctx = Ctx::new(&seed, &mut g.world.cache, cx, cy);
        let mut listed = Vec::new();
        town::houses(&ctx, cx, cy, 0.0, &mut listed);
        n += !listed.iter().any(|h| h.0.lcx == z.lot_x && h.0.lcy == z.lot_y) as usize;
    }
    n
}

fn on_ground(g: &Game, p: (f64, f64, f64)) -> bool {
    (p.2 - g.world.footing(p.0, p.1)).abs() < 3.0
}

// The player upstairs beside a cupboard or bed that E searches.
fn searching(g: &mut Game, s: &HouseSpec, floor: usize) -> bool {
    let near = places(g, s, floor);
    for n in 0..near.len() {
        if !stands_at(g, near[n]) {
            continue;
        }
        for turn in 0..8 {
            g.boom.yaw = (turn as f32) * 0.785;
            g.ch.yaw = g.boom.yaw;
            live(g, 0, 1);
            live(g, KEY_E, 1);
            if survival(g).loot.search.is_some() {
                return true;
            }
            live(g, 0, 1);
        }
    }
    false
}

fn taken_away(c: &mut Check) {
    let mut g = new_grid_game();
    let s = match home(&mut g) {
        Some(s) => s,
        None => {
            c.line(false, "an open home of two storeys");
            return;
        }
    };
    let searched = searching(&mut g, &s, 1);
    let (low, high) = (places(&g, &s, 0), places(&g, &s, 1));
    if low.len() < 3 || high.len() < 3 {
        c.line(false, "room on both floors of the home");
        return;
    }
    survival_mut(&mut g).foes.list.clear();
    let down = resident(&mut g, &s, low[0]);
    let up = resident(&mut g, &s, high[high.len() - 1]);
    let dead = resident(&mut g, &s, high[high.len() / 2]);
    kill(&mut g, dead);
    drop_at(&mut g, low[low.len() / 2], 91);
    drop_at(&mut g, high[0], 92);
    live(&mut g, 0, 90);
    let floor = high[0].2;
    let upstairs = searched && (g.ch.z - floor).abs() < 2.0 && survival(&g).loot.search.is_some();
    let (mx, my) = house_centre(&s);
    let line = format!("remove house {} {} within 1500", mx.round(), my.round());
    g.world.change_edits(parsed(&line));
    live(&mut g, 0, 1);
    let ended = survival(&g).loot.search.is_none() && survival(&g).loot.container.is_none();
    live(&mut g, 0, 300);
    let fell = !g.world.indoors(g.ch.x, g.ch.y, g.ch.z + 30.0) && (g.ch.z - g.world.footing(g.ch.x, g.ch.y)).abs() < 3.0;
    c.line(upstairs && ended && fell, "the home is removed under a player who searches upstairs: the search ends and he is on the ground");
    let out = |g: &Game, id: u32| match find(g, id) {
        Some(z) => z.inside == OUTDOORS && z.resident && z.z < floor - 40.0,
        None => false,
    };
    c.line(out(&g, down) && out(&g, up), "its residents, from both floors, are out of doors on the ground");
    c.line(homeless(&mut g) == 0, "nobody lives or waits in a house that is not there");
    let a = things(&g, 91);
    let b = things(&g, 92);
    let lie = a.map_or(false, |p| on_ground(&g, p)) && b.map_or(false, |p| on_ground(&g, p));
    let mut body = false;
    let dolls = &survival(&g).foes.dolls;
    for i in 0..dolls.len() {
        if dolls[i].id == dead {
            body = dolls[i].z - g.world.footing(dolls[i].x, dolls[i].y) < 40.0;
        }
    }
    c.line(lie && body, "what lay on its floors lies on the ground, the dead one too");
    let from = (g.ch.x, g.ch.y);
    let mut walked = false;
    for turn in 0..4 {
        g.boom.yaw = (turn as f32) * 1.571;
        live(&mut g, KEY_UP, 60);
        walked = walked || (g.ch.x - from.0).abs() + (g.ch.y - from.1).abs() > 60.0;
    }
    c.line(walked, "and the player walks off");
    g.world.change_edits(Edits::none());
    live(&mut g, 0, 300);
    c.line(walk_of(&g, &s).is_some() && homeless(&mut g) == 0, "the line undone, the home stands again");
}

// A spot `away` from the figure, on open ground.
fn open_ground(g: &mut Game, away: f64) -> Option<(f64, f64)> {
    for k in 0..32 {
        let a = (k as f32) * 0.196;
        let x = (g.ch.x + away * (fang::math::cos(a) as f64)).round();
        let y = (g.ch.y + away * (fang::math::sin(a) as f64)).round();
        let seed = g.world.seed;
        let ctx = Ctx::new(&seed, &mut g.world.cache, chunk_of(x), chunk_of(y));
        if ctx.road_near(x, y) > 150.0 && ctx.water_dist(x, y) > 800.0 && !g.world.indoors(x, y, g.world.footing(x, y) + 30.0) {
            return Some((x, y));
        }
    }
    None
}

fn put_down(c: &mut Check) {
    let mut g = new_grid_game();
    quiet(&mut g, 0, 400);
    survival_mut(&mut g).foes.list.clear();
    let (x, y) = match open_ground(&mut g, 700.0) {
        Some(v) => v,
        None => {
            c.line(false, "open ground for a house near the start");
            return;
        }
    };
    let line = format!("place house large {} {} turn 40 storeys 2", x, y);
    let spec = placed_spec(&parsed(&line).places[0], 0.0);
    let mut ids = Vec::new();
    let mut spots = Vec::new();
    for j in 0..3 {
        for i in 0..4 {
            let p = housewalk::to_world(&spec, spec.w * ((i as f64) * 0.3 - 0.45), spec.front_b - spec.d * (0.05 + (j as f64) * 0.45));
            spots.push((p.0, p.1, g.world.footing(p.0, p.1)));
        }
    }
    for n in 0..spots.len() {
        ids.push(spawn(&mut g, spots[n].0, spots[n].1, 0.0, Mind::Idle, false));
    }
    let dead = ids[5];
    kill(&mut g, dead);
    for n in 0..4 {
        drop_at(&mut g, spots[n * 3], 93 + n as u16);
    }
    live(&mut g, 0, 60);
    g.world.change_edits(parsed(&line));
    live(&mut g, 0, 120);
    let mut inside = 0;
    for n in 0..ids.len() {
        if let Some(z) = find(&g, ids[n]) {
            // (a body may lie where it fell, but for the dead one, which is moved as the rest)
            inside += over(&spec, z.x, z.y, 0.0) as usize;
        }
    }
    let mut things_in = 0;
    for n in 0..4 {
        things_in += things(&g, 93 + n).map_or(1, |p| over(&spec, p.0, p.1, 0.0) as usize);
    }
    let mut body = false;
    let dolls = &survival(&g).foes.dolls;
    for i in 0..dolls.len() {
        if dolls[i].id == dead {
            body = !over(&spec, dolls[i].x, dolls[i].y, 0.0);
        }
    }
    let there = walk_of(&g, &spec).is_some();
    c.line(there && inside == 0 && things_in == 0 && body, "a house is put down on zombies, a dead one and things: it stands, with rooms, and none of them is in it");
    live(&mut g, 0, 300);
    let mut walls = 0;
    for n in 0..survival(&g).foes.list.len() {
        let z = survival(&g).foes.list[n];
        walls += crate::foes::in_a_wall(&g, z.x, z.y, z.z) as usize;
    }
    c.line(walls == 0, "300 steps on, nobody is in a wall");
    g.world.change_edits(Edits::none());
    live(&mut g, 0, 300);
    c.line(walk_of(&g, &spec).is_none() && homeless(&mut g) == 0, "and the line undone, it is gone again");
}

// A step at a time, E held, with the hunter in the house: no panic is half of it. How many steps still had a search under way or a
// window open.
fn held(g: &mut Game, frames: u32) -> u32 {
    let mut open = 0;
    for _n in 0..frames {
        live(g, KEY_E, 1);
        let _words = survival(g).use_prompt();
        open += (survival(g).loot.search.is_some() || survival(g).loot.container.is_some()) as u32;
    }
    open
}

// A placed house of three storeys, in use, made one of one storey and then turned: the same name, with a smaller plan under it.
fn made_smaller(c: &mut Check) {
    let mut g = new_grid_game();
    quiet(&mut g, 0, 400);
    let (x, y) = match open_ground(&mut g, 700.0) {
        Some(v) => v,
        None => {
            c.line(false, "open ground for a house near the start");
            return;
        }
    };
    let line = |turn: u32, storeys: u32| format!("place house large {} {} turn {} storeys {}", x, y, turn, storeys);
    let spec = placed_spec(&parsed(&line(40, 3)).places[0], 0.0);
    g.world.change_edits(parsed(&line(40, 3)));
    quiet(&mut g, 0, 200);
    let searched = searching(&mut g, &spec, 2);
    let high = places(&g, &spec, 2);
    if !searched || high.len() < 3 {
        c.line(false, "a search on the third floor of a placed house");
        return;
    }
    survival_mut(&mut g).foes.list.clear();
    let id = resident(&mut g, &spec, high[high.len() - 1]);
    let list = &mut survival_mut(&mut g).foes.list;
    for i in 0..list.len() {
        if list[i].id == id {
            list[i].mind = Mind::Hunt;
        }
    }
    live(&mut g, KEY_E, 30);
    let busy = survival(&g).loot.search.is_some() || survival(&g).loot.container.is_some();
    let top = g.ch.z;
    g.world.change_edits(parsed(&line(40, 1)));
    let first = held(&mut g, 1);
    held(&mut g, 300);
    let low = match walk_of(&g, &spec) {
        Some(h) => h.storeys == 1 && g.ch.z < h.floor_z(0) + 40.0 && g.ch.z < top - 100.0,
        None => false,
    };
    let out = find(&g, id).map_or(false, |z| z.inside == OUTDOORS && z.z < top - 100.0);
    c.line(busy && first == 0 && low && out && homeless(&mut g) == 0, "a house of three storeys made one, searched and hunted in upstairs: the search ends, player and zombie come down");
    g.world.change_edits(parsed(&line(130, 1)));
    held(&mut g, 300);
    let mut walls = 0;
    for n in 0..survival(&g).foes.list.len() {
        let z = survival(&g).foes.list[n];
        walls += crate::foes::in_a_wall(&g, z.x, z.y, z.z) as usize;
    }
    g.world.change_edits(parsed(&line(130, 3)));
    held(&mut g, 100);
    c.line(walls == 0 && walk_of(&g, &spec).map_or(false, |h| h.storeys == 3), "turned, and three storeys again: nobody is in a wall");
}

// What a search of each cupboard of a house would find, by its number in the house's list; "" for what holds nothing.
fn cupboards(g: &Game, s: &HouseSpec, at: usize) -> Vec<String> {
    let slot = &g.world.plans[at];
    let house = survival(g).house_loot_seed(&g.world, s);
    let mut out = vec![String::new(); slot.pieces.len()];
    let mut rolled: Vec<Rolled> = Vec::new();
    for floor in 0..slot.plan.floors.len() {
        for room in 0..slot.plan.floors[floor].rooms.len() {
            room_things(house, &slot.pieces, floor, room, slot.plan.floors[floor].rooms[room].kind, &mut rolled);
            for i in 0..rolled.len() {
                if rolled[i].at != loot::NOWHERE {
                    out[rolled[i].at].push_str(&format!(" {} x{}", item::def(rolled[i].stack.item).name, rolled[i].stack.count));
                }
            }
        }
    }
    out
}

// Of an open house: a cupboard on the ground floor with something in it, that E finds from in front of it, and no second of its
// sort in that room (so that the prompt's name tells them apart); and another with something in it, of the same room if one has (a
// public building's rooms hold one such thing each).
fn two_cupboards(g: &mut Game, s: &HouseSpec) -> Option<(usize, usize)> {
    let at = open_house(g, s)?;
    let full = cupboards(g, s, at);
    let pieces = g.world.plans[at].pieces.clone();
    for i in 0..pieces.len() {
        let p = pieces[i];
        if p.floor != 0 || full[i].is_empty() {
            continue;
        }
        let alone = (0..pieces.len()).all(|k| {
            let q = pieces[k];
            k == i || q.floor != 0 || q.room != p.room || !loot::searchable(q.kind) || loot::container_name(q.kind) != loot::container_name(p.kind)
        });
        if !alone || !face(g, s, &p) {
            continue;
        }
        for pass in 0..2 {
            for k in 0..pieces.len() {
                let q = pieces[k];
                if k != i && q.floor == 0 && (pass == 1 || q.room == p.room) && !full[k].is_empty() && face(g, s, &q) {
                    return Some((i, k));
                }
            }
        }
    }
    None
}

// Frames until a house is open and furnished.
fn opens(g: &mut Game, s: &HouseSpec) -> bool {
    for _n in 0..40 {
        if open_house(g, s).is_some() {
            return true;
        }
        quiet(g, 0, 60);
    }
    false
}

// The private houses that are open at the start, or the public buildings (police, school, fire, power) of the towns near.
fn candidates(g: &mut Game, public: bool) -> Vec<HouseSpec> {
    quiet(g, 0, 600);
    let mut out = Vec::new();
    let (ccx, ccy) = (chunk_of(g.ch.x), chunk_of(g.ch.y));
    if !public {
        for i in 0..g.world.slots.len() {
            for k in 0..g.world.slots[i].open.len() {
                if g.world.slots[i].open[k].spec.civic == 0 {
                    out.push(g.world.slots[i].open[k].spec);
                }
            }
        }
        return out;
    }
    let seed = g.world.seed;
    for ring in 0..25 {
        for dy in -ring..(ring + 1) {
            for dx in -ring..(ring + 1) {
                let (dx, dy): (i32, i32) = (dx, dy);
                if out.len() >= 6 || (dx.abs() != ring && dy.abs() != ring) {
                    continue;
                }
                let ctx = Ctx::new(&seed, &mut g.world.cache, ccx + dx, ccy + dy);
                let mut list = Vec::new();
                town::houses(&ctx, ccx + dx, ccy + dy, 0.0, &mut list);
                for i in 0..list.len() {
                    if list[i].0.civic != 0 && list[i].0.civic < sites::CONTROL {
                        out.push(list[i].0);
                    }
                }
            }
        }
    }
    out
}

// How many things the "name xN" list holds.
fn amount(list: &str) -> u32 {
    let mut n = 0;
    for word in list.split_whitespace() {
        if let Some(v) = word.strip_prefix('x') {
            n += v.parse::<u32>().unwrap_or(0);
        }
    }
    n
}

// A cupboard removed by an edit file (docs/design/edits.md, "Furniture"), in a house and in a public building: every other one of
// the house holds what it held, to the rolls and to a search, and what was in the removed one is not to be had.
fn furniture(c: &mut Check, public: bool) {
    let what = if public { "a public building" } else { "a house" };
    let mut g = new_grid_game();
    let list = candidates(&mut g, public);
    let mut found = None;
    for i in 0..list.len() {
        let s = list[i];
        if public {
            let (x, y) = house_centre(&s);
            g.teleport(x, y, 0.0);
        }
        if !opens(&mut g, &s) {
            continue;
        }
        if let Some((gone, kept)) = two_cupboards(&mut g, &s) {
            found = Some((s, gone, kept));
            break;
        }
    }
    let (s, gone, kept) = match found {
        Some(v) => v,
        None => {
            c.line(false, &format!("{} with two cupboards that hold something", what));
            return;
        }
    };
    let at = match open_house(&g, &s) {
        Some(a) => a,
        None => return,
    };
    let before = cupboards(&g, &s, at);
    let piece = g.world.plans[at].pieces[gone];
    let other = g.world.plans[at].pieces[kept];
    let (x, y) = housewalk::piece_at(&s, &piece);
    let line = format!("remove {} {} {}", edits::FURNITURE[piece.kind as usize], (x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0);

    // a new life in the world with the line
    let mut g = new_grid_game();
    g.set_edits(parsed(&line));
    if public {
        let (x, y) = house_centre(&s);
        g.teleport(x, y, 0.0);
    }
    quiet(&mut g, 0, 600);
    let at = match (opens(&mut g, &s), open_house(&g, &s)) {
        (true, Some(a)) => a,
        _ => {
            c.line(false, &format!("{} opens in the world with the line", what));
            return;
        }
    };
    let after = cupboards(&g, &s, at);
    let removed = g.world.plans[at].pieces.len() == before.len() && g.world.plans[at].pieces[gone].state == REMOVED;
    let others = g.world.plans[at].pieces.iter().filter(|p| p.state != OF_SEED).count();
    let same = after == before;
    c.line(removed && others == 1 && same, &format!("{}: a removed {} stays in the list, and every cupboard rolls what it rolled", what, loot::container_name(piece.kind)));
    let offered = face(&mut g, &s, &piece);
    c.line(!offered, &format!("{}: E offers nothing where it stood, so what it held cannot be had ({})", what, before[gone].trim()));
    let ready = face(&mut g, &s, &other);
    search(&mut g);
    let mut got = String::new();
    if let Some(k) = &survival(&g).loot.container {
        for i in 0..k.items.len() {
            got.push_str(&format!(" {} x{}", item::def(k.items[i].item).name, k.items[i].count));
        }
    }
    // (a window adds up the stacks of one thing: the amounts are compared)
    c.line(ready && amount(&before[kept]) > 0 && amount(&got) == amount(&before[kept]), &format!("{}: a search of another, a {}, finds{}", what, loot::container_name(other.kind), got));
}

// What a search of the last placed piece of a house under these lines would find, as a window's words; how many stacks.
fn placed_window(g: &Game, s: &HouseSpec, lines: &str) -> (String, usize, Piece) {
    let mut slot = PlanSlot::new(&g.world.seed, s, 0, 0);
    while !slot.ready() {
        slot.furnish_next(&g.world.seed, s);
    }
    slot.apply(&parsed(lines), 1);
    let p = slot.pieces[slot.pieces.len() - 1];
    let mut rolled: Vec<Rolled> = Vec::new();
    placed_things(survival(g).house_loot_seed(&g.world, s), &p, placed_room_kind(s, &slot.plan, &p), &mut rolled);
    let mut items: Vec<Stack> = Vec::new();
    for i in 0..rolled.len() {
        if rolled[i].at == 0 {
            loot::put_in(&mut items, rolled[i].stack);
        }
    }
    let mut out = String::from(loot::container_name(p.kind));
    for i in 0..items.len() {
        out.push_str(&format!(", {} x{}", item::def(items[i].item).name, items[i].count));
    }
    (out, items.len(), p)
}

// A `place` line for a piece like `p` of the house at `s`, `by` units of the world farther east.
fn like(s: &HouseSpec, p: &Piece, by: f64) -> String {
    let (x, y) = housewalk::piece_at(s, p);
    let (vx, vy) = housewalk::looks(s, p.turn);
    let turn = js_atan2(vy, vx) * (180.0 / 3.141592653589793);
    let (wide, deep) = if p.turn % 2 == 0 { (p.hx * 2.0, p.hy * 2.0) } else { (p.hy * 2.0, p.hx * 2.0) };
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    format!("place {} {} {} floor {} turn {} wide {} deep {} high {}", edits::FURNITURE[p.kind as usize], tenth(x + by), tenth(y), p.floor + 1, tenth(turn), tenth(wide), tenth(deep), tenth(p.height))
}

// A new life in the world with the lines, the house at `s` open.
fn life_with(lines: &str, s: &HouseSpec, public: bool) -> Option<(Game, usize)> {
    let mut g = new_grid_game();
    g.set_edits(parsed(lines));
    if public {
        let (x, y) = house_centre(s);
        g.teleport(x, y, 0.0);
    }
    quiet(&mut g, 0, 600);
    if !opens(&mut g, s) {
        return None;
    }
    let at = open_house(&g, s)?;
    Some((g, at))
}

// The piece of the open house kept under `key`, if it can be faced.
fn face_key(g: &mut Game, s: &HouseSpec, key: u32) -> bool {
    let at = match open_house(g, s) {
        Some(a) => a,
        None => return false,
    };
    let pieces = g.world.plans[at].pieces.clone();
    for n in 0..pieces.len() {
        if piece_key(n, &pieces[n]) == key {
            return face(g, s, &pieces[n]);
        }
    }
    false
}

// A cupboard placed by an edit file where one was removed (docs/design/edits.md, "Furniture"): the seed's roll what they rolled; it
// has contents of its own, the same whatever the other lines are and in whatever order; partly taken, another edit of the house
// neither refills nor empties it; and one with its middle in a wall can be searched.
fn put_in_place(c: &mut Check, public: bool) {
    let what = if public { "a public building" } else { "a house" };
    let mut g = new_grid_game();
    let list = candidates(&mut g, public);
    let mut found = None;
    for i in 0..list.len() {
        let s = list[i];
        if public {
            let (x, y) = house_centre(&s);
            g.teleport(x, y, 0.0);
        }
        if !opens(&mut g, &s) {
            continue;
        }
        if let Some((gone, kept)) = two_cupboards(&mut g, &s) {
            found = Some((s, gone, kept));
            break;
        }
    }
    let (s, gone, kept) = match found {
        Some(v) => v,
        None => {
            c.line(false, &format!("{}: cupboards to place one among", what));
            return;
        }
    };
    let at = match open_house(&g, &s) {
        Some(a) => a,
        None => return,
    };
    let before = cupboards(&g, &s, at);
    let piece = g.world.plans[at].pieces[gone];
    let other = g.world.plans[at].pieces[kept];
    let (x, y) = housewalk::piece_at(&s, &piece);
    let remove = format!("remove {} {} {} floor 1 within 1", edits::FURNITURE[piece.kind as usize], (x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0);
    // where it stands, or a little beside it, until it holds enough to take some of (a public one holds one thing at most)
    let mut chosen = None;
    for n in 0..60 {
        let put = like(&s, &piece, (n as f64) * 0.1);
        let (words, stacks, _p) = placed_window(&g, &s, &format!("{}\n{}", remove, put));
        if stacks >= if public { 1 } else { 2 } {
            chosen = Some((put, words));
            break;
        }
    }
    let (put, expected) = match chosen {
        Some(v) => v,
        None => {
            c.line(false, &format!("{}: a placed {} with something in it", what, loot::container_name(piece.kind)));
            return;
        }
    };
    // (the last placed line is the one asked about; and one in a wall behind it)
    let lines = format!("{}\n{}", remove, put);
    let (_w, _n, mine) = placed_window(&g, &s, &lines);
    let key = piece_key(0, &mine);

    let (mut g, at) = match life_with(&lines, &s, public) {
        Some(v) => v,
        None => {
            c.line(false, &format!("{} opens in the world with the placing line", what));
            return;
        }
    };
    let after = cupboards(&g, &s, at);
    let pieces = g.world.plans[at].pieces.clone();
    let same = pieces.len() == before.len() + 1 && after[..before.len()] == before[..] && pieces[before.len()].state == PLACED && after[before.len()].is_empty();
    c.line(same, &format!("{}: with a placed {}, every cupboard of the seed's rolls what it rolled", what, loot::container_name(piece.kind)));
    let ready = face_key(&mut g, &s, key);
    search(&mut g);
    let got = window(&g);
    c.line(ready && got == expected, &format!("{}: it has contents of its own: {}", what, got));
    survival_mut(&mut g).take_from_container(0);
    let left = window(&g);
    survival_mut(&mut g).close_container();
    let stacks = survival(&g).left_in_piece(&s, key as usize);
    c.line(left != got && stacks.is_some(), &format!("{}: some of it taken, left: {}", what, left));

    // other lines, before it and after: another cupboard placed, one of the seed's removed, and the first in another order
    let (ox, oy) = housewalk::piece_at(&s, &other);
    let more = format!("{}\nremove {} {} {} floor 1\n{}", like(&s, &other, 2.0), edits::FURNITURE[other.kind as usize], (ox * 10.0).round() / 10.0, (oy * 10.0).round() / 10.0, lines);
    g.set_edits(parsed(&more));
    quiet(&mut g, 0, 600);
    // (E's word for a searched one is not face's "Search": it is read from the prompt; an emptied one is not offered at all)
    let open = opens(&mut g, &s);
    let _ = face_key(&mut g, &s, key);
    let offered = survival(&g).use_prompt().map_or(false, |p| p.ends_with(loot::container_name(piece.kind)));
    search(&mut g);
    let still = window(&g);
    survival_mut(&mut g).close_container();
    let kept_so = survival(&g).left_in_piece(&s, key as usize) == stacks;
    if stacks == Some(0) {
        c.line(open && !offered && still.is_empty() && kept_so, &format!("{}: after another edit of the house the emptied one is not filled again", what));
    } else {
        c.line(open && offered && still == left && kept_so, &format!("{}: after another edit of the house it holds the same: {}", what, still));
    }
    match life_with(&more, &s, public) {
        Some((mut h, _at)) => {
            let ready = face_key(&mut h, &s, key);
            search(&mut h);
            let fresh = window(&h);
            c.line(ready && fresh == expected, &format!("{}: in a new life with the other lines first, the same contents: {}", what, fresh));
        }
        None => c.line(false, &format!("{} opens in the world with more lines", what)),
    }
}

// A cupboard with its middle in a wall belongs to no room: it is searched like any other, and nothing is out of range.
fn in_no_room(c: &mut Check) {
    let mut g = new_grid_game();
    let list = candidates(&mut g, false);
    for i in 0..list.len() {
        let s = list[i];
        let at = match (opens(&mut g, &s), open_house(&g, &s)) {
            (true, Some(a)) => a,
            _ => continue,
        };
        let pieces = g.world.plans[at].pieces.clone();
        for n in 0..pieces.len() {
            let p = pieces[n];
            if p.floor != 0 || !loot::searchable(p.kind) || !face(&mut g, &s, &p) {
                continue;
            }
            // pushed back until its middle is in the wall it stands against
            let (dx, dy) = front_of(p.turn);
            let mut back = p;
            let mut far = 1.0;
            while far < 30.0 && g.world.plans[at].placed_piece(&parsed(&like(&s, &back, 0.0)).pieces_placed[0]).map_or(false, |q| q.room != NO_ROOM) {
                back.x = p.x - dx * far;
                back.y = p.y - dy * far;
                far += 1.0;
            }
            if far >= 30.0 {
                continue;
            }
            let (x, y) = housewalk::piece_at(&s, &p);
            let lines = format!("remove {} {} {} floor 1 within 1\n{}", edits::FURNITURE[p.kind as usize], (x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0, like(&s, &back, 0.0));
            let (_words, _stacks, mine) = placed_window(&g, &s, &lines);
            let key = piece_key(0, &mine);
            let (mut h, _at) = match life_with(&lines, &s, false) {
                Some(v) => v,
                None => continue,
            };
            if mine.room != NO_ROOM || !face_key(&mut h, &s, key) {
                continue;
            }
            let frames = search(&mut h);
            c.line(frames > 0 && survival(&h).loot.container.is_some(), &format!("a house: a placed {} in no room is searched: {}", loot::container_name(p.kind), window(&h)));
            return;
        }
    }
    c.line(false, "a house: a cupboard to push into its wall");
}

// Frames until the chunks in view are built again after a change, and three more.
fn built(g: &mut Game) {
    let mut n = 0;
    live(g, 0, 1);
    while g.world.rebuilding() && n < 600 {
        live(g, 0, 1);
        n += 1;
    }
    live(g, 0, 3);
}

fn change(g: &mut Game, lines: &str) {
    g.world.change_edits(parsed(lines));
    built(g);
}

// The line that takes one of the seed's pieces.
fn gone_line(s: &HouseSpec, p: &Piece) -> String {
    let (x, y) = housewalk::piece_at(s, p);
    format!("remove {} {} {} floor {} within 1", edits::FURNITURE[p.kind as usize], (x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0, p.floor + 1)
}

// Is E's word for what is in front that of a piece of this kind, searched or not?
fn offers(g: &mut Game, s: &HouseSpec, key: u32, kind: u8) -> bool {
    let _ = face_key(g, s, key);
    survival(g).use_prompt().map_or(false, |p| p.ends_with(loot::container_name(kind)) && (p.starts_with("Search ") || p.starts_with("Open ")))
}

// Furniture lines that change while a life goes on (docs/design/edits.md, "Furniture"): searches and windows, and what was taken.
fn changed_while_searched(c: &mut Check) {
    let mut g = new_grid_game();
    let list = candidates(&mut g, false);
    let mut found = None;
    for i in 0..list.len() {
        let s = list[i];
        if !opens(&mut g, &s) {
            continue;
        }
        if let Some((a, b)) = two_cupboards(&mut g, &s) {
            found = Some((s, a, b));
            break;
        }
    }
    let (s, one, two) = match found {
        Some(v) => v,
        None => {
            c.line(false, "changed in play: a house with two cupboards that hold something");
            return;
        }
    };
    let at = match open_house(&g, &s) {
        Some(a) => a,
        None => return,
    };
    let first = g.world.plans[at].pieces[one];
    let second = g.world.plans[at].pieces[two];
    let (key1, key2) = (piece_key(one, &first), piece_key(two, &second));

    // a search under way ends when its piece is taken, and one on another piece goes on
    let ready = face(&mut g, &s, &first);
    live(&mut g, KEY_E, 1);
    let under = survival(&g).loot.search.is_some();
    change(&mut g, &gone_line(&s, &first));
    let ended = survival(&g).loot.search.is_none() && survival(&g).loot.container.is_none() && survival(&g).left_in_piece(&s, key1 as usize).is_none();
    c.line(ready && under && ended, "changed in play: the piece searched is taken: the search ends, and nothing is taken in");
    change(&mut g, "");
    let ready = face(&mut g, &s, &second);
    live(&mut g, KEY_E, 1);
    g.world.change_edits(parsed(&gone_line(&s, &first)));
    search(&mut g);
    let got = window(&g);
    c.line(ready && !got.is_empty(), &format!("changed in play: another is taken during a search: it goes on: {}", got));

    // the window, and what is left in the piece
    built(&mut g);
    let stays = window(&g) == got;
    survival_mut(&mut g).take_from_container(0);
    let left = window(&g);
    let stacks = survival(&g).left_in_piece(&s, key2 as usize);
    change(&mut g, "");
    c.line(stays && left != got && window(&g) == left, "changed in play: and its window stays open over that and its undo");
    change(&mut g, &gone_line(&s, &second));
    let shut = survival(&g).loot.container.is_none() && !offers(&mut g, &s, key2, second.kind);
    c.line(shut, "changed in play: the piece in the window is taken: the window shuts, and E offers nothing there");
    change(&mut g, "");
    let offered = offers(&mut g, &s, key2, second.kind);
    search(&mut g);
    let back = window(&g);
    survival_mut(&mut g).close_container();
    let kept = survival(&g).left_in_piece(&s, key2 as usize) == stacks;
    let same = if stacks == Some(0) { !offered && back.is_empty() } else { offered && back == left };
    c.line(kept && same, &format!("changed in play: put back, what was taken is still taken ({} stacks left)", stacks.unwrap_or(99)));

    // a placed one: it moves in the list, and is replaced
    let (ox, oy) = housewalk::piece_at(&s, &first);
    let rug = format!("place rug {} {} floor 1", (ox * 10.0).round() / 10.0, (oy * 10.0).round() / 10.0);
    let base = gone_line(&s, &first);
    let mut put = None;
    for n in 0..60 {
        let line = like(&s, &first, (n as f64) * 0.1);
        let (words, held, mine) = placed_window(&g, &s, &format!("{}\n{}", base, line));
        if held >= 2 {
            put = Some((line, words, piece_key(0, &mine)));
            break;
        }
    }
    let (line, expected, key) = match put {
        Some(v) => v,
        None => {
            c.line(false, "changed in play: a placed piece with something in it");
            return;
        }
    };
    change(&mut g, &format!("{}\n{}", base, line));
    let ready = face_key(&mut g, &s, key);
    search(&mut g);
    let got = window(&g);
    survival_mut(&mut g).take_from_container(0);
    let left = window(&g);
    change(&mut g, &format!("{}\n{}\n{}", base, rug, line));
    c.line(ready && got == expected && left != got && window(&g) == left, &format!("changed in play: a line before a placed piece's moves it in the list: its window stays: {}", got));
    change(&mut g, &format!("{}\n{}\n{}", base, rug, like(&s, &first, 7.0)));
    c.line(survival(&g).loot.container.is_none(), "changed in play: its line says another place: the window shuts");
    let stacks = survival(&g).left_in_piece(&s, key as usize);
    change(&mut g, &base);
    change(&mut g, &format!("{}\n{}", base, line));
    let _ = face_key(&mut g, &s, key);
    search(&mut g);
    let back = window(&g);
    survival_mut(&mut g).close_container();
    c.line(stacks == Some(1) && back == left, &format!("changed in play: and the line as it was again finds what was left in it: {}", back));
}

// Wardrobes put where zombies stand: in the middle of a room, against walls, in doorways and beside the stair's hole. Nobody stays
// in one, goes through a wall or a floor, or ends in anything.
fn put_on_zombies(c: &mut Check) {
    let mut g = new_grid_game();
    let s = match home(&mut g) {
        Some(s) => s,
        None => {
            c.line(false, "changed in play: an open home of two storeys");
            return;
        }
    };
    // the places, in the house's frame: (a, f, floor, turn)
    let mut spots: Vec<(f64, f64, usize, u8)> = Vec::new();
    if let Some(h) = walk_of(&g, &s) {
        for cut in h.cuts.iter() {
            if cut.door && cut.side < 0 {
                let (m, line) = ((cut.lo + cut.hi) * 0.5, (cut.t0 + cut.t1) * 0.5);
                let (a, f) = if cut.along_i { (m, line) } else { (line, m) };
                spots.push((a, f, cut.floor, if cut.along_i { 0 } else { 1 }));
            }
        }
        spots.truncate(3);
        for w in h.walls.iter() {
            if spots.len() < 7 && w.floor == 0 && w.b.a1 - w.b.a0 + w.b.f1 - w.b.f0 > 150.0 {
                let (ma, mf) = ((w.b.a0 + w.b.a1) * 0.5, (w.b.f0 + w.b.f1) * 0.5);
                // 2 off the face that is nearer the middle of the house
                if w.along_i {
                    let up = mf < (h.f0 + h.f1) * 0.5;
                    spots.push((ma, if up { w.b.f1 + 18.0 } else { w.b.f0 - 18.0 }, 0, 0));
                } else {
                    let up = ma < (h.a0 + h.a1) * 0.5;
                    spots.push((if up { w.b.a1 + 18.0 } else { w.b.a0 - 18.0 }, mf, 0, 1));
                }
            }
        }
        for flight in h.stairs.iter() {
            if flight.floor == 0 {
                spots.push((flight.b.a0 - 18.0, (flight.b.f0 + flight.b.f1) * 0.5, 1, 1));
                spots.push((flight.b.a1 + 18.0, (flight.b.f0 + flight.b.f1) * 0.5, 1, 1));
            }
        }
    }
    let mut lines = String::new();
    for &(a, f, floor, q) in spots.iter() {
        let (x, y) = housewalk::to_world(&s, a, f);
        let (vx, vy) = housewalk::looks(&s, q);
        let turn = js_atan2(vy, vx) * (180.0 / 3.141592653589793);
        lines.push_str(&format!("place wardrobe {} {} floor {} turn {}\n", (x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0, floor + 1, turn.round()));
    }
    // the player beside the house, not in it
    let (ox, oy) = housewalk::to_world(&s, s.shift, s.front_b + 90.0);
    g.ch.place(ox, oy, 0.0);
    quiet(&mut g, 0, 120);
    let (mut put, mut caught, mut bad) = (0, 0, 0);
    let mut said = String::new();
    let (mut body_left, mut thing_left) = (false, false);
    for round in 0..7 {
        survival_mut(&mut g).foes.list.clear();
        survival_mut(&mut g).loot.ground.clear();
        // one in each piece, each round at another part of it: where he could stand, and will be in the way
        let off = [(0.0, 0.0), (-22.0, -6.0), (22.0, 6.0), (-12.0, 9.0), (12.0, -9.0), (0.0, -13.0), (0.0, 13.0)][round];
        let mut ids = Vec::new();
        for &(a, f, floor, q) in spots.iter() {
            let (a, f) = if q % 2 == 0 { (a + off.0, f + off.1) } else { (a + off.1, f + off.0) };
            let h = match walk_of(&g, &s) {
                Some(h) => h,
                None => break,
            };
            let z = h.floor_z(floor);
            let (x, y) = housewalk::to_world(&s, a, f);
            let (mut px, mut py) = (x, y);
            let stands = h.surface(x, y, z).map_or(false, |v| v.1 && (v.0 - z).abs() < 4.0) && !h.push(&mut px, &mut py, 9.0, z);
            if stands {
                ids.push((resident(&mut g, &s, (x, y, z)), x, y, z));
            }
        }
        let mut dead = None;
        if round == 0 && ids.len() > 1 {
            // one of them dead, and a thing under another piece
            let n = ids.len() - 1;
            kill(&mut g, ids[n].0);
            drop_at(&mut g, (ids[0].1, ids[0].2, ids[0].3), 91);
            live(&mut g, 0, 120);
            dead = find(&g, ids[n].0).map(|z| (z.id, z.x, z.y, z.z));
            ids.truncate(n);
        }
        let lay = things(&g, 91);
        change(&mut g, &lines);
        put += ids.len();
        for &(id, x, y, z) in ids.iter() {
            let (now, h) = match (find(&g, id), walk_of(&g, &s)) {
                (Some(z), Some(h)) => (z, h),
                _ => {
                    bad += 1;
                    continue;
                }
            };
            let (mut was_x, mut was_y) = (x, y);
            caught += h.push(&mut was_x, &mut was_y, 6.0, z) as usize;
            let (mut px, mut py) = (now.x, now.y);
            let stuck = h.push(&mut px, &mut py, 6.0, now.z);
            let fell = (now.z - z).abs() > 4.0 || !h.surface(now.x, now.y, z).map_or(false, |v| v.1 && (v.0 - z).abs() < 4.0);
            let through = h.sight([x, y, z + 10.0], [now.x, now.y, z + 10.0]) < 1.0;
            if stuck || fell || through {
                bad += 1;
                said = format!(" (at {} {} floor {}: in something {}, off its floor {}, through a wall {})", x.round(), y.round(), ((z - h.floor_z(0)) / 90.0).round() + 1.0, stuck, fell, through);
            }
        }
        if let Some(d) = dead {
            body_left = find(&g, d.0).map_or(false, |z| z.x == d.1 && z.y == d.2 && z.z == d.3);
            thing_left = lay.is_some() && things(&g, 91) == lay;
        }
        change(&mut g, "");
    }
    c.line(caught >= 12 && bad == 0, &format!("changed in play: wardrobes put on {} zombies ({} of them in one): none is left in it, or through a wall or a floor{}", put, caught, said));
    c.line(body_left && thing_left, "changed in play: the dead one and the thing under a new piece stay where they are");
}

// What the console answers in a life under way.
fn typed(g: &mut Game, line: &str) -> String {
    let eye = [g.ch.x, g.ch.y, g.ch.z + 500.0];
    editor::command(g, line, eye, [0.0, 0.0, -1.0]).map_or(String::new(), |v| v[0].clone())
}

// No piece that stops walkers rises round the player, typed or by undo; removing is never refused.
fn not_on_the_player(c: &mut Check) {
    let mut g = new_grid_game();
    let s = match home(&mut g) {
        Some(s) => s,
        None => {
            c.line(false, "changed in play: an open home of two storeys");
            return;
        }
    };
    let (low, high) = (places(&g, &s, 0), places(&g, &s, 1));
    if low.len() < 2 || high.len() < 1 {
        c.line(false, "changed in play: room to stand in");
        return;
    }
    let (spot, away, up) = (low[0], low[low.len() - 1], high[0]);
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    let put = format!("place wardrobe {} {}", tenth(spot.0), tenth(spot.1));
    let take = format!("remove wardrobe {} {} floor 1 within 1", tenth(spot.0), tenth(spot.1));
    let back = "you are standing there: step back";
    let on = stands_at(&mut g, spot);
    let said = typed(&mut g, &put);
    c.line(on && said == back, &format!("changed in play: a wardrobe where the player stands: {}", said));
    let upstairs = stands_at(&mut g, up);
    let said = typed(&mut g, &put);
    built(&mut g);
    c.line(upstairs && said.contains("adds 1"), "changed in play: under a player on the floor above it is put");
    let on = stands_at(&mut g, spot);
    let said = typed(&mut g, &take);
    built(&mut g);
    c.line(on && said.contains("takes out 1"), &format!("changed in play: round the player it is taken, which is never refused: {}", said));
    let said = typed(&mut g, "undo");
    c.line(said == back, &format!("changed in play: and undo does not bring it back round him: {}", said));
    let off = stands_at(&mut g, away);
    let said = typed(&mut g, "undo");
    c.line(off && said.starts_with("undone"), "changed in play: a step aside, undo does");
}

// One frame of edit mode with these keys and this motion of the mouse, as worldvk does it.
fn edit_frame(g: &mut Game, i: &Input) {
    survival_mut(g).needs = Needs::new();
    survival_mut(g).foes.list.clear();
    let rest = pointer::keys(g, i);
    frame(g, &rest);
    pointer::aim(g);
}

// The same with a pad that holds `buttons` and its triggers so far down, and then let go.
fn pad_press(g: &mut Game, h: &mut Hands, buttons: u32, rt: f32, lt: f32) {
    let mut p = Pad::idle();
    p.buttons = buttons;
    p.rt = rt;
    p.lt = lt;
    for held in [p, Pad::idle()] {
        let a = h.step(&held, g, DT);
        edit_frame(g, &Input { keys: a.keys, dt: DT, buttons: a.buttons, dx: a.dx, dy: a.dy, wheel: a.wheel });
    }
    for _n in 0..20 {
        edit_frame(g, &input(0, 0));
    }
}

// Indoors in edit mode, with a pad: A takes a piece of the rooms' list, X changes its look, LB and RB turn it, RT puts it down and
// picks one up, LT empties the hand and removes.
fn by_pad(c: &mut Check) {
    let mut g = new_grid_game();
    let s = match home(&mut g) {
        Some(s) => s,
        None => return c.line(false, "pad in a room: a house with rooms"),
    };
    let mut h = Hands::new();
    edit_frame(&mut g, &input(KEY_F2, 0));
    // a place in the house and a way to look from which the bed can be put down
    let spots = places(&g, &s, 0);
    let mut taken = String::new();
    let mut found = false;
    'spots: for n in 0..spots.len() {
        if !stands_at(&mut g, spots[n]) {
            continue;
        }
        if taken == "" {
            for _n in 0..20 {
                edit_frame(&mut g, &input(0, 0));
            }
            pad_press(&mut g, &mut h, PAD_SOUTH, 0.0, 0.0);
            taken = g.pointer.held();
        }
        for turn in 0..8 {
            g.ch.place(spots[n].0, spots[n].1, 0.785 * (turn as f32));
            g.ch.z = spots[n].2;
            for _n in 0..20 {
                edit_frame(&mut g, &input(0, 0));
            }
            if g.pointer.would().starts_with("place bed ") && !g.pointer.label().starts_with("you are") {
                found = true;
                break 'spots;
            }
            let mut down = input(0, 0);
            down.dy = if turn == 7 { -60 } else { 0 };
            if n == 0 {
                down.dy = 25;
            }
            edit_frame(&mut g, &down);
        }
    }
    c.line(taken.starts_with("in hand: bed") && found, &format!("pad in a room: A takes the first piece of the rooms' list, and it has a place: {} / {}", taken, g.pointer.would()));
    pad_press(&mut g, &mut h, PAD_WEST, 0.0, 0.0);
    let looked = g.pointer.held();
    pad_press(&mut g, &mut h, PAD_RB, 0.0, 0.0);
    let turned = g.pointer.held();
    pad_press(&mut g, &mut h, PAD_LB, 0.0, 0.0);
    let back = g.pointer.held();
    c.line(looked.ends_with("look 0") && turned.contains("turned") && !back.contains("turned"), &format!("pad in a room: X the next look, RB and LB turn it: {} / {} / {}", looked, turned, back));
    pad_press(&mut g, &mut h, 0, 1.0, 0.0);
    let put = g.pointer.answer().map_or(String::new(), String::from);
    c.line(put.starts_with("place bed ") && put.contains("adds 1"), &format!("pad in a room: RT puts it down: {}", put));
    pad_press(&mut g, &mut h, 0, 0.0, 1.0);
    pad_press(&mut g, &mut h, 0, 1.0, 0.0);
    let lifted = g.pointer.held();
    pad_press(&mut g, &mut h, 0, 0.0, 1.0);
    let let_go = g.pointer.held();
    pad_press(&mut g, &mut h, 0, 0.0, 1.0);
    let removed = g.pointer.answer().map_or(String::new(), String::from);
    c.line(lifted.starts_with("moving: ") && let_go == "" && removed != put && removed.contains("take"), &format!("pad in a room: RT picks a piece up, LT lets it go and then removes it: {} / {}", lifted, removed));
}

pub fn run(c: &mut Check) {
    taken_away(c);
    put_down(c);
    made_smaller(c);
    furniture(c, false);
    furniture(c, true);
    put_in_place(c, false);
    put_in_place(c, true);
    in_no_room(c);
    changed_while_searched(c);
    put_on_zombies(c);
    not_on_the_player(c);
    by_pad(c);
}
