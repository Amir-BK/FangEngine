// fangvk::gpu::look - the richer look (FANG_VK_LOOK=1): the sun casts shadows, every material has a pattern, the sky has clouds. Off by
// default, and then nothing here runs and every frame is what it was.
//
// A program draws exactly as before. Every opaque draw call also leaves a note of what it drew (Caster), and when the frame ends the
// notes are drawn once more from the sun into four shadow maps, each for a larger square round the camera (CASCADES), in a command
// buffer of their own that goes to the queue in front of the frame's. So the frame can be recorded first and the shadows after it, and
// a mesh behind the camera still throws its shadow into the picture (the note is made before the draw call's own frustum test).
//
// The scenery's pipelines have a twin here with the same state, the shaders of the look and one descriptor set: the shadow maps (one
// depth image in four tiles) and a uniform block with the four matrices. The far pass has a twin too, with its own old set.
//
// The time of day (Gpu::look_day): a second uniform block with the light of the hour and the lamps, and a third set of pipelines whose
// fragment shaders read it (the LK_TIME variants). Until it is asked for, none of that exists and the look draws as it always did.

use super::*;
use crate::mesh::{GROVE_INSTANCE_BYTES, PUFF_BYTES};

pub const CASCADES: usize = 4;
pub(super) const RADII: [f32; CASCADES] = [9.0, 34.0, 120.0, 330.0]; // half the side of each map's square, renderer units (3 m)
const DEFAULT_MAP_SIDE: i32 = 4096; // default whole shadow image; a tile is half of it each way (FANG_VK_SHADOW_SIZE=2048|4096)
pub(super) const REACH_UP: f32 = 160.0; // how far towards the sun beyond the square something can still throw a shadow into it
pub const WAKE_POINTS: usize = 26;
const BLOCK_WAKE: usize = CASCADES * 16 + 12; // where the wake begins in the block, floats
const BLOCK_JOIN: usize = BLOCK_WAKE + 4 + WAKE_POINTS * 4; // and where the chunks' ground thins out
const BLOCK_SPOT: usize = BLOCK_JOIN + 4; // perspective matrix for active car headlamps / flashlight shadow map
const BLOCK_SPOT_INFO: usize = BLOCK_SPOT + 16; // x: active 0/1, y: 1/SPOT_SIDE, zw: unused
const BLOCK_BYTES: usize = (BLOCK_SPOT_INFO + 4) * 4;
const SPOT_SIDE: i32 = 1024;
const LOOK_MODULES: usize = 23;
const LOOK_PIPES: usize = 22;
const DAY_MODULES: usize = 15;
const TRAMPLE_SIDE: usize = 128;
const TRAMPLE_BYTES: usize = TRAMPLE_SIDE * TRAMPLE_SIDE * 4;
const SNOW_SIDE: usize = 512;
const SNOW_BYTES: usize = SNOW_SIDE * SNOW_SIDE * 4;
// the block of the time of day (shaders/night.glsl): 14 vectors, the lamps, and the night sky
pub const DAY_LAMPS: usize = 48;
pub const DAY_HEAD: usize = 14;
pub const DAY_STARS: usize = 64; // the brightest stars, after one vector for the moon and the turn of the sky
pub const DAY_HEAVEN: usize = DAY_HEAD + DAY_LAMPS;
pub const DAY_MIST: usize = DAY_HEAVEN + 1 + DAY_STARS;
pub const DAY_SNOW: usize = DAY_MIST + 1;
pub const DAY_ROOMS: usize = DAY_SNOW + 1; // the rooms of the nearest houses (night.glsl's `room`)
pub const DAY_ROOM_VECS: usize = 906;
pub const DAY_FLOATS: usize = (DAY_ROOMS + DAY_ROOM_VECS) * 4;

// the pipelines of what the camera sees (P_LEAVES last: without a time of day there is none), and of what the shadow maps do
const SCENERY: [usize; 18] = [P_SKY, P_WORLD, P_HORDE, P_BLEND, P_TREES, P_FAR, P_PLANTS, P_ROADS, P_PEOPLE, P_GROVE, P_WATER_THROUGH, P_WATER, P_WATER_LID, P_PUFF, P_PLANTS_FAR, P_GLASS, P_WIRES, P_LEAVES];
const SHADOWS: [usize; 4] = [P_SHADOW, P_SHADOW_HORDE, P_SHADOW_PEOPLE, P_SHADOW_GROVE];
const P_SKY: usize = 0;
const P_WORLD: usize = 1;
const P_HORDE: usize = 2;
const P_BLEND: usize = 3;
const P_TREES: usize = 4;
const P_FAR: usize = 5;
const P_SHADOW: usize = 6;
const P_SHADOW_HORDE: usize = 7;
const P_PLANTS: usize = 8; // ground cover and the sprays of leaves (draw_plants): they receive shadows and throw none
const P_ROADS: usize = 9; // the distant road strips, which blend by the alpha road.frag would give (look.frag with ROAD)
const P_PEOPLE: usize = 10; // the dressed crowd (people_draw) ...
const P_SHADOW_PEOPLE: usize = 11; // ... and its shadows
const P_GROVE: usize = 12; // the branching trees (grove.rs) ...
const P_SHADOW_GROVE: usize = 13; // ... and their shadows
const P_WATER_THROUGH: usize = 14; // the see-through water: what it lets through (water.frag with THROUGH) ...
const P_WATER: usize = 15; // ... and what it gives itself
const P_WATER_LID: usize = 16; // what keeps it out of a boat: depth and no colour (Gpu::draw_water_lid)
const P_PUFF: usize = 17; // dust, smoke and flames (puff.rs)
const P_PLANTS_FAR: usize = 18; // the plants through a scope (draw_plants_far)
const P_LEAVES: usize = 19; // P_GROVE with the leaves' own fragment shader; the last one, as only the look with a time of day has it (look_pipe)
const P_GLASS: usize = 20; // see-through glass panes and vehicle/boat windows (glass.frag), premultiplied blend in the overlay subpass
const P_WIRES: usize = 21; // P_ROADS for wires: seen from both sides, depth not written, in the overlay subpass

#[derive(Clone, Copy)]
pub(super) struct GlassDraw {
    pub(super) dist_sq: f32,
    pub(super) buffer: u64,
    pub(super) offset: u64,
    pub(super) verts: u32,
    pub(super) translate: Vec3,
}

// Something a frame drew that throws a shadow: `verts` vertices at `offset` of `buffer`, moved by `at`; with `count` above 0 a crowd of
// that many instances whose records start at `inst` of the same buffer (a crowd has no bounding sphere: radius below 0).
#[derive(Clone, Copy)]
struct Caster {
    buffer: u64,
    block: usize, // mesh pool block index (usize::MAX for dynamic/crowd/grove buffers)
    offset: u64,
    verts: u32,
    index_at: u64, // 0, or where in `buffer` the indices of a grove's shape start (Gpu::upload_shape)
    inst: u64,
    count: u32,
    inst_buffer: u64, // where those records are: `buffer`, but for a grove
    grove: Option<([f32; 4], usize)>, // a list of branching trees: what grove.vert's `wind` holds, and the one shadow map it is for
    at: Vec3,
    center: Vec3,
    radius: f32,
    people: bool, // a dressed crowd (people.vert)
}

pub struct Look {
    pub on: bool,
    pub(super) origin: [f32; 2], // where the renderer's origin is in the world, -4096 to 4096 and then again (Gpu::look_origin)
    pub(super) time: f32, // seconds, repeating (Gpu::look_time)
    pub(super) wind: f32, // the wind of the weather as shaders/wind.glsl reads it, 0 without (Gpu::look_wind) ...
    blown: [f32; 2], // ... and the renderer's origin less the way it has come, repeating as `origin` does
    cmd: [VkCommandBuffer; FRAMES],
    set_layout: u64,
    layout: u64,
    pool: u64,
    set: [u64; FRAMES],
    set_count: usize,
    block_buf: [u64; FRAMES],
    block_mem: [u64; FRAMES],
    block_ptr: [*mut u8; FRAMES],
    map_side: i32,
    tile: i32,
    image: u64,
    mem: u64,
    view: u64,
    sampler: u64,
    pass: u64,
    pass_keep: u64,
    framebuffer: u64,
    framebuffer_keep: u64,
    spot_image: u64,
    spot_mem: u64,
    spot_view: u64,
    spot_fb: u64,
    spot_on: bool,
    spot_ready: bool,
    spot_clip: [f32; 16],
    spot_center: Vec3,
    spot_radius: f32,
    shadow_ready: bool,
    shadow_frame: u64,
    again: bool, // the next frame is the last one drawn once more (look_again)
    kept_sun: Vec3,
    kept_origin: [f32; 2],
    phase: [[f32; 2]; CASCADES], // where each map's grid of texels lies, right and up, less than a texel (look_begin)
    kept_middle: [Vec3; CASCADES],
    kept_clip: [[f32; 16]; CASCADES],
    kept_texel: [f32; CASCADES],
    shadow_update: [bool; CASCADES],
    modules: [u64; LOOK_MODULES],
    pipes: [u64; LOOK_PIPES],
    casters: Vec<Caster>,
    pending_crowd_bounds: Option<(Vec3, f32)>, // bounding sphere computed in people_draw for look_cast_crowd
    sea: f32,                    // 0, or 1 + the wind with a sea (Gpu::look_sea)
    swell: [f32; 4],             // the phases of its waves
    wake: [f32; 4 + WAKE_POINTS * 4], // as the block has it (Gpu::look_wake)
    join: [f32; 2],              // from where to where the chunks' ground thins out (Gpu::look_join)
    waters: Vec<(f32, MeshId, Vec3)>, // the see-through water of the frame being recorded (how far off, squared), drawn after everything opaque
    lids: Vec<(u64, u32)>, // where in the dynamic buffer the triangles are that keep it out of the boats, and how many corners
    pub(super) glasses: Vec<GlassDraw>, // see-through glass draws queued for glass_flush (sorted back-to-front)
    pub(super) glass_opaque: Vec<Vertex>, // scratch buffers for draw_dynamic glass partitioning
    pub(super) glass_tmp: Vec<Vertex>,
    // the time of day: the block's content, its buffers, and the twins that read it (made at the first look_day)
    day_on: bool,
    day: Vec<f32>,
    day_buf: [u64; FRAMES],
    day_mem: [u64; FRAMES],
    day_ptr: [*mut u8; FRAMES],
    day_modules: [u64; DAY_MODULES],
    day_pipes: [u64; LOOK_PIPES],
    far_layout: u64, // the far set as set 0 and the look's as set 1
    // persistent toroidal grass trample map (128x128 RGBA8, 64 KB)
    trample_tex: TextureId,
    trample_sampler: u64,
    trample_buf: [u64; FRAMES],
    trample_mem: [u64; FRAMES],
    trample_ptr: [*mut u8; FRAMES],
    trample_cpu: Vec<u8>,
    trample_dirty: bool,
    // persistent toroidal snow deformation map (512x512 RGBA8, 1 MB)
    snow_tex: TextureId,
    snow_buf: [u64; FRAMES],
    snow_mem: [u64; FRAMES],
    snow_ptr: [*mut u8; FRAMES],
    snow_cpu: Vec<u8>,
    snow_dirty: bool,
    // of the frame being recorded: the directions across the shadow maps, and the middle of each square
    pub(super) right: Vec3,
    pub(super) up: Vec3,
    pub(super) sun: Vec3,
    pub(super) middle: [Vec3; CASCADES],
    clip: [[f32; 16]; CASCADES],
}

impl Look {
    // Where the plants' shaders take the renderer's origin to be: with the weather's wind the pattern of its gusts has moved on.
    pub(super) fn wind_at(&self) -> [f32; 2] {
        if self.wind > 0.0 { self.blown } else { self.origin }
    }

    pub fn off() -> Look {
        Look {
            on: false,
            origin: [0.0; 2],
            time: 0.0,
            wind: 0.0,
            blown: [0.0; 2],
            cmd: [0; FRAMES],
            set_layout: 0,
            layout: 0,
            pool: 0,
            set: [0; FRAMES],
            set_count: 0,
            block_buf: [0; FRAMES],
            block_mem: [0; FRAMES],
            block_ptr: [std::ptr::null_mut(); FRAMES],
            map_side: DEFAULT_MAP_SIDE,
            tile: DEFAULT_MAP_SIDE / 2,
            image: 0,
            mem: 0,
            view: 0,
            sampler: 0,
            pass: 0,
            pass_keep: 0,
            framebuffer: 0,
            framebuffer_keep: 0,
            spot_image: 0,
            spot_mem: 0,
            spot_view: 0,
            spot_fb: 0,
            spot_on: false,
            spot_ready: false,
            spot_clip: [0.0f32; 16],
            spot_center: Vec3::ZERO,
            spot_radius: 0.0,
            shadow_ready: false,
            shadow_frame: 0,
            again: false,
            kept_sun: Vec3::ZERO,
            kept_origin: [0.0; 2],
            phase: [[0.0; 2]; CASCADES],
            kept_middle: [Vec3::ZERO; CASCADES],
            kept_clip: [[0.0f32; 16]; CASCADES],
            kept_texel: [0.0f32; CASCADES],
            shadow_update: [true; CASCADES],
            modules: [0u64; LOOK_MODULES],
            pipes: [0u64; LOOK_PIPES],
            casters: Vec::new(),
            pending_crowd_bounds: None,
            sea: 0.0,
            swell: [0.0; 4],
            join: [0.0; 2],
            wake: [0.0; 4 + WAKE_POINTS * 4],
            waters: Vec::new(),
            lids: Vec::new(),
            glasses: Vec::new(),
            glass_opaque: Vec::new(),
            glass_tmp: Vec::new(),
            day_on: false,
            day: Vec::new(),
            day_buf: [0; FRAMES],
            day_mem: [0; FRAMES],
            day_ptr: [std::ptr::null_mut(); FRAMES],
            day_modules: [0u64; DAY_MODULES],
            day_pipes: [0u64; LOOK_PIPES],
            far_layout: 0,
            trample_tex: 0,
            trample_sampler: 0,
            trample_buf: [0; FRAMES],
            trample_mem: [0; FRAMES],
            trample_ptr: [std::ptr::null_mut(); FRAMES],
            trample_cpu: Vec::new(),
            trample_dirty: false,
            snow_tex: 0,
            snow_buf: [0; FRAMES],
            snow_mem: [0; FRAMES],
            snow_ptr: [std::ptr::null_mut(); FRAMES],
            snow_cpu: Vec::new(),
            snow_dirty: false,
            right: Vec3::ZERO,
            up: Vec3::ZERO,
            sun: Vec3::ZERO,
            middle: [Vec3::ZERO; CASCADES],
            clip: [[0.0f32; 16]; CASCADES],
        }
    }
}

fn stage(kind: u32, module: u64) -> VkPipelineShaderStageCreateInfo {
    VkPipelineShaderStageCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, p_next: null(), flags: 0, stage: kind, module: module, p_name: b"main\0".as_ptr(), p_specialization_info: null() }
}

fn vertex_input(bindings: &[VkVertexInputBindingDescription], attrs: &[VkVertexInputAttributeDescription]) -> VkPipelineVertexInputStateCreateInfo {
    VkPipelineVertexInputStateCreateInfo {
        s_type: STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO,
        p_next: null(),
        flags: 0,
        vertex_binding_description_count: bindings.len() as u32,
        p_vertex_binding_descriptions: bindings.as_ptr(),
        vertex_attribute_description_count: attrs.len() as u32,
        p_vertex_attribute_descriptions: attrs.as_ptr(),
    }
}

fn attr(location: u32, binding: u32, format: u32, offset: u32) -> VkVertexInputAttributeDescription {
    VkVertexInputAttributeDescription { location: location, binding: binding, format: format, offset: offset }
}

impl Gpu {
    // Is the richer look on (FANG_VK_LOOK=1)? A program may want to send richer geometry then.
    pub fn look_on(&self) -> bool {
        self.look.on
    }

    // Leaves the look and its passes over the picture out of the frames that follow (`rest`), or puts them back: the same shapes in the plain
    // light and its linear fog, which a measuring frame can read distances from. Call between frames; nothing happens without the look.
    pub fn look_rest(&mut self, rest: bool) {
        if self.look.pipes[P_SHADOW] == 0 || self.in_frame {
            return;
        }
        if rest && self.scaled() {
            // (the plain picture has no pass that brings it up)
            if let Err(e) = self.set_render_scale(100) {
                eprintln!("fangvk: {}", e);
                return;
            }
        }
        if !rest && !self.look.on {
            self.look.shadow_ready = false; // the maps were not kept up meanwhile (this is called every frame: only a change counts)
        }
        self.look.on = !rest;
        self.post.on = !rest;
    }

    // Tells the look where the renderer's origin is in the world (x and z in renderer units), so that the patterns of the ground, the
    // walls and the clouds stay where they are when the origin moves. Call before begin_frame.
    pub fn look_origin(&mut self, x: f64, z: f64) {
        // The noise repeats every 4096 units, but tiles, boards and papers on a floor do not: where this jumps they are others. So it jumps
        // 4096 units from the world's middle, out at sea, and not at 0, in the middle of a town. The numbers get no larger than with one period.
        let p = 4096.0f64;
        let wrap = |v: f64| (v - ((v + p) / (2.0 * p)).floor() * 2.0 * p) as f32;
        self.look.origin = [wrap(x), wrap(z)];
    }

    // The ground of the chunks gives way to the far pass's from `near` to `far` units from the eye (0, 0: it does not). The far pass has to be
    // told the same (far.frag's v[31].w). Call before begin_frame.
    pub fn look_join(&mut self, near: f32, far: f32) {
        self.look.join = [near, far];
    }

    // The wind of the weather for what grows (shaders/wind.glsl): its direction (x and z) times its strength, about 1 in a storm's gusts, and
    // `at`, the renderer's origin in the world less the way the wind has come so far, renderer units. None: the small sway without weather.
    // Call before begin_frame.
    pub fn look_wind(&mut self, wind: Option<([f32; 2], [f64; 2])>) {
        match wind {
            Some((blow, at)) => {
                let p = 4096.0f64;
                self.look.blown = [(at[0] - (at[0] / p).floor() * p) as f32, (at[1] - (at[1] / p).floor() * p) as f32];
                // two numbers of twelve bits in one float, which holds 24 exactly; wind.glsl has the same 1.5
                let a = ((blow[0] / 1.5).max(-1.0).min(1.0) * 2047.0 + 2047.5).floor();
                let b = ((blow[1] / 1.5).max(-1.0).min(1.0) * 2047.0 + 2047.5).floor();
                self.look.wind = a * 4096.0 + b + 1.0;
            }
            None => self.look.wind = 0.0,
        }
    }

    // The frame that follows is the last one drawn once more, as under a form over a world that stands still: the shadow maps take no new
    // turn, so that the picture is the same to the byte. Call before begin_frame.
    pub fn look_again(&mut self) {
        self.look.again = true;
    }

    // The time for what moves in the look (the water), seconds. It repeats every 65536: the wave speeds in look.glsl are whole
    // sixteenths of a noise unit a second, so that nothing jumps when it starts again. Call before begin_frame.
    pub fn look_time(&mut self, seconds: f64) {
        let p = 65536.0f64;
        self.look.time = (seconds - (seconds / p).floor() * p) as f32;
    }

    // A sea whose water near the eye is seen through (draw_water), for the frames that follow: the phases of the swell of
    // shaders/waves.glsl and how windy it is (0 to 1), or None for no sea. Call before begin_frame.
    pub fn look_sea(&mut self, sea: Option<([f32; 4], f32)>) {
        match sea {
            Some((phases, wind)) => {
                self.look.swell = phases;
                self.look.sea = 1.0 + wind.max(0.0).min(1.0);
            }
            None => self.look.sea = 0.0,
        }
    }

    // The wake on the see-through water for the frames that follow: its line in the renderer's space, the oldest point first (x, z, the age and
    // how strong it is, both 0 to 1), and half the beam of what leaves it. Fewer than two points: none. Call before begin_frame.
    pub fn look_wake(&mut self, beam: f32, line: &[[f32; 4]]) {
        let n = line.len().min(WAKE_POINTS);
        self.look.wake = [0.0; 4 + WAKE_POINTS * 4];
        if n < 2 {
            return;
        }
        let line = &line[line.len() - n..];
        let (mut lo, mut hi) = ([line[0][0], line[0][1]], [line[0][0], line[0][1]]);
        for i in 0..WAKE_POINTS {
            let p = if i < n { line[i] } else { [0.0, 0.0, 1.0, -1.0] };
            for k in 0..4 {
                self.look.wake[4 + i * 4 + k] = p[k];
            }
            if i < n {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        self.look.wake[0] = 0.5 * (lo[0] + hi[0]);
        self.look.wake[1] = 0.5 * (lo[1] + hi[1]);
        self.look.wake[2] = 0.5 * (w * w + h * h).sqrt() + 9.0 * beam; // (the arms run 7 beams apart and fade)
        self.look.wake[3] = beam;
    }

    // See-through water (a mesh of water.vert's corners), moved by `offset`. It is drawn when everything opaque has been, before the
    // clouds; it throws no shadow. Without the look the mesh is drawn as any other. False if it was not in view.
    pub fn draw_water(&mut self, id: MeshId, offset: Vec3) -> bool {
        if !self.look.on {
            return self.draw_mesh(id, offset);
        }
        if !self.in_frame || id >= self.meshes.len() || !self.meshes[id].live || (self.meshes[id].vertices == 0 && self.meshes[id].glass_vertices == 0) {
            return false;
        }
        // (the swell and the surf lift the corners a little)
        if !self.visible(self.meshes[id].center + offset, self.meshes[id].radius + 0.3) {
            self.stats.culled += 1;
            return false;
        }
        let eye = Vec3::new(self.frame_pc[20], self.frame_pc[21], self.frame_pc[22]);
        self.look.waters.push(((self.meshes[id].center + offset - eye).length_sq(), id, offset));
        true
    }

    // Triangles in the renderer's space behind which draw_water shows no water, though what is there stays in the picture: the hull of a
    // boat. Without the look nothing happens.
    pub fn draw_water_lid(&mut self, verts: &[Vertex]) {
        let bytes = verts.len() * VERTEX_BYTES;
        if !self.look.on || !self.in_frame || verts.is_empty() || !self.dyn_ensure_room(bytes) {
            return;
        }
        // SAFETY: dyn_ptr maps at least dyn_size[slot] bytes and the range [cursor, cursor + bytes) is inside them
        unsafe { std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, self.dyn_ptr.add(self.dyn_cursor), bytes) };
        self.look.lids.push((self.dyn_cursor as u64, verts.len() as u32));
        self.dyn_cursor += (bytes + 15) & !15usize;
    }

    // Records the water queued by draw_water: the nearest meshes first, so that where one lies behind another it is left out.
    pub(super) fn water_flush(&mut self) {
        if self.look.waters.is_empty() || !self.in_frame {
            return;
        }
        let mut list = std::mem::take(&mut self.look.waters);
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut pc = self.frame_pc;
        for k in 0..4 {
            pc[28 + k] = self.look.swell[k];
        }
        if !self.look.lids.is_empty() {
            let pipe = self.look_timed(P_WATER_LID);
            // SAFETY: recording inside the scene's pass; the pipeline belongs to it
            unsafe { vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe) };
            if !self.look_set_bound {
                self.look_bind_set();
            }
            for k in 0..self.look.lids.len() {
                let (at, n) = self.look.lids[k];
                let mut lid_pc = self.frame_pc;
                for q in 16..19 {
                    lid_pc[q] = 0.0;
                }
                let offs: [u64; 1] = [at];
                let bufs: [u64; 1] = [self.dyn_buf];
                // SAFETY: recording with a pipeline bound that takes the scenery's vertices; draw_water_lid wrote them at that offset
                unsafe {
                    vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, lid_pc.as_ptr() as *const u8);
                    vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
                    vkCmdDraw(self.cmd, n, 1, 0, 0);
                }
                self.stats.draws += 1;
            }
        }
        for pass in [P_WATER_THROUGH, P_WATER] {
            let pipe = self.look_timed(pass);
            // SAFETY: recording inside the scene's pass; the pipeline belongs to it
            unsafe { vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe) };
            if !self.look_set_bound {
                self.look_bind_set();
            }
            for &(_, id, offset) in list.iter() {
                pc[16] = offset.x;
                pc[17] = offset.y;
                pc[18] = offset.z;
                let offs: [u64; 1] = [self.meshes[id].offset];
                let bufs: [u64; 1] = [self.meshes[id].buffer];
                let n = self.meshes[id].vertices + self.meshes[id].glass_vertices;
                // SAFETY: recording with a water pipeline bound, which takes the scenery's vertices; pc is FRAME_PUSH_BYTES long
                unsafe {
                    vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
                    vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
                    vkCmdDraw(self.cmd, n, 1, 0, 0);
                }
                self.stats.draws += 1;
                self.stats.triangles += n / 3;
            }
        }
        self.bound_pipe = BOUND_FAR; // not a scenery pipeline: the next one binds its own
        self.bound_vb_block = usize::MAX;
        list.clear();
        self.look.waters = list;
    }

    // Records the see-through glass queued during the frame, sorted back-to-front, in the overlay subpass after clouds and water.
    pub(super) fn glass_flush(&mut self) {
        if self.look.glasses.is_empty() || !self.in_frame {
            return;
        }
        let mut list = std::mem::take(&mut self.look.glasses);
        list.sort_by(|a, b| b.dist_sq.total_cmp(&a.dist_sq));
        let mut pc = self.frame_pc;
        let pipe = self.look_timed(P_GLASS);
        // SAFETY: recording inside the overlay subpass; P_GLASS belongs to it
        unsafe { vkCmdBindPipeline(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, pipe) };
        if !self.look_set_bound {
            self.look_bind_set();
        }
        for g in list.iter() {
            pc[16] = g.translate.x;
            pc[17] = g.translate.y;
            pc[18] = g.translate.z;
            let offs: [u64; 1] = [g.offset];
            let bufs: [u64; 1] = [g.buffer];
            // SAFETY: recording with P_GLASS bound; g.buffer holds g.verts vertices at g.offset (multiple of 4 bytes)
            unsafe {
                vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
                vkCmdBindVertexBuffers(self.cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
                vkCmdDraw(self.cmd, g.verts, 1, 0, 0);
            }
            self.stats.draws += 1;
            self.stats.triangles += g.verts / 3;
        }
        self.bound_pipe = BOUND_FAR;
        self.bound_vb_block = usize::MAX;
        list.clear();
        self.look.glasses = list;
    }

    // The time of day for the frames that follow (worldvk's daylight.rs has what the numbers are): DAY_FLOATS floats for the block of
    // shaders/night.glsl, or None for the light the look has without a time. Call before begin_frame. Nothing happens with the look off.
    pub fn look_day(&mut self, day: Option<&[f32]>) -> Result<(), String> {
        let day = match day {
            Some(d) if self.look.on && d.len() == DAY_FLOATS => d,
            _ => {
                self.look.day_on = false;
                return Ok(());
            }
        };
        if self.look.day_pipes[0] == 0 {
            self.create_day_pipelines()?;
        }
        self.look.day.clear();
        self.look.day.extend_from_slice(day);
        self.look.day_on = true;
        Ok(())
    }

    fn create_day_pipelines(&mut self) -> Result<(), String> {
        self.look.day_modules[0] = self.shader_module(&spv::TIME_FRAG)?;
        self.look.day_modules[1] = self.shader_module(&spv::TIME_SKY_FRAG)?;
        self.look.day_modules[2] = self.shader_module(&spv::TIME_FAR_FRAG)?;
        self.look.day_modules[3] = self.shader_module(&spv::TIME_ROAD_FRAG)?;
        self.look.day_modules[4] = self.shader_module(&spv::TIME_WATER_THROUGH_FRAG)?;
        self.look.day_modules[5] = self.shader_module(&spv::TIME_WATER_FRAG)?;
        self.look.day_modules[6] = self.shader_module(&spv::TIME_MASK_FRAG)?;
        self.look.day_modules[7] = self.shader_module(&spv::TIME_PUFF_VERT)?;
        self.look.day_modules[8] = self.shader_module(&spv::TIME_PUFF_FRAG)?;
        self.look.day_modules[9] = self.shader_module(&spv::TIME_LEAVES_FRAG)?;
        self.look.day_modules[10] = self.shader_module(&spv::TIME_THING_FRAG)?;
        self.look.day_modules[11] = self.shader_module(&spv::TIME_PLANT_FAR_VERT)?;
        self.look.day_modules[12] = self.shader_module(&spv::TIME_PLANTS_FRAG)?;
        self.look.day_modules[13] = self.shader_module(&spv::TIME_PLANT_VERT)?;
        self.look.day_modules[14] = self.shader_module(&spv::TIME_GLASS_FRAG)?;
        let m = self.look.day_modules;
        let mut pipes = [0u64; LOOK_PIPES];
        let made = self.make_look_pipelines(m[6], m[0], m[10], m[9], [m[13], m[12]], [m[11], m[12]], m[3], m[1], m[2], [m[4], m[5]], [m[7], m[8]], m[14], self.look.far_layout, &SCENERY, &mut pipes);
        self.look.day_pipes = pipes;
        made?;
        if self.cloud.on {
            self.cloud.create_look_pipes(self.device, self.pipeline_cache, self.post.scene_pass, self.samples, self.modules[2], clouds::TIMED)?;
        }
        Ok(())
    }

    // Everything of the look that lives as long as the renderer.
    pub(super) fn create_look(&mut self) -> Result<(), String> {
        let frames = self.active_frames();
        let ainfo = VkCommandBufferAllocateInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, p_next: null(), command_pool: self.cmd_pool, level: COMMAND_BUFFER_LEVEL_PRIMARY, command_buffer_count: frames as u32 };
        let mut cmds: [VkCommandBuffer; FRAMES] = [0; FRAMES];
        // SAFETY: valid device and pool; room for `frames` buffers
        let r = unsafe { vkAllocateCommandBuffers(self.device, &ainfo, cmds.as_mut_ptr()) };
        vk("vkAllocateCommandBuffers", r)?;
        self.look.cmd = cmds;

        self.look.map_side = match std::env::var("FANG_VK_SHADOW_SIZE") {
            Ok(v) if v.trim() == "2048" => 2048,
            _ => DEFAULT_MAP_SIDE,
        };
        self.look.tile = self.look.map_side / 2;
        let map_side = self.look.map_side;
        let tile = self.look.tile;

        let (image, mem, view) = self.create_image_sized(self.depth_format, 1, IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | IMAGE_USAGE_SAMPLED_BIT, IMAGE_ASPECT_DEPTH_BIT, map_side, map_side)?;
        self.look.image = image;
        self.look.mem = mem;
        self.look.view = view;
        let smooth = self.format_features(self.depth_format) & FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT != 0;
        let filter = if smooth { FILTER_LINEAR } else { FILTER_NEAREST };
        let sinfo = VkSamplerCreateInfo {
            s_type: STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
            p_next: null(),
            flags: 0,
            mag_filter: filter,
            min_filter: filter,
            mipmap_mode: SAMPLER_MIPMAP_MODE_NEAREST,
            address_mode_u: SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            address_mode_v: SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            address_mode_w: SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE,
            mip_lod_bias: 0.0,
            anisotropy_enable: FALSE,
            max_anisotropy: 1.0,
            compare_enable: TRUE,
            compare_op: COMPARE_OP_LESS_OR_EQUAL,
            min_lod: 0.0,
            max_lod: 0.0,
            border_color: BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
            unnormalized_coordinates: FALSE,
        };
        let mut sampler: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateSampler(self.device, &sinfo, null(), &mut sampler) };
        vk("vkCreateSampler", r)?;
        self.look.sampler = sampler;

        let (spot_image, spot_mem, spot_view) = self.create_image_sized(self.depth_format, 1, IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT | IMAGE_USAGE_SAMPLED_BIT, IMAGE_ASPECT_DEPTH_BIT, SPOT_SIDE, SPOT_SIDE)?;
        self.look.spot_image = spot_image;
        self.look.spot_mem = spot_mem;
        self.look.spot_view = spot_view;

        self.create_shadow_pass()?;
        let spot_views: [u64; 1] = [self.look.spot_view];
        let spot_finfo = VkFramebufferCreateInfo {
            s_type: STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
            p_next: null(),
            flags: 0,
            render_pass: self.look.pass,
            attachment_count: 1,
            p_attachments: spot_views.as_ptr(),
            width: SPOT_SIDE as u32,
            height: SPOT_SIDE as u32,
            layers: 1,
        };
        let mut spot_fb: u64 = 0;
        // SAFETY: spot_view belongs to this device and matches self.look.pass
        let r = unsafe { vkCreateFramebuffer(self.device, &spot_finfo, null(), &mut spot_fb) };
        vk("vkCreateFramebuffer", r)?;
        self.look.spot_fb = spot_fb;

        self.create_look_set()?;
        self.create_look_pipelines()?;
        self.look.on = true;
        eprintln!("fangvk: the richer look is on: {} shadow maps of {} x {}{}", CASCADES, tile, tile, if smooth { "" } else { " (unfiltered)" });
        Ok(())
    }

    // The render passes of the shadow maps: one that clears the whole image, and one that preserves untouched cascade tiles for time-slicing.
    fn create_shadow_pass(&mut self) -> Result<(), String> {
        let map_side = self.look.map_side;
        let depth = VkAttachmentDescription {
            flags: 0,
            format: self.depth_format,
            samples: 1,
            load_op: ATTACHMENT_LOAD_OP_CLEAR,
            store_op: ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_UNDEFINED,
            final_layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL,
        };
        let depth_ref = VkAttachmentReference { attachment: 0, layout: IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
        let subpass = VkSubpassDescription {
            flags: 0,
            pipeline_bind_point: PIPELINE_BIND_POINT_GRAPHICS,
            input_attachment_count: 0,
            p_input_attachments: null(),
            color_attachment_count: 0,
            p_color_attachments: null(),
            p_resolve_attachments: null(),
            p_depth_stencil_attachment: &depth_ref,
            preserve_attachment_count: 0,
            p_preserve_attachments: null(),
        };
        let tests = PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT | PIPELINE_STAGE_LATE_FRAGMENT_TESTS_BIT;
        let deps: [VkSubpassDependency; 2] = [
            // the last frame has to be done reading the maps before they are written again
            VkSubpassDependency { src_subpass: SUBPASS_EXTERNAL, dst_subpass: 0, src_stage_mask: PIPELINE_STAGE_FRAGMENT_SHADER_BIT, dst_stage_mask: tests, src_access_mask: ACCESS_SHADER_READ_BIT, dst_access_mask: ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT, dependency_flags: 0 },
            // and they have to be written before this frame (the next command buffer) reads them
            VkSubpassDependency { src_subpass: 0, dst_subpass: SUBPASS_EXTERNAL, src_stage_mask: tests, dst_stage_mask: PIPELINE_STAGE_FRAGMENT_SHADER_BIT, src_access_mask: ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT, dst_access_mask: ACCESS_SHADER_READ_BIT, dependency_flags: 0 },
        ];
        let info = VkRenderPassCreateInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: null(),
            flags: 0,
            attachment_count: 1,
            p_attachments: &depth,
            subpass_count: 1,
            p_subpasses: &subpass,
            dependency_count: 2,
            p_dependencies: deps.as_ptr(),
        };
        let mut pass: u64 = 0;
        // SAFETY: valid device; the info and everything it points to live until the call returns
        let r = unsafe { vkCreateRenderPass(self.device, &info, null(), &mut pass) };
        vk("vkCreateRenderPass", r)?;
        self.look.pass = pass;

        let depth_keep = VkAttachmentDescription {
            flags: 0,
            format: self.depth_format,
            samples: 1,
            load_op: ATTACHMENT_LOAD_OP_LOAD,
            store_op: ATTACHMENT_STORE_OP_STORE,
            stencil_load_op: ATTACHMENT_LOAD_OP_DONT_CARE,
            stencil_store_op: ATTACHMENT_STORE_OP_DONT_CARE,
            initial_layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL,
            final_layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL,
        };
        let deps_keep: [VkSubpassDependency; 2] = [
            VkSubpassDependency { src_subpass: SUBPASS_EXTERNAL, dst_subpass: 0, src_stage_mask: PIPELINE_STAGE_FRAGMENT_SHADER_BIT, dst_stage_mask: tests, src_access_mask: ACCESS_SHADER_READ_BIT, dst_access_mask: ACCESS_DEPTH_STENCIL_ATTACHMENT_READ_BIT | ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT, dependency_flags: 0 },
            VkSubpassDependency { src_subpass: 0, dst_subpass: SUBPASS_EXTERNAL, src_stage_mask: tests, dst_stage_mask: PIPELINE_STAGE_FRAGMENT_SHADER_BIT, src_access_mask: ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT, dst_access_mask: ACCESS_SHADER_READ_BIT, dependency_flags: 0 },
        ];
        let info_keep = VkRenderPassCreateInfo {
            s_type: STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO,
            p_next: null(),
            flags: 0,
            attachment_count: 1,
            p_attachments: &depth_keep,
            subpass_count: 1,
            p_subpasses: &subpass,
            dependency_count: 2,
            p_dependencies: deps_keep.as_ptr(),
        };
        let mut pass_keep: u64 = 0;
        // SAFETY: valid device; the info and everything it points to live until the call returns
        let r = unsafe { vkCreateRenderPass(self.device, &info_keep, null(), &mut pass_keep) };
        vk("vkCreateRenderPass", r)?;
        self.look.pass_keep = pass_keep;

        let views: [u64; 1] = [self.look.view];
        let finfo = VkFramebufferCreateInfo {
            s_type: STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO,
            p_next: null(),
            flags: 0,
            render_pass: pass,
            attachment_count: 1,
            p_attachments: views.as_ptr(),
            width: map_side as u32,
            height: map_side as u32,
            layers: 1,
        };
        let mut fb: u64 = 0;
        // SAFETY: the view belongs to this device and matches the render pass
        let r = unsafe { vkCreateFramebuffer(self.device, &finfo, null(), &mut fb) };
        vk("vkCreateFramebuffer", r)?;
        self.look.framebuffer = fb;

        let mut finfo_keep = finfo;
        finfo_keep.render_pass = pass_keep;
        let mut fb_keep: u64 = 0;
        // SAFETY: the view belongs to this device and matches pass_keep
        let r = unsafe { vkCreateFramebuffer(self.device, &finfo_keep, null(), &mut fb_keep) };
        vk("vkCreateFramebuffer", r)?;
        self.look.framebuffer_keep = fb_keep;
        Ok(())
    }

    // The descriptor sets (0: shadow maps, 1: uniform block, 2: time of day, 3: cloud shade, 4: FFT wind waves, 5: grass trample map, 6: snow deformation map, 7: spot shadow map) and the pipeline layout.
    fn create_look_set(&mut self) -> Result<(), String> {
        let frames = self.active_frames();
        let fc = frames as u32;
        let bindings: [VkDescriptorSetLayoutBinding; 8] = [
            VkDescriptorSetLayoutBinding { binding: 7, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 6, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 5, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 4, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 3, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 0, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 1, stage_flags: SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 1, descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: 1, stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
            VkDescriptorSetLayoutBinding { binding: 2, descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: 1, stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, p_immutable_samplers: null() },
        ];
        let sl_info = VkDescriptorSetLayoutCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, p_next: null(), flags: 0, binding_count: 8, p_bindings: bindings.as_ptr() };
        let mut set_layout: u64 = 0;
        // SAFETY: valid device; `bindings` outlives the call
        let r = unsafe { vkCreateDescriptorSetLayout(self.device, &sl_info, null(), &mut set_layout) };
        vk("vkCreateDescriptorSetLayout", r)?;
        self.look.set_layout = set_layout;
        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, offset: 0, size: FRAME_PUSH_BYTES };
        let sets: [u64; 1] = [set_layout];
        let linfo = VkPipelineLayoutCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: null(),
            flags: 0,
            set_layout_count: 1,
            p_set_layouts: sets.as_ptr(),
            push_constant_range_count: 1,
            p_push_constant_ranges: &range,
        };
        let mut layout: u64 = 0;
        // SAFETY: valid device; `linfo`, `sets` and `range` outlive the call
        let r = unsafe { vkCreatePipelineLayout(self.device, &linfo, null(), &mut layout) };
        vk("vkCreatePipelineLayout", r)?;
        self.look.layout = layout;
        let sizes: [VkDescriptorPoolSize; 2] = [
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, descriptor_count: 6 * fc },
            VkDescriptorPoolSize { type_: DESCRIPTOR_TYPE_UNIFORM_BUFFER, descriptor_count: 2 * fc },
        ];
        let pinfo = VkDescriptorPoolCreateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, p_next: null(), flags: 0, max_sets: fc, pool_size_count: 2, p_pool_sizes: sizes.as_ptr() };
        let mut pool: u64 = 0;
        // SAFETY: valid device; `pinfo` and `sizes` outlive the call
        let r = unsafe { vkCreateDescriptorPool(self.device, &pinfo, null(), &mut pool) };
        vk("vkCreateDescriptorPool", r)?;
        self.look.pool = pool;
        let set_layouts: [u64; FRAMES] = [set_layout; FRAMES];
        let ainfo = VkDescriptorSetAllocateInfo { s_type: STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, p_next: null(), descriptor_pool: pool, descriptor_set_count: fc, p_set_layouts: set_layouts.as_ptr() };
        let mut alloc_sets: [u64; FRAMES] = [0; FRAMES];
        // SAFETY: valid device; the pool has room for `fc` sets, `set_layouts` outlives the call
        let r = unsafe { vkAllocateDescriptorSets(self.device, &ainfo, alloc_sets.as_mut_ptr()) };
        vk("vkAllocateDescriptorSets", r)?;
        self.look.set = alloc_sets;
        self.look.set_count = frames;

        let iinfo = VkDescriptorImageInfo { sampler: self.look.sampler, image_view: self.look.view, image_layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL };
        let spinfo = VkDescriptorImageInfo { sampler: self.look.sampler, image_view: self.look.spot_view, image_layout: IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL };
        let day_bytes = (DAY_FLOATS * 4) as u64;
        for s in 0..frames {
            let (b, m, _f) = self.create_buffer(BLOCK_BYTES as u64, BUFFER_USAGE_UNIFORM_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            self.look.block_buf[s] = b;
            self.look.block_mem[s] = m;
            self.look.block_ptr[s] = self.map(m)?;
            // SAFETY: the buffer is mapped whole and holds BLOCK_BYTES bytes
            unsafe { std::ptr::write_bytes(self.look.block_ptr[s], 0u8, BLOCK_BYTES) };

            let (db, dm, _df) = self.create_buffer(day_bytes, BUFFER_USAGE_UNIFORM_BUFFER_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            self.look.day_buf[s] = db;
            self.look.day_mem[s] = dm;
            self.look.day_ptr[s] = self.map(dm)?;
            // SAFETY: the buffer is mapped whole and holds day_bytes bytes
            unsafe { std::ptr::write_bytes(self.look.day_ptr[s], 0u8, day_bytes as usize) };

            let binfo = VkDescriptorBufferInfo { buffer: b, offset: 0, range: BLOCK_BYTES as u64 };
            let dinfo = VkDescriptorBufferInfo { buffer: db, offset: 0, range: day_bytes };
            let writes: [VkWriteDescriptorSet; 4] = [
                VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: alloc_sets[s], dst_binding: 0, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, p_image_info: &iinfo, p_buffer_info: null(), p_texel_buffer_view: null() },
                VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: alloc_sets[s], dst_binding: 1, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER, p_image_info: null(), p_buffer_info: &binfo, p_texel_buffer_view: null() },
                VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: alloc_sets[s], dst_binding: 2, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_UNIFORM_BUFFER, p_image_info: null(), p_buffer_info: &dinfo, p_texel_buffer_view: null() },
                VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: alloc_sets[s], dst_binding: 7, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, p_image_info: &spinfo, p_buffer_info: null(), p_texel_buffer_view: null() },
            ];
            // SAFETY: valid device; the set is not in use (nothing was recorded yet); the writes and what they point to outlive the call
            unsafe { vkUpdateDescriptorSets(self.device, 4, writes.as_ptr(), 0, null()) };
        }
        // no volumetric clouds, no shade: a texel of nothing, unless create_clouds puts its map there
        let none = self.texture_create(1, 1, FORMAT_R8G8B8A8_UNORM)?;
        self.look_shade(self.textures[none].view);
        // startup-baked 128x128 directional FFT wind-wave spectrum (130x130 with a 1-texel periodic border)
        let waves = self.texture_create(130, 130, FORMAT_R8G8B8A8_UNORM)?;
        let wdata = waves_fft_map();
        self.texture_upload(waves, &wdata)?;
        let winfo = VkDescriptorImageInfo { sampler: self.sampler, image_view: self.textures[waves].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL };
        for s in 0..frames {
            let write = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: alloc_sets[s], dst_binding: 4, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, p_image_info: &winfo, p_buffer_info: null(), p_texel_buffer_view: null() };
            // SAFETY: valid device; set not in use yet; write and winfo outlive the call
            unsafe { vkUpdateDescriptorSets(self.device, 1, &write, 0, null()) };
        }
        // persistent toroidal 128x128 RGBA8 grass trample map (linear, repeat wrap)
        let tsinfo = VkSamplerCreateInfo {
            s_type: STRUCTURE_TYPE_SAMPLER_CREATE_INFO,
            p_next: null(),
            flags: 0,
            mag_filter: FILTER_LINEAR,
            min_filter: FILTER_LINEAR,
            mipmap_mode: SAMPLER_MIPMAP_MODE_NEAREST,
            address_mode_u: SAMPLER_ADDRESS_MODE_REPEAT,
            address_mode_v: SAMPLER_ADDRESS_MODE_REPEAT,
            address_mode_w: SAMPLER_ADDRESS_MODE_REPEAT,
            mip_lod_bias: 0.0,
            anisotropy_enable: FALSE,
            max_anisotropy: 1.0,
            compare_enable: FALSE,
            compare_op: COMPARE_OP_ALWAYS,
            min_lod: 0.0,
            max_lod: 0.0,
            border_color: BORDER_COLOR_FLOAT_TRANSPARENT_BLACK,
            unnormalized_coordinates: FALSE,
        };
        let mut trample_sampler: u64 = 0;
        // SAFETY: valid device and info
        let r = unsafe { vkCreateSampler(self.device, &tsinfo, null(), &mut trample_sampler) };
        vk("vkCreateSampler", r)?;
        self.look.trample_sampler = trample_sampler;
        let trample_tex = self.texture_create(TRAMPLE_SIDE as i32, TRAMPLE_SIDE as i32, FORMAT_R8G8B8A8_UNORM)?;
        let mut init = vec![0u8; TRAMPLE_BYTES];
        let mut k = 0;
        while k < TRAMPLE_BYTES {
            init[k] = 128;
            init[k + 1] = 128;
            init[k + 2] = 0;
            init[k + 3] = 255;
            k += 4;
        }
        self.texture_upload(trample_tex, &init)?;
        self.look.trample_tex = trample_tex;
        self.look.trample_cpu = init;
        let tinfo = VkDescriptorImageInfo { sampler: trample_sampler, image_view: self.textures[trample_tex].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL };
        for s in 0..frames {
            let (tb, tm, _tf) = self.create_buffer(TRAMPLE_BYTES as u64, BUFFER_USAGE_TRANSFER_SRC_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            self.look.trample_buf[s] = tb;
            self.look.trample_mem[s] = tm;
            self.look.trample_ptr[s] = self.map(tm)?;
            let write = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: alloc_sets[s], dst_binding: 5, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, p_image_info: &tinfo, p_buffer_info: null(), p_texel_buffer_view: null() };
            // SAFETY: valid device; set not in use yet; write and tinfo outlive the call
            unsafe { vkUpdateDescriptorSets(self.device, 1, &write, 0, null()) };
        }
        // persistent toroidal 512x512 RGBA8 snow deformation map (linear, repeat wrap)
        let snow_tex = self.texture_create(SNOW_SIDE as i32, SNOW_SIDE as i32, FORMAT_R8G8B8A8_UNORM)?;
        let mut sinit = vec![0u8; SNOW_BYTES];
        let mut sk = 0;
        while sk < SNOW_BYTES {
            sinit[sk] = 0;
            sinit[sk + 1] = 0;
            sinit[sk + 2] = 0;
            sinit[sk + 3] = 128;
            sk += 4;
        }
        self.texture_upload(snow_tex, &sinit)?;
        self.look.snow_tex = snow_tex;
        self.look.snow_cpu = sinit;
        let sinfo = VkDescriptorImageInfo { sampler: trample_sampler, image_view: self.textures[snow_tex].view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL };
        for s in 0..frames {
            let (sb, sm, _sf) = self.create_buffer(SNOW_BYTES as u64, BUFFER_USAGE_TRANSFER_SRC_BIT, MEMORY_PROPERTY_HOST_VISIBLE_BIT | MEMORY_PROPERTY_HOST_COHERENT_BIT, 0)?;
            self.look.snow_buf[s] = sb;
            self.look.snow_mem[s] = sm;
            self.look.snow_ptr[s] = self.map(sm)?;
            let write = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: alloc_sets[s], dst_binding: 6, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, p_image_info: &sinfo, p_buffer_info: null(), p_texel_buffer_view: null() };
            // SAFETY: valid device; set not in use yet; write and sinfo outlive the call
            unsafe { vkUpdateDescriptorSets(self.device, 1, &write, 0, null()) };
        }
        Ok(())
    }

    // Updates the CPU copy of the persistent 128x128 RGBA8 grass trample map; call before begin_frame.
    pub fn look_trample(&mut self, data: &[u8]) {
        if !self.look.on || data.len() != TRAMPLE_BYTES {
            return;
        }
        self.look.trample_cpu.copy_from_slice(data);
        self.look.trample_dirty = true;
    }

    // Records a copy of the grass trample map into the frame's command buffer (outside a render pass).
    pub(super) fn record_trample(&mut self) {
        let slot = self.frame_slot;
        if !self.look.on || !self.look.trample_dirty || self.look.trample_buf[slot] == 0 {
            return;
        }
        self.look.trample_dirty = false;
        let ptr = self.look.trample_ptr[slot];
        // SAFETY: the staging buffer is mapped whole (TRAMPLE_BYTES) and this slot's prior frame has completed
        unsafe { std::ptr::copy_nonoverlapping(self.look.trample_cpu.as_ptr(), ptr, TRAMPLE_BYTES) };
        let image = self.textures[self.look.trample_tex].image;
        let buffer = self.look.trample_buf[slot];
        let range = VkImageSubresourceRange { aspect_mask: IMAGE_ASPECT_COLOR_BIT, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let to_dst = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_SHADER_READ_BIT,
            dst_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            old_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
            new_layout: IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            image: image,
            subresource_range: range,
        };
        let to_read = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            dst_access_mask: ACCESS_SHADER_READ_BIT,
            old_layout: IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            new_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            image: image,
            subresource_range: range,
        };
        let region = VkBufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 },
            image_offset: VkOffset3D { x: 0, y: 0, z: 0 },
            image_extent: extent3(TRAMPLE_SIDE as i32, TRAMPLE_SIDE as i32),
        };
        let shader_stages = PIPELINE_STAGE_VERTEX_SHADER_BIT | PIPELINE_STAGE_FRAGMENT_SHADER_BIT;
        // SAFETY: recording outside a render pass; image is in SHADER_READ_ONLY_OPTIMAL; buffer holds TRAMPLE_BYTES
        unsafe {
            vkCmdPipelineBarrier(self.cmd, shader_stages, PIPELINE_STAGE_TRANSFER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_dst);
            vkCmdCopyBufferToImage(self.cmd, buffer, image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &region);
            vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_TRANSFER_BIT, shader_stages, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_read);
        }
    }

    // Updates the CPU copy of the persistent 512x512 RGBA8 snow deformation map; call before begin_frame.
    pub fn look_snow(&mut self, data: &[u8]) {
        if !self.look.on || data.len() != SNOW_BYTES {
            return;
        }
        self.look.snow_cpu.copy_from_slice(data);
        self.look.snow_dirty = true;
    }

    // Records a copy of the snow deformation map into the frame's command buffer (outside a render pass).
    pub(super) fn record_snow(&mut self) {
        let slot = self.frame_slot;
        if !self.look.on || !self.look.snow_dirty || self.look.snow_buf[slot] == 0 {
            return;
        }
        self.look.snow_dirty = false;
        let ptr = self.look.snow_ptr[slot];
        // SAFETY: the staging buffer is mapped whole (SNOW_BYTES) and this slot's prior frame has completed
        unsafe { std::ptr::copy_nonoverlapping(self.look.snow_cpu.as_ptr(), ptr, SNOW_BYTES) };
        let image = self.textures[self.look.snow_tex].image;
        let buffer = self.look.snow_buf[slot];
        let range = VkImageSubresourceRange { aspect_mask: IMAGE_ASPECT_COLOR_BIT, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
        let to_dst = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_SHADER_READ_BIT,
            dst_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            old_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
            new_layout: IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            image: image,
            subresource_range: range,
        };
        let to_read = VkImageMemoryBarrier {
            s_type: STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER,
            p_next: null(),
            src_access_mask: ACCESS_TRANSFER_WRITE_BIT,
            dst_access_mask: ACCESS_SHADER_READ_BIT,
            old_layout: IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,
            new_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL,
            src_queue_family_index: QUEUE_FAMILY_IGNORED,
            dst_queue_family_index: QUEUE_FAMILY_IGNORED,
            image: image,
            subresource_range: range,
        };
        let region = VkBufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: VkImageSubresourceLayers { aspect_mask: IMAGE_ASPECT_COLOR_BIT, mip_level: 0, base_array_layer: 0, layer_count: 1 },
            image_offset: VkOffset3D { x: 0, y: 0, z: 0 },
            image_extent: extent3(SNOW_SIDE as i32, SNOW_SIDE as i32),
        };
        let shader_stages = PIPELINE_STAGE_VERTEX_SHADER_BIT | PIPELINE_STAGE_FRAGMENT_SHADER_BIT;
        // SAFETY: recording outside a render pass; image is in SHADER_READ_ONLY_OPTIMAL; buffer holds SNOW_BYTES
        unsafe {
            vkCmdPipelineBarrier(self.cmd, shader_stages, PIPELINE_STAGE_TRANSFER_BIT, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_dst);
            vkCmdCopyBufferToImage(self.cmd, buffer, image, IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &region);
            vkCmdPipelineBarrier(self.cmd, PIPELINE_STAGE_TRANSFER_BIT, shader_stages, 0, 0, std::ptr::null(), 0, std::ptr::null(), 1, &to_read);
        }
    }

    // The map of the volumetric clouds' shade that the look's shaders read. The sets are not in use.
    pub(super) fn look_shade(&mut self, view: u64) {
        let sampler = if self.look.trample_sampler != 0 { self.look.trample_sampler } else { self.sampler };
        let iinfo = VkDescriptorImageInfo { sampler: sampler, image_view: view, image_layout: IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL };
        for s in 0..self.look.set_count {
            let write = VkWriteDescriptorSet { s_type: STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, p_next: null(), dst_set: self.look.set[s], dst_binding: 3, dst_array_element: 0, descriptor_count: 1, descriptor_type: DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, p_image_info: &iinfo, p_buffer_info: null(), p_texel_buffer_view: null() };
            // SAFETY: valid device; no frame that reads the set has been recorded yet; the write and the info outlive the call
            unsafe { vkUpdateDescriptorSets(self.device, 1, &write, 0, null()) };
        }
    }

    // The look's sets and their layout, for the clouds' pipelines.
    pub(super) fn look_set(&self) -> (u64, [u64; FRAMES]) {
        (self.look.set_layout, self.look.set)
    }

    fn create_look_pipelines(&mut self) -> Result<(), String> {
        self.look.modules[1] = self.shader_module(&spv::LOOK_WORLD_VERT)?;
        self.look.modules[2] = self.shader_module(&spv::LOOK_HORDE_VERT)?;
        self.look.modules[3] = self.shader_module(&spv::LOOK_TREE_VERT)?;
        self.look.modules[6] = self.shader_module(&spv::SHADOW_VERT)?;
        self.look.modules[7] = self.shader_module(&spv::SHADOW_HORDE_VERT)?;
        self.look.modules[8] = self.shader_module(&spv::PLANT_VERT)?;
        self.look.modules[10] = self.shader_module(&spv::PEOPLE_VERT)?;
        self.look.modules[11] = self.shader_module(&spv::PEOPLE_SHADOW_VERT)?;
        let grove = self.grove_modules()?;
        self.look.modules[12] = grove.0;
        self.look.modules[13] = grove.1;
        self.look.modules[14] = self.shader_module(&spv::WATER_VERT)?;
        let range = VkPushConstantRange { stage_flags: SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, offset: 0, size: FRAME_PUSH_BYTES };
        let sets: [u64; 2] = [self.set_layout, self.look.set_layout];
        let linfo = VkPipelineLayoutCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO,
            p_next: null(),
            flags: 0,
            set_layout_count: 2,
            p_set_layouts: sets.as_ptr(),
            push_constant_range_count: 1,
            p_push_constant_ranges: &range,
        };
        let mut layout: u64 = 0;
        // SAFETY: valid device; `linfo`, `sets` and `range` outlive the call
        let r = unsafe { vkCreatePipelineLayout(self.device, &linfo, null(), &mut layout) };
        vk("vkCreatePipelineLayout", r)?;
        self.look.far_layout = layout;
        let mut pipes = [0u64; LOOK_PIPES];
        let made = self.make_look_pipelines(0, 0, 0, 0, [0, 0], [0, 0], 0, 0, 0, [0, 0], [0, 0], 0, layout, &SHADOWS, &mut pipes);
        // a failed call may still have made some of them, so keep whatever handles there are
        self.look.pipes = pipes;
        made
    }

    // The pipelines for a frame that has no time of day, made at the first such frame: a program with a time (the game) never draws one, and
    // these are half of all that a browser has to compile before the first picture.
    pub(super) fn look_ready(&mut self) -> Result<(), String> {
        if !self.look.on || self.look.day_on || self.look.pipes[P_WORLD] != 0 {
            return Ok(());
        }
        self.look.modules[0] = self.shader_module(&spv::LOOK_FRAG)?;
        self.look.modules[4] = self.shader_module(&spv::LOOK_SKY_FRAG)?;
        self.look.modules[5] = self.shader_module(&spv::LOOK_FAR_FRAG)?;
        self.look.modules[9] = self.shader_module(&spv::LOOK_ROAD_FRAG)?;
        self.look.modules[15] = self.shader_module(&spv::WATER_THROUGH_FRAG)?;
        self.look.modules[16] = self.shader_module(&spv::WATER_FRAG)?;
        self.look.modules[17] = self.shader_module(&spv::LOOK_MASK_FRAG)?;
        self.look.modules[18] = self.shader_module(&spv::PUFF_VERT)?;
        self.look.modules[19] = self.shader_module(&spv::PUFF_FRAG)?;
        self.look.modules[20] = self.shader_module(&spv::LOOK_THING_FRAG)?;
        self.look.modules[21] = self.shader_module(&spv::PLANT_FAR_VERT)?;
        self.look.modules[22] = self.shader_module(&spv::GLASS_FRAG)?;
        let m = self.look.modules;
        let mut pipes = self.look.pipes;
        let made = self.make_look_pipelines(m[17], m[0], m[20], 0, [m[8], m[20]], [m[21], m[20]], m[9], m[4], m[5], [m[15], m[16]], [m[18], m[19]], m[22], self.look.far_layout, &SCENERY[..SCENERY.len() - 1], &mut pipes);
        self.look.pipes = pipes;
        made?;
        if self.cloud.on {
            self.cloud.create_look_pipes(self.device, self.pipeline_cache, self.post.scene_pass, self.samples, self.modules[2], clouds::LOOK)?;
        }
        Ok(())
    }

    // The pipelines `which` of the look into `pipes`, with these fragment shaders: the world where some of it is let through, the world that is
    // solid, what is drawn as instances and has no walls, leaves, both shaders of normal plants, both shaders of the plants through a scope, distant roads, the sky, the far pass, water,
    // and both shaders of the puffs, plus the see-through glass pass.
    fn make_look_pipelines(&mut self, frag_world: u64, frag_opaque: u64, frag_thing: u64, leaves: u64, plants: [u64; 2], plants_far: [u64; 2], road: u64, sky: u64, far: u64, water: [u64; 2], puff: [u64; 2], glass: u64, far_layout: u64, which: &[usize], pipes: &mut [u64; LOOK_PIPES]) -> Result<(), String> {
        let m = self.look.modules;
        let (v, f) = (SHADER_STAGE_VERTEX_BIT, SHADER_STAGE_FRAGMENT_BIT);
        let s_sky: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, self.modules[2]), stage(f, sky)];
        let s_world: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[1]), stage(f, frag_world)];
        let s_world_opaque: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[1]), stage(f, frag_opaque)];
        let s_lid: [VkPipelineShaderStageCreateInfo; 1] = [stage(v, m[1])];
        let s_horde: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[2]), stage(f, frag_thing)];
        let s_trees: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[3]), stage(f, frag_thing)];
        let s_roads: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[3]), stage(f, road)];
        let s_far: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, self.modules[2]), stage(f, far)];
        let s_plants: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, plants[0]), stage(f, plants[1])];
        let s_plants_far: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, plants_far[0]), stage(f, plants_far[1])];
        let s_shadow: [VkPipelineShaderStageCreateInfo; 1] = [stage(v, m[6])];
        let s_shadow_horde: [VkPipelineShaderStageCreateInfo; 1] = [stage(v, m[7])];

        let s_people: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[10]), stage(f, frag_thing)];
        let s_shadow_people: [VkPipelineShaderStageCreateInfo; 1] = [stage(v, m[11])];

        let s_grove: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[12]), stage(f, frag_thing)];
        let s_leaves: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[12]), stage(f, leaves)];
        let s_shadow_grove: [VkPipelineShaderStageCreateInfo; 1] = [stage(v, m[13])];

        let s_through: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[14]), stage(f, water[0])];
        let s_water: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[14]), stage(f, water[1])];

        let s_puff: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, puff[0]), stage(f, puff[1])];
        let s_glass: [VkPipelineShaderStageCreateInfo; 2] = [stage(v, m[1]), stage(f, glass)];

        // the vertex layouts of the scenery, the crowd and the stand-ins (as gpu.rs has them)
        let per_vertex = VkVertexInputBindingDescription { binding: 0, stride: VERTEX_BYTES as u32, input_rate: VERTEX_INPUT_RATE_VERTEX };
        let b_world: [VkVertexInputBindingDescription; 1] = [per_vertex];
        let b_horde: [VkVertexInputBindingDescription; 2] = [per_vertex, VkVertexInputBindingDescription { binding: 1, stride: INSTANCE_BYTES as u32, input_rate: VERTEX_INPUT_RATE_INSTANCE }];
        let b_trees: [VkVertexInputBindingDescription; 2] = [per_vertex, VkVertexInputBindingDescription { binding: 1, stride: TREE_INSTANCE_BYTES as u32, input_rate: VERTEX_INPUT_RATE_INSTANCE }];
        let a_pos = attr(0, 0, FORMAT_R32G32B32_SFLOAT, 0);
        let a_normal = attr(1, 0, FORMAT_R8G8B8A8_SNORM, 12);
        let a_color = attr(2, 0, FORMAT_R8G8B8A8_UNORM, 16);
        let rows = [attr(3, 1, FORMAT_R32G32B32A32_SFLOAT, 0), attr(4, 1, FORMAT_R32G32B32A32_SFLOAT, 16), attr(5, 1, FORMAT_R32G32B32A32_SFLOAT, 32)];
        let a_world: [VkVertexInputAttributeDescription; 3] = [a_pos, a_normal, a_color];
        let a_horde: [VkVertexInputAttributeDescription; 7] = [a_pos, a_normal, a_color, rows[0], rows[1], rows[2], attr(6, 1, FORMAT_R8G8B8A8_UNORM, 48)];
        let a_trees: [VkVertexInputAttributeDescription; 5] = [a_pos, a_normal, a_color, attr(3, 1, FORMAT_R16G16B16A16_UNORM, 0), attr(4, 1, FORMAT_R8G8B8A8_UNORM, 8)];
        let a_shadow: [VkVertexInputAttributeDescription; 2] = [a_pos, a_normal];
        let a_shadow_horde: [VkVertexInputAttributeDescription; 4] = [a_pos, rows[0], rows[1], rows[2]];
        // the dressed crowd reads its colour bytes in the shadow pass too
        let a_shadow_people: [VkVertexInputAttributeDescription; 6] = [a_pos, a_color, rows[0], rows[1], rows[2], attr(6, 1, FORMAT_R8G8B8A8_UNORM, 48)];
        let in_shadow_people = vertex_input(&b_horde, &a_shadow_people);
        // the branching trees: their shadows read all of it too, a blade's corners are in the colour bytes
        let b_grove: [VkVertexInputBindingDescription; 2] = [per_vertex, VkVertexInputBindingDescription { binding: 1, stride: GROVE_INSTANCE_BYTES as u32, input_rate: VERTEX_INPUT_RATE_INSTANCE }];
        let a_grove: [VkVertexInputAttributeDescription; 7] = [a_pos, a_normal, a_color, rows[0], rows[1], attr(5, 1, FORMAT_R8G8B8A8_UNORM, 32), attr(6, 1, FORMAT_R8G8B8A8_UNORM, 36)];
        let in_grove = vertex_input(&b_grove, &a_grove);
        // dust, smoke and flames: nothing per vertex, a record an instance (mesh.rs Puff)
        let b_puff: [VkVertexInputBindingDescription; 1] = [VkVertexInputBindingDescription { binding: 0, stride: PUFF_BYTES as u32, input_rate: VERTEX_INPUT_RATE_INSTANCE }];
        let a_puff: [VkVertexInputAttributeDescription; 3] = [attr(0, 0, FORMAT_R32G32B32A32_SFLOAT, 0), attr(1, 0, FORMAT_R32G32B32_SFLOAT, 16), attr(2, 0, FORMAT_R8G8B8A8_UNORM, 28)];
        let in_puff = vertex_input(&b_puff, &a_puff);
        let in_none = vertex_input(&[], &[]);
        let in_world = vertex_input(&b_world, &a_world);
        let in_horde = vertex_input(&b_horde, &a_horde);
        let in_trees = vertex_input(&b_trees, &a_trees);
        let in_shadow = vertex_input(&b_world, &a_shadow);
        let in_shadow_horde = vertex_input(&b_horde, &a_shadow_horde);

        let assembly = VkPipelineInputAssemblyStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, p_next: null(), flags: 0, topology: PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, primitive_restart_enable: FALSE };
        // viewport and scissor are dynamic; these values are placeholders
        let viewport = VkViewport { x: 0.0, y: 0.0, width: self.width as f32, height: self.height as f32, min_depth: 0.0, max_depth: 1.0 };
        let scissor = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: self.width as u32, height: self.height as u32 } };
        let vstate = VkPipelineViewportStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, p_next: null(), flags: 0, viewport_count: 1, p_viewports: &viewport, scissor_count: 1, p_scissors: &scissor };
        let states: [u32; 3] = [DYNAMIC_STATE_VIEWPORT, DYNAMIC_STATE_SCISSOR, DYNAMIC_STATE_BLEND_CONSTANTS];
        let dyn2 = VkPipelineDynamicStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, p_next: null(), flags: 0, dynamic_state_count: 2, p_dynamic_states: states.as_ptr() };
        let dyn3 = VkPipelineDynamicStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, p_next: null(), flags: 0, dynamic_state_count: 3, p_dynamic_states: states.as_ptr() };
        let raster = VkPipelineRasterizationStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            depth_clamp_enable: FALSE,
            rasterizer_discard_enable: FALSE,
            polygon_mode: POLYGON_MODE_FILL,
            cull_mode: CULL_MODE_BACK_BIT,
            front_face: FRONT_FACE_COUNTER_CLOCKWISE,
            depth_bias_enable: FALSE,
            depth_bias_constant_factor: 0.0,
            depth_bias_clamp: 0.0,
            depth_bias_slope_factor: 0.0,
            line_width: 1.0,
        };
        let mut raster_screen = raster;
        raster_screen.cull_mode = CULL_MODE_NONE;
        // both sides of everything throw shadows (a roof is one sheet), pushed away from the sun by their slope
        let mut raster_shadow = raster_screen;
        raster_shadow.depth_bias_enable = TRUE;
        raster_shadow.depth_bias_slope_factor = 1.5;
        let samples = VkPipelineMultisampleStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            rasterization_samples: self.samples,
            sample_shading_enable: FALSE,
            min_sample_shading: 0.0,
            p_sample_mask: null(),
            alpha_to_coverage_enable: FALSE,
            alpha_to_one_enable: FALSE,
        };
        let mut samples_shadow = samples;
        samples_shadow.rasterization_samples = 1;
        let keep = VkStencilOpState { fail_op: STENCIL_OP_KEEP, pass_op: STENCIL_OP_KEEP, depth_fail_op: STENCIL_OP_KEEP, compare_op: COMPARE_OP_ALWAYS, compare_mask: 0, write_mask: 0, reference: 0 };
        let depth = VkPipelineDepthStencilStateCreateInfo {
            s_type: STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            depth_test_enable: TRUE,
            depth_write_enable: TRUE,
            depth_compare_op: COMPARE_OP_GREATER,
            depth_bounds_test_enable: FALSE,
            stencil_test_enable: FALSE,
            front: keep,
            back: keep,
            min_depth_bounds: 0.0,
            max_depth_bounds: 1.0,
        };
        let mut depth_none = depth;
        depth_none.depth_test_enable = FALSE;
        depth_none.depth_write_enable = FALSE;
        let mut depth_seen = depth; // see-through: tested, not written
        depth_seen.depth_write_enable = FALSE;
        let mut depth_again = depth_seen; // the second pass over the water: only the nearest surface, which the first one left in the depth, gives light
        depth_again.depth_compare_op = COMPARE_OP_GREATER_OR_EQUAL;
        let mut depth_far = depth; // the far pass writes the depth its shader gives
        depth_far.depth_compare_op = COMPARE_OP_ALWAYS;
        let mut depth_shadow = depth; // the nearest to the sun stays
        depth_shadow.depth_compare_op = COMPARE_OP_LESS_OR_EQUAL;
        let att = VkPipelineColorBlendAttachmentState {
            blend_enable: FALSE,
            src_color_blend_factor: BLEND_FACTOR_ONE,
            dst_color_blend_factor: BLEND_FACTOR_ZERO,
            color_blend_op: BLEND_OP_ADD,
            src_alpha_blend_factor: BLEND_FACTOR_ONE,
            dst_alpha_blend_factor: BLEND_FACTOR_ZERO,
            alpha_blend_op: BLEND_OP_ADD,
            color_write_mask: COLOR_COMPONENT_R_BIT | COLOR_COMPONENT_G_BIT | COLOR_COMPONENT_B_BIT | COLOR_COMPONENT_A_BIT,
        };
        let mut att_on = att;
        att_on.blend_enable = TRUE;
        att_on.src_color_blend_factor = BLEND_FACTOR_CONSTANT_ALPHA;
        att_on.dst_color_blend_factor = BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA;
        let blend = VkPipelineColorBlendStateCreateInfo { s_type: STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, p_next: null(), flags: 0, logic_op_enable: FALSE, logic_op: LOGIC_OP_COPY, attachment_count: 1, p_attachments: &att, blend_constants: [0.0; 4] };
        let mut blend_on = blend;
        blend_on.p_attachments = &att_on;
        let mut att_road = att; // by the shader's alpha; the picture's own alpha, the glow, stays
        att_road.blend_enable = TRUE;
        att_road.src_color_blend_factor = BLEND_SRC_ALPHA;
        att_road.dst_color_blend_factor = BLEND_ONE_MINUS_SRC_ALPHA;
        att_road.src_alpha_blend_factor = BLEND_FACTOR_ZERO;
        att_road.dst_alpha_blend_factor = BLEND_FACTOR_ONE;
        let mut blend_road = blend;
        blend_road.p_attachments = &att_road;
        let mut att_through = att; // what is there times what the water lets through; the glow stays
        att_through.blend_enable = TRUE;
        att_through.src_color_blend_factor = BLEND_FACTOR_ZERO;
        att_through.dst_color_blend_factor = BLEND_FACTOR_SRC_COLOR;
        att_through.src_alpha_blend_factor = BLEND_FACTOR_ZERO;
        att_through.dst_alpha_blend_factor = BLEND_FACTOR_ONE;
        let mut blend_through = blend;
        blend_through.p_attachments = &att_through;
        let mut att_water = att; // the water's own light on top; alpha attenuates underlying bed ambient_share
        att_water.blend_enable = TRUE;
        att_water.src_color_blend_factor = BLEND_FACTOR_ONE;
        att_water.dst_color_blend_factor = BLEND_FACTOR_ONE;
        att_water.src_alpha_blend_factor = BLEND_FACTOR_ZERO;
        att_water.dst_alpha_blend_factor = BLEND_ONE_MINUS_SRC_ALPHA;
        let mut blend_water = blend;
        blend_water.p_attachments = &att_water;
        let mut att_puff = att; // premultiplied colour over scene; alpha attenuates underlying ambient_share by puff transmittance
        att_puff.blend_enable = TRUE;
        att_puff.src_color_blend_factor = BLEND_FACTOR_ONE;
        att_puff.dst_color_blend_factor = BLEND_ONE_MINUS_SRC_ALPHA;
        att_puff.src_alpha_blend_factor = BLEND_FACTOR_ZERO;
        att_puff.dst_alpha_blend_factor = BLEND_ONE_MINUS_SRC_ALPHA;
        let mut blend_puff = blend;
        blend_puff.p_attachments = &att_puff;
        let mut att_glass = att; // premultiplied colour over the scene; destination alpha (glow/AO) stays untouched
        att_glass.blend_enable = TRUE;
        att_glass.src_color_blend_factor = BLEND_FACTOR_ONE;
        att_glass.dst_color_blend_factor = BLEND_ONE_MINUS_SRC_ALPHA;
        att_glass.color_blend_op = BLEND_OP_ADD;
        att_glass.src_alpha_blend_factor = BLEND_FACTOR_ZERO;
        att_glass.dst_alpha_blend_factor = BLEND_FACTOR_ONE;
        att_glass.alpha_blend_op = BLEND_OP_ADD;
        let mut blend_glass = blend;
        blend_glass.p_attachments = &att_glass;
        let mut att_lid = att;
        att_lid.color_write_mask = 0;
        let mut blend_lid = blend;
        blend_lid.p_attachments = &att_lid;
        let mut blend_none = blend;
        blend_none.attachment_count = 0;
        blend_none.p_attachments = null();

        let world = VkGraphicsPipelineCreateInfo {
            s_type: STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO,
            p_next: null(),
            flags: 0,
            stage_count: 2,
            p_stages: s_world.as_ptr(),
            p_vertex_input_state: &in_world,
            p_input_assembly_state: &assembly,
            p_tessellation_state: null(),
            p_viewport_state: &vstate,
            p_rasterization_state: &raster,
            p_multisample_state: &samples,
            p_depth_stencil_state: &depth,
            p_color_blend_state: &blend,
            p_dynamic_state: &dyn2 as *const VkPipelineDynamicStateCreateInfo as *const u8,
            layout: self.look.layout,
            render_pass: self.post.scene_pass,
            subpass: 0,
            base_pipeline_handle: 0,
            base_pipeline_index: -1,
        };
        let mut infos: [VkGraphicsPipelineCreateInfo; LOOK_PIPES] = [world; LOOK_PIPES];
        infos[P_SKY].p_stages = s_sky.as_ptr();
        infos[P_SKY].p_vertex_input_state = &in_none;
        infos[P_SKY].p_rasterization_state = &raster_screen;
        infos[P_SKY].p_depth_stencil_state = &depth_none;
        infos[P_HORDE].p_stages = s_horde.as_ptr();
        infos[P_HORDE].p_vertex_input_state = &in_horde;
        infos[P_BLEND].p_stages = s_world_opaque.as_ptr();
        infos[P_BLEND].p_depth_stencil_state = &depth_seen;
        infos[P_BLEND].subpass = self.cloud.overlay_subpass();
        infos[P_BLEND].p_color_blend_state = &blend_on;
        infos[P_BLEND].p_dynamic_state = &dyn3 as *const VkPipelineDynamicStateCreateInfo as *const u8;
        infos[P_TREES].p_stages = s_trees.as_ptr();
        infos[P_TREES].p_vertex_input_state = &in_trees;
        infos[P_ROADS].p_stages = s_roads.as_ptr();
        infos[P_ROADS].p_vertex_input_state = &in_trees;
        infos[P_ROADS].p_color_blend_state = &blend_road;
        // the plants' instance records are the stand-in trees' (mesh.rs TreeInstance); blades and leaves are seen from both sides
        infos[P_PLANTS].p_stages = s_plants.as_ptr();
        infos[P_PLANTS].p_vertex_input_state = &in_trees;
        infos[P_PLANTS].p_rasterization_state = &raster_screen;
        infos[P_PLANTS_FAR] = infos[P_PLANTS];
        infos[P_PLANTS_FAR].p_stages = s_plants_far.as_ptr();
        infos[P_FAR].p_stages = s_far.as_ptr();
        infos[P_FAR].p_vertex_input_state = &in_none;
        infos[P_FAR].p_rasterization_state = &raster_screen;
        infos[P_FAR].p_depth_stencil_state = &depth_far;
        infos[P_FAR].layout = far_layout;
        infos[P_PEOPLE].p_stages = s_people.as_ptr();
        infos[P_PEOPLE].p_vertex_input_state = &in_horde;
        infos[P_GROVE].p_stages = s_grove.as_ptr();
        infos[P_GROVE].p_vertex_input_state = &in_grove;
        infos[P_GROVE].p_rasterization_state = &raster_screen;
        infos[P_LEAVES] = infos[P_GROVE];
        infos[P_LEAVES].p_stages = s_leaves.as_ptr();
        infos[P_WATER_THROUGH].p_stages = s_through.as_ptr();
        infos[P_WATER_THROUGH].p_color_blend_state = &blend_through;
        infos[P_WATER].p_stages = s_water.as_ptr();
        infos[P_WATER].p_color_blend_state = &blend_water;
        infos[P_WATER].p_depth_stencil_state = &depth_again;
        infos[P_WATER_LID].stage_count = 1;
        infos[P_WATER_LID].p_stages = s_lid.as_ptr();
        infos[P_WATER_LID].p_color_blend_state = &blend_lid;
        infos[P_WATER_LID].p_rasterization_state = &raster_screen;
        infos[P_PUFF].p_stages = s_puff.as_ptr();
        infos[P_PUFF].p_vertex_input_state = &in_puff;
        infos[P_PUFF].p_rasterization_state = &raster_screen;
        infos[P_PUFF].p_depth_stencil_state = &depth_seen;
        infos[P_PUFF].subpass = self.cloud.overlay_subpass();
        infos[P_PUFF].p_color_blend_state = &blend_puff;
        infos[P_PUFF].p_dynamic_state = &dyn3 as *const VkPipelineDynamicStateCreateInfo as *const u8;
        infos[P_GLASS].p_stages = s_glass.as_ptr();
        infos[P_GLASS].p_vertex_input_state = &in_world;
        infos[P_GLASS].p_rasterization_state = &raster;
        infos[P_GLASS].p_depth_stencil_state = &depth_seen;
        infos[P_GLASS].subpass = self.cloud.overlay_subpass();
        infos[P_GLASS].p_color_blend_state = &blend_glass;
        infos[P_WIRES] = infos[P_ROADS];
        infos[P_WIRES].p_rasterization_state = &raster_screen;
        infos[P_WIRES].p_depth_stencil_state = &depth_seen;
        infos[P_WIRES].subpass = self.cloud.overlay_subpass();
        for k in [P_SHADOW, P_SHADOW_HORDE, P_SHADOW_PEOPLE, P_SHADOW_GROVE] {
            infos[k].stage_count = 1;
            infos[k].p_rasterization_state = &raster_shadow;
            infos[k].p_multisample_state = &samples_shadow;
            infos[k].p_depth_stencil_state = &depth_shadow;
            infos[k].p_color_blend_state = &blend_none;
            infos[k].render_pass = self.look.pass;
        }
        infos[P_SHADOW].p_stages = s_shadow.as_ptr();
        infos[P_SHADOW].p_vertex_input_state = &in_shadow;
        infos[P_SHADOW_HORDE].p_stages = s_shadow_horde.as_ptr();
        infos[P_SHADOW_HORDE].p_vertex_input_state = &in_shadow_horde;
        infos[P_SHADOW_PEOPLE].p_stages = s_shadow_people.as_ptr();
        infos[P_SHADOW_PEOPLE].p_vertex_input_state = &in_shadow_people;
        infos[P_SHADOW_GROVE].p_stages = s_shadow_grove.as_ptr();
        infos[P_SHADOW_GROVE].p_vertex_input_state = &in_grove;
        let mut active: [VkGraphicsPipelineCreateInfo; LOOK_PIPES] = [world; LOOK_PIPES];
        for i in 0..which.len() {
            active[i] = infos[which[i]];
        }
        let mut out = [0u64; LOOK_PIPES];
        // SAFETY: `active` and all it points to (locals above) live until the call returns; `out` has room for all of them
        let r = unsafe { vkCreateGraphicsPipelines(self.device, self.pipeline_cache, which.len() as u32, active.as_ptr(), null(), out.as_mut_ptr()) };
        for i in 0..which.len() {
            pipes[which[i]] = out[i];
        }
        vk("vkCreateGraphicsPipelines", r)
    }

    // The twin of one of the scenery pipelines.
    pub(super) fn look_pipe(&self, which: u32) -> u64 {
        let k = if which == BOUND_HORDE {
            P_HORDE
        } else if which == BOUND_BLEND {
            P_BLEND
        } else if which == BOUND_TREES {
            P_TREES
        } else if which == BOUND_ROADS {
            P_ROADS
        } else if which == BOUND_WIRES {
            P_WIRES
        } else if which == BOUND_PLANTS {
            P_PLANTS
        } else if which == BOUND_PLANTS_FAR {
            P_PLANTS_FAR
        } else if which == BOUND_LEAVES && self.look.day_on {
            P_LEAVES
        } else if which == BOUND_GROVE || which == BOUND_LEAVES {
            P_GROVE
        } else if which == BOUND_PEOPLE {
            P_PEOPLE
        } else if which == BOUND_PUFF {
            P_PUFF
        } else {
            P_WORLD
        };
        self.look_timed(k)
    }

    fn look_timed(&self, k: usize) -> u64 {
        if self.look.day_on {
            self.look.day_pipes[k]
        } else {
            self.look.pipes[k]
        }
    }

    pub(super) fn look_sky_pipe(&self) -> u64 {
        self.look_timed(P_SKY)
    }

    pub(super) fn look_far_pipe(&self) -> u64 {
        self.look_timed(P_FAR)
    }

    pub(super) fn look_day_on(&self) -> bool {
        self.look.day_on
    }

    // Current tone parameters for post_bright/post_compose: (exposure, night, shadow_strength).
    pub(super) fn look_tone(&self) -> (f32, f32, f32) {
        if self.look.day_on && self.look.day.len() >= 16 {
            (self.look.day[15], self.look.day[3], self.look.day[11])
        } else {
            (0.47, 0.0, 1.0)
        }
    }

    // The look's set for the far pass, whose own set is set 0 and was just bound.
    pub(super) fn look_bind_far(&mut self) {
        let sets: [u64; 1] = [self.look.set[self.frame_slot]];
        // SAFETY: recording; the layout has the far set's layout as set 0, so that one stays bound, and the look's as set 1
        unsafe { vkCmdBindDescriptorSets(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.look.far_layout, 1, 1, sets.as_ptr(), 0, std::ptr::null()) };
    }

    // The look's descriptor set, for the pipeline that was just bound (the far pass binds another in its place).
    pub(super) fn look_bind_set(&mut self) {
        let sets: [u64; 1] = [self.look.set[self.frame_slot]];
        // SAFETY: recording; the set was made for this layout, its image and buffer live as long as the renderer
        unsafe { vkCmdBindDescriptorSets(self.cmd, PIPELINE_BIND_POINT_GRAPHICS, self.look.layout, 0, 1, sets.as_ptr(), 0, std::ptr::null()) };
        self.look_set_bound = true;
    }

    // The eye's place in the world (repeating), as the sky and the far pass want it.
    pub(super) fn look_eye(&self) -> [f32; 3] {
        [self.look.origin[0] + self.frame_pc[20], self.frame_pc[21], self.look.origin[1] + self.frame_pc[22]]
    }

    // As horde_draw for a dressed crowd: the pose region holds a figure whose colour bytes are regions of paint, dirt and blood, and each
    // instance's tint is its four look bytes (shaders/people.vert). Only with the look on; false if nothing was drawn.
    pub fn people_draw(&mut self, slot: usize, inst: &[HordeInstance]) -> bool {
        if !self.look.on {
            return false;
        }
        if !inst.is_empty() {
            let mut lo = Vec3::new(inst[0].row0[3], inst[0].row1[3], inst[0].row2[3]);
            let mut hi = lo;
            let mut max_s2: f32 = 0.0;
            for h in inst.iter() {
                let p = Vec3::new(h.row0[3], h.row1[3], h.row2[3]);
                lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
                hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
                let s0 = h.row0[0] * h.row0[0] + h.row0[1] * h.row0[1] + h.row0[2] * h.row0[2];
                let s1 = h.row1[0] * h.row1[0] + h.row1[1] * h.row1[1] + h.row1[2] * h.row1[2];
                let s2 = h.row2[0] * h.row2[0] + h.row2[1] * h.row2[1] + h.row2[2] * h.row2[2];
                max_s2 = max_s2.max(s0.max(s1.max(s2)));
            }
            let center = (lo + hi) * 0.5;
            // Dressed figure meshes live in game units with ~0.01 model scale (up to ~250 game units / 2.5 renderer units).
            let s = max_s2.sqrt();
            let pad = if s < 0.1 { (250.0 * s).max(1.5) } else { 2.0 * s };
            let radius = (hi - center).length() + pad;
            self.look.pending_crowd_bounds = Some((center, radius));
        } else {
            self.look.pending_crowd_bounds = None;
        }
        let drawn = self.horde_draw_as(slot, inst, BOUND_PEOPLE);
        self.look.pending_crowd_bounds = None;
        drawn
    }

    // Draws one kind of plant: the mesh `shape` (upload_mesh) once for every instance of `batch` (upload_trees, whose records
    // shaders/plant.vert reads its own way), placed by `offset`. `time` (seconds) moves the wind; the plants have shrunk to nothing
    // `end` renderer units from the eye. Only with the look on; false if nothing was drawn.
    // `bends` false: the wind of the weather leaves them alone (stones). Of the records `most` are
    // drawn, from `first` on; `part` is the middle and the radius of the sphere they stand in if that is not the whole batch's.
    pub fn draw_plants(&mut self, shape: MeshId, batch: MeshId, offset: Vec3, time: f32, end: f32, bends: bool, first: u32, most: u32, part: Option<(Vec3, f32)>) -> bool {
        if !self.look.on || !self.in_frame || shape >= self.meshes.len() || batch >= self.meshes.len() || !self.meshes[shape].live || !self.meshes[batch].live {
            return false;
        }
        let count = if first < self.meshes[batch].vertices { (self.meshes[batch].vertices - first).min(most) } else { 0 };
        let verts = self.meshes[shape].vertices;
        if count == 0 || verts == 0 {
            return false;
        }
        let (middle, radius) = match part {
            Some(p) => p,
            None => (self.meshes[batch].center, self.meshes[batch].radius),
        };
        if !self.visible(middle + offset, radius) {
            self.stats.culled += 1;
            return false;
        }
        self.use_pipeline(BOUND_PLANTS);
        // the scenery's push constants, with the fog colour (which look.frag does not read) carrying what plant.vert needs
        let mut pc = self.frame_pc;
        pc[16] = offset.x;
        pc[17] = offset.y;
        pc[18] = offset.z;
        let at = self.look.wind_at();
        pc[27] = if bends { self.look.wind } else { 0.0 };
        pc[28] = time;
        pc[29] = at[0];
        pc[30] = at[1];
        pc[31] = end;
        // SAFETY: recording; pc is FRAME_PUSH_BYTES long
        unsafe { vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8) };
        let offs: [u64; 2] = [self.meshes[shape].offset, self.meshes[batch].offset + (first as u64) * (std::mem::size_of::<crate::mesh::TreeInstance>() as u64)];
        let bufs: [u64; 2] = [self.meshes[shape].buffer, self.meshes[batch].buffer];
        // SAFETY: recording with the plant pipeline bound; binding 0 holds `verts` vertices (the shape), binding 1 `count` records from `first` on
        unsafe {
            vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
            vkCmdDraw(self.cmd, verts, count, 0, 0);
        }
        self.bound_vb_block = usize::MAX;
        self.stats.draws += 1;
        self.stats.triangles += (verts / 3) * count;
        true
    }

    // The same through a scope (plant.vert with FAR): of the records of `batch` those in `runs` (first and how many each), all of one kind, which the caller has
    // found to be in view (box_in_view). `sight` is how much a distance counts, below 0 for what is not made of blades of grass; `grown` how
    // far the plants have come out of the ground, 0 to 1.
    pub fn draw_plants_far(&mut self, shape: MeshId, batch: MeshId, offset: Vec3, time: f32, sight: f32, grown: f32, bends: bool, runs: &[(u32, u32)]) -> bool {
        if !self.look.on || !self.in_frame || shape >= self.meshes.len() || batch >= self.meshes.len() || !self.meshes[shape].live || !self.meshes[batch].live {
            return false;
        }
        let (verts, all) = (self.meshes[shape].vertices, self.meshes[batch].vertices);
        if verts == 0 || !runs.iter().any(|r| r.1 > 0) {
            return false;
        }
        self.use_pipeline(BOUND_PLANTS_FAR);
        let mut pc = self.frame_pc;
        pc[16] = offset.x;
        pc[17] = grown;
        pc[18] = offset.z;
        let at = self.look.wind_at();
        pc[27] = if bends { self.look.wind } else { 0.0 };
        pc[28] = time;
        pc[29] = at[0];
        pc[30] = at[1];
        pc[31] = sight;
        let offs: [u64; 2] = [self.meshes[shape].offset, self.meshes[batch].offset];
        let bufs: [u64; 2] = [self.meshes[shape].buffer, self.meshes[batch].buffer];
        // SAFETY: recording with the plants' pipeline bound; pc is FRAME_PUSH_BYTES long; binding 0 holds the shape, binding 1 the batch
        unsafe {
            vkCmdPushConstants(self.cmd, self.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
            vkCmdBindVertexBuffers(self.cmd, 0, 2, bufs.as_ptr(), offs.as_ptr());
        }
        self.bound_vb_block = usize::MAX;
        for r in runs.iter() {
            let count = if r.0 < all { (all - r.0).min(r.1) } else { 0 };
            if count > 0 {
                // SAFETY: as above; the shape has `verts` vertices, and the records [r.0, r.0 + count) are the batch's
                unsafe { vkCmdDraw(self.cmd, verts, count, 0, r.0) };
                self.stats.draws += 1;
                self.stats.triangles += (verts / 3) * count;
            }
        }
        true
    }

    // At the start of a frame: where the four shadow maps lie. Each square's middle moves in whole texels, so that the edges of the
    // shadows do not crawl when the camera moves. When the sun turns, the grid of texels turns with it, but about the middle of the square
    // and not about the origin, which can be far off (the land is up to hundreds of units above it): there it would slide over all of
    // the ground by many texels a second. Away from the middle it still slides a little, so far edges creep and a few of their pixels flicker. In native windowed mode cascades 2 and 3
    // alternate updates while keeping their previous matrices/centers until refreshed; a replayed tape takes the same turns, so that its
    // pictures are the session's.
    pub(super) fn look_begin(&mut self, camera: &Camera, sun: Vec3) {
        self.look.casters.clear();
        self.look.pending_crowd_bounds = None;
        self.look.waters.clear();
        self.look.lids.clear();
        self.look.glasses.clear();
        let side = Vec3::new(0.0, 1.0, 0.0).cross(sun);
        let right = if side.length_sq() > 1.0e-6 { side.normalized() } else { Vec3::new(1.0, 0.0, 0.0) };
        let up = sun.cross(right);
        let (turned_right, turned_up) = if self.look.sun.length_sq() > 0.0 { (right - self.look.right, up - self.look.up) } else { (Vec3::ZERO, Vec3::ZERO) };
        self.look.right = right;
        self.look.up = up;
        self.look.sun = sun;

        let tile = self.look.tile as f32;
        let mut fresh_middle = [Vec3::ZERO; CASCADES];
        let mut fresh_clip = [[0.0f32; 16]; CASCADES];
        let mut fresh_texel = [0.0f32; CASCADES];
        for i in 0..CASCADES {
            let r = RADII[i];
            let texel = 2.0 * r / tile;
            let c = camera.position + camera.forward() * (r * 0.62);
            // the sun has turned the grid about the origin: it goes back to where it was at the middle of the square
            let mut p = self.look.phase[i];
            p[0] += c.dot(turned_right);
            p[1] += c.dot(turned_up);
            p[0] -= (p[0] / texel).floor() * texel;
            p[1] -= (p[1] / texel).floor() * texel;
            self.look.phase[i] = p;
            let a = ((c.dot(right) - p[0]) / texel).floor() * texel + p[0];
            let b = ((c.dot(up) - p[1]) / texel).floor() * texel + p[1];
            let d = c.dot(sun);
            fresh_middle[i] = right * a + up * b + sun * d;
            let deep = r + REACH_UP;
            // clip space: x and y -1 to 1 across the square, z 0 (towards the sun) to 1
            let mut m = [0.0f32; 16];
            m[0] = right.x / r;
            m[4] = right.y / r;
            m[8] = right.z / r;
            m[12] = -a / r;
            m[1] = up.x / r;
            m[5] = up.y / r;
            m[9] = up.z / r;
            m[13] = -b / r;
            let k = -0.5 / deep;
            m[2] = sun.x * k;
            m[6] = sun.y * k;
            m[10] = sun.z * k;
            m[14] = 0.5 - d * k;
            m[15] = 1.0;
            fresh_clip[i] = m;
            fresh_texel[i] = texel;
        }

        let full_update = !self.windowed
            || cfg!(target_arch = "wasm32")
            || !self.look.shadow_ready
            || self.look.origin != self.look.kept_origin // the kept matrices are for places from the origin
            || sun.dot(self.look.kept_sun) < 0.999999;
        let mut update = [true; CASCADES];
        let again = self.look.again && self.look.shadow_ready;
        self.look.again = false;
        if again {
            update = self.look.shadow_update;
        } else if !full_update {
            let jump2 = (fresh_middle[2] - self.look.kept_middle[2]).length() > 12.0;
            let jump3 = (fresh_middle[3] - self.look.kept_middle[3]).length() > 30.0;
            let even = (self.look.shadow_frame & 1) == 0;
            update[2] = even || jump2;
            update[3] = !even || jump3;
        }
        self.look.shadow_update = update;
        self.look.kept_sun = sun;
        self.look.kept_origin = self.look.origin;
        self.look.shadow_ready = true;
        if !again {
            self.look.shadow_frame = self.look.shadow_frame.wrapping_add(1);
        }

        let mut block = [0.0f32; BLOCK_BYTES / 4];
        for i in 0..CASCADES {
            if update[i] {
                self.look.kept_middle[i] = fresh_middle[i];
                self.look.kept_clip[i] = fresh_clip[i];
                self.look.kept_texel[i] = fresh_texel[i];
            }
            self.look.middle[i] = self.look.kept_middle[i];
            self.look.clip[i] = self.look.kept_clip[i];
            let m = self.look.clip[i];
            let texel = self.look.kept_texel[i];
            // for the lookup: x and y 0 to 1
            for j in 0..4 {
                block[i * 16 + j * 4] = m[j * 4] * 0.5 + if j == 3 { 0.5 } else { 0.0 };
                block[i * 16 + j * 4 + 1] = m[j * 4 + 1] * 0.5 + if j == 3 { 0.5 } else { 0.0 };
                block[i * 16 + j * 4 + 2] = m[j * 4 + 2];
                block[i * 16 + j * 4 + 3] = m[j * 4 + 3];
            }
            block[CASCADES * 16 + i] = texel;
        }
        block[CASCADES * 16 + 4] = self.look.origin[0];
        block[CASCADES * 16 + 5] = self.look.origin[1];
        block[CASCADES * 16 + 6] = self.look.time;
        block[CASCADES * 16 + 7] = self.look.sea;
        for i in 0..self.look.wake.len() {
            block[BLOCK_WAKE + i] = self.look.wake[i];
        }
        block[BLOCK_JOIN] = self.look.join[0];
        block[BLOCK_JOIN + 1] = self.look.join[1];
        block[BLOCK_JOIN + 2] = 1.0 / (self.look.map_side as f32);
        // Active car headlamp / player flashlight perspective shadow map.
        self.look.spot_on = false;
        block[BLOCK_SPOT_INFO] = 0.0;
        block[BLOCK_SPOT_INFO + 1] = 1.0 / (SPOT_SIDE as f32);
        if self.look.day_on && self.look.day.len() >= 44 && self.look.day[39] > 0.01 {
            let car = Vec3::new(self.look.day[36], self.look.day[37], self.look.day[38]);
            let dir_raw = Vec3::new(self.look.day[40], self.look.day[41], self.look.day[42]);
            let half_len = self.look.day[43];
            let dir_len = dir_raw.length();
            if dir_len > 1.0e-4 {
                let fwd0 = dir_raw * (1.0 / dir_len);
                let (origin, fwd, fov, near, far) = if half_len > 0.0 {
                    let aim = (fwd0 + Vec3::new(0.0, -0.055, 0.0)).normalized();
                    (car + fwd0 * half_len + Vec3::new(0.0, 0.30, 0.0), aim, 96.0f32 * (3.14159265 / 180.0), 0.15f32, 19.0f32)
                } else {
                    (car, fwd0, 78.0f32 * (3.14159265 / 180.0), 0.08f32, 16.5f32)
                };
                let r_raw = fwd.cross(Vec3::new(0.0, 1.0, 0.0));
                let r_vec = if r_raw.length_sq() > 1.0e-6 { r_raw.normalized() } else { Vec3::new(1.0, 0.0, 0.0) };
                let u_vec = r_vec.cross(fwd);
                let s = 1.0 / (fov * 0.5).tan();
                let k = far / (far - near);
                let er = origin.dot(r_vec);
                let eu = origin.dot(u_vec);
                let ef = origin.dot(fwd);
                let mut m = [0.0f32; 16];
                m[0] = r_vec.x * s; m[4] = r_vec.y * s; m[8] = r_vec.z * s; m[12] = -er * s;
                m[1] = u_vec.x * s; m[5] = u_vec.y * s; m[9] = u_vec.z * s; m[13] = -eu * s;
                m[2] = fwd.x * k;   m[6] = fwd.y * k;   m[10] = fwd.z * k;  m[14] = (-ef - near) * k;
                m[3] = fwd.x;       m[7] = fwd.y;       m[11] = fwd.z;      m[15] = -ef;
                self.look.spot_clip = m;
                self.look.spot_center = origin + fwd * (far * 0.5);
                self.look.spot_radius = far * 0.55;
                self.look.spot_on = true;
                for j in 0..4 {
                    block[BLOCK_SPOT + j * 4] = m[j * 4] * 0.5 + m[j * 4 + 3] * 0.5;
                    block[BLOCK_SPOT + j * 4 + 1] = m[j * 4 + 1] * 0.5 + m[j * 4 + 3] * 0.5;
                    block[BLOCK_SPOT + j * 4 + 2] = m[j * 4 + 2];
                    block[BLOCK_SPOT + j * 4 + 3] = m[j * 4 + 3];
                }
                block[BLOCK_SPOT_INFO] = 1.0;
            }
        }
        if self.cloud.on {
            let v = self.cloud.for_look(self.look.origin);
            for i in 0..4 {
                block[CASCADES * 16 + 8 + i] = v[i];
            }
        }
        let slot = self.frame_slot;
        // SAFETY: the block is mapped, BLOCK_BYTES long, and the previous frame that read this slot is done (begin_frame waited for it)
        unsafe { std::ptr::copy_nonoverlapping(block.as_ptr() as *const u8, self.look.block_ptr[slot], BLOCK_BYTES) };
        if self.look.day_on {
            // SAFETY: mapped, DAY_FLOATS floats long (look_day checked the length), and nothing reads this slot: its last frame is done
            unsafe { std::ptr::copy_nonoverlapping(self.look.day.as_ptr() as *const u8, self.look.day_ptr[slot], DAY_FLOATS * 4) };
        }
    }

    // Notes of what the frame draws (see Caster).
    pub(super) fn look_cast(&mut self, buffer: u64, block: usize, offset: u64, verts: u32, at: Vec3, center: Vec3, radius: f32) {
        if self.look.on {
            self.look.casters.push(Caster { buffer: buffer, block: block, offset: offset, verts: verts, index_at: 0, inst: 0, count: 0, inst_buffer: buffer, grove: None, at: at, center: center, radius: radius, people: false });
        }
    }

    pub(super) fn look_cast_crowd(&mut self, buffer: u64, offset: u64, verts: u32, inst: u64, count: u32, people: bool, bounds: Option<(Vec3, f32)>) {
        if self.look.on {
            let (center, radius) = match if people { self.look.pending_crowd_bounds } else { bounds } {
                Some(b) => b,
                None => (Vec3::ZERO, -1.0),
            };
            self.look.casters.push(Caster { buffer: buffer, block: usize::MAX, offset: offset, verts: verts, index_at: 0, inst: inst, count: count, inst_buffer: buffer, grove: None, at: Vec3::ZERO, center: center, radius: radius, people: people });
        }
    }

    // As look_cast_crowd for a list of branching trees whose records are in a buffer of their own, for shadow map `map` alone.
    pub(super) fn look_cast_grove(&mut self, buffer: u64, offset: u64, index_at: u64, verts: u32, inst_buffer: u64, inst: u64, count: u32, wind: [f32; 4], map: usize) {
        if self.look.on {
            self.look.casters.push(Caster { buffer: buffer, block: usize::MAX, offset: offset, verts: verts, index_at: index_at, inst: inst, count: count, inst_buffer: inst_buffer, grove: Some((wind, map)), at: Vec3::ZERO, center: Vec3::ZERO, radius: -1.0, people: false });
        }
    }

    // The same for a shared mesh with its records in a buffer of their own (Gpu::swarm_draw).
    pub(super) fn look_cast_swarm(&mut self, buffer: u64, offset: u64, verts: u32, inst_buffer: u64, inst: u64, list: &[HordeInstance], people: bool) {
        if !self.look.on || list.is_empty() {
            return;
        }
        let mut lo = Vec3::new(list[0].row0[3], list[0].row1[3], list[0].row2[3]);
        let mut hi = lo;
        for h in list.iter() {
            let p = Vec3::new(h.row0[3], h.row1[3], h.row2[3]);
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let center = (lo + hi) * 0.5;
        let radius = (hi - center).length() + 1.5;
        self.look.casters.push(Caster { buffer: buffer, block: usize::MAX, offset: offset, verts: verts, index_at: 0, inst: inst, count: list.len() as u32, inst_buffer: inst_buffer, grove: None, at: Vec3::ZERO, center: center, radius: radius, people: people });
    }

    // At the end of a frame: the shadow maps' own command buffer, which the caller submits in front of the frame's.
    pub(super) fn look_record_shadows(&mut self) -> Result<VkCommandBuffer, String> {
        let slot = self.frame_slot;
        let cmd = self.look.cmd[slot];
        let map_side = self.look.map_side;
        let tile = self.look.tile;
        let begin = VkCommandBufferBeginInfo { s_type: STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, p_next: null(), flags: COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT, p_inheritance_info: null() };
        // SAFETY: the command buffer is idle: begin_frame waited for this slot's last frame
        let r = unsafe { vkBeginCommandBuffer(cmd, &begin) };
        vk("vkBeginCommandBuffer", r)?;
        self.marks.reset(cmd, marks::SHADOWS_BEGIN, marks::SHADOWS + 1);
        self.marks.mark(cmd, marks::SHADOWS_BEGIN);
        let clear = VkClearValue { v: [1.0, 0.0, 0.0, 0.0] };
        let all = self.look.shadow_update[0] && self.look.shadow_update[1] && self.look.shadow_update[2] && self.look.shadow_update[3];
        if all {
            let rp = VkRenderPassBeginInfo {
                s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
                p_next: null(),
                render_pass: self.look.pass,
                framebuffer: self.look.framebuffer,
                render_area: VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: map_side as u32, height: map_side as u32 } },
                clear_value_count: 1,
                p_clear_values: &clear,
            };
            // SAFETY: recording; the clear value matches the one attachment
            unsafe { vkCmdBeginRenderPass(cmd, &rp, SUBPASS_CONTENTS_INLINE) };
        } else {
            let rp = VkRenderPassBeginInfo {
                s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
                p_next: null(),
                render_pass: self.look.pass_keep,
                framebuffer: self.look.framebuffer_keep,
                render_area: VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: map_side as u32, height: map_side as u32 } },
                clear_value_count: 0,
                p_clear_values: null(),
            };
            let clear_att = VkClearAttachment { aspect_mask: IMAGE_ASPECT_DEPTH_BIT, color_attachment: 0, clear_value: clear };
            let mut rects: [VkClearRect; CASCADES] = [VkClearRect { rect: VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: 0, height: 0 } }, base_array_layer: 0, layer_count: 1 }; CASCADES];
            let mut rect_count: u32 = 0;
            for i in 0..CASCADES {
                if self.look.shadow_update[i] {
                    rects[rect_count as usize] = VkClearRect {
                        rect: VkRect2D { offset: VkOffset2D { x: ((i & 1) as i32) * tile, y: ((i >> 1) as i32) * tile }, extent: VkExtent2D { width: tile as u32, height: tile as u32 } },
                        base_array_layer: 0,
                        layer_count: 1,
                    };
                    rect_count += 1;
                }
            }
            // SAFETY: recording inside pass_keep; depth attachment is loaded and only updated cascade tiles are cleared
            unsafe {
                vkCmdBeginRenderPass(cmd, &rp, SUBPASS_CONTENTS_INLINE);
                if rect_count > 0 {
                    vkCmdClearAttachments(cmd, 1, &clear_att, rect_count, rects.as_ptr());
                }
            }
        }
        for i in 0..CASCADES {
            if !self.look.shadow_update[i] {
                continue;
            }
            let x = ((i & 1) as i32) * tile;
            let y = ((i >> 1) as i32) * tile;
            let viewport = VkViewport { x: x as f32, y: y as f32, width: tile as f32, height: tile as f32, min_depth: 0.0, max_depth: 1.0 };
            let scissor = VkRect2D { offset: VkOffset2D { x: x, y: y }, extent: VkExtent2D { width: tile as u32, height: tile as u32 } };
            // SAFETY: recording; the shadow pipelines have viewport and scissor as dynamic state
            unsafe {
                vkCmdSetViewport(cmd, 0, 1, &viewport);
                vkCmdSetScissor(cmd, 0, 1, &scissor);
            }
            let mut pc = [0.0f32; 32];
            for k in 0..16 {
                pc[k] = self.look.clip[i][k];
            }
            let r = RADII[i];
            let mut bound = usize::MAX;
            let mut bound_buf: u64 = 0;
            for c in self.look.casters.iter() {
                if c.radius >= 0.0 {
                    let d = c.center - self.look.middle[i];
                    if d.dot(self.look.right).abs() > r + c.radius || d.dot(self.look.up).abs() > r + c.radius || d.dot(self.look.sun).abs() > r + REACH_UP + c.radius {
                        continue;
                    }
                }
                if let Some((wind, map)) = c.grove {
                    if map != i {
                        continue;
                    }
                    // Outer shadow cascades (120u, 330u): leaf shiver is sub-pixel, skip the weather wind trig branch.
                    pc[27] = if i >= 2 { 0.0 } else { self.look.wind };
                    for k in 0..4 {
                        pc[28 + k] = wind[k];
                    }
                }
                let want = if c.grove.is_some() { P_SHADOW_GROVE } else if c.people { P_SHADOW_PEOPLE } else if c.count > 0 { P_SHADOW_HORDE } else { P_SHADOW };
                pc[16] = c.at.x;
                pc[17] = c.at.y;
                pc[18] = c.at.z;
                // SAFETY: recording inside the pass the pipelines were made for; the caster's buffers hold what the frame's own draw call
                // read from them; pc is FRAME_PUSH_BYTES long
                unsafe {
                    if bound != want {
                        vkCmdBindPipeline(cmd, PIPELINE_BIND_POINT_GRAPHICS, self.look.pipes[want]);
                        bound = want;
                    }
                    vkCmdPushConstants(cmd, self.look.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
                    if c.count == 0 && c.block != usize::MAX {
                        let first_vert = (c.offset / (VERTEX_BYTES as u64)) as u32;
                        if bound_buf != c.buffer {
                            let offs: [u64; 1] = [0];
                            let bufs: [u64; 1] = [c.buffer];
                            vkCmdBindVertexBuffers(cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
                            bound_buf = c.buffer;
                        }
                        vkCmdDraw(cmd, c.verts, 1, first_vert, 0);
                    } else {
                        let bufs: [u64; 2] = [c.buffer, c.inst_buffer];
                        let offs: [u64; 2] = [c.offset, c.inst];
                        vkCmdBindVertexBuffers(cmd, 0, if c.count > 0 { 2 } else { 1 }, bufs.as_ptr(), offs.as_ptr());
                        if c.index_at > 0 {
                            vkCmdBindIndexBuffer(cmd, c.buffer, c.index_at, INDEX_TYPE_UINT32);
                            vkCmdDrawIndexed(cmd, c.verts, c.count, 0, 0, 0);
                        } else {
                            vkCmdDraw(cmd, c.verts, if c.count > 0 { c.count } else { 1 }, 0, 0);
                        }
                        bound_buf = 0;
                    }
                }
            }
        }
        // SAFETY: recording, inside the render pass
        unsafe { vkCmdEndRenderPass(cmd) };
        if self.look.spot_on || !self.look.spot_ready {
            let srp = VkRenderPassBeginInfo {
                s_type: STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO,
                p_next: null(),
                render_pass: self.look.pass,
                framebuffer: self.look.spot_fb,
                render_area: VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: SPOT_SIDE as u32, height: SPOT_SIDE as u32 } },
                clear_value_count: 1,
                p_clear_values: &clear,
            };
            let svp = VkViewport { x: 0.0, y: 0.0, width: SPOT_SIDE as f32, height: SPOT_SIDE as f32, min_depth: 0.0, max_depth: 1.0 };
            let ssc = VkRect2D { offset: VkOffset2D { x: 0, y: 0 }, extent: VkExtent2D { width: SPOT_SIDE as u32, height: SPOT_SIDE as u32 } };
            // SAFETY: recording; spot_fb matches self.look.pass and clear value
            unsafe {
                vkCmdBeginRenderPass(cmd, &srp, SUBPASS_CONTENTS_INLINE);
                vkCmdSetViewport(cmd, 0, 1, &svp);
                vkCmdSetScissor(cmd, 0, 1, &ssc);
            }
            if self.look.spot_on {
                let mut pc = [0.0f32; 32];
                for k in 0..16 {
                    pc[k] = self.look.spot_clip[k];
                }
                let mut bound = usize::MAX;
                let mut bound_buf: u64 = 0;
                for c in self.look.casters.iter() {
                    if c.radius >= 0.0 {
                        let d = c.center - self.look.spot_center;
                        let max_d = self.look.spot_radius + c.radius;
                        if d.length_sq() > max_d * max_d {
                            continue;
                        }
                    }
                    if let Some((wind, map)) = c.grove {
                        if map > 1 {
                            continue;
                        }
                        pc[27] = self.look.wind;
                        for k in 0..4 {
                            pc[28 + k] = wind[k];
                        }
                    }
                    let want = if c.grove.is_some() { P_SHADOW_GROVE } else if c.people { P_SHADOW_PEOPLE } else if c.count > 0 { P_SHADOW_HORDE } else { P_SHADOW };
                    pc[16] = c.at.x;
                    pc[17] = c.at.y;
                    pc[18] = c.at.z;
                    // SAFETY: recording inside self.look.pass; caster buffers are valid; pc is FRAME_PUSH_BYTES long
                    unsafe {
                        if bound != want {
                            vkCmdBindPipeline(cmd, PIPELINE_BIND_POINT_GRAPHICS, self.look.pipes[want]);
                            bound = want;
                        }
                        vkCmdPushConstants(cmd, self.look.layout, SHADER_STAGE_VERTEX_BIT | SHADER_STAGE_FRAGMENT_BIT, 0, FRAME_PUSH_BYTES, pc.as_ptr() as *const u8);
                        if c.count == 0 && c.block != usize::MAX {
                            let first_vert = (c.offset / (VERTEX_BYTES as u64)) as u32;
                            if bound_buf != c.buffer {
                                let offs: [u64; 1] = [0];
                                let bufs: [u64; 1] = [c.buffer];
                                vkCmdBindVertexBuffers(cmd, 0, 1, bufs.as_ptr(), offs.as_ptr());
                                bound_buf = c.buffer;
                            }
                            vkCmdDraw(cmd, c.verts, 1, first_vert, 0);
                        } else {
                            let bufs: [u64; 2] = [c.buffer, c.inst_buffer];
                            let offs: [u64; 2] = [c.offset, c.inst];
                            vkCmdBindVertexBuffers(cmd, 0, if c.count > 0 { 2 } else { 1 }, bufs.as_ptr(), offs.as_ptr());
                            if c.index_at > 0 {
                                vkCmdBindIndexBuffer(cmd, c.buffer, c.index_at, INDEX_TYPE_UINT32);
                                vkCmdDrawIndexed(cmd, c.verts, c.count, 0, 0, 0);
                            } else {
                                vkCmdDraw(cmd, c.verts, if c.count > 0 { c.count } else { 1 }, 0, 0);
                            }
                            bound_buf = 0;
                        }
                    }
                }
            }
            // SAFETY: recording, inside spot render pass
            unsafe { vkCmdEndRenderPass(cmd) };
            self.look.spot_ready = true;
        }
        self.marks.mark(cmd, marks::SHADOWS);
        // SAFETY: recording
        let r = unsafe { vkEndCommandBuffer(cmd) };
        vk("vkEndCommandBuffer", r)?;
        Ok(cmd)
    }

    // Releases everything of the look (the device is idle). Handles that were never made are 0, which every call below ignores.
    pub(super) fn destroy_look(&mut self) {
        let d = self.device;
        for s in 0..FRAMES {
            let (b, m) = (self.look.block_buf[s], self.look.block_mem[s]);
            self.destroy_buffer(b, m);
            let (b, m) = (self.look.day_buf[s], self.look.day_mem[s]);
            self.destroy_buffer(b, m);
            let (b, m) = (self.look.trample_buf[s], self.look.trample_mem[s]);
            self.destroy_buffer(b, m);
            let (b, m) = (self.look.snow_buf[s], self.look.snow_mem[s]);
            self.destroy_buffer(b, m);
        }
        // SAFETY (each call below): the handle is either 0 (a no-op) or was created from this device, which is idle
        unsafe {
            for i in 0..LOOK_PIPES {
                vkDestroyPipeline(d, self.look.pipes[i], null());
                vkDestroyPipeline(d, self.look.day_pipes[i], null());
            }
            for i in 0..DAY_MODULES {
                vkDestroyShaderModule(d, self.look.day_modules[i], null());
            }
            vkDestroyPipelineLayout(d, self.look.far_layout, null());
            for i in 0..LOOK_MODULES {
                vkDestroyShaderModule(d, self.look.modules[i], null());
            }
            vkDestroyPipelineLayout(d, self.look.layout, null());
            vkDestroyDescriptorPool(d, self.look.pool, null());
            vkDestroyDescriptorSetLayout(d, self.look.set_layout, null());
            vkDestroySampler(d, self.look.trample_sampler, null());
            vkDestroySampler(d, self.look.sampler, null());
            vkDestroyFramebuffer(d, self.look.spot_fb, null());
            vkDestroyFramebuffer(d, self.look.framebuffer_keep, null());
            vkDestroyFramebuffer(d, self.look.framebuffer, null());
            vkDestroyRenderPass(d, self.look.pass_keep, null());
            vkDestroyRenderPass(d, self.look.pass, null());
            vkDestroyImageView(d, self.look.spot_view, null());
            vkDestroyImage(d, self.look.spot_image, null());
            vkDestroyImageView(d, self.look.view, null());
            vkDestroyImage(d, self.look.image, null());
        }
        let sm = self.look.spot_mem;
        self.free_memory(sm);
        let m = self.look.mem;
        self.free_memory(m);
        self.look = Look::off();
    }
}

// ---- Startup-baked 128x128 directional FFT wind-wave map (adapted from EnglandRPG tools/bluff/maps.py::ruffle) ----

fn fft_next_u32(s: &mut u32) -> f64 {
    let mut a = (*s).wrapping_add(0x6d2b79f5u32);
    *s = a;
    a = (a ^ (a >> 15)).wrapping_mul(a | 1u32);
    a ^= a.wrapping_add((a ^ (a >> 7)).wrapping_mul(a | 61u32));
    ((a ^ (a >> 14)) >> 8) as f64 / 16777216.0
}

fn fft_gaussian(s: &mut u32) -> f64 {
    let mut u1 = fft_next_u32(s);
    if u1 < 1.0e-7 {
        u1 = 1.0e-7;
    }
    let u2 = fft_next_u32(s);
    (-2.0 * u1.ln()).sqrt() * (6.283185307179586 * u2).cos()
}

fn fft1d_inv(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j: usize = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            let tr = re[i];
            re[i] = re[j];
            re[j] = tr;
            let ti = im[i];
            im[i] = im[j];
            im[j] = ti;
        }
    }
    let mut len: usize = 2;
    while len <= n {
        let ang = 6.283185307179586 / (len as f64);
        let wlr = ang.cos();
        let wli = ang.sin();
        let half = len >> 1;
        let mut i: usize = 0;
        while i < n {
            let mut wr = 1.0f64;
            let mut wi = 0.0f64;
            for k in 0..half {
                let a = i + k;
                let b = a + half;
                let ur = re[a];
                let ui = im[a];
                let vr = re[b] * wr - im[b] * wi;
                let vi = re[b] * wi + im[b] * wr;
                re[a] = ur + vr;
                im[a] = ui + vi;
                re[b] = ur - vr;
                im[b] = ui - vi;
                let nwr = wr * wlr - wi * wli;
                wi = wr * wli + wi * wlr;
                wr = nwr;
            }
            i += len;
        }
        len <<= 1;
    }
    let inv_n = 1.0 / (n as f64);
    for i in 0..n {
        re[i] *= inv_n;
        im[i] *= inv_n;
    }
}

fn ifft2d(re: &mut [f64], im: &mut [f64], n: usize) {
    let mut rr: Vec<f64> = vec![0.0; n];
    let mut ri: Vec<f64> = vec![0.0; n];
    for y in 0..n {
        let off = y * n;
        for x in 0..n {
            rr[x] = re[off + x];
            ri[x] = im[off + x];
        }
        fft1d_inv(&mut rr, &mut ri);
        for x in 0..n {
            re[off + x] = rr[x];
            im[off + x] = ri[x];
        }
    }
    for x in 0..n {
        for y in 0..n {
            rr[y] = re[y * n + x];
            ri[y] = im[y * n + x];
        }
        fft1d_inv(&mut rr, &mut ri);
        for y in 0..n {
            re[y * n + x] = rr[y];
            im[y * n + x] = ri[y];
        }
    }
}

fn fft_byte(v: f64) -> u8 {
    let c = if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v };
    (c * 255.0 + 0.5) as u8
}

// 130x130 RGBA8 (128x128 with a 1-texel periodic border): R = dx, G = dy, B = crest, A = 255.
fn waves_fft_map() -> Vec<u8> {
    let n: usize = 128;
    let total = n * n;
    let metres = 32.0f64;
    let pi = 3.141592653589793f64;
    let peak = 2.0 * pi / 2.6;
    let wx = 0.50f64;
    let wy = -0.866f64;
    let k_scale = 2.0 * pi / metres;
    let max_k = pi * (n as f64) / metres * 0.8;
    let mut seed: u32 = 2209u32;

    let mut f_re: Vec<f64> = vec![0.0; total];
    let mut f_im: Vec<f64> = vec![0.0; total];
    let mut dx_re: Vec<f64> = vec![0.0; total];
    let mut dx_im: Vec<f64> = vec![0.0; total];
    let mut dy_re: Vec<f64> = vec![0.0; total];
    let mut dy_im: Vec<f64> = vec![0.0; total];

    for iy in 0..n {
        let ky_i = if iy <= n / 2 { iy as f64 } else { (iy as f64) - (n as f64) };
        let ky = ky_i * k_scale;
        for ix in 0..n {
            let kx_i = if ix <= n / 2 { ix as f64 } else { (ix as f64) - (n as f64) };
            let kx = kx_i * k_scale;
            let r = (kx * kx + ky * ky).sqrt();
            if r < 1.0e-6 || r >= max_k {
                continue;
            }
            let dot_w = (kx * wx + ky * wy) / r;
            let toward = if dot_w > 0.0 { dot_w } else { 0.0 };
            let pr = peak / r;
            let r2 = r * r;
            let r4 = r2 * r2;
            let dir_term = (toward * toward * toward.sqrt()) + 0.03;
            let amp = ((-1.25 * pr * pr).exp() * dir_term / r4).sqrt();
            let nr = fft_gaussian(&mut seed) * amp;
            let ni = fft_gaussian(&mut seed) * amp;
            let idx = iy * n + ix;
            f_re[idx] = nr;
            f_im[idx] = ni;
            dx_re[idx] = -kx * ni;
            dx_im[idx] = kx * nr;
            dy_re[idx] = -ky * ni;
            dy_im[idx] = ky * nr;
        }
    }

    ifft2d(&mut f_re, &mut f_im, n);
    ifft2d(&mut dx_re, &mut dx_im, n);
    ifft2d(&mut dy_re, &mut dy_im, n);

    let mut mean_h = 0.0f64;
    let mut ms_slope = 0.0f64;
    for i in 0..total {
        mean_h += f_re[i];
        ms_slope += dx_re[i] * dx_re[i] + dy_re[i] * dy_re[i];
    }
    mean_h /= total as f64;
    let mut var_h = 0.0f64;
    for i in 0..total {
        let d = f_re[i] - mean_h;
        var_h += d * d;
    }
    let mut std_h = (var_h / (total as f64)).sqrt();
    if std_h < 1.0e-6 {
        std_h = 1.0;
    }
    let mut rms_slope = (ms_slope / (total as f64)).sqrt();
    if rms_slope < 1.0e-6 {
        rms_slope = 1.0;
    }
    let slope_scale = 0.21 / rms_slope;

    let side = n + 2;
    let mut out: Vec<u8> = vec![0u8; side * side * 4];
    for y in 0..side {
        let sy = (y + n - 1) % n;
        for x in 0..side {
            let sx = (x + n - 1) % n;
            let i = sy * n + sx;
            let o = (y * side + x) * 4;
            let dx = (dx_re[i] * slope_scale).max(-1.0).min(1.0);
            let dy = (dy_re[i] * slope_scale).max(-1.0).min(1.0);
            let crest = ((f_re[i] - mean_h) / std_h).max(-2.5).min(2.5);
            out[o] = fft_byte(dx * 0.5 + 0.5);
            out[o + 1] = fft_byte(dy * 0.5 + 0.5);
            out[o + 2] = fft_byte(crest * 0.18 + 0.5);
            out[o + 3] = 255;
        }
    }
    out
}
