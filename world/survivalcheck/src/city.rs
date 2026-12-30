// city - the high blocks of a large town (docs/design/cities.md) and its church in the survival game: that one of each height comes down by the rule for every house,
// that the rubble lies there and the game goes on, and that a tower can burn on several floors.

use worldlib::survive::EventKind;
use worldlib::survive_blaze::What;
use worldlib::housewalk::to_world;
use worldgen::civic::{BLOCK, CHURCH, TOWER};
use worldlib::game::Game;
use worldlib::town::{organic_spec_of, HouseSpec};

use crate::collapse::{columns, knock, round_about, walk};
use crate::harness::{frame, input, seen, survival, survival_mut, Check};

// The survival game's island with its roads and large towns, and nobody on it.
fn game() -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.enable_survival();
    let s = survival_mut(&mut g);
    s.director.on = false;
    s.foes.nobody = true;
    s.newcomer = false;
    wait(&mut g, 30);
    survival_mut(&mut g).foes.list.clear();
    g
}

fn wait(g: &mut Game, frames: u32) {
    for _n in 0..frames {
        survival_mut(g).needs = survival::needs::Needs::new();
        frame(g, &input(0, 0));
    }
}

// Puts the player before the house's front, and waits until its rooms are there (a city's chunks take longer than a village's).
fn before(g: &mut Game, s: &HouseSpec) {
    crate::collapse::before(g, s);
    for _n in 0..60 {
        if walk(g, (s.lcx, s.lcy)).is_some() {
            return;
        }
        wait(g, 10);
    }
}

// The first of each kind and height in the first large town.
fn picks(g: &mut Game) -> Vec<HouseSpec> {
    let seed = g.world.seed;
    let mut out: Vec<HouseSpec> = Vec::new();
    if seed.larges == 0 {
        return out;
    }
    let t = worldgen::roads::town_at(&seed, seed.large[0].0 as i32, seed.large[0].1 as i32);
    let cache = &mut g.world.cache;
    let i = cache.org.slot(&seed, &mut cache.lakes, &t);
    for l in cache.org.slots[i].lots.iter() {
        let s = organic_spec_of(&seed, l);
        if (s.civic == BLOCK || s.civic == TOWER || s.civic == CHURCH) && !out.iter().any(|o| o.civic == s.civic && o.storeys == s.storeys) {
            out.push(s);
        }
    }
    out
}

// Its ground floor's columns are broken one after the other until it comes down.
fn comes_down(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    before(g, s);
    let lot = (s.lcx, s.lcy);
    let list = round_about(&columns(g, lot));
    let mut cracks = 0;
    for (n, col) in list.iter().enumerate() {
        if knock(g, col) && seen(g, EventKind::HouseCracks) > 0 {
            cracks = n + 1;
            break;
        }
    }
    g.teleport(s.lcx + s.fx * (s.front_b + 900.0), s.lcy + s.fy * (s.front_b + 900.0), 0.0);
    wait(g, 900);
    let lies = g.world.ruins.list.iter().any(|r| r.spec.lcx == s.lcx && r.spec.lcy == s.lcy && r.lies());
    // (what stood over its roof, a church's tower with it, went too: nothing unseen is left in the air)
    let left = g.world.slots.iter().filter(|q| q.live).map(|q| q.obs.iter().filter(|o| o.rooftop && o.lot_x == s.lcx && o.lot_y == s.lcy).count()).sum::<usize>();
    // over the heap and off it again
    g.teleport(s.lcx, s.lcy, 0.0);
    wait(g, 120);
    let on = g.ch.z.is_finite();
    crate::collapse::before(g, s);
    c.line(cracks > 0 && lies && on && left == 0 && walk(g, lot).is_none(), &format!("{} of {} storeys comes down when {} of its {} columns are out, and its rubble lies there ({} things left in the air)", if s.civic == CHURCH { "a church" } else { "one" }, s.storeys, cracks, list.len(), left));
}

// How many of the house's parts have caught, and on how many floors.
fn caught(g: &Game, s: &HouseSpec) -> (usize, usize) {
    let mut floors = [false; 32];
    let mut n = 0;
    for p in survival(g).blaze.parts.iter() {
        if let What::Room { lot_x, lot_y, floor, .. } = p.what {
            if lot_x == s.lcx && lot_y == s.lcy && p.age >= 0.0 {
                n += 1;
                floors[floor as usize] = true;
            }
        }
    }
    (n, floors.iter().filter(|f| **f).count())
}

// Lit in one corner of every floor.
fn burns(c: &mut Check, g: &mut Game, s: &HouseSpec) {
    before(g, s);
    let floors: Vec<f64> = walk(g, (s.lcx, s.lcy)).map_or(Vec::new(), |h| (0..h.storeys).map(|k| h.floor_z(k)).collect());
    let (x, y) = to_world(s, s.shift - s.w * 0.5 + 40.0, s.front_b - s.d + 40.0);
    for z in floors.iter() {
        if let Some(sv) = g.survival.as_mut() {
            sv.warm(&g.world, [x, y, *z + 40.0], 10.0, 10.0);
        }
        wait(g, 2);
    }
    let first = caught(g, s);
    let mut last = first;
    for _n in 0..90 {
        wait(g, 60);
        last = caught(g, s);
    }
    c.line(floors.len() == s.storeys as usize && first.1 == floors.len() && last.0 > first.0, &format!("a tower of {} storeys that is lit in a corner of each burns on {} of them, and the fire spreads: {} parts, {} after a minute and a half",
        floors.len(), first.1, first.0, last.0));
}

pub fn run(c: &mut Check) {
    let mut g = game();
    let list = picks(&mut g);
    c.line(list.len() == 5, &format!("the large town has blocks of three heights, a tower and a church ({} kinds)", list.len()));
    if let Some(s) = list.iter().find(|s| s.civic == TOWER) {
        burns(c, &mut g, s);
    }
    for s in list.iter() {
        comes_down(c, &mut g, s);
    }
}
