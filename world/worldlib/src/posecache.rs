// posecache - which region of a renderer's pose buffer holds which posed mesh of the dressed dead (onslaught.rs's buckets). There are
// thousands of buckets (figure, level of detail, pose), far too many for a region each: the shared ones share a cache, the least recently
// drawn replaced; the ragdolls and the near ones with bones of their own have a region each. Bookkeeping only: no GPU in it.
//
// The regions: SLOTS of the slots', then `near` of the near meshes' size, then `far` of the far ones'. A slot's may hold either, so those are
// of the near size. A region drawn from in a frame is not replaced in that frame.
//
// Skinning is what a crowd costs, so a frame skins only so many new poses (BUDGET). A bucket that gets none is drawn from the region of the
// same figure in a pose a step or three away; a near one failing that from its figure's far mesh; and only where a class is full, from
// whatever there is. The order in which they are served turns from frame to frame, so that nobody waits long.

use crate::onslaught::{Onslaught, LODS, SLOTS};

pub const NEAR_REGIONS: usize = 96; // of the shared near poses
pub const FAR_REGIONS: usize = 768; // and of the far ones
const BUDGET: [usize; LODS] = [8, 16]; // new shared poses a frame, near and far; up to HARD times as many where nothing else is close
const HARD: usize = 3;
const STEPS: usize = 3; // so many poses off is close: a tenth of a stride
const NONE: usize = 0xFFFFFFFF;

pub struct PoseCache {
    near: usize,
    far: usize,
    region_of: Vec<usize>, // of each shared bucket, NONE if it has none
    held: Vec<usize>,      // of each region: the bucket it holds, NONE at first,
    used: Vec<u32>,        // the frame it was last drawn from, 0 never,
    stamp: Vec<u32>,       // and the bucket_stamp of what it holds (only a slot's ever changes)
    frame: u32,
    full: [bool; LODS],   // this frame: nothing of the class is left to replace
    served: Vec<bool>,     // this frame, of each mesh: a region of it is drawn from
    misses: Vec<usize>,
    spent: [usize; LODS],  // this frame: new poses of the class
    pub skins: Vec<(usize, usize)>, // this frame: (region, bucket) to skin and write, before any is drawn
    pub draws: Vec<(usize, usize)>, // this frame: (bucket, region) for every bucket that has instances
}

impl PoseCache {
    // For `buckets` of them (Onslaught::buckets with the richer look), with so many regions for the shared poses.
    pub fn new(buckets: usize, near: usize, far: usize) -> PoseCache {
        let regions = SLOTS + near + far;
        PoseCache {
            near: near,
            far: far,
            region_of: vec![NONE; buckets],
            held: vec![NONE; regions],
            used: vec![0; regions],
            stamp: vec![0; regions],
            frame: 0,
            full: [false; LODS],
            served: Vec::new(),
            misses: Vec::new(),
            spent: [0; LODS],
            skins: Vec::new(),
            draws: Vec::new(),
        }
    }

    // The regions for Gpu::horde_reserve_classes, as (how many, vertices each), of the vertices of the largest mesh near and far.
    pub fn classes(&self, near_verts: usize, far_verts: usize) -> [(usize, usize); 2] {
        [(SLOTS + self.near, near_verts), (self.far, far_verts)]
    }

    // This frame's `skins` and `draws` from the draw list of `on`. Once a frame of the renderer's.
    pub fn plan(&mut self, on: &Onslaught) {
        self.frame = self.frame.wrapping_add(1);
        self.full = [false; LODS];
        self.spent = [0; LODS];
        self.served.clear();
        self.misses.clear();
        self.skins.clear();
        self.draws.clear();
        let shared = on.shared_buckets();
        for b in 0..on.buckets() {
            let (a, e) = on.bucket_range(b);
            if a == e {
                continue;
            }
            if b >= shared {
                let r = b - shared;
                let stamp = on.bucket_stamp(b);
                if stamp == 0 {
                    continue; // it has no bones yet
                }
                if self.held[r] != b || self.stamp[r] != stamp {
                    self.held[r] = b;
                    self.stamp[r] = stamp;
                    self.skins.push((r, b));
                }
                self.draws.push((b, r));
            } else if self.region_of[b] != NONE {
                let r = self.region_of[b];
                self.used[r] = self.frame;
                self.serve(on.bucket_mesh(b));
                self.draws.push((b, r));
            } else {
                self.misses.push(b);
            }
        }
        // those that have none: first one for each mesh that is not drawn yet, then the rest
        let n = self.misses.len();
        let first = if n > 0 { (self.frame as usize).wrapping_mul(31) % n } else { 0 };
        for pass in 0..2 {
            for i in 0..n {
                let k = (first + i) % n;
                let b = self.misses[k];
                if b == NONE {
                    continue;
                }
                let mesh = on.bucket_mesh(b);
                if pass == 0 && mesh < self.served.len() && self.served[mesh] {
                    continue;
                }
                self.misses[k] = NONE;
                let mut r = self.settle(on, b);
                if r == NONE {
                    r = self.stand_in(on, b);
                }
                if r != NONE {
                    self.used[r] = self.frame;
                    self.serve(mesh);
                    self.draws.push((b, r));
                }
            }
        }
    }

    // A region of its own for shared bucket `b` while the frame's budget lasts, else one that shows nearly the same; NONE if there is neither.
    fn settle(&mut self, on: &Onslaught, b: usize) -> usize {
        let lod = on.bucket_lod(b);
        if self.region_of[b] != NONE {
            return self.region_of[b];
        }
        if self.spent[lod] < BUDGET[lod] && self.take(b, lod) {
            return self.region_of[b];
        }
        let mut r = self.neighbour(on, b, STEPS);
        if r == NONE && lod == 0 {
            // the same figure and pose as the far mesh
            r = self.settle(on, b + on.poses());
        }
        if r == NONE && self.spent[lod] < BUDGET[lod] * HARD && self.take(b, lod) {
            r = self.region_of[b];
        }
        if r == NONE {
            r = self.neighbour(on, b, on.poses());
        }
        r
    }

    // The region of the same mesh in the pose nearest to that of bucket `b`, at most `steps` away.
    fn neighbour(&self, on: &Onslaught, b: usize, steps: usize) -> usize {
        let poses = on.poses();
        let pose = on.bucket_pose(b);
        for d in 1..(steps + 1) {
            if d <= pose && self.region_of[b - d] != NONE {
                return self.region_of[b - d];
            }
            if pose + d < poses && self.region_of[b + d] != NONE {
                return self.region_of[b + d];
            }
        }
        NONE
    }

    // What was to be written to region `r` could not be: it holds nothing.
    pub fn lost(&mut self, r: usize) {
        let b = self.held[r];
        if b != NONE && r >= SLOTS {
            self.region_of[b] = NONE;
        }
        self.held[r] = NONE;
        self.stamp[r] = 0;
        self.used[r] = 0;
    }

    fn serve(&mut self, mesh: usize) {
        while self.served.len() <= mesh {
            self.served.push(false);
        }
        self.served[mesh] = true;
    }

    // The regions of a class, first and one past the last.
    fn class(&self, lod: usize) -> (usize, usize) {
        if lod == 0 {
            (SLOTS, SLOTS + self.near)
        } else {
            (SLOTS + self.near, SLOTS + self.near + self.far)
        }
    }

    // Gives shared bucket `b` the region of its class that was drawn from longest ago, if one has not been this frame.
    fn take(&mut self, b: usize, lod: usize) -> bool {
        if self.full[lod] {
            return false;
        }
        let (from, to) = self.class(lod);
        let mut best = NONE;
        for r in from..to {
            if self.used[r] != self.frame && (best == NONE || self.used[r] < self.used[best]) {
                best = r;
                if self.used[r] == 0 {
                    break;
                }
            }
        }
        if best == NONE {
            self.full[lod] = true;
            return false;
        }
        if self.held[best] != NONE {
            self.region_of[self.held[best]] = NONE;
        }
        self.held[best] = b;
        self.stamp[best] = 1;
        self.used[best] = self.frame;
        self.region_of[b] = best;
        self.skins.push((best, b));
        self.spent[lod] += 1;
        true
    }

    // Of a class, the region drawn from this frame whose pose number is nearest to that of bucket `b`; of mesh `mesh` only, unless NONE.
    fn nearest(&self, on: &Onslaught, b: usize, lod: usize, mesh: usize) -> usize {
        let (from, to) = self.class(lod);
        let pose = on.bucket_pose(b) as i32;
        let mut best = NONE;
        let mut off = 0;
        for r in from..to {
            if self.used[r] != self.frame || (mesh != NONE && on.bucket_mesh(self.held[r]) != mesh) {
                continue;
            }
            let d = (on.bucket_pose(self.held[r]) as i32 - pose).abs();
            if best == NONE || d < off {
                best = r;
                off = d;
            }
        }
        best
    }

    // A region for a bucket whose class is full and holds nothing of its figure: that at the other level, else whatever is nearest.
    fn stand_in(&mut self, on: &Onslaught, b: usize) -> usize {
        let mesh = on.bucket_mesh(b);
        let lod = mesh % LODS;
        let other = 1 - lod;
        let mut r = self.nearest(on, b, other, mesh - lod + other);
        if r == NONE {
            r = self.nearest(on, b, lod, NONE);
        }
        if r == NONE {
            r = self.nearest(on, b, other, NONE);
        }
        r
    }
}
