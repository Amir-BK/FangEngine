// figures - the dressed figures of the richer look (worldlib's people.rs) on the GPU: the player, skinned every frame like the clay
// figure it stands in for, and the crowd, instanced with the look bytes of each zombie (fangvk's people_draw, shaders/people.vert). The
// crowd is many figures, so which posed mesh lies in which region of the buffer is a cache's to say (worldlib's posecache.rs).

use std::time::Instant;

use fang::math::{Mat4, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_skinned, push_soft, push_soft_displaced, HordeInstance, Vertex};
use worldlib::character::Character;
use worldlib::onslaught::Onslaught;
use worldlib::posecache::{PoseCache, FAR_REGIONS, NEAR_REGIONS};

// A mouth that breathes out in this frame (breathdraw.rs).
pub struct Mouth {
    pub at: Vec3,    // the renderer's units, as all here
    pub out: Vec3,   // the way it breathes
    pub goes: Vec3,  // and how fast it goes along itself, units a second
    pub hard: f32,   // how much leaves it now, 0 to 1
    pub fast: f32,   // 0 rested .. 1 out of breath
}

const MOUTHS: usize = 64; // a frame

pub struct Figures {
    pub mouths: Vec<Mouth>, // of the figures drawn in this frame
    posed: Vec<Vertex>,
    verts: Vec<Vertex>,
    mats: Vec<Mat4>,
    bones: Vec<Mat4>,
    batch: Vec<HordeInstance>,
    cache: Option<PoseCache>, // of the crowd's pose regions, once they are reserved
}

impl Figures {
    pub fn new() -> Figures {
        Figures { mouths: Vec::new(), posed: Vec::new(), verts: Vec::new(), mats: Vec::new(), bones: Vec::new(), batch: Vec::new(), cache: None }
    }

    // The player, at the matrix ch.pose() gave: dressed with the look on, else the clay figure.
    pub fn player(&mut self, gpu: &mut Gpu, ch: &Character, model: &Mat4, scratch: &mut Vec<Vec3>) {
        self.verts.clear();
        match ch.dressed() {
            Some(soft) => push_soft_displaced(soft, ch.bones(), model, ch.cloth_overrides(), &mut self.mats, &mut self.posed, &mut self.verts),
            None => push_skinned(ch.mesh(), ch.bones(), model, &mut self.mats, scratch, &mut self.verts),
        }
        if let Some(rig) = ch.rig() {
            push_skinned(rig, ch.bones(), model, &mut self.mats, scratch, &mut self.verts);
        }
        gpu.draw_dynamic(&self.verts);
        if let Some((hard, fast)) = ch.exhale().filter(|_b| gpu.look_on() && self.mouths.len() < MOUTHS) {
            let (at, out) = ch.mouth(model);
            self.mouths.push(Mouth { at: at, out: out, goes: ch.goes(), hard: hard, fast: fast });
        }
    }

    // The dressed crowd of the draw list. Returns the microseconds spent posing and filling.
    pub fn crowd(&mut self, gpu: &mut Gpu, on: &mut Onslaught) -> Result<(u64, u64), String> {
        if self.cache.is_none() {
            let cache = PoseCache::new(on.buckets(), NEAR_REGIONS, FAR_REGIONS);
            let (near, far) = on.dressed_sizes();
            gpu.horde_reserve_classes(&cache.classes(near, far), on.horde_cap + 256)?;
            self.cache = Some(cache);
        }
        let cache = match self.cache.as_mut() {
            Some(c) => c,
            None => return Ok((0, 0)),
        };
        let t = Instant::now();
        cache.plan(on);
        for k in 0..cache.skins.len() {
            let (r, b) = cache.skins[k];
            on.bucket_bones(b, &mut self.bones);
            self.verts.clear();
            if let Some(m) = on.bucket_dressed(b) {
                push_soft(m, &self.bones, &Mat4::IDENTITY, &mut self.mats, &mut self.posed, &mut self.verts);
                if !gpu.horde_set_pose(r, &self.verts) {
                    cache.lost(r);
                }
            }
        }
        let pose = t.elapsed().as_micros() as u64;
        let t = Instant::now();
        for k in 0..cache.draws.len() {
            let (b, r) = cache.draws[k];
            let (a, e) = on.bucket_range(b);
            self.batch.clear();
            for i in a..e {
                let mut h = HordeInstance::new(&on.instances[i].model, on.instances[i].tint);
                h.tint = on.instances[i].look;
                self.batch.push(h);
            }
            gpu.people_draw(r, &self.batch);
        }
        Ok((pose, t.elapsed().as_micros() as u64))
    }
}
