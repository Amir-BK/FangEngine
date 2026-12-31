// world - the streamed chunks around the camera, kept in one of two ways, chosen when the world is made. A world for one eye (new,
// with_max) is a ring: a chunk lives in the slot (cx mod W, cy mod W), W = 2 * rmax + 1 for the largest view distance the host asked
// for (the software renderer 14, the Vulkan one up to 64); the nearest missing one is generated, a few per frame, so crossing into new country costs about the same every frame. Chunks farther than `detail` chunks from the camera
// are built as the far variant (chunk::build): when the camera moves they are rebuilt in the other variant, with a margin of
// DETAIL_HYST chunks so that a chunk on the edge does not flap. A chunk that an edit has touched since (change_edits) is stale: it is
// built again where it stands, and the old one serves until then. A chunk whose houses have rooms has them from its new build on: the
// plans it lacks are made at once there, so that no house of it shuts.
// A world for several eyes (for_many, manyeyes.rs; a server) finds a chunk by its place instead, in slots that are as many as are
// needed, measures from the nearest eye and lets go of what is far from all of them. It is streamed with set_eyes, stream_many and
// prefetch_house_many. Its generator caches are sized for the whole island.

use worldgen::airfield::Airfield;
use worldgen::edits::{self, Edits};
use worldgen::hash::Seed;
use worldgen::colour::Look;
use worldgen::roads::{floor_div, town_at, Town, TownCache, OMT_F, TOWN_REGION};
use worldgen::terrain::{Cache, Ctx, STOREY};
use worldgen::zones::{LakeCache, REGION};

use crate::airfield;
use crate::blocks::Blocks;
use crate::logs::Logs;
use crate::ruins::Ruins;
use crate::chunk::{build_with, surf, WATER_Y, Chunk, LIFT_N};
use crate::doors::Doors;
use crate::fleet::Fleet;
use crate::grove::Grove;
use crate::gfx::Pal;
use crate::housechange::{self, HouseChange};
use crate::housewalk::{self, HouseWalk, PlanSlot, STEP_UP};
use crate::leaf::Leaf;
use crate::manyeyes::Places;
use crate::obstacle::{Obstacle, KIND_TRUNK, RIDGE_NONE};
use crate::sites;
use crate::town;
use fang::batch::Batch;

pub const R_MIN: i32 = 2;
pub const R_DEFAULT: i32 = 6;
pub const R_MAX: i32 = 14; // the most chunks loaded on each side of the camera chunk by default (the software renderer's limit)
pub const R_LIMIT: i32 = 64; // the most any host may ask for
pub const DETAIL_ALL: i32 = 4000; // `detail` value meaning every chunk is built with everything
pub const DETAIL_HYST: i32 = 2;
pub const INNER_R: i32 = 3; // chunks this near the camera's have rooms in their houses (walk-in houses),
pub const INNER_KEEP: i32 = 5; // and keep them out to here
const HOUSE_SPAN: f64 = 1000.0; // nothing of a house is farther than this from the chunk that draws it
const WIRE_SPAN: f64 = 480.0; // a wire goes with the pole at either of its ends, this far off (townprops.rs)
const HOUSE_CHANGE: f64 = 1500.0; // nothing that a house changes is farther from it
const PLANE: [f64; 4] = [-1.0e18, -1.0e18, 1.0e18, 1.0e18]; // a rectangle (x0, y0, x1, y1) that holds everything

// An edit as numbers, its line left out (deleting one renumbers the rest): kind, x, y, a removal's radius or -1 for a placing, and
// the placing's variant, size, turn, paint and, of a house, storeys, walls, roof, shape and door.
type Mark = [f64; 13];

fn marks(e: &Edits) -> (Vec<Mark>, Vec<Mark>) {
    let mut removals: Vec<Mark> = Vec::new();
    for i in 0..e.removals.len() {
        let r = e.removals[i];
        removals.push([r.kind as f64, r.x, r.y, r.r, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    let mut places: Vec<Mark> = Vec::new();
    for i in 0..e.places.len() {
        let p = e.places[i];
        places.push([p.kind as f64, p.x, p.y, -1.0, p.variant as f64, p.size, p.turn, p.paint as f64, p.storeys as f64, p.walls as f64, p.roof as f64, p.shape as f64, p.door as f64]);
    }
    (removals, places)
}

// Where an edit can change anything: a placing at its own place, a removal in its circle, one that takes poles also along the wires. A
// house, placed or removed, also round that: its box, its ground, its porch and what it takes are kept by chunks that far off. They go
// by the house's name, which for a removed one is up to HOUSE_OFF from the middle that the circle took it by.
fn reach_of(m: &Mark) -> [f64; 4] {
    let mut r = m[3].max(0.0);
    if m[0] == edits::HOUSE as f64 {
        r += HOUSE_CHANGE;
        if m[3] >= 0.0 {
            r += edits::HOUSE_OFF;
        }
    } else if m[3] >= 0.0 && (m[0] == edits::POLE as f64 || m[0] == edits::ALL as f64) {
        r += WIRE_SPAN;
    } else if m[0] == edits::FENCE as f64 && (m[3] == crate::airbase::LEFT || m[3] == crate::airbase::RIGHT) {
        r += worldgen::airbase::PANEL; // (the lengths beside it hang from it)
    }
    [m[1] - r, m[2] - r, m[1] + r, m[2] + r]
}

// The furniture lines as marks: kind, x, y, a removal's radius or -1 for a placing, the floor, and the placing's turn, size, height
// above the floor and look (0: none said). They are of a sort of their own: they change only what stands in rooms, so they are not
// logged, and `touched` does not answer to them.
fn piece_marks(e: &Edits) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    for i in 0..e.pieces_gone.len() {
        let r = e.pieces_gone[i];
        out.push([r.kind as f64, r.x, r.y, r.r, r.floor as f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    for i in 0..e.pieces_placed.len() {
        let p = e.pieces_placed[i];
        let look = match p.look {
            Some(v) => v as f64 + 1.0,
            None => 0.0,
        };
        out.push([p.kind as f64, p.x, p.y, -1.0, p.floor as f64, p.turn, p.wide, p.deep, p.high, p.up, look, 0.0, 0.0]);
    }
    out
}

// The marks that only one of the two lists has. An edit at a time leaves the two alike at both ends, so only what is between is
// matched one for one.
fn differ(a: &[Mark], b: &[Mark]) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    let mut lo = 0;
    while lo < a.len() && lo < b.len() && a[lo] == b[lo] {
        lo += 1;
    }
    let mut ha = a.len();
    let mut hb = b.len();
    while ha > lo && hb > lo && a[ha - 1] == b[hb - 1] {
        ha -= 1;
        hb -= 1;
    }
    let mut used = vec![false; hb - lo];
    for i in lo..ha {
        let mut found = false;
        for j in lo..hb {
            if !used[j - lo] && a[i] == b[j] {
                used[j - lo] = true;
                found = true;
                break;
            }
        }
        if !found {
            out.push(a[i]);
        }
    }
    for j in lo..hb {
        if !used[j - lo] {
            out.push(b[j]);
        }
    }
    out
}

// The rectangles of the marks that only one of the two lists has, appended to `out`.
fn changed(a: &[Mark], b: &[Mark], out: &mut Vec<[f64; 4]>) {
    let list = differ(a, b);
    for i in 0..list.len() {
        out.push(reach_of(&list[i]));
    }
}

fn of_houses(list: &Vec<Mark>) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    for i in 0..list.len() {
        if list[i][0] == edits::HOUSE as f64 {
            out.push(list[i]);
        }
    }
    out
}

// What a car can knock down, as removals.
const BREAKS: [u8; 11] = [edits::SHED, edits::LAMP, edits::FENCE, edits::HEDGE, edits::BENCH, edits::MAILBOX, edits::BIN, edits::SIGN, edits::SHRUB, edits::HYDRANT, edits::WASHING];
pub(crate) const WASHING_R: f64 = 80.0; // a washing line lies in the middle between its posts

// A floor that is not the ground's: the deck of the ferry while she lies somewhere (boats.rs). Its middle, the way it is long, its half
// length and width and its height.
#[derive(Clone, Copy)]
pub struct Raft {
    pub x: f64,
    pub y: f64,
    pub ux: f64,
    pub uy: f64,
    pub hl: f64,
    pub hw: f64,
    pub z: f64,
}

pub struct World {
    pub rafts: Vec<Raft>,
    pub seed: Seed,
    pub seed_idx: usize,
    pub live: u32,
    pub cache: Cache,
    pub(crate) look: Look,
    pub pal: Pal,
    pub slots: Vec<Chunk>,
    pub(crate) open_slots: Vec<usize>, // sorted slot indices with live chunks and non-empty `open`
    pub radius: i32, // view distance: chunks streamed and drawn on each side of the camera chunk
    pub rmax: i32,   // the largest radius this world can hold
    pub w: i32,      // slots per side: 2 * rmax + 1
    pub detail: i32, // chunks within this distance of the camera get everything; farther ones the far variant (DETAIL_ALL: all)
    pub organic: bool, // organic towns (worldgen::organic), always so in the game; false: the original's grid towns, for the checks that ask for them
    // and for a session recorded while there was a choice (set_organic)
    pub grown: bool, // those towns are as large as the grid's were (Seed::grown), always so in the game
    pub collide: bool, // buildings, trunks and rocks stop the figure and the zombies
    pub airfield: bool, // airfields (worldgen::airfield)
    pub relief: bool, // the mountain layer (worldgen::relief); FANG_RELIEF=1 turns it on (off by default)
    pub island: u32,  // island mode radius in game units (worldgen::island); 0 means off
    pub rivers: bool, // the island's rivers (worldgen::islerivers); FANG_RIVERS=1 turns them on (off by default)
    pub flow: bool,   // those rivers have rapids and falls and are seen to run (docs/design/flow.md); on, FANG_FLOW=0 turns it off
    pub sea: bool,    // a deep sea to swim and sail in (docs/design/water.md); FANG_SEA=1 turns it on (off by default)
    pub roads: bool,  // one network of roads for the island (worldgen::isleroads); FANG_ROADS=1 turns it on (off by default)
    pub large: bool,  // and it has large towns (worldgen::roads::with_large): to be cleared before `set_roads`; FANG_LARGE_TOWNS=0 does (on by default)
    pub built_detail: u32, // chunks built so far, by variant (counters for the hosts' reports)
    pub built_far: u32,
    pub epoch: u32, // goes up whenever every chunk is dropped: a copy of a chunk made under another number is of an older world
    pub deep: Option<crate::bunker::Deep>, // the island's bunker (bunker.rs), whether its rooms are there now or not
    pub houses: bool, // walk-in houses (FANG_HOUSES=1; off by default, and then nothing changes)
    pub rooms_from: i32, // and opens this near it (INNER_R; wider for a film, whose windows must not fill before the camera)
    pub rooms_keep: i32, // a house that has opened stays open this far from the eye, chunks (INNER_KEEP; a round's is wider, royale.rs)
    pub plans: Vec<PlanSlot>, // the plans of the houses near the camera
    pub blocks: Blocks, // what the player has built (blocks.rs; what stays of it in a new life: keep.rs)
    pub logs: Logs, // the trees that have been felled (logs.rs); each stays as long as its tree is gone from the edits
    pub leaves: Vec<Leaf>, // the tall cupboard doors that stand open round the player (survive_leaf.rs), for the camera
    pub ruins: Ruins, // and the houses that have come down (ruins.rs), as long as theirs is
    pub wiped: u32,     // how often the world was changed as a whole, with all that was built in it gone
    pub doors: Doors, // whether doors work (survival), and those that are not as they were made
    pub fleet: Fleet, // the vehicles of a world that several play in (fleet.rs); off unless switched on
    pub(crate) flat: Vec<(f64, f64, bool)>, // the wild bushes that something went over, and whether each was a low shrub (brush.rs)
    sides: Vec<(f64, f64, f64)>, // the way lengths of an airfield's fence were thrown (World::thrown)
    pub(crate) felled: Vec<crate::felled::Thing>, // what cars have knocked down in such a world (felled.rs)
    pub(crate) eyes: Vec<[i32; 2]>, // the chunks the eyes were in when the streaming last ran; for one eye, the camera's alone
    pub(crate) many: bool,          // chunks are kept for several eyes (for_many): found by `places`, not in a ring
    pub(crate) places: Places,
    pub pictures: bool, // chunks keep what only drawing needs; off, one built from then on drops it (a server)
    pub plans_made: u32, // counters for walkcheck
    pub interiors_built: u32,
    pub house_tris_built: u32, // triangles of house interiors made by chunk builds
    pub edits: Edits,      // the edit file's (worldgen::edits); `cache.edits` has them only in the world they are for
    defer_edits: u32,      // nesting depth of deferred/batched edit updates
    edits_dirty: bool,     // edits were appended while deferred
    pub edits_stamp: u32,  // goes up whenever `edits` is replaced: what is kept of the old world asks `touched` since the number it has
    pub pieces_changed: u32, // goes up whenever a change while playing is one of furniture lines (change_edits)
    log: Vec<(u32, [f64; 4])>, // the rectangles each of those changes reaches, with the number it made
    house_log: Vec<(u32, [f64; 4])>, // and those of them that a line of a house reaches
    made: u32,             // chunks built, ever: the number the last one got (Chunk::made)
}

// A tree that the editor has set there is felled for good: a removal takes only what the seed has grown.
pub(crate) fn unplace(e: &mut edits::Edits, x: f64, y: f64) {
    e.places.retain(|p| p.kind != edits::TREE || (p.x - x).abs() > 0.01 || (p.y - y).abs() > 0.01);
}

impl World {
    pub fn new(names: &str) -> World {
        World::with_max(names, R_MAX)
    }

    pub fn with_max(names: &str, rmax: i32) -> World {
        let rm = rmax.max(R_MIN).min(R_LIMIT);
        let w = 2 * rm + 1;
        let mut slots: Vec<Chunk> = Vec::new();
        for _i in 0..(w * w) {
            slots.push(Chunk::empty());
        }
        let mut world = World { rafts: Vec::new(), seed: Seed::new(names), seed_idx: 0, live: 0, cache: Cache::new(), look: Look::new(), pal: Pal::new(), slots: slots, open_slots: Vec::new(), radius: R_DEFAULT, rmax: rm, w: w, detail: DETAIL_ALL, organic: true, grown: true, collide: true, airfield: true, relief: false, island: 0, rivers: false, flow: true, roads: false, large: true, sea: false, built_detail: 0, built_far: 0, epoch: 0, deep: None, houses: false, rooms_from: INNER_R, rooms_keep: INNER_KEEP, plans: Vec::new(), blocks: Blocks::none(), logs: Logs::none(), leaves: Vec::new(), ruins: Ruins::none(), wiped: 0, doors: Doors::none(), fleet: Fleet::new(), flat: Vec::new(), sides: Vec::new(), felled: Vec::new(), eyes: vec![[0, 0]], many: false, places: Places::new(), pictures: true, plans_made: 0, interiors_built: 0, house_tris_built: 0, edits: Edits::none(), defer_edits: 0, edits_dirty: false, edits_stamp: 0, pieces_changed: 0, log: Vec::new(), house_log: Vec::new(), made: 0 };
        world.cache = world.fresh_cache();
        world.seed.grown = true;
        world.seed.flow = true;
        world
    }

    // The slot chunk (cx, cy) has in the ring. In a world for several eyes: the one it is in, `slots.len()` when it is not there.
    pub fn slot_of(&self, cx: i32, cy: i32) -> usize {
        if self.many {
            return self.places.find(&self.slots, cx, cy).unwrap_or(self.slots.len());
        }
        let a = ((cx % self.w) + self.w) % self.w;
        let b = ((cy % self.w) + self.w) % self.w;
        (b * self.w + a) as usize
    }

    pub(crate) fn fresh_cache(&self) -> Cache {
        let mut c = Cache::new();
        // Players anywhere on the island must not push each other's towns, lakes and sites out. (Without an island the land has no
        // end: players in far more places than these sizes hold make some of them again.)
        if self.many {
            let towns = if self.island > 0 { 2 * ((self.island as f64 / (TOWN_REGION as f64 * OMT_F)) as i32) + 7 } else { 32 };
            let lakes = if self.island > 0 { 2 * ((self.island as f64 / REGION) as i32) + 12 } else { 96 };
            c.towns = TownCache::of(towns, towns);
            c.lakes = LakeCache::of(lakes);
            c.sites_kept = 4096;
        }
        c.towns.organic = self.organic;
        c.air.on = self.airfield;
        c.share(&crate::reuse::share());
        c
    }

    // A fresh cache that keeps the island's rivers and roads, which are made again only if they are of another world.
    fn renew_cache(&mut self) {
        let kept = self.cache.isle.take();
        let laid = self.cache.roads.take();
        let signs = self.cache.signs.take();
        self.cache = self.fresh_cache();
        self.cache.isle = kept;
        self.cache.roads = laid;
        self.cache.signs = signs;
        self.cache.ready_isle(&self.seed);
        self.deep = crate::bunker::deep(&self.cache, &self.seed);
    }

    fn set_open_slot(&mut self, i: usize, has_open: bool) {
        let mut pos = 0;
        while pos < self.open_slots.len() && self.open_slots[pos] < i {
            pos += 1;
        }
        let found = pos < self.open_slots.len() && self.open_slots[pos] == i;
        if has_open && !found {
            self.open_slots.insert(pos, i);
        } else if !has_open && found {
            self.open_slots.remove(pos);
        }
    }

    // The one place where a slot is emptied.
    pub(crate) fn empty_slot(&mut self, i: usize) {
        if self.slots[i].live {
            if self.many {
                self.places.remove(&self.slots, i);
            }
            self.live -= 1;
        }
        self.set_open_slot(i, false);
        self.slots[i] = Chunk::empty();
    }

    fn drop_all(&mut self) {
        for i in 0..self.slots.len() {
            self.empty_slot(i);
        }
        self.epoch = self.epoch.wrapping_add(1);
        self.flat.clear();
        self.plans.clear();
        self.cache.levels.clear();
    }

    // Puts the edits that hold in the current world, or none, into the cache the generators read. To be called wherever the seed, the
    // town layout or the cache changes.
    fn install_edits(&mut self) {
        let e = &self.edits;
        let s = &self.seed;
        let same = e.organic == self.organic && e.world.len() == s.len && e.world.as_bytes() == &s.name[..s.len];
        self.cache.edits = if same { e.clone() } else { Edits::none() };
    }

    // The edits' furniture lines on the house of plans[i], unless it has had those of now; a partly furnished one too, since a chunk
    // may be built with what there is. Called for the houses of a chunk in the step that builds it, and for a house being furnished
    // ahead, which is not open: what is seen, what stops a walker and what E finds in an open house are of one moment.
    fn apply_to_plan(&mut self, i: usize) {
        if self.plans[i].stamp != self.edits_stamp {
            self.plans[i].apply(&self.cache.edits, self.edits_stamp);
            self.plans[i].wreck(&self.doors.wrecks);
        }
    }

    // A furniture line's place, or a removal's circle, met an open house: its chunk is to be built again, and no other.
    fn stale_rooms(&mut self, marks: &Vec<Mark>) {
        for idx in 0..self.open_slots.len() {
            let i = self.open_slots[idx];
            for k in 0..self.slots[i].open.len() {
                let s = self.slots[i].open[k].spec;
                if marks.iter().any(|m| housewalk::footprint_away(&s, m[1], m[2]) <= m[3].max(0.0)) {
                    self.slots[i].stale = true;
                    break;
                }
            }
        }
    }

    // Defers `change_edits` calls from `break_things` until the matching `flush_edits`, so a blast/plough/fire diffs once per step.
    pub fn begin_edits(&mut self) {
        self.defer_edits = self.defer_edits.saturating_add(1);
    }

    pub fn flush_edits(&mut self) {
        if self.defer_edits > 0 {
            self.defer_edits -= 1;
        }
        if self.defer_edits == 0 && self.edits_dirty {
            self.force_flush_edits();
        }
    }

    pub(crate) fn force_flush_edits(&mut self) {
        if self.edits_dirty {
            self.edits_dirty = false;
            let e = self.edits.clone();
            self.change_edits_in(e, None);
        }
    }

    // The edits of a file (or Edits::none()); every chunk is dropped.
    pub fn set_edits(&mut self, edits: Edits) {
        self.edits = edits;
        self.edits_dirty = false;
        self.logs.clear();
        self.ruins.clear();
        self.edits_stamp = self.edits_stamp.wrapping_add(1);
        self.log.push((self.edits_stamp, PLANE));
        self.install_edits();
        self.drop_all();
    }

    // The edits replaced while playing (the console): nothing is dropped but what is kept under the names of changed houses. Where the
    // old and the new ones differ is logged, and the chunks there are marked stale. The levels of placed houses (Cache::levels) stay:
    // each is of the seed's ground at one place, which no edit changes.
    pub fn change_edits(&mut self, edits: Edits) {
        self.change_edits_in(edits, None);
    }

    // The same. `only`: one house of the seed's is taken, and nothing beyond this rectangle has to do with it (ruins.rs).
    pub(crate) fn change_edits_in(&mut self, edits: Edits, only: Option<[f64; 4]>) {
        let was = self.cache.edits.clone();
        let old = marks(&was);
        let old_pieces = piece_marks(&was);
        self.edits = edits;
        self.install_edits();
        if self.logs.any() && self.cache.edits.removals.len() < was.removals.len() {
            // (a felled tree stands again: `undo`)
            let down = &self.cache.edits.removals;
            let count = self.logs.list.len();
            self.logs.list.retain(|l| down.iter().any(|r| r.kind == l.removal() && (r.x - l.x).abs() < 0.01 && (r.y - l.y).abs() < 0.01));
            if self.logs.list.len() < count {
                self.logs.touch();
            }
        }
        if self.ruins.any() {
            self.ruins.agree(&self.cache.edits);
        }
        let new = marks(&self.cache.edits);
        let pieces = differ(&old_pieces, &piece_marks(&self.cache.edits));
        let mut rects: Vec<[f64; 4]> = Vec::new();
        match only {
            Some(r) => rects.push(r),
            None => {
                changed(&old.0, &new.0, &mut rects);
                changed(&old.1, &new.1, &mut rects);
            }
        }
        let since = self.edits_stamp;
        self.edits_stamp = self.edits_stamp.wrapping_add(1);
        for i in 0..rects.len() {
            self.log.push((self.edits_stamp, rects[i]));
        }
        for i in 0..self.slots.len() {
            let (live, cx, cy) = (self.slots[i].live, self.slots[i].cx, self.slots[i].cy);
            let x = (cx as f64) * 1000.0;
            let y = (cy as f64) * 1000.0;
            if live && self.touched(since, [x, y, x + 1000.0, y + 1000.0]) {
                self.slots[i].stale = true;
            }
        }
        if self.fleet.on {
            self.fleet_forget();
        }
        let mut homes: Vec<[f64; 4]> = Vec::new();
        match only {
            Some(r) => homes.push(r),
            None => {
                changed(&of_houses(&old.0), &of_houses(&new.0), &mut homes);
                changed(&of_houses(&old.1), &of_houses(&new.1), &mut homes);
            }
        }
        if homes.len() > 0 {
            for i in 0..homes.len() {
                self.house_log.push((self.edits_stamp, homes[i]));
            }
            self.forget_houses(HouseChange::new(was, homes));
        }
        if pieces.len() > 0 {
            self.pieces_changed = self.pieces_changed.wrapping_add(1);
            self.stale_rooms(&pieces);
        }
    }

    // Where houses may have changed since `edits_stamp` was `since`: the rectangles, none if no line of a house changed.
    pub fn houses_changed_since(&self, since: u32) -> Vec<[f64; 4]> {
        let mut out = Vec::new();
        for i in 0..self.house_log.len() {
            if self.house_log[i].0 > since {
                out.push(self.house_log[i].1);
            }
        }
        out
    }

    // What is kept under the name of a house that a line changed goes: its plan and its door records. An untouched house keeps both.
    fn forget_houses(&mut self, mut change: HouseChange) {
        let mut k = 0;
        while k < self.plans.len() {
            let (x, y) = (self.plans[k].x, self.plans[k].y);
            if change.renamed(self, x, y) {
                self.plans.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.doors.list.len() {
            let (x, y) = (self.doors.list[k].lot_x, self.doors.list[k].lot_y);
            if change.renamed(self, x, y) {
                self.doors.list.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.doors.wrecks.len() {
            let (x, y) = (self.doors.wrecks[k].lot_x, self.doors.wrecks[k].lot_y);
            if change.renamed(self, x, y) {
                self.doors.wrecks.remove(k);
            } else {
                k += 1;
            }
        }
        let mut holes = std::mem::replace(&mut self.doors.holes, Vec::new());
        let before = holes.len();
        holes.retain(|h| !change.renamed(self, h.lot_x, h.lot_y));
        self.doors.holes = holes;
        if self.doors.holes.len() != before {
            self.doors.rebuild_hole_index();
        }
        let mut k = 0;
        while k < self.doors.roofs.len() {
            let (x, y) = (self.doors.roofs[k].lot_x, self.doors.roofs[k].lot_y);
            if change.renamed(self, x, y) {
                self.doors.roofs.remove(k);
            } else {
                k += 1;
            }
        }
        let mut k = 0;
        while k < self.doors.forts.len() {
            let (x, y) = (self.doors.forts[k].lot_x, self.doors.forts[k].lot_y);
            if change.renamed(self, x, y) {
                self.doors.forts.remove(k);
            } else {
                k += 1;
            }
        }
    }

    // Is a chunk in view (round where the streaming last ran) still to be built again for an edit? (One out of view is, when it is
    // seen again.)
    pub fn rebuilding(&self) -> bool {
        let rad = self.radius;
        for k in 0..self.eyes.len() {
            let ex = self.eyes[k][0];
            let ey = self.eyes[k][1];
            for dy in -rad..(rad + 1) {
                for dx in -rad..(rad + 1) {
                    if let Some(i) = self.get(ex + dx, ey + dy) {
                        if self.slots[i].stale {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    // The removals that may take the thing at `at` away.
    fn breaks_by(&self, at: (f64, f64, u8)) -> &'static [u8] {
        for i in 0..self.slots.len() {
            if !self.slots[i].live {
                continue;
            }
            for o in self.slots[i].obs.iter() {
                if o.kind == at.2 && (o.x - at.0).abs() < 0.01 && (o.y - at.1).abs() < 0.01 {
                    return crate::breakwall::removals_of(o);
                }
            }
        }
        &BREAKS
    }

    // How many more changes this world takes: none if the edits there are are another world's.
    pub fn changes_left(&self) -> usize {
        let e = &self.edits;
        let ours = e.world.len() == self.seed.len && e.world.as_bytes() == &self.seed.name[..self.seed.len] && e.organic == self.organic;
        if e.is_empty() {
            edits::MAX_EDITS
        } else if ours {
            edits::MAX_EDITS - (e.removals.len() + e.places.len()).min(edits::MAX_EDITS)
        } else {
            0
        }
    }

    // A copy of its edits to add to, which has this world's name if there were none yet.
    pub(crate) fn own_edits(&self) -> edits::Edits {
        let mut e = self.edits.clone();
        if e.is_empty() {
            e.world.clear();
            for i in 0..self.seed.len {
                e.world.push(self.seed.name[i] as char);
            }
            e.organic = self.organic;
        }
        e
    }

    // What is about to be knocked down is pushed the way (wx, wy): a length of an airfield's fence comes to lie on that side (airbase.rs). To be said
    // before break_things, or `fell`.
    pub fn thrown(&mut self, o: &Obstacle, wx: f64, wy: f64) {
        if !crate::carbox::is_mesh(o) || wx * wx + wy * wy < 1.0e-6 {
            return;
        }
        let r = if crate::airbase::side_of(o.ux, o.uy, wx, wy) > 0.0 { crate::airbase::LEFT } else { crate::airbase::RIGHT };
        self.sides.retain(|s| s.0 != o.x || s.1 != o.y);
        if self.sides.len() >= crate::felled::MOST {
            self.sides.remove(0);
        }
        self.sides.push((o.x, o.y, r));
    }

    // A length of fence starts to go down, and somebody else draws it until it lies.
    pub(crate) fn falls(&mut self, o: &Obstacle) {
        self.cache.falling.push((o.x, o.y));
    }

    // Only these are still on their way down: the chunks draw the others.
    pub(crate) fn still_fall(&mut self, now: &[(f64, f64)]) {
        let mut k = 0;
        while k < self.cache.falling.len() {
            let (x, y) = self.cache.falling[k];
            if now.contains(&(x, y)) {
                k += 1;
                continue;
            }
            self.cache.falling.remove(k);
            if let Some(i) = self.get((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32) {
                self.slots[i].repaint = true;
            }
        }
    }

    // Is the chunk that draws what stands or lies at (x, y) still to be made again?
    pub(crate) fn to_repaint(&self, x: f64, y: f64) -> bool {
        self.get((x / 1000.0).floor() as i32, (y / 1000.0).floor() as i32).map_or(false, |i| self.slots[i].repaint || self.slots[i].stale)
    }

    // To which side of its run a length of an airfield's fence that somebody threw down lies: true to the left.
    pub fn lies_left(&self, o: &Obstacle) -> Option<bool> {
        self.edits.knocked(edits::FENCE, o.x, o.y).map(|r| r == crate::airbase::LEFT)
    }

    // The radius of the removal that takes such a thing at (x, y) away.
    pub(crate) fn takes(&self, kind: u8, x: f64, y: f64) -> f64 {
        if kind == edits::WASHING {
            return WASHING_R;
        }
        if kind == edits::FENCE {
            if let Some(s) = self.sides.iter().find(|s| s.0 == x && s.1 == y) {
                return s.2;
            }
        }
        1.5
    }

    // The fences, hedges, benches and small posts whose own places are `at` are knocked down (a car in survival): out of what stops
    // one at once, and out of the picture when their chunk is made again, by a removal like the editor's. False if the edits are
    // another world's, or too many.
    pub fn break_things(&mut self, at: &Vec<(f64, f64, u8)>) -> bool {
        if at.len() * BREAKS.len() > self.changes_left() {
            return false;
        }
        if self.defer_edits > 0 {
            if self.edits.is_empty() {
                self.edits.world.clear();
                for i in 0..self.seed.len {
                    self.edits.world.push(self.seed.name[i] as char);
                }
                self.edits.organic = self.organic;
            }
            for i in 0..at.len() {
                if at[i].2 == KIND_TRUNK {
                    unplace(&mut self.edits, at[i].0, at[i].1);
                    self.edits.removals.push(edits::Removal { kind: edits::TREE, x: at[i].0, y: at[i].1, r: 1.5, line: 0 });
                    continue;
                }
                let kinds = self.breaks_by(at[i]);
                for k in 0..kinds.len() {
                    let r = self.takes(kinds[k], at[i].0, at[i].1);
                    self.edits.removals.push(edits::Removal { kind: kinds[k], x: at[i].0, y: at[i].1, r: r, line: 0 });
                }
            }
            let chunk = |v: f64| (v / 1000.0).floor() as i32;
            for i in 0..self.slots.len() {
                let (live, cx, cy) = (self.slots[i].live, self.slots[i].cx, self.slots[i].cy);
                if live && at.iter().any(|p| (chunk(p.0) - cx).abs() <= 2 && (chunk(p.1) - cy).abs() <= 2) {
                    self.slots[i].obs.retain(|o| !at.iter().any(|p| (o.x - p.0).abs() < 0.01 && (o.y - p.1).abs() < 0.01 && o.kind == p.2));
                }
            }
            self.edits_dirty = true;
            return true;
        }
        let mut e = self.own_edits();
        for i in 0..at.len() {
            if at[i].2 == KIND_TRUNK {
                unplace(&mut e, at[i].0, at[i].1);
                e.removals.push(edits::Removal { kind: edits::TREE, x: at[i].0, y: at[i].1, r: 1.5, line: 0 });
                continue;
            }
            // (what it is may be told from its shape, and a world takes only so many edits)
            let kinds = self.breaks_by(at[i]);
            for k in 0..kinds.len() {
                e.removals.push(edits::Removal { kind: kinds[k], x: at[i].0, y: at[i].1, r: self.takes(kinds[k], at[i].0, at[i].1), line: 0 });
            }
        }
        // (what stands is in the list of its own chunk or of one beside it: to search them all takes milliseconds)
        let chunk = |v: f64| (v / 1000.0).floor() as i32;
        for i in 0..self.slots.len() {
            let (live, cx, cy) = (self.slots[i].live, self.slots[i].cx, self.slots[i].cy);
            if live && at.iter().any(|p| (chunk(p.0) - cx).abs() <= 2 && (chunk(p.1) - cy).abs() <= 2) {
                self.slots[i].obs.retain(|o| !at.iter().any(|p| (o.x - p.0).abs() < 0.01 && (o.y - p.1).abs() < 0.01 && o.kind == p.2));
            }
        }
        self.change_edits(e);
        true
    }

    // What was felled near a base in an earlier session goes again (keep.rs), as break_things() did it.
    pub(crate) fn fell_again(&mut self, felled: Vec<edits::Removal>) {
        if felled.len() > self.changes_left() {
            return;
        }
        let mut e = self.own_edits();
        e.removals.extend(felled);
        self.change_edits(e);
    }

    // Has any change of the edits since `edits_stamp` was `since` reached the rectangle (x0, y0, x1, y1)? What every keeper of
    // something built from the world asks: the chunks, the cars' groups, the stand-ins' tiles.
    pub fn touched(&self, since: u32, rect: [f64; 4]) -> bool {
        let mut i = self.log.len();
        while i > 0 && self.log[i - 1].0 > since {
            i -= 1;
            let r = self.log[i].1;
            if r[0] <= rect[2] && r[2] >= rect[0] && r[1] <= rect[3] && r[3] >= rect[1] {
                return true;
            }
        }
        false
    }

    // Starts over with another seed: every chunk is dropped.
    pub fn set_seed(&mut self, name: &str, idx: usize) {
        let civic = self.seed.civic;
        self.seed = Seed::new(name);
        self.seed.civic = civic;
        self.seed.relief = self.relief;
        self.seed.island = self.island;
        self.seed.rivers = self.rivers;
        self.seed.flow = self.flow;
        self.seed.sea = self.sea;
        self.seed.roads = self.roads;
        self.seed.grown = self.grown;
        self.seed_idx = idx;
        self.find_large();
        self.renew_cache();
        self.install_edits();
        self.doors.clear();
        self.blocks.clear();
        self.logs.clear();
        self.ruins.clear();
        self.wiped = self.wiped.wrapping_add(1);
        self.drop_all();
    }

    // The game's towns, or the original's grid towns (for the checks that compare with it, and old sessions), in place: the seed stays, every
    // chunk is dropped and generated again as the camera needs it. The roads of an island lead into organic towns, so there it stays on.
    pub fn set_organic(&mut self, on: bool) {
        let on = on || self.seed.laid();
        self.set_towns(on, on);
    }

    fn set_towns(&mut self, organic: bool, grown: bool) {
        self.organic = organic;
        self.grown = grown;
        self.seed.grown = grown;
        self.renew_cache();
        self.install_edits();
        self.doors.clear();
        self.blocks.clear();
        self.logs.clear();
        self.ruins.clear();
        self.wiped = self.wiped.wrapping_add(1);
        self.drop_all();
    }

    // The organic towns of a session recorded before they were as large as they are now (Game::start_small_towns).
    pub fn set_small_towns(&mut self) {
        self.set_towns(true, false);
    }

    pub fn is_rich(&self) -> bool {
        self.pal.rich
    }

    // The richer geometry on or off (Pal::rich); every chunk is dropped, those built with the first view included.
    pub fn set_rich(&mut self, on: bool) {
        self.pal.dress(on);
        self.drop_all();
    }

    // How far the buildings of the richer look have gone down, 0 (kept) to 100 (upkeep.rs); every chunk is dropped.
    pub fn set_decay(&mut self, decay: u8) {
        self.pal.decay = decay.min(100);
        self.drop_all();
    }

    pub fn decay(&self) -> u8 {
        self.pal.decay
    }

    // Tall branching trees in place of the plain ones, with the richer look (Pal::forest); every chunk is dropped.
    pub fn set_forest(&mut self, on: bool) {
        self.pal.forest = on && self.pal.rich;
        self.drop_all();
    }

    // Walk-in houses on or off; every chunk is dropped.
    pub fn set_houses(&mut self, on: bool) {
        self.houses = on;
        self.drop_all();
    }

    // Airfields on or off (off: the world as it was without them); every chunk is dropped.
    pub fn set_airfield(&mut self, on: bool) {
        self.airfield = on;
        self.cache.air.on = on;
        self.cache.ready_isle(&self.seed);
        self.deep = crate::bunker::deep(&self.cache, &self.seed);
        self.drop_all();
    }

    // The mountain layer on or off (off: the world as it was without it); every chunk is dropped and the caches start over (the lakes,
    // towns and airfields of a seed are not the same with the layer on).
    pub fn set_relief(&mut self, on: bool) {
        self.relief = on;
        self.seed.relief = on;
        self.renew_cache();
        self.install_edits();
        self.drop_all();
    }

    // Island mode radius in game units (0 turns it off); every chunk is dropped and the caches start over.
    pub fn set_island(&mut self, radius: u32) {
        self.island = radius;
        self.seed.island = radius;
        self.find_large();
        self.renew_cache();
        self.install_edits();
        self.doors.clear();
        self.blocks.clear();
        self.logs.clear();
        self.ruins.clear();
        self.wiped = self.wiped.wrapping_add(1);
        self.drop_all();
    }

    // Every chunk of a small island that is not there yet, the far variant, and nothing of the sea. They stay as long as `rmax` leaves the
    // slots to them: a round of battle royale goes on everywhere at once (royale.rs).
    pub fn load_island(&mut self) {
        let n = (self.seed.island as f64 * 1.1 / 1000.0) as i32 + 1;
        for cy in -n..(n + 1) {
            for cx in -n..(n + 1) {
                let (x, y) = (cx as f64 * 1000.0 + 500.0, cy as f64 * 1000.0 + 500.0);
                let near = (x * x + y * y).sqrt() < self.seed.island as f64 * 1.1;
                if near && !self.has(cx, cy) && worldgen::island::on_land(&self.seed, x, y, -900.0) {
                    self.build_at(cx, cy, false);
                }
            }
        }
    }

    // The island's rivers on or off (off: the world as it was without them); every chunk is dropped. They are made now if the world is
    // an island with mountains, and again when it changes to another: a host that knows its world asks last.
    pub fn set_rivers(&mut self, on: bool) {
        self.rivers = on;
        self.seed.rivers = on;
        self.renew_cache(); // the land, its lakes and where the towns stand differ
        self.install_edits();
        self.doors.clear();
        self.blocks.clear();
        self.logs.clear();
        self.ruins.clear();
        self.wiped = self.wiped.wrapping_add(1);
        self.drop_all();
    }

    // Rapids, falls and running water on or off (off: the rivers as they were before). Before `set_rivers` or `set_roads`, or they are made twice.
    pub fn set_flow(&mut self, on: bool) {
        self.flow = on;
        self.seed.flow = on;
        if !self.rivers {
            return; // (nothing that is built depends on it)
        }
        self.renew_cache();
        self.install_edits();
        self.doors.clear();
        self.blocks.clear();
        self.logs.clear();
        self.ruins.clear();
        self.drop_all();
    }

    // The deep sea on or off (off: 1 m deep, with a wall in it); every chunk is dropped.
    pub fn set_sea(&mut self, on: bool) {
        self.sea = on;
        self.seed.sea = on;
        self.renew_cache(); // it keeps the heights of the ground
        self.install_edits();
        self.drop_all();
    }

    // One network of roads for the island in place of the lattice's, on or off. It is laid last, round everything else, and leads to all of it:
    // so with it the island has its rivers, organic towns and the public buildings and sites too. Like `set_rivers`, a host asks last.
    // Without an island with mountains it does nothing.
    pub fn set_roads(&mut self, on: bool) {
        let on = on && self.seed.island > 0 && self.seed.relief;
        if !on && !self.roads {
            return;
        }
        self.roads = on;
        self.seed.roads = on;
        if on {
            self.organic = true;
            self.grown = true;
            self.seed.grown = true;
            self.rivers = true;
            self.seed.rivers = true;
            self.seed.civic = true;
        }
        self.find_large();
        self.renew_cache();
        self.install_edits();
        self.doors.clear();
        self.blocks.clear();
        self.logs.clear();
        self.ruins.clear();
        self.wiped = self.wiped.wrapping_add(1);
        self.drop_all();
    }

    // The places of the large towns, if it is to have any. (After everything else about the seed is settled.)
    fn find_large(&mut self) {
        self.seed.larges = 0;
        if self.large && self.seed.laid() {
            self.seed = worldgen::roads::with_large(&self.seed);
        }
    }

    // The largest view distance this world was made for (the host's choice), and the distance within which chunks get everything.
    pub fn set_detail(&mut self, chunks: i32) {
        self.detail = chunks.max(1).min(DETAIL_ALL);
    }

    // Takes a step (OrganicCache::step) towards the plan of the nearest organic town around the camera that has none yet, so that plans are
    // spread over frames instead of landing in the frame of the first chunk that needs one.
    pub fn prefetch_organic(&mut self, ccx: i32, ccy: i32) {
        if !self.organic {
            return;
        }
        let reach = ((self.radius + 1) as f64) * 1000.0 + 9000.0;
        let px = ((ccx as f64) + 0.5) * 1000.0;
        let py = ((ccy as f64) + 0.5) * 1000.0;
        let span = (TOWN_REGION as f64) * OMT_F;
        let rx = (px / span + 0.5).floor() as i32;
        let ry = (py / span + 0.5).floor() as i32;
        let mut best = 1.0e18;
        let mut found = false;
        let mut bt = Town::none(0, 0);
        for dy in -1..2 {
            for dx in -1..2 {
                let t = town_at(&self.seed, rx + dx, ry + dy);
                if !t.ok || self.cache.org.is_cached(&self.seed, t.tx, t.ty) {
                    continue;
                }
                let ex = (t.cx as f64) * OMT_F - px;
                let ey = (t.cy as f64) * OMT_F - py;
                let d = ex * ex + ey * ey;
                if d < best && d < reach * reach {
                    best = d;
                    bt = t;
                    found = true;
                }
            }
        }
        if found {
            self.cache.org.step(&self.seed, &mut self.cache.lakes, &bt);
        }
    }

    // Takes a step towards placing the airfield of one town that has none yet, among those that can touch what the camera sees (a whole
    // placement takes up to a few tens of milliseconds, a step about 3 at most: worldgen::airfield). True if it did.
    pub fn prefetch_airfields(&mut self, ccx: i32, ccy: i32) -> bool {
        if !self.airfield {
            return false;
        }
        // the corner of the square view, and the 6500 + half a chunk that a chunk there gathers beyond itself
        let reach = ((self.radius + 1) as f64) * 1414.3 + 8000.0;
        let px = ((ccx as f64) + 0.5) * 1000.0;
        let py = ((ccy as f64) + 0.5) * 1000.0;
        self.cache.air.prefetch(&self.seed, &mut self.cache.towns, &mut self.cache.lakes, px, py, reach)
    }

    // The airfield nearest to a point (by its centre), among the towns within 100 km; None if airfields are off or there is none.
    // Places the ones it has to (a few milliseconds each).
    pub fn airfield_near(&mut self, x: f64, y: f64) -> Option<Airfield> {
        self.cache.air.nearest(&self.seed, &mut self.cache.towns, &mut self.cache.lakes, x, y, 40000.0)
    }

    pub fn has(&self, cx: i32, cy: i32) -> bool {
        self.get(cx, cy).is_some()
    }

    pub fn get(&self, cx: i32, cy: i32) -> Option<usize> {
        if self.many {
            return self.places.find(&self.slots, cx, cy);
        }
        let i = self.slot_of(cx, cy);
        let s = &self.slots[i];
        if s.live && s.cx == cx && s.cy == cy {
            return Some(i);
        }
        None
    }

    // Which variant a chunk at squared distance d2 (in chunks) from the camera should be: new chunks by the radius, built ones keep
    // theirs while they are within DETAIL_HYST chunks of it.
    pub(crate) fn want_detail(&self, d2: i32, current: Option<bool>) -> bool {
        let r = self.detail;
        match current {
            Some(true) => d2 <= (r + DETAIL_HYST) * (r + DETAIL_HYST),
            Some(false) => d2 <= r * r,
            None => d2 <= r * r,
        }
    }

    pub(crate) fn build_at(&mut self, cx: i32, cy: i32, detail: bool) {
        let mut inner = self.houses && self.eye_d2(cx, cy) <= self.rooms_from * self.rooms_from;
        if let Some(i) = self.get(cx, cy) {
            // built again for an edit: a house does not close, or open, because of one beside it
            if self.slots[i].stale || self.slots[i].repaint {
                inner = self.slots[i].inner;
                if inner && detail {
                    self.rooms_anew(i, cx, cy);
                }
            }
        }
        if inner {
            for i in 0..self.plans.len() {
                if self.plans[i].cx == cx && self.plans[i].cy == cy {
                    self.apply_to_plan(i);
                }
            }
        }
        let mut ch = build_with(&self.seed, &mut self.cache, &self.look, &self.pal, cx, cy, detail, self.houses, inner, &self.plans, &self.doors);
        self.made = self.made.wrapping_add(1);
        ch.made = self.made;
        if self.ruins.any() {
            self.ruins.stand_in(cx, cy, &mut ch.obs);
        }
        if ch.open.len() > 0 {
            self.interiors_built = self.interiors_built.wrapping_add(1);
            for k in 0..ch.open.len() {
                self.house_tris_built = self.house_tris_built.wrapping_add(ch.open[k].tris);
            }
        }
        if !self.pictures {
            // (new ones, so that the memory goes too)
            ch.land = Batch::new();
            ch.water = Batch::new();
            ch.grove = Grove::empty();
            ch.gcol = Vec::new();
            ch.lamps = Vec::new();
            ch.signs = Vec::new();
        }
        let i = match self.get(cx, cy) {
            Some(i) => i,
            None => {
                if self.many {
                    self.places.take(&mut self.slots)
                } else {
                    self.slot_of(cx, cy)
                }
            }
        };
        let came = !self.slots[i].live;
        if detail {
            self.built_detail += 1;
        } else {
            self.built_far += 1;
        }
        self.slots[i] = ch;
        if !self.felled.is_empty() {
            self.fell_in(i);
            self.slots[i].repaint = false;
            if self.pictures {
                self.repaint(i, inner);
            }
        }
        self.stay_flat(i);
        self.set_open_slot(i, !self.slots[i].open.is_empty());
        if came {
            self.live += 1;
            if self.many {
                self.places.add(&self.slots, i);
            }
        }
    }

    // The picture of the chunk just built in slot i without what lies in it: built a second time, by the edits that would take it away, for its
    // picture alone.
    fn repaint(&mut self, i: usize, inner: bool) {
        let (cx, cy, detail) = (self.slots[i].cx, self.slots[i].cy, self.slots[i].detail);
        let e = match self.felled_edits(cx, cy) {
            Some(e) => e,
            None => return,
        };
        let was = std::mem::replace(&mut self.cache.edits, e);
        let ch = build_with(&self.seed, &mut self.cache, &self.look, &self.pal, cx, cy, detail, self.houses, inner, &self.plans, &self.doors);
        self.cache.edits = was;
        let c = &mut self.slots[i];
        c.land = ch.land;
        c.water = ch.water;
        c.tris = ch.tris;
        c.gcol = ch.gcol;
        c.grove = ch.grove;
        c.lamps = ch.lamps;
        c.signs = ch.signs;
        c.screens = ch.screens;
    }

    // Before the stale chunk in slot i is built again with rooms.
    // A house stays open, and its doors workable, until then: what was noted at one since the edits changed goes too, when the house is
    // not among those listed now as it was. (A shed is no line's house.)
    // And the plans and the furniture that the chunk lacks, those of the houses an edit placed or changed, are made now, all of them: a
    // step that goes by neither a clock nor a count, so that a replay does the same. Not when the edits change: the old house is still
    // open then, and must not meet the new one's plan.
    fn rooms_anew(&mut self, i: usize, cx: i32, cy: i32) {
        let mut lots = Vec::new();
        let ctx = Ctx::new(&self.seed, &mut self.cache, cx, cy);
        town::openable_lots(&ctx, cx, cy, &mut lots);
        airfield::add_lots(&ctx, cx, cy, &mut lots);
        for h in 0..self.slots[i].open.len() {
            let s = self.slots[i].open[h].spec;
            if s.civic != sites::SHED && !lots.iter().any(|n| housechange::same(n, &s)) {
                self.doors.forget(s.lcx, s.lcy);
            }
        }
        for n in 0..lots.len() {
            let s = lots[n];
            let at = match housewalk::find_plan(&self.plans, &s) {
                Some(p) => p,
                None => {
                    self.plans.push(PlanSlot::new(&self.seed, &s, cx, cy));
                    self.plans_made = self.plans_made.wrapping_add(1);
                    self.plans.len() - 1
                }
            };
            while !self.plans[at].ready() {
                self.plans[at].furnish_next(&self.seed, &s);
            }
        }
    }

    // Builds the lake shape of the nearest region around the camera that has none yet (one per call: a shape takes a few
    // milliseconds, so they are spread over frames instead of landing in the frame that needs them). True if it did, and there is a lake.
    pub fn prefetch_lakes(&mut self, ccx: i32, ccy: i32) -> bool {
        let rx = floor_div(ccx, 8);
        let ry = floor_div(ccy, 8);
        let mut best = 1 << 20;
        let mut bx = 0;
        let mut by = 0;
        // the regions that the view reaches (a region is 8 chunks wide), at least 3 each way, and one more ring ahead of them: the
        // chunks at the view's edge need the outermost of those the moment the camera enters a new region
        let rr = ((self.radius + 8) / 8 + 2).max(4);
        for dy in -rr..(rr + 1) {
            for dx in -rr..(rr + 1) {
                let d = dx * dx + dy * dy;
                if d < best && !self.cache.lakes.is_cached(&self.seed, rx + dx, ry + dy) {
                    best = d;
                    bx = dx;
                    by = dy;
                }
            }
        }
        if best == (1 << 20) {
            return false;
        }
        let i = self.cache.lakes.slot(&self.seed, rx + bx, ry + by);
        self.cache.lakes.s[i].has
    }

    // The next chunk to build around (ccx, ccy), nearest first: a missing one, a stale one (as it is), or one of the wrong variant (a far chunk that came
    // within the detail radius is built again with everything; a detailed one that fell out of it, with the margin, in the far
    // variant, but only when nothing else is waiting). (cx, cy, detail).
    pub fn next_job(&self, ccx: i32, ccy: i32) -> Option<(i32, i32, bool)> {
        self.job_in(ccx, ccy).map(|j| (j.1, j.2, j.3))
    }

    // The same with its priority in front: of the view round (ccx, ccy), the lowest, ties by row and then column.
    pub(crate) fn job_in(&self, ccx: i32, ccy: i32) -> Option<(i32, i32, i32, bool)> {
        let rad = self.radius;
        let mut best = 1 << 28;
        let mut job = (0, 0, true);
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                let d = if self.many { self.eye_d2(ccx + dx, ccy + dy) } else { dx * dx + dy * dy };
                if d >= best {
                    continue;
                }
                if let Some((prio, detail)) = self.job_for(ccx + dx, ccy + dy, d) {
                    if prio < best {
                        best = prio;
                        job = (ccx + dx, ccy + dy, detail);
                    }
                }
            }
        }
        if best == (1 << 28) {
            return None;
        }
        Some((best, job.0, job.1, job.2))
    }

    // What chunk (cx, cy), at squared distance d from the eye, is waiting for: (priority, detail).
    fn job_for(&self, cx: i32, cy: i32, d: i32) -> Option<(i32, bool)> {
        let i = match self.get(cx, cy) {
            Some(i) => i,
            None => return Some((d, self.want_detail(d, None))),
        };
        let cur = self.slots[i].detail;
        if self.slots[i].stale || self.slots[i].repaint {
            return Some((d, cur));
        }
        let want = self.want_detail(d, Some(cur));
        if want != cur {
            // a downgrade is only an optimisation: after everything else
            return Some((if want { d } else { d + (1 << 20) }, want));
        }
        if self.houses && cur {
            let prio = self.rooms_due(i, d);
            if prio < (1 << 28) {
                return Some((prio, true));
            }
        }
        None
    }

    // Walk-in houses: is the chunk in slot i, at squared distance d from the camera's, to be built again with rooms in its houses, or
    // without? Its priority for next_job, or a number nothing beats.
    fn rooms_due(&self, i: usize, d: i32) -> i32 {
        let c = &self.slots[i];
        if !c.inner && d <= self.rooms_from * self.rooms_from && (c.lots.len() > 0 || c.sheds > 0) && self.planned(i) {
            return d;
        }
        if c.inner && c.open.len() > 0 && d > self.rooms_keep * self.rooms_keep {
            return d + (1 << 20);
        }
        1 << 28
    }

    fn planned(&self, i: usize) -> bool {
        town::all_planned(&self.slots[i].lots, &self.plans)
    }

    // (False if there was none.) Once a frame: makes the plan of one house that wants one, or furnishes one room of it, in the nearest chunk that is to have rooms
    // (one such step a frame, each a millisecond or two at most), and forgets the plans of chunks far behind.
    pub fn prefetch_house(&mut self, ccx: i32, ccy: i32) -> bool {
        if !self.houses {
            return false;
        }
        self.set_eye(ccx, ccy);
        self.forget_plans();
        let near = self.rooms_from;
        let mut best = near * near + 1;
        let mut slot = 0;
        let mut lot = 0;
        for dy in -near..(near + 1) {
            for dx in -near..(near + 1) {
                let d = dx * dx + dy * dy;
                if d >= best {
                    continue;
                }
                if let Some(i) = self.get(ccx + dx, ccy + dy) {
                    if let Some(n) = self.wanting(i) {
                        best = d;
                        slot = i;
                        lot = n;
                    }
                }
            }
        }
        if best > near * near {
            return false;
        }
        self.house_step(slot, lot);
        true
    }

    // Builds everything the view of chunk (ccx, ccy) is to have, whatever it costs: every chunk, in the variant it is to be, with its rooms. Then
    // what there is depends on the place and not on the way there (a film's frame, worldvk's offline.rs).
    pub fn complete(&mut self, ccx: i32, ccy: i32) {
        self.stream(ccx, ccy, self.radius, 0);
        while self.prefetch_house(ccx, ccy) {}
        while self.build_next(ccx, ccy) {}
    }

    pub(crate) fn forget_plans(&mut self) {
        let mut k = 0;
        while k < self.plans.len() {
            if !self.seen_within(self.plans[k].cx, self.plans[k].cy, self.rooms_keep + 1) {
                self.plans.swap_remove(k);
            } else {
                k += 1;
            }
        }
    }

    // The first house of the chunk in slot i whose plan is not ready, if the chunk is one that is to be built with rooms.
    pub(crate) fn wanting(&self, i: usize) -> Option<usize> {
        // (a stale chunk still lists its houses as they were)
        if self.slots[i].inner || self.slots[i].stale {
            return None;
        }
        for n in 0..self.slots[i].lots.len() {
            let done = match housewalk::find_plan(&self.plans, &self.slots[i].lots[n]) {
                Some(p) => self.plans[p].ready(),
                None => false,
            };
            if !done {
                return Some(n);
            }
        }
        None
    }

    // Everything that can stop or carry a walker within `near` chunks (INNER_R - 1 at most) of chunk (cx, cy) is there, as it will stay: built in
    // detail, with the edits' changes, and with rooms in its houses. Whatever it costs, in time: streaming does the same ahead of a walker,
    // and then there is nothing left to do here. Returns how many chunks it had to build. (In a world for many, one of its eyes is to be there.)
    pub fn settle(&mut self, cx: i32, cy: i32, near: i32) -> u32 {
        if !self.many {
            self.set_eye(cx, cy);
        }
        let mut built = 0;
        for y in (cy - near)..(cy + near + 1) {
            for x in (cx - near)..(cx + near + 1) {
                let there = match self.get(x, y) {
                    Some(i) => self.slots[i].detail && !self.slots[i].stale,
                    None => false,
                };
                if !there {
                    self.build_at(x, y, true);
                    built += 1;
                }
                if self.closed(x, y) {
                    while let Some((slot, lot)) = self.unplanned(x, y) {
                        self.house_step(slot, lot);
                    }
                    self.build_at(x, y, true);
                    built += 1;
                }
            }
        }
        if self.fleet.on {
            // vehicles, into the chunks whose ring is there now (fleet.rs)
            for y in (cy - near + 1)..(cy + near) {
                for x in (cx - near + 1)..(cx + near) {
                    self.fleet_dress(x, y);
                }
            }
        }
        built
    }

    // Has the chunk houses that are to be opened yet?
    fn closed(&self, cx: i32, cy: i32) -> bool {
        match self.get(cx, cy) {
            Some(i) => self.houses && !self.slots[i].inner && (self.slots[i].lots.len() > 0 || self.slots[i].sheds > 0),
            None => false,
        }
    }

    fn unplanned(&self, cx: i32, cy: i32) -> Option<(usize, usize)> {
        let slot = self.get(cx, cy)?;
        let lot = self.wanting(slot)?;
        Some((slot, lot))
    }

    // Is all of it there (settle)?
    pub fn settled(&self, cx: i32, cy: i32, near: i32) -> bool {
        for y in (cy - near)..(cy + near + 1) {
            for x in (cx - near)..(cx + near + 1) {
                match self.get(x, y) {
                    Some(i) => {
                        if !self.slots[i].detail || self.slots[i].stale || self.closed(x, y) {
                            return false;
                        }
                        if self.fleet.on && (x - cx).abs() < near && (y - cy).abs() < near && !self.slots[i].fleeted {
                            return false;
                        }
                    }
                    None => return false,
                }
            }
        }
        true
    }

    // The plan of house `lot` of the chunk in `slot`, or one more room of it.
    pub(crate) fn house_step(&mut self, slot: usize, lot: usize) {
        let s = self.slots[slot].lots[lot];
        match housewalk::find_plan(&self.plans, &s) {
            Some(p) => {
                self.plans[p].furnish_next(&self.seed, &s);
                self.apply_to_plan(p);
            }
            None => {
                let (cx, cy) = (self.slots[slot].cx, self.slots[slot].cy);
                self.plans.push(PlanSlot::new(&self.seed, &s, cx, cy));
                self.plans_made = self.plans_made.wrapping_add(1);
            }
        }
    }

    // Is the house of this box obstacle open: built with rooms, so that walkers go by its walls and not by its box?
    pub fn opened(&self, o: &Obstacle) -> bool {
        if !o.house {
            return false;
        }
        if let Some(i) = self.get(o.own_cx, o.own_cy) {
            let open = &self.slots[i].open;
            for k in 0..open.len() {
                if open[k].spec.lcx == o.lot_x && open[k].spec.lcy == o.lot_y {
                    return true;
                }
            }
        }
        false
    }

    // Gathers the (slot, house) pairs of open houses that can reach within `reach` of (x, y), in the same chunk order as push_houses.
    pub(crate) fn open_houses_near(&self, x: f64, y: f64, reach: f64, out: &mut Vec<(usize, usize)>) {
        out.clear();
        if !self.houses {
            return;
        }
        let span = reach + HOUSE_SPAN;
        let cx0 = ((x - span) / 1000.0).floor() as i32;
        let cx1 = ((x + span) / 1000.0).floor() as i32;
        let cy0 = ((y - span) / 1000.0).floor() as i32;
        let cy1 = ((y + span) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                if let Some(i) = self.get(cx, cy) {
                    let open = &self.slots[i].open;
                    for k in 0..open.len() {
                        let h = &open[k];
                        if (h.cx - x).abs() <= h.reach + reach && (h.cy - y).abs() <= h.reach + reach {
                            out.push((i, k));
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn push_house_list(&self, houses: &[(usize, usize)], x: &mut f64, y: &mut f64, r: f64, z: f64) -> bool {
        let mut moved = false;
        for idx in 0..houses.len() {
            let (i, k) = houses[idx];
            if self.slots[i].open[k].push(x, y, r, z) {
                moved = true;
            }
        }
        moved
    }

    pub(crate) fn stand_in_list(&self, houses: &[(usize, usize)], x: f64, y: f64, z: f64) -> f64 {
        let mut best = self.blocks.surface(x, y, z).map(|h| h.max(self.footing(x, y)));
        if self.houses {
            for idx in 0..houses.len() {
                let (i, k) = houses[idx];
                let h = &self.slots[i].open[k];
                if let Some((sh, inside)) = h.surface(x, y, z) {
                    let sh = if inside { sh } else { sh.max(self.footing(x, y)) };
                    if best.is_none() || sh > best.unwrap_or(0.0) {
                        best = Some(sh);
                    }
                }
                if let Some(rh) = self.roof_under(i, h, x, y, z) {
                    if best.is_none() || rh > best.unwrap_or(0.0) {
                        best = Some(rh);
                    }
                }
            }
        }
        match best {
            Some(h) => h,
            None => self.bare_ground(x, y, z),
        }
    }

    // Pushes a walker out of the walls, rails and stairs of the open houses near it. True if it moved.
    pub fn push_houses(&self, x: &mut f64, y: &mut f64, r: f64, z: f64) -> bool {
        let mut moved = false;
        let cx0 = ((*x - HOUSE_SPAN) / 1000.0).floor() as i32;
        let cx1 = ((*x + HOUSE_SPAN) / 1000.0).floor() as i32;
        let cy0 = ((*y - HOUSE_SPAN) / 1000.0).floor() as i32;
        let cy1 = ((*y + HOUSE_SPAN) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                if let Some(i) = self.get(cx, cy) {
                    let open = &self.slots[i].open;
                    for k in 0..open.len() {
                        if open[k].push(x, y, r, z) {
                            moved = true;
                        }
                    }
                }
            }
        }
        moved
    }

    // The roof of the house that has this box, at (x, y), as one stands on it: its shape for aircraft (obstacle.rs), and the tiles.
    pub(crate) fn roof_top(&self, o: &Obstacle, x: f64, y: f64) -> f64 {
        // (through a hole in it one comes down to the floor of the top storey: roofs.rs)
        if let Some(h) = self.holed(o, x, y) {
            return h.floor_z(h.storeys - 1);
        }
        let tiles = self.pal.rich && o.ridge != RIDGE_NONE && (o.civic == 0 || crate::barn::is(o.civic) || crate::lodge::is(o.civic));
        o.roof_at(x, y) + if tiles { town::ROOF_THICK } else { 0.0 }
    }

    // The roof of the open house `h` of slot `i` at (x, y), if it is not more than a step above z: for who comes from above (off what the
    // player built).
    fn roof_under(&self, i: usize, h: &HouseWalk, x: f64, y: f64, z: f64) -> Option<f64> {
        if z + STEP_UP < h.top() || h.buried {
            return None;
        }
        let (a, f) = housewalk::to_local(&h.spec, x, y);
        let (a0, a1, f0, f1) = h.foot(h.storeys - 1);
        // (no roof runs through a church's tower)
        if a < a0 || a > a1 || f < f0 || f > f1 || self.doors.roof_hole(&h.spec, x, y).is_some() || crate::church::open_above(&h.spec, a, f) {
            return None;
        }
        // (one that a ladder leads to is stood on where it is drawn: ladders.rs)
        let inside = crate::barn::is(h.spec.civic) || crate::church::is(h.spec.civic); // (their decks are lofts)
        let mut roof = if inside { None } else { h.decks.first().map(|d| d.z1) };
        for o in self.slots[i].obs.iter() {
            if roof.is_some() {
                break;
            }
            if o.house && !o.rooftop && o.lot_x == h.spec.lcx && o.lot_y == h.spec.lcy {
                roof = Some(self.roof_top(o, x, y));
                break;
            }
        }
        // (a garden shed is no building to the others)
        let roof = roof.unwrap_or_else(|| self.roof_top(&town::house_obstacle(&h.spec), x, y));
        if roof <= z + STEP_UP {
            Some(roof)
        } else {
            None
        }
    }

    // Does one who was at (x, y, z), and now stands much lower, fall? Off what the player built, out of a hole in a wall upstairs and off a
    // roof, yes. Else it is the ground that is steep there, as it always was.
    pub fn may_fall(&self, x: f64, y: f64, z: f64) -> bool {
        if self.blocks.any() || self.doors.holes.iter().any(|h| h.left <= 0.0) || self.deep.map_or(false, |d| d.in_well(x, y, z)) {
            return true;
        }
        let cx = (x / 1000.0).floor() as i32;
        let cy = (y / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    // (and into a hole in one)
                    if self.houses && self.slots[i].open.iter().any(|h| self.roof_under(i, h, x, y, z).is_some() || z + STEP_UP >= h.top() && self.doors.roof_hole(&h.spec, x, y).is_some()) {
                        return true;
                    }
                }
            }
        }
        false
    }

    // The highest floor, stair, doorstep or roof of an open house at (x, y) not more than a step above z; None away from them. Outside the
    // footprint (on a doorstep) the ground counts too.
    pub fn house_surface(&self, x: f64, y: f64, z: f64) -> Option<f64> {
        self.surface_of(x, y, z, true)
    }

    fn surface_of(&self, x: f64, y: f64, z: f64, roofs: bool) -> Option<f64> {
        // (what the player built is a floor like any)
        let mut best = self.blocks.surface(x, y, z).map(|h| h.max(self.footing(x, y)));
        if let Some(r) = self.raft_surface(x, y, z) {
            best = Some(best.map_or(r, |h| h.max(r)));
        }
        if self.logs.any() && !self.under(x, y, z) {
            // (and a felled tree that lies: logwalk.rs)
            if let Some(l) = self.logs.surface(self, x, y, z) {
                best = Some(best.map_or(l, |h| h.max(l)));
            }
        }
        if !self.houses {
            return best;
        }
        let cx0 = ((x - HOUSE_SPAN) / 1000.0).floor() as i32;
        let cx1 = ((x + HOUSE_SPAN) / 1000.0).floor() as i32;
        let cy0 = ((y - HOUSE_SPAN) / 1000.0).floor() as i32;
        let cy1 = ((y + HOUSE_SPAN) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                if let Some(i) = self.get(cx, cy) {
                    let open = &self.slots[i].open;
                    for k in 0..open.len() {
                        if let Some((h, inside)) = open[k].surface(x, y, z) {
                            let h = if inside { h } else { h.max(self.footing(x, y)) };
                            if best.is_none() || h > best.unwrap_or(0.0) {
                                best = Some(h);
                            }
                        }
                        if let Some(h) = if roofs { self.roof_under(i, &open[k], x, y, z) } else { None } {
                            if best.is_none() || h > best.unwrap_or(0.0) {
                                best = Some(h);
                            }
                        }
                    }
                }
            }
        }
        best
    }

    // The deck of a raft at (x, y), if it is not more than a step above z.
    pub fn raft_surface(&self, x: f64, y: f64, z: f64) -> Option<f64> {
        for r in self.rafts.iter() {
            let (dx, dy) = (x - r.x, y - r.y);
            if z + crate::housewalk::STEP_UP >= r.z && (dx * r.ux + dy * r.uy).abs() <= r.hl && (dy * r.ux - dx * r.uy).abs() <= r.hw {
                return Some(r.z.max(self.footing(x, y)));
            }
        }
        None
    }

    // Is (x, y) on a raft, or within `gap` of one?
    pub fn raft_near(&self, x: f64, y: f64, gap: f64) -> bool {
        self.rafts.iter().any(|r| {
            let (dx, dy) = (x - r.x, y - r.y);
            (dx * r.ux + dy * r.uy).abs() <= r.hl + gap && (dy * r.ux - dx * r.uy).abs() <= r.hw + gap
        })
    }

    // The same for who was in a house that has become a lower one (an edit file's, while somebody plays): through its roof, onto the floor
    // that is there now.
    pub fn floor_under(&self, x: f64, y: f64, z: f64) -> f64 {
        match self.surface_of(x, y, z, false) {
            Some(h) => h,
            None => self.bare_ground(x, y, z),
        }
    }

    // The highest floor, stair, roof or ground not more than a step above z: what a walker at (x, y) stands on.
    pub fn stand(&self, x: f64, y: f64, z: f64) -> f64 {
        match self.house_surface(x, y, z) {
            Some(h) => h,
            None => self.bare_ground(x, y, z),
        }
    }

    // Where the camera looks from, for somebody whose head is at p: off the walls and what stands out of them (HouseWalk::stand_off).
    pub fn stand_off(&self, p: [f64; 3], room: f64) -> [f64; 3] {
        let mut out = p;
        let cx = (p[0] / 1000.0).floor() as i32;
        let cy = (p[1] / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    let open = &self.slots[i].open;
                    for k in 0..open.len() {
                        open[k].stand_off(&mut out, room);
                    }
                }
            }
        }
        self.blocks.stand_off(&mut out, room);
        out
    }

    // How far the camera may go from p towards q (x, y, height) before it comes within `grow` of a wall, floor or ceiling of an open
    // house: a fraction of the way, 1 if nothing is there.
    pub fn house_enter(&self, p: [f64; 3], q: [f64; 3], grow: f64) -> f64 {
        self.house_way(p, q, grow).far(1.0)
    }

    // How far something held out gets from p towards q before furniture, a frame or a door leaf of an open house (House::things_way). The
    // walls are sight_blocked's to say: house_way is the camera's, and that goes through no window.
    pub fn things_way(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        let mut best = 1.0f64;
        let at = |v: f64| (v / 1000.0).floor() as i32;
        for cy in at(p[1] - HOUSE_SPAN)..(at(p[1] + HOUSE_SPAN) + 1) {
            for cx in at(p[0] - HOUSE_SPAN)..(at(p[0] + HOUSE_SPAN) + 1) {
                if let Some(i) = self.get(cx, cy) {
                    best = self.slots[i].open.iter().fold(best, |m, h| h.things_way(p, q).min(m));
                }
            }
        }
        best
    }

    pub fn house_way(&self, p: [f64; 3], q: [f64; 3], grow: f64) -> housewalk::Way {
        let mut way = housewalk::Way::open();
        let cx0 = ((p[0] - HOUSE_SPAN) / 1000.0).floor() as i32;
        let cx1 = ((p[0] + HOUSE_SPAN) / 1000.0).floor() as i32;
        let cy0 = ((p[1] - HOUSE_SPAN) / 1000.0).floor() as i32;
        let cy1 = ((p[1] + HOUSE_SPAN) / 1000.0).floor() as i32;
        for cy in cy0..(cy1 + 1) {
            for cx in cx0..(cx1 + 1) {
                if let Some(i) = self.get(cx, cy) {
                    let open = &self.slots[i].open;
                    for k in 0..open.len() {
                        open[k].enter(p, q, grow, &mut way);
                    }
                }
            }
        }
        if self.blocks.any() {
            let t = self.blocks.view(p, q, grow);
            way.free = way.free.min(t);
            way.tight = way.tight.min(t);
        }
        way
    }

    // The doorway, or the hole in a wall, that (x, y) at about the height z is in or right before, for who fills it with blocks: the middle
    // of a block that stands in it (the nearest of a row, in a wide one), and the way along the wall. Of one whose door is shut, before
    // the door on the side of `who`.
    pub fn opening_near(&self, at: (f64, f64), who: (f64, f64), z: f64) -> Option<(f64, f64, f64, f64)> {
        const BESIDE: f64 = 24.0; // no farther than this beside the hole (one looks past the right shoulder),
        const BEFORE: f64 = 46.0; // or this before the middle of the wall
        const BLOCK: f64 = 40.0;
        let mut best = 1.0e9;
        let mut found = None;
        for idx in 0..self.open_slots.len() {
            let i = self.open_slots[idx];
            for h in self.slots[i].open.iter() {
                if (h.cx - at.0).abs() > h.reach + BEFORE || (h.cy - at.1).abs() > h.reach + BEFORE {
                    continue;
                }
                let (a, f) = housewalk::to_local(&h.spec, at.0, at.1);
                let (wa, wf) = housewalk::to_local(&h.spec, who.0, who.1);
                for n in 0..(h.cuts.len() + h.holes.len()) {
                    let c = if n < h.cuts.len() { h.cuts[n] } else { h.holes[n - h.cuts.len()] };
                    if (n < h.cuts.len() && !c.door) || (c.z0 - z).abs() > 26.0 {
                        continue;
                    }
                    let (u, v, wv) = if c.along_i { (a, f, wf) } else { (f, a, wa) };
                    let mid = (c.lo + c.hi) * 0.5;
                    let half = (c.hi - c.lo) * 0.5;
                    let across = (c.t0 + c.t1) * 0.5;
                    if (u - mid).abs() > half + BESIDE || (v - across).abs() > BEFORE || (u - mid).abs() + (v - across).abs() >= best {
                        continue;
                    }
                    best = (u - mid).abs() + (v - across).abs();
                    let shut = h.doors.iter().any(|d| d.cut == n && !d.open && d.hp > 0.0);
                    let row = (half * 2.0 / BLOCK).round().max(1.0);
                    let first = mid - (row - 1.0) * BLOCK * 0.5;
                    let first = first + ((u - first) / BLOCK).round().max(0.0).min(row - 1.0) * BLOCK;
                    let line = if shut { across + (if wv > across { 1.0 } else { -1.0 }) * ((c.t1 - c.t0) * 0.5 + BLOCK * 0.5 + 1.0) } else { across };
                    let p = if c.along_i { housewalk::to_world(&h.spec, first, line) } else { housewalk::to_world(&h.spec, line, first) };
                    found = Some((p.0, p.1, -h.spec.fy, h.spec.fx));
                }
            }
        }
        found
    }

    // The open house whose walls are within `far` of (x, y): the middle of its lot, and the way along its front.
    pub fn house_beside(&self, x: f64, y: f64, far: f64) -> Option<(f64, f64, f64, f64)> {
        let mut best = 1.0e9;
        let mut found = None;
        for idx in 0..self.open_slots.len() {
            let i = self.open_slots[idx];
            for h in self.slots[i].open.iter() {
                let d = ((h.cx - x) * (h.cx - x) + (h.cy - y) * (h.cy - y)).sqrt() - h.reach;
                if d < far && d < best {
                    best = d;
                    found = Some((h.spec.lcx, h.spec.lcy, -h.spec.fy, h.spec.fx));
                }
            }
        }
        found
    }

    // How many of the open houses have their middle within `far` of (x, y).
    pub fn houses_within(&self, x: f64, y: f64, far: f64) -> usize {
        let mut n = 0;
        for idx in 0..self.open_slots.len() {
            for h in self.slots[self.open_slots[idx]].open.iter() {
                if (h.cx - x) * (h.cx - x) + (h.cy - y) * (h.cy - y) < far * far {
                    n += 1;
                }
            }
        }
        n
    }

    // The same for the outer doorways alone, which shut behind a figure well inside (HouseWalk::enter_doors).
    pub fn house_door(&self, p: [f64; 3], q: [f64; 3]) -> f64 {
        let mut best = 1.0f64;
        let cx = (p[0] / 1000.0).floor() as i32;
        let cy = (p[1] / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    let open = &self.slots[i].open;
                    for k in 0..open.len() {
                        best = best.min(open[k].enter_doors(p, q));
                    }
                }
            }
        }
        best
    }

    // Is (x, y, z) indoors in an open house?
    pub fn indoors(&self, x: f64, y: f64, z: f64) -> bool {
        if self.blocks.indoors(x, y, z) {
            return true; // (a room the player built: storeys.rs)
        }
        if !self.houses {
            return false;
        }
        let cx = (x / 1000.0).floor() as i32;
        let cy = (y / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    let open = &self.slots[i].open;
                    for k in 0..open.len() {
                        if open[k].indoors(x, y, z) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    // Is (x, y) (feet at z) inside the footprint of a house that may be opened but is not yet? (Only after the camera has left a figure standing
    // indoors and come back: it waits for its walls.)
    pub fn shut_in(&self, x: f64, y: f64, z: f64) -> bool {
        if !self.houses || !self.collide {
            return false;
        }
        let cx = (x / 1000.0).floor() as i32;
        let cy = (y / 1000.0).floor() as i32;
        for dy in -1..2 {
            for dx in -1..2 {
                if let Some(i) = self.get(cx + dx, cy + dy) {
                    let c = &self.slots[i];
                    for k in 0..c.lots.len() {
                        let s = &c.lots[k];
                        if s.civic == worldgen::civic::BUNKER && !self.under(x, y, z) {
                            continue; // on the hill over it
                        }
                        let (a, f) = housewalk::to_local(s, x, y);
                        let m = if z > s.base + STOREY { crate::sites::over(s) } else { 0.0 };
                        if !c.inner && (a - s.shift).abs() < s.w * 0.5 + m && f > s.front_b - s.d - m && f < s.front_b + m {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    // The streaming frontier: how far from the camera chunk (in chunks) the nearest chunk inside the view that is not built is (about
    // 1.41 * (radius + 1) when nothing is missing: the view is a square), and how many chunks are built in the far variant that are
    // within the detail radius (waiting for their upgrade: they are drawn, only plainer than they will be).
    pub fn frontier(&self, ccx: i32, ccy: i32) -> (f64, u32) {
        let rad = self.radius;
        let mut best = 2 * (rad + 1) * (rad + 1);
        let mut plain = 0u32;
        for dy in -rad..(rad + 1) {
            for dx in -rad..(rad + 1) {
                let d = dx * dx + dy * dy;
                match self.get(ccx + dx, ccy + dy) {
                    None => {
                        if d < best {
                            best = d;
                        }
                    }
                    Some(i) => {
                        if !self.slots[i].detail && self.want_detail(d, Some(false)) {
                            plain += 1;
                        }
                    }
                }
            }
        }
        ((best as f64).sqrt(), plain)
    }

    // The camera's chunk as the only eye.
    fn set_eye(&mut self, ccx: i32, ccy: i32) {
        self.eyes.clear();
        self.eyes.push([ccx, ccy]);
    }

    // Builds the next chunk that next_job names. False if there is nothing to build.
    pub fn build_next(&mut self, ccx: i32, ccy: i32) -> bool {
        self.set_eye(ccx, ccy);
        match self.next_job(ccx, ccy) {
            Some((cx, cy, detail)) => {
                self.build_at(cx, cy, detail);
                true
            }
            None => false,
        }
    }

    // Makes sure the (2 * near + 1)^2 chunks around (ccx, ccy) exist and none of them is stale (whatever it costs: a figure or a car
    // here stands on them, and some callers never ask for more), then builds up to `budget` more, nearest first, inside the loaded
    // square. Returns how many were built.
    pub fn stream(&mut self, ccx: i32, ccy: i32, near: i32, budget: i32) -> i32 {
        self.set_eye(ccx, ccy);
        let mut built = 0;
        for dy in -near..(near + 1) {
            for dx in -near..(near + 1) {
                let d = match self.get(ccx + dx, ccy + dy) {
                    None => self.want_detail(dx * dx + dy * dy, None),
                    Some(i) => {
                        if !self.slots[i].stale {
                            continue;
                        }
                        self.slots[i].detail
                    }
                };
                self.build_at(ccx + dx, ccy + dy, d);
                built += 1;
            }
        }
        let mut n = 0;
        while n < budget {
            if !self.build_next(ccx, ccy) {
                break;
            }
            n += 1;
            built += 1;
        }
        built
    }

    // Height of the terrain mesh at a point, 0 where its chunk is not loaded.
    pub fn surface(&self, gx: f64, gy: f64) -> f64 {
        let cx = (gx / 1000.0).floor() as i32;
        let cy = (gy / 1000.0).floor() as i32;
        match self.get(cx, cy) {
            Some(i) => surf(&self.slots[i].hn, gx - (cx as f64) * 1000.0, gy - (cy as f64) * 1000.0),
            None => 0.0,
        }
    }

    // The height of the water's surface at a point: that of the lake or river there, WATER_Y everywhere else. Where it is above `surface` there is
    // water. (On land beside a lake or river it passes just under the ground.)
    pub fn water(&self, gx: f64, gy: f64) -> f64 {
        if !self.rivers {
            return WATER_Y;
        }
        let cx = (gx / 1000.0).floor() as i32;
        let cy = (gy / 1000.0).floor() as i32;
        match self.get(cx, cy) {
            Some(i) => {
                let c = &self.slots[i];
                let (lx, ly) = (gx - (cx as f64) * 1000.0, gy - (cy as f64) * 1000.0);
                match crate::falls::level(&c.falls, lx, ly) {
                    Some(l) => l,
                    None => surf(&c.wn, lx, ly),
                }
            }
            None => WATER_Y,
        }
    }

    // How deep the still water is over what one stands on at a point, game units; 0 or less: dry. (Under a bridge the deck counts.)
    pub fn water_over(&self, gx: f64, gy: f64) -> f64 {
        self.water(gx, gy) - self.footing(gx, gy)
    }

    // How much of the sea's swell reaches a point of the water (waves.rs): 1 on the sea, little on a lake or river.
    pub fn openness(&self, gx: f64, gy: f64) -> f64 {
        if self.seed.island > 0 && worldgen::island::sea_depth(&self.seed, gx, gy) > 0.0 {
            1.0
        } else {
            crate::waves::LAKE
        }
    }

    // River current velocity at (gx, gy), game units per second; (0, 0) when still or flow is off.
    pub fn flow(&self, gx: f64, gy: f64) -> (f64, f64) {
        if !self.seed.flow || !self.rivers {
            return (0.0, 0.0);
        }
        match self.cache.network(&self.seed) {
            Some(net) => {
                let f = net.flow_at(gx, gy);
                (f.x, f.y)
            }
            None => (0.0, 0.0),
        }
    }

    // Height of what is drawn to stand on: the terrain mesh, or the road surface where there is one.
    pub fn footing(&self, gx: f64, gy: f64) -> f64 {
        let (base, lift) = self.base(gx, gy);
        base + lift
    }

    // The same in two parts: the terrain mesh (at a road on a bridge the mesh it is laid on), and how far a road surface stands above it. The rubble of a
    // house is ground too.
    pub fn base(&self, gx: f64, gy: f64) -> (f64, f64) {
        let (base, lift) = self.bare_base(gx, gy);
        if self.ruins.any() {
            if let Some(z) = self.ruins.top(gx, gy) {
                if z > base + lift {
                    return (z, 0.0);
                }
            }
        }
        (base, lift)
    }

    fn bare_base(&self, gx: f64, gy: f64) -> (f64, f64) {
        let cx = (gx / 1000.0).floor() as i32;
        let cy = (gy / 1000.0).floor() as i32;
        match self.get(cx, cy) {
            Some(i) => {
                let c = &self.slots[i];
                let (lx, ly) = (gx - (cx as f64) * 1000.0, gy - (cy as f64) * 1000.0);
                if c.ways.len() > 0 {
                    // the park's stairs are laid without the mesh
                    if let Some(z) = crate::statuepark_stairs::level(&c.ways, gx, gy) {
                        return (z, 0.0);
                    }
                }
                let (base, lift) = base_of(&c.hn, &c.rn, &c.lift, lx, ly);
                if c.falls.len() > 0 {
                    // a fall's ledge is rock like the ground: exactly, for the bed under it is too steep for the cells of `lift`
                    if let Some(z) = crate::falls::top(&c.falls, lx, ly) {
                        return (z.max(surf(&c.hn, lx, ly)), 0.0);
                    }
                }
                (base, lift)
            }
            None => (0.0, 0.0),
        }
    }
}

// World::base in a chunk, at (lx, ly) of it.
pub fn base_of(hn: &[f32; 121], rn: &[f32; 121], lift: &Vec<u8>, lx: f64, ly: f64) -> (f64, f64) {
    if lift.len() == LIFT_N * LIFT_N {
        let n = LIFT_N as f64;
        let xi = ((lx * n / 1000.0) as usize).min(LIFT_N - 1);
        let yi = ((ly * n / 1000.0) as usize).min(LIFT_N - 1);
        let l = lift[yi * LIFT_N + xi];
        if l > 0 {
            return (surf(rn, lx, ly), l as f64);
        }
    }
    (surf(hn, lx, ly), 0.0)
}
