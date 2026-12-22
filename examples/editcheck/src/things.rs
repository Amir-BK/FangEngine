// What stands in a chunk of the seed's own world that an edit file could take away, found the way the game finds it: the built chunk's
// obstacles (trees, cacti, rocks), the bushes by their rules, the towns' list of dressing and the parked cars.

use fang::batch::Batch;
use worldgen::colour::Look;
use worldgen::edits;
use worldgen::terrain::Ctx;
use worldlib::chunk::{self, Chunk};
use worldlib::game::SEEDS;
use worldlib::obstacle::{Obstacle, KIND_BOX, KIND_ROCK, KIND_TRUNK};
use worldlib::parkedcars::{parked_cars, Parked};
use worldlib::scatter;
use worldlib::townprops::{self, Prop};
use worldlib::world::World;

#[derive(Clone, Copy)]
pub struct Thing {
    pub kind: u8, // edits::TREE ... edits::BUSH
    pub x: f64,
    pub y: f64,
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

// The name a removal calls a prop of the towns by; None for what none takes (the ground before a door, a wire: it goes with a pole).
pub fn prop_kind(kind: u8) -> Option<u8> {
    match kind {
        townprops::PROP_PICKET | townprops::PROP_RAIL | townprops::PROP_BOARD => Some(edits::FENCE),
        townprops::PROP_HEDGE => Some(edits::HEDGE),
        townprops::PROP_PATH => Some(edits::PATH),
        townprops::PROP_DRIVE => Some(edits::DRIVE),
        townprops::PROP_SLAB => Some(edits::PAVING),
        townprops::PROP_SOIL => Some(edits::SOIL),
        townprops::PROP_LAMP => Some(edits::LAMP),
        townprops::PROP_POLE => Some(edits::POLE),
        townprops::PROP_MAILBOX => Some(edits::MAILBOX),
        townprops::PROP_BIN => Some(edits::BIN),
        townprops::PROP_BENCH => Some(edits::BENCH),
        townprops::PROP_HYDRANT => Some(edits::HYDRANT),
        townprops::PROP_SIGN => Some(edits::SIGN),
        townprops::PROP_SHED => Some(edits::SHED),
        townprops::PROP_WASHING => Some(edits::WASHING),
        townprops::PROP_VEG => Some(edits::VEG),
        townprops::PROP_FLOWERS => Some(edits::FLOWERS),
        townprops::PROP_TABLE => Some(edits::TABLE),
        townprops::PROP_SHRUB => Some(edits::SHRUB),
        _ => None,
    }
}

// A chunk's things, and what the warnings about a placing read: where the road is, the ground's height and the houses.
pub struct Info {
    pub cx: i32,
    pub cy: i32,
    pub things: Vec<Thing>,
    pub lift: Vec<u8>,
    pub hn: [f32; 121],
    pub houses: Vec<Obstacle>,
}

pub fn info(w: &mut World, look: &Look, cx: i32, cy: i32) -> Info {
    let ch = build(w, look, cx, cy, true);
    let mut things: Vec<Thing> = Vec::new();
    let mut houses: Vec<Obstacle> = Vec::new();
    for o in ch.obs.iter() {
        if o.kind == KIND_BOX {
            houses.push(*o);
        }
        // (an obstacle may reach in from the next chunk: a thing is its own chunk's)
        if edits::chunk_of(o.x) != cx || edits::chunk_of(o.y) != cy {
            continue;
        }
        if o.kind == KIND_TRUNK {
            things.push(Thing { kind: edits::TREE, x: o.x, y: o.y });
        } else if o.kind == KIND_ROCK {
            things.push(Thing { kind: edits::ROCK, x: o.x, y: o.y });
        }
    }
    // the bushes: the cells the scatter leaves empty, by the rules the chunk's bushes follow
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    let mut empty: Vec<(i32, i32)> = Vec::new();
    let mut unused: Vec<Obstacle> = Vec::new();
    scatter::add_scatter(&mut Batch::new(), &ctx, &w.pal, &ch.hn, &mut unused, cx, cy, true, &mut empty);
    for i in 0..empty.len() {
        if let Some((x, y, _h)) = scatter::bush_spot(&ctx, &ch.hn, &ch.obs, &ch.keep, empty[i].0, empty[i].1, (cx as f64) * 1000.0, (cy as f64) * 1000.0, ch.forest) {
            things.push(Thing { kind: edits::BUSH, x: x, y: y });
        }
    }
    let mut props = Vec::new();
    townprops::list_props(&ctx, cx, cy, &mut props);
    for p in props.iter() {
        if let Some(k) = prop_kind(p.kind) {
            things.push(Thing { kind: k, x: p.x, y: p.y });
        }
    }
    let mut cars = Vec::new();
    parked_cars(&ctx, &mut cars);
    for c in cars.iter() {
        things.push(Thing { kind: edits::CAR, x: c.x, y: c.y });
    }
    Info { cx: cx, cy: cy, things: things, lift: ch.lift, hn: ch.hn, houses: houses }
}

// The chunks asked for so far, each built once.
pub struct Chunks {
    pub list: Vec<Info>,
}

impl Chunks {
    pub fn new() -> Chunks {
        Chunks { list: Vec::new() }
    }

    pub fn get(&mut self, w: &mut World, look: &Look, cx: i32, cy: i32) -> usize {
        for i in 0..self.list.len() {
            if self.list[i].cx == cx && self.list[i].cy == cy {
                return i;
            }
        }
        let i = info(w, look, cx, cy);
        self.list.push(i);
        self.list.len() - 1
    }

    // The things of `kind` (ALL: every one) no farther than r from (x, y), with their distance.
    pub fn within(&mut self, w: &mut World, look: &Look, kind: u8, x: f64, y: f64, r: f64) -> Vec<(f64, Thing)> {
        let mut out = Vec::new();
        for cy in edits::chunk_of(y - r)..(edits::chunk_of(y + r) + 1) {
            for cx in edits::chunk_of(x - r)..(edits::chunk_of(x + r) + 1) {
                let i = self.get(w, look, cx, cy);
                for t in self.list[i].things.iter() {
                    let dx = t.x - x;
                    let dy = t.y - y;
                    if (kind == edits::ALL || t.kind == kind) && dx * dx + dy * dy <= r * r {
                        out.push(((dx * dx + dy * dy).sqrt(), *t));
                    }
                }
            }
        }
        out
    }
}

// Nearest first; the same distance in the order of kind and place.
pub fn sort_near(list: &mut Vec<(f64, Thing)>) {
    let before = |a: &(f64, Thing), b: &(f64, Thing)| a.0 < b.0 || (a.0 == b.0 && (a.1.kind < b.1.kind || (a.1.kind == b.1.kind && (a.1.x < b.1.x || (a.1.x == b.1.x && a.1.y < b.1.y)))));
    for i in 1..list.len() {
        let mut j = i;
        while j > 0 && before(&list[j], &list[j - 1]) {
            list.swap(j, j - 1);
            j -= 1;
        }
    }
}
