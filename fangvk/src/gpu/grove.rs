// fangvk::gpu::grove - branching trees in great number (docs/design/forest.md): a few shapes in the mesh pool, each drawn once for every
// tree of a list. The caller sorts a frame's trees into lists that share a shape and a level of detail, copies them into the frame's
// buffer (grove_load) and then draws (grove_draw) or casts the shadows of (grove_cast) ranges of it. Only with the richer look.

use std::ptr::null;

use fang::math::Vec3;

use super::look::{CASCADES, RADII, REACH_UP};
use super::{Gpu, MeshId, BOUND_GROVE, BOUND_LEAVES, FRAMES, FRAME_PUSH_BYTES};
use crate::mesh::{GroveInstance, GROVE_INSTANCE_BYTES};
use crate::sys::*;

pub struct GroveBuffer {
    pub buf: [u64; FRAMES],
    pub mem: [u64; FRAMES],
    ptr: [*mut u8; FRAMES],
    cap: usize,
    pub used: usize, // records written this frame
}

impl GroveBuffer {
    pub fn off() -> GroveBuffer {
        GroveBuffer { buf: [0; FRAMES], mem: [0; FRAMES], ptr: [std::ptr::null_mut(); FRAMES], cap: 0, used: 0 }
    }
}

// A range of a frame's records drawn as one shape (Gpu::upload_shape): the first `verts` corners of its triangles for `count` trees from record
// `first` on; `blades` is how many blades the whole shape has if it is leaves (grove.vert: four vertices each), or 0, `time` the wind's clock.
#[derive(Clone, Copy)]
pub struct GroveDraw {
    pub shape: MeshId,
    pub verts: u32,
    pub blades: u32,
    pub first: u32,
    pub count: u32,
    pub time: f32,
}

impl Gpu {
    // Reserves room for `trees` records a frame, once and for good.
    pub fn grove_reserve(&mut self, trees: usize) -> Result<(), String> {
        if self.grove.buf[0] != 0 || trees == 0 {
            return Ok(());
        }
        let frames = self.active_frames();
        let bytes = (trees * GROVE_INSTANCE_BYTES) as u64;
        for s in 0..frames {
            let (b, m, _f) = self.create_buffer(bytes, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            self.grove.buf[s] = b;
            self.grove.mem[s] = m;
            self.grove.ptr[s] = self.map(m)?;
        }
        self.grove.cap = trees;
        Ok(())
    }

    // Copies records into the frame's buffer and says at which one they start; None if they do not fit. After begin_frame, which has
    // waited for the frame that read this slot's buffer last.
    pub fn grove_load(&mut self, trees: &[GroveInstance]) -> Option<u32> {
        let slot = self.frame_slot;
        if !self.in_frame || self.grove.buf[slot] == 0 || self.grove.used + trees.len() > self.grove.cap {
            self.dynamic_overflow = self.dynamic_overflow || self.grove.buf[slot] != 0;
            return None;
        }
        let first = self.grove.used;
        // SAFETY: the records [first, first + len) are inside the mapping, which holds `cap` of them
        unsafe { std::ptr::copy_nonoverlapping(trees.as_ptr() as *const u8, self.grove.ptr[slot].add(first * GROVE_INSTANCE_BYTES), trees.len() * GROVE_INSTANCE_BYTES) };
        self.grove.used += trees.len();
        Some(first as u32)
    }

    // The records this frame has loaded so far.
    pub fn grove_used(&self) -> usize {
        self.grove.used
    }

    // Is a sphere in the renderer's space at least partly in the view?
    pub fn in_view(&self, center: Vec3, radius: f32) -> bool {
        self.visible(center, radius)
    }

    // Can a thing in this sphere throw a shadow into shadow map `map` (0 the finest) of the frame being recorded?
    pub fn in_shadow_map(&self, map: usize, center: Vec3, radius: f32) -> bool {
        if !self.look.on || map >= CASCADES {
            return false;
        }
        let r = RADII[map];
        let d = center - self.look.middle[map];
        d.dot(self.look.right).abs() <= r + radius && d.dot(self.look.up).abs() <= r + radius && d.dot(self.look.sun).abs() <= r + REACH_UP + radius
    }

    fn grove_ok(&self, d: &GroveDraw) -> bool {
        self.look.on && self.in_frame && d.count > 0 && d.verts > 0 && d.shape < self.meshes.len() && self.meshes[d.shape].live && d.verts <= self.meshes[d.shape].indices && (d.first + d.count) as usize <= self.grove.used
    }

    // Draws one list of trees. False if nothing was drawn.
    pub fn grove_draw(&mut self, d: &GroveDraw) -> bool {
        if !self.grove_ok(d) {
            return false;
        }
        self.use_pipeline(if d.blades > 0 { BOUND_LEAVES } else { BOUND_GROVE });
        // the scenery's push constants, with the fog colour (which look.frag does not read) carrying what grove.vert needs
        let mut pc = self.frame_pc;
        let at = self.look.wind_at();
        pc[27] = self.look.wind;
        pc[28] = d.time;
        pc[29] = at[0];
        pc[30] = at[1];
        pc[31] = d.blades as f32;
        let slot = self.frame_slot;
        let bufs: [u64; 2] = [self.meshes[d.shape].buffer, self.grove.buf[slot]];
        let offs: [u64; 2] = [self.meshes[d.shape].offset, (d.first as usize * GROVE_INSTANCE_BYTES) as u64];
        // SAFETY: recording with the grove pipeline bound; pc is FRAME_PUSH_BYTES long; the shape has at least `verts` indices, which all name
        // one of its vertices in binding 0 (upload_shape), binding 1 holds `count` records from `first` on (grove_ok)
        unsafe {
            vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
            vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
            vkCmdBindIndexBuffer(self.cmd, bufs[0], self.meshes[d.shape].index_at, INDEX_TYPE_UINT32);
            vkCmdDrawIndexed(self.cmd, d.verts, d.count, 0, 0, 0);
        }
        self.bound_vb_block = usize::MAX;
        self.stats.draws += 1;
        self.stats.triangles += (d.verts / 3) * d.count;
        true
    }

    // Notes one list of trees as throwing shadows into shadow map `map`.
    pub fn grove_cast(&mut self, d: &GroveDraw, map: usize) {
        if self.grove_ok(d) {
            let slot = self.frame_slot;
            let at = (d.first as usize * GROVE_INSTANCE_BYTES) as u64;
            let (buffer, offset, index_at) = (self.meshes[d.shape].buffer, self.meshes[d.shape].offset, self.meshes[d.shape].index_at);
            let from = self.look.wind_at();
            let wind = [d.time, from[0], from[1], d.blades as f32];
            self.look_cast_grove(buffer, offset, index_at, d.verts, self.grove.buf[slot], at, d.count, wind, map);
        }
    }

    pub(super) fn destroy_grove(&mut self) {
        for s in 0..FRAMES {
            let (b, m) = (self.grove.buf[s], self.grove.mem[s]);
            self.destroy_buffer(b, m);
        }
        self.grove = GroveBuffer::off();
    }

    // The vertex shaders of the grove's two pipelines (the picture's, the shadow maps').
    pub(super) fn grove_modules(&mut self) -> Result<(u64, u64), String> {
        let a = self.shader_module(&crate::spv::GROVE_VERT)?;
        match self.shader_module(&crate::spv::GROVE_SHADOW_VERT) {
            Ok(b) => Ok((a, b)),
            Err(e) => {
                // SAFETY: the module was just made from this device and nothing uses it
                unsafe { vkDestroyShaderModule(self.device, a, null()) };
                Err(e)
            }
        }
    }
}
