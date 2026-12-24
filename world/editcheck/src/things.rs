// The checks' worlds, and what one chunk of them has, asked the plain way. The listing of a chunk's things is the game's own
// (worldlib::things), which the console answers from too.

use worldgen::colour::Look;
use worldgen::terrain::Ctx;
use worldlib::chunk::{self, Chunk};
use worldlib::game::{Game, SEEDS};
use worldlib::parkedcars::{parked_cars, Parked};
use worldlib::townprops::{self, Prop};
use worldlib::world::World;

// A game in the original's grid towns, where these checks know their places; what they do in the game's own (organic) towns they ask for.
pub fn grid_game() -> Game {
    let mut g = Game::new();
    g.start_grid_towns();
    g
}

// A world as the tool builds it: the richer look, airfields, the mountain layer only when asked for. No edits.
pub fn world_for(idx: usize, organic: bool, relief: bool) -> World {
    let mut w = World::new(SEEDS[idx]);
    w.set_relief(relief);
    w.set_seed(SEEDS[idx], idx);
    w.set_organic(organic);
    w.set_rich(true);
    w
}

pub fn build(w: &mut World, look: &Look, cx: i32, cy: i32, detail: bool) -> Chunk {
    let seed = w.seed;
    chunk::build(&seed, &mut w.cache, look, &w.pal, cx, cy, detail)
}

pub fn props_of(w: &mut World, cx: i32, cy: i32) -> Vec<Prop> {
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    let mut out = Vec::new();
    townprops::list_props(&ctx, cx, cy, &mut out);
    out
}

pub fn cars_of(w: &mut World, cx: i32, cy: i32) -> Vec<Parked> {
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    let mut out = Vec::new();
    parked_cars(&ctx, &mut out);
    out
}

pub use worldlib::things::{houses_within, info, outpost_houses, outpost_within, prop_kind, sort_near, under_house, Chunks, Thing};
