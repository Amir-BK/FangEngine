// figures - the dressed figures of the richer look (worldlib's people.rs) on the GPU: the player, skinned every frame like the clay
// figure it stands in for, and the crowd, instanced with the look bytes of each zombie (fangvk's people_draw, shaders/people.vert).

use std::time::Instant;

use fang::math::Mat4;
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_skinned, push_soft, HordeInstance, Vertex};
use worldlib::character::Character;
use worldlib::onslaught::Onslaught;

pub struct Figures {
    posed: Vec<Vertex>,
    verts: Vec<Vertex>,
    mats: Vec<Mat4>,
    bones: Vec<Mat4>,
    batch: Vec<HordeInstance>,
    kept: Vec<u32>, // the stamp of what each pose region holds, 0 for nothing: a shared pose never changes, a ragdoll does while it moves
}

impl Figures {
    pub fn new() -> Figures {
        Figures { posed: Vec::new(), verts: Vec::new(), mats: Vec::new(), bones: Vec::new(), batch: Vec::new(), kept: Vec::new() }
    }

    // The player, at the matrix ch.pose() gave: dressed with the look on, else the clay figure.
    pub fn player(&mut self, gpu: &mut Gpu, ch: &Character, model: &Mat4, scratch: &mut Vec<fang::math::Vec3>) {
        self.verts.clear();
        match ch.dressed() {
            Some(soft) => push_soft(soft, ch.bones(), model, &mut self.mats, &mut self.posed, &mut self.verts),
            None => push_skinned(ch.mesh(), ch.bones(), model, &mut self.mats, scratch, &mut self.verts),
        }
        if let Some(rig) = ch.rig() {
            push_skinned(rig, ch.bones(), model, &mut self.mats, scratch, &mut self.verts);
        }
        gpu.draw_dynamic(&self.verts);
    }

    // The dressed crowd of the draw list. Returns the microseconds spent posing and filling.
    pub fn crowd(&mut self, gpu: &mut Gpu, on: &mut Onslaught) -> Result<(u64, u64), String> {
        if self.kept.is_empty() {
            let mut most = 0;
            for lod in 0..2 {
                if let Some(m) = on.dressed(lod) {
                    most = most.max(m.indices.len());
                }
            }
            gpu.horde_reserve(on.buckets(), most, on.horde_cap + 256)?;
            self.kept = vec![0; on.buckets()];
        }
        let t = Instant::now();
        for b in 0..on.buckets() {
            let (a, e) = on.bucket_range(b);
            let stamp = on.bucket_stamp(b);
            if a == e || self.kept[b] == stamp {
                continue;
            }
            on.bucket_bones(b, &mut self.bones);
            self.verts.clear();
            if let Some(m) = on.dressed(on.bucket_lod(b)) {
                push_soft(m, &self.bones, &Mat4::IDENTITY, &mut self.mats, &mut self.posed, &mut self.verts);
                self.kept[b] = if gpu.horde_set_pose(b, &self.verts) { stamp } else { 0 };
            }
        }
        let pose = t.elapsed().as_micros() as u64;
        let t = Instant::now();
        for b in 0..on.buckets() {
            let (a, e) = on.bucket_range(b);
            if a == e {
                continue;
            }
            self.batch.clear();
            for i in a..e {
                let mut h = HordeInstance::new(&on.instances[i].model, on.instances[i].tint);
                h.tint = on.instances[i].look;
                self.batch.push(h);
            }
            gpu.people_draw(b, &self.batch);
        }
        Ok((pose, t.elapsed().as_micros() as u64))
    }
}
