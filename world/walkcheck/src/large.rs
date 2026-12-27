// large - the blocks of a large town (worldgen::roads::with_large, docs/design/cities.md): one of three, of four and of five storeys and a tower are gone
// through as the other houses are, in at the front door, into every room and out again.

use worldlib::game::Game;
use worldgen::civic::{BLOCK, TOWER};
use worldlib::town::{organic_spec_of, HouseSpec};

use crate::{check_house, print_times_of, Pick, Report};

// The survival game's island with its large towns, without the game.
pub fn game(rich: bool) -> Game {
    let mut g = Game::with_options(6, true, true, true);
    g.world.large = true;
    g.set_island(worldgen::island::DEFAULT_RADIUS);
    g.set_roads(true);
    g.world.seed.civic = true;
    g.enable_houses();
    let seed = g.world.seed;
    g.world.cache.ready_isle(&seed);
    g.world.set_rich(rich);
    g
}

// The first of each kind in the first large town.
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
        if (s.civic == BLOCK || s.civic == TOWER) && !out.iter().any(|o| o.civic == s.civic && o.storeys == s.storeys) {
            out.push(s);
        }
    }
    out
}

pub fn run(rep: &mut Report) {
    let specs = picks(&mut game(true));
    rep.line(specs.len() == 4, &format!("the large town has blocks of three heights, and a tower ({} kinds)", specs.len()));
    for s in specs {
        check_house(rep, &Pick { organic: true, spec: s });
    }
}

// What the frame costs that opens each.
pub fn times() {
    let list: Vec<Pick> = picks(&mut game(true)).into_iter().map(|s| Pick { organic: true, spec: s }).collect();
    print_times_of(&list);
}
