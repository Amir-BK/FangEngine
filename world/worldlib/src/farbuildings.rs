// farbuildings - the real buildings of one chunk, without the chunk: what worldvk draws beyond the chunk view (housemesh.rs) so that a
// building keeps its model on the way there. It is the far variant's own code (chunk.rs: build_with with `detail` false), called for the
// buildings alone: no terrain mesh, trees, roads or yard props. Closed houses only. So a kind of building that town::add_buildings draws is
// here without a word said about it. The garden sheds are townprops' and are not, nor do the distant stand-ins have them.

use fang::batch::Batch;
use worldgen::hash::Seed;
use worldgen::terrain::{Cache, Ctx};

use crate::doors::Doors;
use crate::gfx::Pal;
use crate::sites::Ask;
use crate::town::{self, HouseSpec};

pub struct Buildings {
    pub batch: Batch,          // in the chunk's frame, as Chunk::land is
    pub lots: Vec<HouseSpec>, // the buildings in it
}

// `houses`: World::houses (the hangar's and the tower's fronts differ with it); `doors`: the world's.
pub fn of_chunk(seed: &Seed, cache: &mut Cache, pal: &Pal, cx: i32, cy: i32, houses: bool, doors: &Doors) -> Buildings {
    let ctx = Ctx::new(seed, cache, cx, cy);
    let mut batch = Batch::new();
    let plans = Vec::new();
    let mut open = Vec::new();
    let ask = Ask { houses: houses, inner: false, plans: &plans, doors: doors };
    crate::airfield::add_buildings(&mut batch, &ctx, pal, cx, cy, &ask, &mut open);
    let mut obs = Vec::new(); // (the chunk's collision, not wanted here)
    town::add_buildings(&mut batch, &ctx, pal, &mut obs, cx, cy, false, false, &plans, doors, &mut open, &mut Vec::new());
    let mut lots = Vec::new();
    lots_of(&ctx, cx, cy, &mut lots);
    Buildings { batch: batch, lots: lots }
}

// The buildings chunk (cx, cy) draws: the houses it owns (as add_buildings does) and the airfields'.
pub fn lots_of(ctx: &Ctx, cx: i32, cy: i32, out: &mut Vec<HouseSpec>) {
    let (x_lo, y_lo) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    let mut list = Vec::new();
    town::houses(ctx, cx, cy, 0.0, &mut list);
    for k in 0..list.len() {
        let (spec, px, py) = list[k];
        if px >= x_lo && px < x_lo + 1000.0 && py >= y_lo && py < y_lo + 1000.0 {
            out.push(spec);
        }
    }
    crate::airfield::add_lots(ctx, cx, cy, out);
}
