// fangvk::marks - how long the GPU took for the parts of a frame: timestamps written between them, read when the frame's fence has been
// waited for. Off until Gpu::time_passes; a device whose queue has no timestamps (and the browser) stays without.
// The times are the clock's: another program that has the GPU meanwhile makes them longer. That is wanted: it is what the player waits for.
use crate::sys::*;

// The places in a frame, in the order the GPU comes to them. Each part is named after the mark that ends it.
pub const SHADOWS_BEGIN: usize = 0; // the shadow maps have a command buffer of their own, in front of the frame's
pub const SHADOWS: usize = 1;
pub const BEGIN: usize = 2; // of the frame's own command buffer
pub const PREPARE: usize = 3; // uploads, compute, the clouds' half-size march
pub const SCENE: usize = 4;
pub const CLOUDS: usize = 5; // and what is see-through, drawn with them
pub const POST: usize = 6; // occlusion, glow, grade, overlay
const COUNT: usize = 7;
const FRAMES: usize = 2;

// Microseconds of the last frame that is done.
#[derive(Clone, Copy)]
pub struct Passes {
    pub shadows: u64,
    pub prepare: u64,
    pub scene: u64,
    pub clouds: u64,
    pub post: u64,
}

pub const NO_PASSES: Passes = Passes { shadows: 0, prepare: 0, scene: 0, clouds: 0, post: 0 };

impl Passes {
    pub fn total(&self) -> u64 {
        self.shadows + self.prepare + self.scene + self.clouds + self.post
    }
}

pub struct Marks {
    pool: u64, // 0: off
    period: f64, // nanoseconds a tick
    mask: u64,   // the bits of a timestamp that count
    slot: usize, // active frame-in-flight slot (0 or 1)
    written: [[bool; COUNT]; FRAMES],
    pub last: Passes,
}

impl Marks {
    pub fn off() -> Marks {
        Marks { pool: 0, period: 0.0, mask: 0, slot: 0, written: [[false; COUNT]; FRAMES], last: NO_PASSES }
    }

    pub fn on(&self) -> bool {
        self.pool != 0
    }

    pub fn set_slot(&mut self, slot: usize) {
        self.slot = slot % FRAMES;
    }

    // `bits`: timestamp_valid_bits of the queue's family; `period`: timestampPeriod of the device.
    pub fn start(&mut self, device: VkDevice, bits: u32, period: f32) {
        if self.pool != 0 || bits == 0 || !(period > 0.0) {
            return;
        }
        let info = VkQueryPoolCreateInfo { s_type: STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, p_next: std::ptr::null(), flags: 0, query_type: QUERY_TYPE_TIMESTAMP, query_count: (FRAMES * COUNT) as u32, pipeline_statistics: 0 };
        let mut pool: u64 = 0;
        // SAFETY: valid device and info
        if unsafe { vkCreateQueryPool(device, &info, std::ptr::null(), &mut pool) } != SUCCESS {
            return; // a measurement less, the game goes on
        }
        self.pool = pool;
        self.period = period as f64;
        self.mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
    }

    // At the start of a command buffer, outside a render pass: the marks it will write are free again.
    pub fn reset(&self, cmd: VkCommandBuffer, first: usize, end: usize) {
        if self.pool != 0 {
            let base = (self.slot * COUNT) as u32;
            // SAFETY: recording outside a render pass; the last frame that wrote this slot's marks is done
            unsafe { vkCmdResetQueryPool(cmd, self.pool, base + (first as u32), (end - first) as u32) };
        }
    }

    // Everything recorded so far is done here. The first call of a frame for a mark counts.
    pub fn mark(&mut self, cmd: VkCommandBuffer, which: usize) {
        let s = self.slot;
        if self.pool != 0 && !self.written[s][which] {
            self.written[s][which] = true;
            let q = (s * COUNT + which) as u32;
            // SAFETY: recording; the query was reset in front of this in the same command buffer and is written once
            unsafe { vkCmdWriteTimestamp(cmd, PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, self.pool, q) };
        }
    }

    // The frame that wrote this slot's marks is done (its fence was waited for): works out `last`.
    pub fn read(&mut self, device: VkDevice) {
        if self.pool == 0 {
            return;
        }
        let s = self.slot;
        let base = (s * COUNT) as u32;
        let mut at = [0u64; COUNT];
        let mut there = [false; COUNT];
        for i in 0..COUNT {
            if self.written[s][i] {
                // SAFETY: one 64-bit result into one u64
                let r = unsafe { vkGetQueryPoolResults(device, self.pool, base + (i as u32), 1, 8, &mut at[i], 8, QUERY_RESULT_64_BIT) };
                there[i] = r == SUCCESS;
            }
            self.written[s][i] = false;
        }
        let mut us = [0u64; COUNT];
        for i in 1..COUNT {
            if i == BEGIN || !there[i] {
                continue;
            }
            // the mark before it; the shadows' part does not reach into the frame's own
            let low = if i < BEGIN { SHADOWS_BEGIN } else { BEGIN };
            let mut j = i - 1;
            while j > low && !there[j] {
                j -= 1;
            }
            if there[j] {
                let ticks = at[i].wrapping_sub(at[j]) & self.mask;
                let t = (ticks as f64) * self.period / 1000.0;
                us[i] = if t < 10.0e6 { t as u64 } else { 0 }; // (a mark that ran backwards)
            }
        }
        self.last = Passes { shadows: us[SHADOWS], prepare: us[PREPARE], scene: us[SCENE], clouds: us[CLOUDS], post: us[POST] };
    }

    pub fn destroy(&mut self, device: VkDevice) {
        if self.pool != 0 {
            // SAFETY: the device is idle and the pool was made from it
            unsafe { vkDestroyQueryPool(device, self.pool, std::ptr::null()) };
            self.pool = 0;
        }
    }
}
