// things - what stands in a chunk that an edit file could take away or has placed, found the way the game finds it: the built chunk's
// obstacles (trees, cacti, rocks), the bushes by their rules, the towns' list of dressing and the parked cars. Built from the world's
// settings and installed edits, never from the loaded chunks: the console's answers (editor.rs) and the edit file checker's
// (world/editcheck) do not depend on what happens to be loaded.

use fang::batch::Batch;
use worldgen::edits::{self, Place};
use worldgen::outposts;
use worldgen::roads::floor_div;
use worldgen::terrain::Ctx;
use worldgen::zones::{zone_for_chunk, Lobes, ZONE_FOREST};

use crate::airfield;
use crate::chunk::{surf, LIFT_N, NODES, WATER_Y};
use crate::doors::Doors;
use crate::grove::Grove;
use crate::housewalk::{HouseWalk, PlanSlot};
use crate::nightlights::Lamp;
use crate::obstacle::{Obstacle, KIND_BOX, KIND_ROCK, KIND_TRUNK};
use crate::parkedcars::parked_cars;
use crate::scatter;
use crate::sites::Ask;
use crate::town;
use crate::townprops;
use crate::townsign;
use crate::world::World;

// A thing: its kind and place, and the upright cylinder that stands for it to whoever looks at it.
#[derive(Clone, Copy)]
pub struct Thing {
    pub kind: u8, // edits::TREE ... edits::BUSH
    pub x: f64,
    pub y: f64,
    pub cx: i32, // the chunk it belongs to
    pub cy: i32,
    pub n: i32, // a car's number in its chunk (parkedcars.rs)
    pub r: f64,
    pub z0: f64,
    pub top: f64,
}

// The name a removal calls a prop of the towns by; None for what none takes (the ground before a door, a wire: it goes with a pole).
pub fn prop_kind(kind: u8) -> Option<u8> {
    match kind {
        townprops::PROP_PICKET | townprops::PROP_RAIL | townprops::PROP_BOARD => Some(edits::FENCE),
        townprops::PROP_HEDGE => Some(edits::HEDGE),
        townprops::PROP_PATH => Some(edits::PATH),
        townprops::PROP_DRIVE | townprops::PROP_YARD => Some(edits::DRIVE),
        townprops::PROP_SLAB => Some(edits::PAVING),
        townprops::PROP_SOIL | townprops::PROP_FURROW => Some(edits::SOIL),
        townprops::PROP_LAMP => Some(edits::LAMP),
        townprops::PROP_POLE => Some(edits::POLE),
        townprops::PROP_MAILBOX => Some(edits::MAILBOX),
        townprops::PROP_BIN => Some(edits::BIN),
        townprops::PROP_BENCH => Some(edits::BENCH),
        townprops::PROP_HYDRANT => Some(edits::HYDRANT),
        townprops::PROP_SIGN => Some(edits::SIGN),
        townprops::PROP_SHED => Some(edits::SHED),
        townprops::PROP_WASHING => Some(edits::WASHING),
        townprops::PROP_VEG | townprops::PROP_CROP => Some(edits::VEG),
        townprops::PROP_FLOWERS => Some(edits::FLOWERS),
        townprops::PROP_TABLE => Some(edits::TABLE),
        townprops::PROP_SHRUB => Some(edits::SHRUB),
        _ => None,
    }
}

// How high a thing of the towns stands (townprops.rs draws them).
fn height(kind: u8) -> f64 {
    match kind {
        edits::LAMP => 165.0,
        edits::POLE => 225.0,
        edits::SHED => 110.0,
        edits::SIGN => 95.0,
        edits::WASHING => 64.0,
        edits::MAILBOX | edits::TABLE | edits::FENCE => 40.0,
        edits::BIN | edits::BENCH | edits::HEDGE | edits::SHRUB => 34.0,
        edits::HYDRANT => 27.0,
        edits::VEG | edits::FLOWERS => 18.0,
        _ => 4.0, // what lies flat: paths, drives, paving, earth
    }
}

// A chunk's things, and what is in the way of a look or what the checker's warnings about a placing read: the ground's height, where the
// road is and the houses.
pub struct Info {
    pub cx: i32,
    pub cy: i32,
    pub things: Vec<Thing>,
    pub lift: Vec<u8>,
    pub hn: [f32; 121],
    pub rn: [f32; 121], // the mesh its roads are laid on (Chunk::rn)
    pub wn: [f32; 121], // the water over it (Chunk::wn)
    pub houses: Vec<Obstacle>,
    pub stamp: u32, // World::edits_stamp when it was built, or when it was last seen to be untouched
}

pub fn info(w: &mut World, cx: i32, cy: i32) -> Info {
    let seed = w.seed;
    let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
    let (ox, oy) = ((cx as f64) * 1000.0, (cy as f64) * 1000.0);
    let mut hn = [0.0f32; 121];
    let mut wn = [WATER_Y as f32; 121];
    let mut rn = [0.0f32; 121];
    for j in 0..NODES {
        for i in 0..NODES {
            let x = ox + (i as f64) * 100.0;
            let y = oy + (j as f64) * 100.0;
            let h = ctx.ground(x, y) + ctx.bed(x, y);
            hn[j * NODES + i] = h as f32;
            wn[j * NODES + i] = ctx.water_node(j * NODES + i, h) as f32;
            rn[j * NODES + i] = (h + ctx.fresh.deck[j * NODES + i]) as f32;
        }
    }
    let mut forest = false;
    if w.pal.rich {
        let mut lobes = Lobes::new();
        forest = zone_for_chunk(&seed, &ctx.lakes, &mut lobes, cx, cy) == ZONE_FOREST;
    }
    let mut b = Batch::new();
    let mut lift = vec![0u8; LIFT_N * LIFT_N];
    town::add_roads(&mut b, &ctx, &w.pal, &rn, &mut lift, cx, cy, true);
    town::add_organic_roads(&mut b, &ctx, &w.pal, &rn, &mut lift, cx, cy, true);
    let mut obs: Vec<Obstacle> = Vec::new();
    if !ctx.fresh.none {
        crate::bridge::add(&mut b, &ctx, &w.pal, &hn, &rn, &mut lift, &mut obs, ox, oy, true);
    }
    let plans: Vec<PlanSlot> = Vec::new();
    let doors = Doors::none();
    let ask = Ask { houses: false, inner: false, plans: &plans, doors: &doors };
    let mut open: Vec<HouseWalk> = Vec::new();
    let mut lamps: Vec<Lamp> = Vec::new();
    let mut keep: Vec<[f64; 6]> = Vec::new();
    airfield::add_airfields(&mut b, &ctx, &w.pal, &hn, &mut lift, &mut obs, cx, cy, &ask, &mut open);
    crate::airbase::add(&mut b, &ctx, &w.pal, &hn, &mut lift, &mut obs, &mut lamps, cx, cy, true, &ask, &mut open);
    if let Some(site) = ctx.site {
        crate::outposts::add(&mut b, &mut obs, &mut lift, site, &w.pal, cx, cy);
    }
    if let Some(net) = w.cache.laid(&seed) {
        if let Some(sl) = &net.lift {
            crate::skilift::add(&mut b, &mut obs, &mut keep, &seed, sl, &w.pal, cx, cy);
        }
    }
    if seed.civic {
        crate::parks::add(&mut b, &ctx, &w.pal, &mut obs, &mut keep, cx, cy, true);
    }
    town::add_buildings(&mut b, &ctx, &w.pal, &mut obs, cx, cy, true, false, &plans, &doors, &mut open);
    let mut empty: Vec<(i32, i32)> = Vec::new();
    scatter::add_scatter(&mut b, &ctx, &w.pal, &hn, &mut obs, cx, cy, true, &mut empty, &mut Grove::empty());
    if w.pal.rich {
        let mut moved = townprops::Moved::new();
        townprops::add_props_lit(&mut b, &ctx, &w.pal, &hn, &mut obs, &mut keep, &mut lamps, &mut moved, cx, cy, true, &ask, &mut open);
        townsign::add_signs(&mut b, &ctx, &w.pal, &hn, &mut obs, &mut keep, cx, cy);
        for i in 0..moved.placed.len() {
            obs.push(moved.placed[i]);
        }
    }
    let ground = |x: f64, y: f64| surf(&hn, x - ox, y - oy);
    let mut things: Vec<Thing> = Vec::new();
    let mut houses: Vec<Obstacle> = Vec::new();
    let of = |kind: u8, x: f64, y: f64, r: f64, z0: f64, top: f64| Thing { kind: kind, x: x, y: y, cx: cx, cy: cy, n: 0, r: r, z0: z0, top: top };
    for o in obs.iter() {
        if o.kind == KIND_BOX {
            houses.push(*o);
        }
        // (an obstacle may reach in from the next chunk: a thing is its own chunk's)
        if edits::chunk_of(o.x) != cx || edits::chunk_of(o.y) != cy {
            continue;
        }
        if o.kind == KIND_TRUNK {
            // a tree with its crown
            things.push(of(edits::TREE, o.x, o.y, o.hu.max(o.crown_r), o.z0, o.top.max(o.crown_top)));
        } else if o.kind == KIND_ROCK {
            things.push(of(edits::ROCK, o.x, o.y, o.hu, o.z0, o.top));
        }
    }
    // the bushes: the cells the scatter leaves empty, by the rules the chunk's bushes follow
    for i in 0..empty.len() {
        if let Some((x, y, _h)) = scatter::bush_spot(&ctx, &hn, &obs, &keep, empty[i].0, empty[i].1, ox, oy, forest) {
            let g = ground(x, y);
            things.push(of(edits::BUSH, x, y, 25.0, g, g + 30.0));
        }
    }
    let mut props = Vec::new();
    townprops::list_props(&ctx, cx, cy, &mut props);
    for p in props.iter() {
        if let Some(k) = prop_kind(p.kind) {
            let g = ground(p.x, p.y);
            // a run of fence or path is long and thin: not as wide as it is long to someone who looks at it
            let r = (p.len.max(p.wid) * 0.5).max(10.0).min(48.0);
            things.push(of(k, p.x, p.y, r, g - 12.0, g + height(k)));
        }
    }
    let mut cars = Vec::new();
    parked_cars(&ctx, &mut cars);
    for c in cars.iter() {
        let g = ground(c.x, c.y);
        let mut t = of(edits::CAR, c.x, c.y, 65.0, g - 12.0, g + 60.0);
        t.n = c.n;
        things.push(t);
    }
    Info { cx: cx, cy: cy, things: things, lift: lift, hn: hn, rn: rn, wn: wn, houses: houses, stamp: w.edits_stamp }
}

const KEPT: usize = 48; // listings that stay from one look to the next

// The chunks asked for so far, each built once and kept until an edit touches it. `keep` is for whoever holds on to them between looks
// (editor.rs).
pub struct Chunks {
    pub list: Vec<Info>,
    pub allow: u32, // the listings `try_get` may still build
    epoch: u32,     // the World::epoch and the look they were built under
    rich: bool,
}

impl Chunks {
    pub fn new() -> Chunks {
        Chunks { list: Vec::new(), allow: 0, epoch: 0, rich: false }
    }

    // Before a look from (x, y): listings of another world or look go, then the farthest beyond KEPT. Never during a look, which holds
    // indices into the list.
    pub fn keep(&mut self, w: &World, x: f64, y: f64) {
        if self.epoch != w.epoch || self.rich != w.is_rich() {
            self.list.clear();
            self.epoch = w.epoch;
            self.rich = w.is_rich();
        }
        while self.list.len() > KEPT {
            let mut far = 0;
            let mut most = -1.0;
            for i in 0..self.list.len() {
                let dx = ((self.list[i].cx as f64) + 0.5) * 1000.0 - x;
                let dy = ((self.list[i].cy as f64) + 0.5) * 1000.0 - y;
                if dx * dx + dy * dy > most {
                    most = dx * dx + dy * dy;
                    far = i;
                }
            }
            self.list.swap_remove(far);
        }
    }

    fn find(&self, cx: i32, cy: i32) -> Option<usize> {
        for i in 0..self.list.len() {
            if self.list[i].cx == cx && self.list[i].cy == cy {
                return Some(i);
            }
        }
        None
    }

    // The listing of a chunk if it is kept and no edit has touched the chunk since; nothing is built.
    pub fn have(&mut self, w: &World, cx: i32, cy: i32) -> Option<usize> {
        let i = self.find(cx, cy)?;
        let x = (cx as f64) * 1000.0;
        let y = (cy as f64) * 1000.0;
        if w.touched(self.list[i].stamp, [x, y, x + 1000.0, y + 1000.0]) {
            return None;
        }
        self.list[i].stamp = w.edits_stamp;
        Some(i)
    }

    pub fn get(&mut self, w: &mut World, cx: i32, cy: i32) -> usize {
        if let Some(i) = self.have(w, cx, cy) {
            return i;
        }
        let made = info(w, cx, cy);
        // one that an edit touched is made again in its place
        if let Some(i) = self.find(cx, cy) {
            self.list[i] = made;
            return i;
        }
        self.list.push(made);
        self.list.len() - 1
    }

    // As `get`, but it builds only while `allow` lasts.
    pub fn try_get(&mut self, w: &mut World, cx: i32, cy: i32) -> Option<usize> {
        if let Some(i) = self.have(w, cx, cy) {
            return Some(i);
        }
        if self.allow == 0 {
            return None;
        }
        self.allow -= 1;
        Some(self.get(w, cx, cy))
    }

    // The things of `kind` (ALL: every one) no farther than r from (x, y), with their distance.
    pub fn within(&mut self, w: &mut World, kind: u8, x: f64, y: f64, r: f64) -> Vec<(f64, Thing)> {
        let mut out = Vec::new();
        for cy in edits::chunk_of(y - r)..(edits::chunk_of(y + r) + 1) {
            for cx in edits::chunk_of(x - r)..(edits::chunk_of(x + r) + 1) {
                let i = self.get(w, cx, cy);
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

// The things that stand where a placed house takes them (edits.rs): those a removal or another house took are not listed.
pub fn under_house(w: &mut World, chunks: &mut Chunks, p: &Place) -> Vec<Thing> {
    let (width, depth) = p.dimensions();
    let list = chunks.within(w, edits::ALL, p.x, p.y, (width * width + depth * depth).sqrt() * 0.5 + edits::TAKEN_ROUND);
    let mut out = Vec::new();
    for (_d, t) in list.iter() {
        if p.from_footprint(t.x, t.y) <= edits::TAKEN_ROUND {
            out.push(*t);
        }
    }
    out
}

// The houses of the world as its installed edits leave it that are named where one within r of (x, y) can be: placed ones included,
// the outposts' among them.
pub fn house_specs_near(w: &mut World, x: f64, y: f64, r: f64) -> Vec<(town::HouseSpec, i32, i32)> {
    let seed = w.seed;
    let mut out = Vec::new();
    // (a chunk lists a house by its owner's place, which can be in the next one)
    let far = r + edits::HOUSE_OFF;
    let mut list = Vec::new();
    for cy in edits::chunk_of(y - far)..(edits::chunk_of(y + far) + 1) {
        for cx in edits::chunk_of(x - far)..(edits::chunk_of(x + far) + 1) {
            let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
            list.clear();
            town::houses(&ctx, cx, cy, 0.0, &mut list);
            for k in 0..list.len() {
                out.push((list[k].0, cx, cy));
            }
        }
    }
    out
}

// The houses within r of (x, y), by the middle of the footprint, as things of kind HOUSE with their distance: those of the world as its
// installed edits leave it, placed ones included (a `remove house` takes only the seed's), without the outposts' buildings. Apart from
// the chunks' listings (Info::things): a look finds a house by its box (editor.rs).
pub fn houses_within(w: &mut World, x: f64, y: f64, r: f64) -> Vec<(f64, Thing)> {
    let mut out = Vec::new();
    let list = house_specs_near(w, x, y, r);
    for k in 0..list.len() {
        let (s, cx, cy) = list[k];
        let (hx, hy) = town::house_centre(&s);
        let d = (hx - x) * (hx - x) + (hy - y) * (hy - y);
        if worldgen::civic::fixed(s.civic) || d > r * r {
            continue;
        }
        out.push((d.sqrt(), Thing { kind: edits::HOUSE, x: hx, y: hy, cx: cx, cy: cy, n: 0, r: s.w.max(s.d) * 0.5, z0: s.base - 10.0, top: s.top() }));
    }
    out
}

// Is something that stays within r of (x, y): an outpost's building (only where the world has them), or an airfield's hangar or control
// tower?
pub fn fixed_within(w: &mut World, x: f64, y: f64, r: f64) -> bool {
    if w.seed.civic && outpost_within(w, x, y, r) {
        return true;
    }
    let seed = w.seed;
    let mut posts = Vec::new();
    let far = r + edits::HOUSE_OFF;
    for cy in edits::chunk_of(y - far)..(edits::chunk_of(y + far) + 1) {
        for cx in edits::chunk_of(x - far)..(edits::chunk_of(x + far) + 1) {
            let ctx = Ctx::new(&seed, &mut w.cache, cx, cy);
            airfield::add_lots(&ctx, cx, cy, &mut posts);
        }
    }
    for i in 0..posts.len() {
        let (hx, hy) = town::house_centre(&posts[i]);
        if (hx - x) * (hx - x) + (hy - y) * (hy - y) <= r * r {
            return true;
        }
    }
    false
}

// The buildings of the outposts of the tiles round (x, y), r and a house's reach out. The outposts stand where the seed has its public
// buildings only (survival, FANG_CIVIC=1), so that is asked for whether `w` has them or not.
pub fn outpost_houses(w: &mut World, x: f64, y: f64, r: f64) -> Vec<town::HouseSpec> {
    let mut seed = w.seed;
    seed.civic = true;
    let tile = |v: f64| floor_div(edits::chunk_of(v), 8);
    let mut lots = Vec::new();
    for ty in tile(y - r - edits::HOUSE_OFF)..(tile(y + r + edits::HOUSE_OFF) + 1) {
        for tx in tile(x - r - edits::HOUSE_OFF)..(tile(x + r + edits::HOUSE_OFF) + 1) {
            if let Some(site) = outposts::site(&seed, &mut w.cache, tx, ty) {
                site.buildings(&mut lots);
            }
        }
    }
    let mut out = Vec::new();
    for i in 0..lots.len() {
        out.push(town::organic_spec_of(&seed, &lots[i]));
    }
    out
}

// Is an outpost's building (a prison's, a base's, a lookout: it stays) within r of (x, y)?
pub fn outpost_within(w: &mut World, x: f64, y: f64, r: f64) -> bool {
    let list = outpost_houses(w, x, y, r);
    for i in 0..list.len() {
        let (hx, hy) = town::house_centre(&list[i]);
        if (hx - x) * (hx - x) + (hy - y) * (hy - y) <= r * r {
            return true;
        }
    }
    false
}
