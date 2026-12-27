// The fine height map of the mountains just beyond the chunks (worldlib::fardetail) on the GPU: kept round the camera, made anew some texels
// a frame and swapped in whole, as FarView does with the far maps (main.rs), which owns this and hands its texture to the far pass.

use fangvk::gpu::Gpu;
use worldgen::hash::Seed;
use worldlib::fardetail::{self, DetailBaker};
use worldlib::farmap;

use crate::{fail, micros};
use std::time::Instant;

const BUDGET: usize = 2500; // texels made a frame (about 1 ms)
const TRIGGER: f64 = 0.0625; // of the width: a new map is begun this far from the middle of the one in use
const SYNC: f64 = 0.15625; // and made at once here
const ROWS: usize = 256; // sent a frame
const FADE_NEAR: f32 = 400.0; // renderer units from the eye: all of the correction; the chunk view's corner if that is farther
const FADE_FAR: f32 = 870.0; // none: 0.5 - SYNC of the width, less a little

pub struct Ridges {
    baker: DetailBaker,
    pub texture: usize,
    spare: usize,
    kind: u32,
    rows: usize, // sent of the finished map in baker.back
    sending: bool,
    bytes: Vec<u8>,
    last: (f64, f64),
    speed: f64, // of the camera, game units a frame, smoothed
    pub on: bool,
    bakes: u32,
    whole: u32,
    steps: u64,
    us: u64,
    worst_us: u64,
}

impl Ridges {
    pub fn new(gpu: &mut Gpu, format: u32, kind: u32) -> Ridges {
        let mut made = [0usize; 2];
        for k in 0..2 {
            made[k] = match gpu.texture_create(fardetail::N as i32, fardetail::N as i32, format) {
                Ok(t) => t,
                Err(e) => fail("texture_create", e),
            };
        }
        Ridges { baker: DetailBaker::new(), texture: made[0], spare: made[1], kind: kind, rows: 0, sending: false, bytes: Vec::new(), last: (0.0, 0.0), speed: 0.0, on: false, bakes: 0, whole: 0, steps: 0, us: 0, worst_us: 0 }
    }

    // Between frames, before draw_far. True when `texture` is another one than before (the caller binds it).
    pub fn update(&mut self, gpu: &mut Gpu, seed: &Seed, x: f64, y: f64) -> bool {
        self.on = seed.relief;
        if !self.on {
            return false;
        }
        let moved = (x - self.last.0).abs().max((y - self.last.1).abs());
        self.last = (x, y);
        let width = fardetail::extent();
        if !self.baker.covers(seed, x, y, width * if crate::offline::on() { TRIGGER } else { SYNC }) {
            self.baker.bake_now(seed, x, y);
            fardetail::pack_rows(&self.baker.front, self.kind, 0, fardetail::N, &mut self.bytes);
            if let Err(e) = gpu.texture_upload(self.texture, &self.bytes) {
                fail("texture_upload", e);
            }
            self.sending = false;
            self.whole += 1;
            self.speed = 0.0; // a jump is not a speed
            return false;
        }
        self.speed += (moved - self.speed) * 0.125;
        let t = Instant::now();
        let mut swapped = false;
        if self.sending {
            let end = (self.rows + ROWS).min(fardetail::N);
            fardetail::pack_rows(&self.baker.back, self.kind, self.rows, end, &mut self.bytes);
            if let Err(e) = gpu.texture_upload_rows(self.spare, self.rows as i32, &self.bytes) {
                fail("texture_upload_rows", e);
            }
            self.rows = end;
            if end >= fardetail::N {
                self.baker.swap();
                std::mem::swap(&mut self.texture, &mut self.spare);
                self.sending = false;
                self.bakes += 1;
                swapped = true;
            }
        } else {
            if !self.baker.active {
                if self.baker.covers(seed, x, y, width * TRIGGER) {
                    return false;
                }
                self.baker.start(seed, x, y);
            }
            // enough a frame to be in time at this speed, with a third to spare
            let room = (width * SYNC - self.baker.front.off_centre(x, y)) * 0.67;
            let frames = if self.speed > 0.0 { (room / self.speed).max(1.0) } else { 1.0e9 };
            let budget = BUDGET.max(((self.baker.left() as f64) / frames) as usize);
            if self.baker.step(budget) {
                self.sending = true;
                self.rows = 0;
            }
        }
        let us = micros(t);
        self.steps += 1;
        self.us += us;
        self.worst_us = self.worst_us.max(us);
        swapped
    }

    // The highest it lifts the ground, renderer units.
    pub fn lift(&self) -> f32 {
        if self.on { (self.baker.front.top * 0.01) as f32 } else { 0.0 }
    }

    // v[30] and v[31] of far.frag: the map's corner from (ox, oy), the corner of the far maps, its width (0: off) and texel; then from where to where
    // it fades, for a chunk view of `reach` units, and what stands for no difference. Renderer units.
    pub fn block(&self, ox: f64, oy: f64, reach: f32) -> [f32; 8] {
        let f = &self.baker.front;
        let t = fardetail::TEXEL;
        let near = FADE_NEAR.max(reach * 1.45).min(FADE_FAR - 100.0);
        [
            (((f.ix as f64) * t - ox) * 0.01) as f32,
            (((f.iy as f64) * t - oy) * 0.01) as f32,
            if self.on { (fardetail::extent() * 0.01) as f32 } else { 0.0 },
            (t * 0.01) as f32,
            near,
            FADE_FAR,
            (fardetail::ZERO * farmap::HSPAN / 65535.0 * 0.01) as f32,
            0.0,
        ]
    }

    pub fn report(&self) {
        eprintln!("worldvk: the mountains' fine map: {} background bakes, {} at once; {} us a frame of work on average, the worst {} us", self.bakes, self.whole, self.us / self.steps.max(1), self.worst_us);
    }
}
