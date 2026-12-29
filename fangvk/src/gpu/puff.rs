// fangvk::gpu::puff - soft dust, smoke and flames (mesh.rs Puff, shaders puff.vert and puff.frag): one instanced draw of camera-facing
// quads, the farthest first, depth tested and not written, blended with the alpha already multiplied in. The picture's own alpha says
// what glows (1 less it): a ball of smoke covers that, and leaves VEIL of it to say that it is there, so that the passes after the scene lay no shade of
// the corners behind it over it; a flame makes more (about half of its own cover). The blend constant sets both for each run. Only with the richer look,
// and nothing is made before the first puff.

use fang::math::Vec3;

use super::{Gpu, BOUND_PUFF, FRAMES, FRAME_PUSH_BYTES};
use crate::mesh::{Puff, PUFF_BYTES};
use crate::sys::*;

pub const MOST_PUFFS: usize = 2000; // a frame
pub(super) const VEIL: f32 = 0.12; // in a frame with puffs, what the alpha is short of 1 tells of their cover up to here, and of a glow beyond
const BURNS: f32 = 0.54; // how strongly a flame glows

pub struct PuffBuffer {
    pub buf: [u64; FRAMES],
    pub mem: [u64; FRAMES],
    ptr: [*mut u8; FRAMES],
    pub used: usize,    // records written this frame
    pub veils: bool,    // some of them dust, smoke or flames: the passes after the scene read VEIL then
    sorted: Vec<Puff>,  // the ones in view of a draw
}

impl PuffBuffer {
    pub fn off() -> PuffBuffer {
        PuffBuffer { buf: [0; FRAMES], mem: [0; FRAMES], ptr: [std::ptr::null_mut(); FRAMES], used: 0, veils: false, sorted: Vec::new() }
    }
}

// What a run of puffs has in common: its blend constant.
const SMOKE: u8 = 0;
const FLAME: u8 = 1;
const BREATH: u8 = 2; // so thin that it says nothing to the passes after the scene: the whole picture would change a little with every breath

fn kind(p: &Puff) -> u8 {
    if p.wide < 0.0 {
        FLAME
    } else if p.own[1] < 0.0 {
        BREATH
    } else {
        SMOKE
    }
}

// The middle of a puff and how far it reaches from there.
fn ball(p: &Puff) -> (Vec3, f32) {
    if p.wide < 0.0 {
        if p.own[2] > 0.5 {
            (Vec3::new(p.at[0], p.at[1], p.at[2]), -p.wide)
        } else {
            let high = p.own[0];
            (Vec3::new(p.at[0], p.at[1] + 0.5 * high, p.at[2]), (-p.wide * 1.65).max(0.90 * high))
        }
    } else {
        (Vec3::new(p.at[0], p.at[1], p.at[2]), p.wide * 1.5)
    }
}

impl Gpu {
    fn puff_reserve(&mut self) -> bool {
        if self.puffs.buf[0] != 0 {
            return true;
        }
        let frames = self.active_frames();
        for s in 0..frames {
            let made = self.create_buffer((MOST_PUFFS * PUFF_BYTES) as u64, BUFFER_USAGE_VERTEX_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0);
            let (b, m) = match made {
                Ok((b, m, _f)) => (b, m),
                Err(_) => return false,
            };
            let ptr = match self.map(m) {
                Ok(p) => p,
                Err(_) => return false,
            };
            self.puffs.buf[s] = b;
            self.puffs.mem[s] = m;
            self.puffs.ptr[s] = ptr;
        }
        true
    }

    // Draws puffs (mesh.rs Puff::cloud and Puff::flame) over everything opaque: after that and before the overlay. Sorts them, the
    // farthest from the camera first. `time`: seconds, for what moves inside them. False if nothing was drawn.
    pub fn draw_puffs(&mut self, puffs: &mut Vec<Puff>, time: f32) -> bool {
        if !self.look.on || !self.in_frame || puffs.is_empty() || !self.puff_reserve() {
            return false;
        }
        let eye = Vec3::new(self.frame_pc[20], self.frame_pc[21], self.frame_pc[22]);
        let has_smoke = puffs.iter().any(|p| p.wide >= 0.0);
        let has_flame = puffs.iter().any(|p| p.wide < 0.0);
        if has_smoke && has_flame {
            // Quantized 0.75 m depth bands when both kinds are present to reduce interleaved blend-constant draw splits.
            puffs.sort_by_key(|p| {
                let b = ball(p).0 - eye;
                let band = (b.length_sq().sqrt() * 4.0) as u32;
                let kind = if p.wide < 0.0 { 1u32 } else { 0u32 };
                (u32::MAX - band, kind)
            });
        } else {
            puffs.sort_by_key(|p| u32::MAX - (ball(p).0 - eye).length_sq().to_bits());
        }
        let mut seen = std::mem::take(&mut self.puffs.sorted);
        seen.clear();
        for p in puffs.iter() {
            let (middle, reach) = ball(p);
            if self.visible(middle, reach) {
                seen.push(*p);
            }
        }
        let room = MOST_PUFFS - self.puffs.used;
        let skip = if seen.len() > room { seen.len() - room } else { 0 }; // the farthest go
        let count = seen.len() - skip;
        if count == 0 {
            self.dynamic_overflow = self.dynamic_overflow || skip > 0;
            self.puffs.sorted = seen;
            return false;
        }
        let slot = self.frame_slot;
        let first = self.puffs.used;
        // SAFETY: the records [first, first + count) are inside the mapping, which holds MOST_PUFFS of them, and `seen` has them from `skip` on
        unsafe { std::ptr::copy_nonoverlapping(seen.as_ptr().add(skip) as *const u8, self.puffs.ptr[slot].add(first * PUFF_BYTES), count * PUFF_BYTES) };
        self.puffs.used += count;
        self.cloud_pass();
        self.use_pipeline(BOUND_PUFF);
        let mut pc = self.frame_pc;
        pc[16] = 0.0; // (they are where they say)
        pc[17] = 0.0;
        pc[18] = 0.0;
        pc[28] = time;
        // SAFETY: recording with the puffs' pipeline bound; pc is FRAME_PUSH_BYTES long
        unsafe { vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8) };
        let mut a = 0;
        while a < count {
            let one = kind(&seen[skip + a]);
            let mut b = a + 1;
            while b < count && kind(&seen[skip + b]) == one {
                b += 1;
            }
            let covers: f32 = if one == BREATH { 1.0 } else { 1.0 - VEIL - if one == FLAME { BURNS * (1.0 - VEIL) } else { 0.0 } };
            self.puffs.veils = self.puffs.veils || one != BREATH;
            let constants: [f32; 4] = [covers, covers, covers, covers];
            let bufs: [u64; 1] = [self.puffs.buf[slot]];
            let offs: [u64; 1] = [((first + a) * PUFF_BYTES) as u64];
            // SAFETY: recording with a pipeline whose blend constants are dynamic; the buffer holds (b - a) records from that offset
            unsafe {
                vkCmdSetBlendConstants(self.cmd, constants.as_ptr());
                vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
                vkCmdDraw(self.cmd, 6, (b - a) as u32, 0, 0);
            }
            self.stats.draws += 1;
            a = b;
        }
        self.bound_vb_block = usize::MAX;
        self.stats.triangles += 2 * count as u32;
        self.puffs.sorted = seen;
        true
    }

    pub(super) fn destroy_puffs(&mut self) {
        for s in 0..FRAMES {
            let (b, m) = (self.puffs.buf[s], self.puffs.mem[s]);
            self.destroy_buffer(b, m);
        }
        self.puffs = PuffBuffer::off();
    }
}
