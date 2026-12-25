// manyeyes - the other way World keeps its chunks, for several eyes (World::for_many; a server's players). The ring of world.rs is made
// for one camera: two eyes a ring apart take each other's slots. Here a chunk is found by its place through buckets with chains over
// `World::slots`, a chunk has its slot for as long as it lives, and `slots` grows when none is free. Rules that measure from the camera
// measure from the nearest eye. A chunk farther than radius + 2 from every eye is let go by stream_many. Doors stay in `World::doors`.

use crate::chunk::Chunk;
use crate::world::{World, INNER_R, R_LIMIT, R_MIN};

const NONE: usize = usize::MAX;
const BUCKETS: usize = 256; // to begin with; doubled when there are more chunks than buckets
const LET_GO: i32 = 2; // a chunk is kept to this far beyond the radius of the nearest eye

pub(crate) struct Places {
    heads: Vec<usize>, // per bucket the first slot in it, NONE
    next: Vec<usize>,  // per slot the next in its bucket
    free: Vec<usize>,  // the slots without a chunk
}

impl Places {
    pub(crate) fn new() -> Places {
        Places { heads: vec![NONE; BUCKETS], next: Vec::new(), free: Vec::new() }
    }

    fn bucket(&self, cx: i32, cy: i32) -> usize {
        let h = (cx as u32).wrapping_mul(0x9e37_79b1) ^ (cy as u32).wrapping_mul(0x85eb_ca77);
        (((h >> 16) ^ h) as usize) % self.heads.len()
    }

    pub(crate) fn find(&self, slots: &Vec<Chunk>, cx: i32, cy: i32) -> Option<usize> {
        let mut i = self.heads[self.bucket(cx, cy)];
        while i != NONE {
            if slots[i].cx == cx && slots[i].cy == cy {
                return Some(i);
            }
            i = self.next[i];
        }
        None
    }

    // A slot for a chunk that is not here: a free one, or a new one.
    pub(crate) fn take(&mut self, slots: &mut Vec<Chunk>) -> usize {
        match self.free.pop() {
            Some(i) => i,
            None => {
                slots.push(Chunk::empty());
                self.next.push(NONE);
                slots.len() - 1
            }
        }
    }

    fn chain(&mut self, slots: &Vec<Chunk>, i: usize) {
        let b = self.bucket(slots[i].cx, slots[i].cy);
        self.next[i] = self.heads[b];
        self.heads[b] = i;
    }

    // Slot i, taken, now holds its chunk.
    pub(crate) fn add(&mut self, slots: &Vec<Chunk>, i: usize) {
        if slots.len() - self.free.len() > self.heads.len() {
            let n = 2 * self.heads.len();
            self.heads = vec![NONE; n];
            for k in 0..slots.len() {
                if slots[k].live {
                    self.chain(slots, k);
                }
            }
        } else {
            self.chain(slots, i);
        }
    }

    // Before the chunk in slot i goes.
    pub(crate) fn remove(&mut self, slots: &Vec<Chunk>, i: usize) {
        let b = self.bucket(slots[i].cx, slots[i].cy);
        if self.heads[b] == i {
            self.heads[b] = self.next[i];
        } else {
            let mut k = self.heads[b];
            while k != NONE {
                if self.next[k] == i {
                    self.next[k] = self.next[i];
                    break;
                }
                k = self.next[k];
            }
        }
        self.next[i] = NONE;
        self.free.push(i);
    }

    // Does the index say of every slot what the slot says? (For the check.)
    fn agrees(&self, slots: &Vec<Chunk>, live: u32) -> bool {
        if self.next.len() != slots.len() {
            return false;
        }
        let mut alive = 0usize;
        for i in 0..slots.len() {
            if slots[i].live {
                alive += 1;
                if self.find(slots, slots[i].cx, slots[i].cy) != Some(i) {
                    return false;
                }
            }
        }
        let mut chained = 0usize;
        for b in 0..self.heads.len() {
            let mut i = self.heads[b];
            while i != NONE {
                if i >= slots.len() || !slots[i].live || self.bucket(slots[i].cx, slots[i].cy) != b || chained >= slots.len() {
                    return false;
                }
                chained += 1;
                i = self.next[i];
            }
        }
        let mut seen = vec![false; slots.len()];
        for k in 0..self.free.len() {
            let i = self.free[k];
            if i >= slots.len() || slots[i].live || seen[i] {
                return false;
            }
            seen[i] = true;
        }
        alive == live as usize && chained == alive && self.free.len() + alive == slots.len()
    }
}

impl World {
    // A world for several eyes, each with `radius` chunks of view. It keeps them as they are set (set_eyes) and streamed (stream_many,
    // prefetch_house_many). `pictures` off drops from every chunk built from then on what only drawing needs.
    pub fn for_many(names: &str, radius: i32) -> World {
        let mut world = World::with_max(names, R_MIN);
        world.many = true;
        world.slots.clear();
        world.eyes.clear();
        world.radius = radius.max(R_MIN).min(R_LIMIT);
        world.rmax = R_LIMIT;
        world.cache = world.fresh_cache();
        world
    }

    // Is the index in step with the slots? True of a world for one eye, which has none.
    pub fn places_agree(&self) -> bool {
        !self.many || self.places.agrees(&self.slots, self.live)
    }

    // The eyes, as chunks: the same one twice counts once. They are kept sorted, so that nothing depends on the order they come in.
    pub fn set_eyes(&mut self, eyes: &[[i32; 2]]) {
        self.eyes.clear();
        for n in 0..eyes.len() {
            let e = eyes[n];
            let mut at = 0;
            while at < self.eyes.len() && (self.eyes[at][1] < e[1] || (self.eyes[at][1] == e[1] && self.eyes[at][0] < e[0])) {
                at += 1;
            }
            if at == self.eyes.len() || self.eyes[at] != e {
                self.eyes.insert(at, e);
            }
        }
    }

    // The squared distance in chunks from (cx, cy) to the nearest eye.
    pub(crate) fn eye_d2(&self, cx: i32, cy: i32) -> i32 {
        let mut best = 1 << 28;
        for k in 0..self.eyes.len() {
            let dx = cx - self.eyes[k][0];
            let dy = cy - self.eyes[k][1];
            // (farther than this is as good as never, and the squares stay small)
            if dx.abs() < 10000 && dy.abs() < 10000 {
                best = best.min(dx * dx + dy * dy);
            }
        }
        best
    }

    // Is (cx, cy) within the square of `rad` chunks round an eye?
    pub(crate) fn seen_within(&self, cx: i32, cy: i32, rad: i32) -> bool {
        for k in 0..self.eyes.len() {
            if (cx - self.eyes[k][0]).abs() <= rad && (cy - self.eyes[k][1]).abs() <= rad {
                return true;
            }
        }
        false
    }

    // Lets go of the chunks far from every eye. Makes sure the (2 * near + 1)^2 chunks round each eye exist and none of them is stale,
    // whatever it costs, then builds up to `budget` more, nearest to any eye first. Returns how many were built.
    pub fn stream_many(&mut self, near: i32, budget: i32) -> i32 {
        let far = self.radius.max(near) + LET_GO;
        for i in 0..self.slots.len() {
            if self.slots[i].live && !self.seen_within(self.slots[i].cx, self.slots[i].cy, far) {
                self.empty_slot(i);
            }
        }
        let mut built = 0;
        for k in 0..self.eyes.len() {
            let e = self.eyes[k];
            for dy in -near..(near + 1) {
                for dx in -near..(near + 1) {
                    let (cx, cy) = (e[0] + dx, e[1] + dy);
                    let d = match self.get(cx, cy) {
                        None => self.want_detail(self.eye_d2(cx, cy), None),
                        Some(i) => {
                            if !self.slots[i].stale {
                                continue;
                            }
                            self.slots[i].detail
                        }
                    };
                    self.build_at(cx, cy, d);
                    built += 1;
                }
            }
        }
        let mut n = 0;
        while n < budget {
            // (priority, then row, then column: nothing of the slots)
            let mut best: Option<(i32, i32, i32, bool)> = None;
            for k in 0..self.eyes.len() {
                if let Some(j) = self.job_in(self.eyes[k][0], self.eyes[k][1]) {
                    let first = match best {
                        Some(b) => j.0 < b.0 || (j.0 == b.0 && (j.2 < b.2 || (j.2 == b.2 && j.1 < b.1))),
                        None => true,
                    };
                    if first {
                        best = Some(j);
                    }
                }
            }
            match best {
                Some((_, cx, cy, detail)) => self.build_at(cx, cy, detail),
                None => break,
            }
            n += 1;
            built += 1;
        }
        if self.fleet.on {
            // (who waits for `settled` gets the vehicles without asking `settle`)
            for k in 0..self.eyes.len() {
                let e = self.eyes[k];
                for dy in -1..2 {
                    for dx in -1..2 {
                        self.fleet_dress(e[0] + dx, e[1] + dy);
                    }
                }
            }
        }
        built
    }

    // prefetch_house for all eyes: `steps` steps (fewer when nothing is left to do), each for the wanting house nearest to any eye.
    // Returns how many there were to do.
    pub fn prefetch_house_many(&mut self, steps: i32) -> i32 {
        if !self.houses {
            return 0;
        }
        self.forget_plans();
        for step in 0..steps {
            let mut best = (INNER_R * INNER_R + 1, 0, 0);
            let mut slot = 0;
            let mut lot = 0;
            for k in 0..self.eyes.len() {
                let e = self.eyes[k];
                for dy in -INNER_R..(INNER_R + 1) {
                    for dx in -INNER_R..(INNER_R + 1) {
                        let at = (dx * dx + dy * dy, e[1] + dy, e[0] + dx);
                        if at.0 > best.0 || (at.0 == best.0 && (at.1 > best.1 || (at.1 == best.1 && at.2 >= best.2))) {
                            continue;
                        }
                        if let Some(i) = self.get(at.2, at.1) {
                            if let Some(n) = self.wanting(i) {
                                best = at;
                                slot = i;
                                lot = n;
                            }
                        }
                    }
                }
            }
            if best.0 > INNER_R * INNER_R {
                return step;
            }
            self.house_step(slot, lot);
        }
        steps
    }
}
