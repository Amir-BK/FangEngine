// fangvk::gpu::wires - thin wires seen from 5 m to a few kilometres (worldvk's wires.rs; fangvk/README.md, "Wires"). A wire narrower on screen than
// a pixel or so is widened to that and blended by how much of it is real (tree.vert's mode 4), so nothing of it breaks into dots. They are blended
// and write no depth, so they are kept until everything opaque has been drawn, the water and the clouds too, and go before the see-through glass.

use fang::math::Vec3;

use super::{Gpu, MeshId, BOUND_WIRES, FRAME_PUSH_BYTES, SHAPE_STEP};
use crate::sys::*;

const WIRE_MODE: f32 = 4.0;

impl Gpu {
    // Queues a mesh of wires for this frame, its corners placed by `offset` (renderer units; no height: theirs are the world's). The mesh is a
    // shape (upload_shape) with two corners for every point of a wire: the position is the point on the wire, the normal the wire's direction,
    // the colour's alpha 128 for the second side plus the wire's radius in tenths of a game unit. `rr` is the half-width in chunks of the chunk
    // view's square. False if it is outside the view.
    pub fn draw_wires(&mut self, id: MeshId, offset: Vec3, rr: i32) -> bool {
        if !self.in_frame || id >= self.meshes.len() || !self.meshes[id].live || self.meshes[id].indices == 0 {
            return false;
        }
        // (a wire is widened on screen, at 3 km by some metres)
        if !self.visible(self.meshes[id].center + offset, self.meshes[id].radius + 2.0) {
            self.stats.culled += 1;
            return false;
        }
        self.wires.push((id, offset, rr));
        true
    }

    // Records the queued wires, inside the overlay subpass if there is one.
    pub(super) fn wire_flush(&mut self) {
        if self.wires.is_empty() || !self.in_frame {
            return;
        }
        let mut list = std::mem::take(&mut self.wires);
        self.use_pipeline(BOUND_WIRES);
        // as for the other distant things: the scenery's push constants with the tree pass's matrix, the mesh's offset and tree.vert's mode
        let mut pc = self.frame_pc;
        for i in 0..16 {
            pc[i] = self.tree_vp[i];
        }
        pc[17] = (self.scene_h as f32) * 0.5; // wires measure their width in pixels, as road strips do (the offset has no height)
        for &(id, offset, rr) in list.iter() {
            pc[16] = offset.x;
            pc[18] = offset.z;
            pc[31] = (rr as f32) * 32768.0 + WIRE_MODE * SHAPE_STEP;
            let m = &self.meshes[id];
            // (binding 1, the distant things' record of an instance, is not read in this mode: the mesh itself stands in for one)
            let bufs: [u64; 2] = [m.buffer, m.buffer];
            let offs: [u64; 2] = [m.offset, m.offset];
            // SAFETY: recording with the wire pipeline bound, which takes the distant trees' two bindings; upload_shape checked that every index names
            // one of the mesh's corners, and the mesh holds more than the one instance record read; pc is FRAME_PUSH_BYTES long
            unsafe {
                vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
                vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
                vkCmdBindIndexBuffer(self.cmd, m.buffer, m.index_at, INDEX_TYPE_UINT32);
                vkCmdDrawIndexed(self.cmd, m.indices, 1, 0, 0, 0);
            }
            self.stats.draws += 1;
            self.stats.triangles += m.indices / 3;
        }
        self.bound_vb_block = usize::MAX;
        list.clear();
        self.wires = list;
    }
}
